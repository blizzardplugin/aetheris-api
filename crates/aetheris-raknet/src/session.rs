//! Sessões RakNet 6 com janelas finitas, retransmissão e reassembly supervisionado.
use crate::{
    DecodeError, Reader,
    frame::{Datagram, Frame, Split, decode_ack, single_ack},
    write_address, write_le24,
};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    net::SocketAddrV4,
    time::{Duration, Instant},
};

const MASK: u32 = 0xffffff;
const WINDOW: u32 = 256;
const MAX_PENDING: usize = 64;
const MAX_BUFFERED_BYTES: usize = 256 * 1024;
const RETRY: Duration = Duration::from_millis(500);
const FAST_RETRY: Duration = Duration::from_millis(50);
const MAX_FAST_RETRIES: u8 = 2;
const MAX_RETRIES: u8 = 8;
fn advance(value: u32) -> u32 {
    (value + 1) & MASK
}
fn distance(a: u32, b: u32) -> u32 {
    a.wrapping_sub(b) & MASK
}
struct Window {
    next: u32,
    seen: VecDeque<u32>,
}
impl Window {
    fn new() -> Self {
        Self {
            next: 0,
            seen: VecDeque::new(),
        }
    }
    fn receive(&mut self, index: u32) -> Result<Option<Vec<u32>>, DecodeError> {
        if self.seen.contains(&index) {
            return Ok(None);
        }
        let ahead = distance(index, self.next);
        let missing = if ahead < WINDOW {
            let mut missing = Vec::new();
            let mut cursor = self.next;
            while cursor != index {
                missing.push(cursor);
                cursor = advance(cursor);
            }
            self.next = advance(index);
            missing
        } else if distance(self.next, index) <= WINDOW {
            Vec::new()
        } else {
            return Err(DecodeError::Limit);
        };
        self.seen.push_back(index);
        if self.seen.len() > WINDOW as usize {
            self.seen.pop_front();
        }
        Ok(Some(missing))
    }
}
struct Pending {
    bytes: Vec<u8>,
    sent: Instant,
    retries: u8,
    nacked: bool,
    fast_retries: u8,
}
struct Queued {
    bytes: Vec<u8>,
    cursor: usize,
    order: u32,
    split_id: u16,
    count: usize,
}
struct Reassembly {
    count: u32,
    reliability: u8,
    order: Option<(u32, u8)>,
    parts: BTreeMap<u32, Vec<u8>>,
    bytes: usize,
    expires: Instant,
}
/// Saídas limitadas de um datagrama: o caller aplica somente após sucesso.
#[derive(Default, Debug)]
pub struct SessionOutput {
    /// ACKs, NACKs e respostas de transporte.
    pub datagrams: Vec<Vec<u8>>,
    /// Payloads de aplicação com prefixo 0xfe, ainda não autenticados.
    pub application: Vec<Vec<u8>>,
    /// Indicação de encerramento solicitado pelo cliente.
    pub disconnect: bool,
}
/// Estado de handshake; Connected não significa login ou mundo sincronizado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionState {
    /// Request 2 concluído, aguardando client connect.
    Connecting,
    /// Server handshake enviado, aguardando client handshake.
    AwaitingHandshake,
    /// Transporte conectado sem autenticação de aplicação.
    Connected,
}
/// Recursos por sessão: 64 retransmissões retidas, 4 splits e 256 KiB por fila.
pub struct Session {
    peer: SocketAddrV4,
    server: SocketAddrV4,
    client_id: u64,
    mtu: usize,
    timeout: Duration,
    last_seen: Instant,
    created: Instant,
    state: SessionState,
    receive: Window,
    messages: Window,
    send_seq: u32,
    send_message: u32,
    send_order: u32,
    split_id: u16,
    pending: BTreeMap<u32, Pending>,
    ordered: BTreeMap<(u8, u32), Vec<u8>>,
    ordered_bytes: usize,
    expected: [u32; 32],
    sequenced: [Option<u32>; 32],
    splits: HashMap<u16, Reassembly>,
    split_bytes: usize,
    queued: VecDeque<Queued>,
    queued_bytes: usize,
}
impl Session {
    /// Requisição offline já validada. Cada sessão mantém cotas próprias.
    pub fn new(
        peer: SocketAddrV4,
        server: SocketAddrV4,
        client_id: u64,
        mtu: u16,
        timeout: Duration,
        now: Instant,
    ) -> Result<Self, DecodeError> {
        if !(400..=1492).contains(&mtu) || timeout.is_zero() || client_id == 0 {
            return Err(DecodeError::Limit);
        }
        Ok(Self {
            peer,
            server,
            client_id,
            mtu: mtu as usize,
            timeout,
            last_seen: now,
            created: now,
            state: SessionState::Connecting,
            receive: Window::new(),
            messages: Window::new(),
            send_seq: 0,
            send_message: 0,
            send_order: 0,
            split_id: 0,
            pending: BTreeMap::new(),
            ordered: BTreeMap::new(),
            ordered_bytes: 0,
            expected: [0; 32],
            sequenced: [None; 32],
            splits: HashMap::new(),
            split_bytes: 0,
            queued: VecDeque::new(),
            queued_bytes: 0,
        })
    }
    /// Estado observável do transporte, sem status de jogador.
    pub fn state(&self) -> SessionState {
        self.state
    }
    /// MTU negociada, em bytes de datagrama.
    pub fn mtu(&self) -> usize {
        self.mtu
    }
    /// Quantidade de datagramas reliable aguardando ACK.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
    /// Quantidade de mensagens lógicas ainda não inteiramente fragmentadas.
    pub fn queued_count(&self) -> usize {
        self.queued.len()
    }
    /// Enfileira uma mensagem inteira sem ultrapassar a janela de retransmissão.
    /// Fragmentos são emitidos por poll conforme ACKs liberam slots.
    pub fn queue_reliable(&mut self, bytes: Vec<u8>) -> Result<(), DecodeError> {
        let count = bytes.len().div_ceil(self.mtu - 24);
        if bytes.is_empty()
            || bytes.len() > MAX_BUFFERED_BYTES
            || count > 128
            || self.queued.len() >= 64
            || self.queued_bytes + bytes.len() > MAX_BUFFERED_BYTES
        {
            return Err(DecodeError::Limit);
        }
        let order = self.send_order;
        self.send_order = advance(order);
        let split_id = self.split_id;
        self.split_id = self.split_id.wrapping_add(1);
        self.queued_bytes += bytes.len();
        self.queued.push_back(Queued {
            bytes,
            cursor: 0,
            order,
            split_id,
            count,
        });
        Ok(())
    }
    fn flush_queued(&mut self, now: Instant) -> Result<Vec<Vec<u8>>, DecodeError> {
        let mut out = Vec::new();
        let maximum = self.mtu - 24;
        while self.pending.len() < MAX_PENDING {
            let Some(mut next) = self.queued.pop_front() else {
                break;
            };
            let index = next.cursor / maximum;
            let end = (next.cursor + maximum).min(next.bytes.len());
            let split = if next.count > 1 {
                Some(Split {
                    count: next.count as u32,
                    id: next.split_id,
                    index: index as u32,
                })
            } else {
                None
            };
            out.push(self.encode(&next.bytes[next.cursor..end], true, split, next.order, now)?);
            next.cursor = end;
            if next.cursor == next.bytes.len() {
                self.queued_bytes -= next.bytes.len();
            } else {
                self.queued.push_front(next);
            }
        }
        Ok(out)
    }
    fn encode(
        &mut self,
        payload: &[u8],
        reliable: bool,
        split: Option<Split>,
        order: u32,
        now: Instant,
    ) -> Result<Vec<u8>, DecodeError> {
        if payload.is_empty()
            || payload.len() > 8191
            || (reliable && self.pending.len() >= MAX_PENDING)
        {
            return Err(DecodeError::Limit);
        }
        let seq = self.send_seq;
        self.send_seq = advance(seq);
        let mut out = vec![0x84];
        write_le24(&mut out, seq);
        out.push(if reliable { 0x60 } else { 0 } | if split.is_some() { 0x10 } else { 0 });
        out.extend(((payload.len() * 8) as u16).to_be_bytes());
        if reliable {
            write_le24(&mut out, self.send_message);
            self.send_message = advance(self.send_message);
            write_le24(&mut out, order);
            out.push(0);
        }
        if let Some(s) = split {
            out.extend(s.count.to_be_bytes());
            out.extend(s.id.to_be_bytes());
            out.extend(s.index.to_be_bytes());
        }
        out.extend(payload);
        if out.len() > self.mtu {
            return Err(DecodeError::Limit);
        }
        if reliable {
            self.pending.insert(
                seq,
                Pending {
                    bytes: out.clone(),
                    sent: now,
                    retries: 0,
                    nacked: false,
                    fast_retries: 0,
                },
            );
        }
        Ok(out)
    }
    /// Envio reliable ordered, fragmentado quando necessário; fila é pré-verificada.
    pub fn send_reliable(
        &mut self,
        payload: &[u8],
        now: Instant,
    ) -> Result<Vec<Vec<u8>>, DecodeError> {
        if payload.is_empty() || payload.len() > MAX_BUFFERED_BYTES {
            return Err(DecodeError::Limit);
        }
        let maximum = self.mtu - 24;
        let count = payload.len().div_ceil(maximum);
        if count > 128 || self.pending.len() + count > MAX_PENDING {
            return Err(DecodeError::Limit);
        }
        let order = self.send_order;
        self.send_order = advance(order);
        let id = self.split_id;
        self.split_id = self.split_id.wrapping_add(1);
        let mut out = Vec::with_capacity(count);
        for (index, part) in payload.chunks(maximum).enumerate() {
            let split = if count > 1 {
                Some(Split {
                    count: count as u32,
                    id,
                    index: index as u32,
                })
            } else {
                None
            };
            out.push(self.encode(part, true, split, order, now)?);
        }
        Ok(out)
    }
    /// Valida timeout, expira fragmentos e repete pacotes com número limitado de tentativas.
    pub fn poll(&mut self, now: Instant) -> Result<Vec<Vec<u8>>, DecodeError> {
        if now.duration_since(self.last_seen) >= self.timeout
            || (self.state != SessionState::Connected
                && now.duration_since(self.created) >= self.timeout)
        {
            return Err(DecodeError::State);
        }
        self.splits.retain(|_, s| {
            if s.expires <= now {
                self.split_bytes -= s.bytes;
                false
            } else {
                true
            }
        });
        let mut out = Vec::new();
        for p in self.pending.values_mut() {
            let fast = p.nacked && p.fast_retries < MAX_FAST_RETRIES;
            if now.duration_since(p.sent) >= if fast { FAST_RETRY } else { RETRY } {
                if p.retries >= MAX_RETRIES {
                    return Err(DecodeError::State);
                }
                if fast {
                    p.fast_retries += 1;
                } else {
                    p.retries += 1;
                }
                p.nacked = false;
                p.sent = now;
                out.push(p.bytes.clone());
            }
        }
        out.extend(self.flush_queued(now)?);
        Ok(out)
    }
    /// Processa datagrama conectado; caller deve destruir a sessão em erro de estado/formato.
    pub fn receive(&mut self, bytes: &[u8], now: Instant) -> Result<SessionOutput, DecodeError> {
        if bytes.len() > self.mtu {
            return Err(DecodeError::Limit);
        }
        let mut output = SessionOutput::default();
        if matches!(bytes.first(), Some(0xc0 | 0xa0)) {
            let (ack, ranges) = decode_ack(bytes)?;
            for range in ranges {
                if ack {
                    self.pending
                        .retain(|seq, _| *seq < range.start || *seq > range.end);
                } else {
                    for (_, p) in self.pending.range_mut(range.start..=range.end) {
                        // Poll aplica espaçamento e no máximo duas antecipações por datagrama.
                        // NACK repetido não muda sent nem cria trabalho adicional na mesma janela.
                        if p.fast_retries < MAX_FAST_RETRIES {
                            p.nacked = true;
                        }
                    }
                }
            }
        } else {
            let datagram = Datagram::decode(bytes)?;
            output.datagrams.push(single_ack(datagram.sequence)?);
            if let Some(missing) = self.receive.receive(datagram.sequence)? {
                if !missing.is_empty() {
                    let mut nack = vec![0xa0];
                    nack.extend((missing.len() as u16).to_be_bytes());
                    for seq in missing {
                        nack.push(1);
                        write_le24(&mut nack, seq);
                    }
                    output.datagrams.push(nack);
                }
                for frame in datagram.frames {
                    if let Some(index) = frame.message
                        && self.messages.receive(index)?.is_none()
                    {
                        continue;
                    }
                    self.frame(frame, now, &mut output)?;
                }
            }
        }
        if output.datagrams.len() > 64 {
            return Err(DecodeError::Limit);
        }
        self.last_seen = now;
        Ok(output)
    }
    fn frame(
        &mut self,
        frame: Frame<'_>,
        now: Instant,
        out: &mut SessionOutput,
    ) -> Result<(), DecodeError> {
        let reliability = frame.reliability;
        let order = frame.order;
        let payload = if let Some(split) = frame.split {
            if !self.splits.contains_key(&split.id) && self.splits.len() >= 4 {
                return Err(DecodeError::Limit);
            }
            let entry = self.splits.entry(split.id).or_insert_with(|| Reassembly {
                count: split.count,
                reliability,
                order,
                parts: BTreeMap::new(),
                bytes: 0,
                expires: now + Duration::from_secs(3),
            });
            if entry.count != split.count
                || entry.reliability != reliability
                || entry.order != order
            {
                return Err(DecodeError::Invalid);
            }
            if let Some(previous) = entry.parts.get(&split.index) {
                if previous.as_slice() != frame.payload {
                    return Err(DecodeError::Invalid);
                }
                return Ok(());
            }
            if self.split_bytes + frame.payload.len() > MAX_BUFFERED_BYTES {
                return Err(DecodeError::Limit);
            }
            entry.bytes += frame.payload.len();
            self.split_bytes += frame.payload.len();
            entry.parts.insert(split.index, frame.payload.to_vec());
            if entry.parts.len() != entry.count as usize {
                return Ok(());
            }
            let entry = self
                .splits
                .remove(&split.id)
                .expect("split selecionado existe");
            self.split_bytes -= entry.bytes;
            let mut joined = Vec::with_capacity(entry.bytes);
            for bytes in entry.parts.values() {
                joined.extend(bytes);
            }
            joined
        } else {
            frame.payload.to_vec()
        };
        if let Some((index, channel)) = order {
            let c = channel as usize;
            if reliability == 3 {
                let ahead = distance(index, self.expected[c]);
                if ahead == 0 {
                    self.deliver(&payload, now, out)?;
                    self.expected[c] = advance(index);
                    while let Some(next) = self.ordered.remove(&(channel, self.expected[c])) {
                        self.ordered_bytes -= next.len();
                        self.deliver(&next, now, out)?;
                        self.expected[c] = advance(self.expected[c]);
                    }
                } else if ahead < WINDOW {
                    if self.ordered.len() >= 128
                        || self.ordered_bytes + payload.len() > MAX_BUFFERED_BYTES
                    {
                        return Err(DecodeError::Limit);
                    }
                    if let Some(previous) = self.ordered.get(&(channel, index)) {
                        if previous != &payload {
                            return Err(DecodeError::Invalid);
                        }
                    } else {
                        self.ordered_bytes += payload.len();
                        self.ordered.insert((channel, index), payload);
                    }
                } else if distance(self.expected[c], index) > WINDOW {
                    return Err(DecodeError::Limit);
                }
                return Ok(());
            }
            if let Some(previous) = self.sequenced[c] {
                let delta = distance(index, previous);
                if delta == 0 || delta >= 0x800000 {
                    return Ok(());
                }
            }
            self.sequenced[c] = Some(index);
        }
        self.deliver(&payload, now, out)
    }
    fn deliver(
        &mut self,
        payload: &[u8],
        now: Instant,
        out: &mut SessionOutput,
    ) -> Result<(), DecodeError> {
        let mut r = Reader::new(payload);
        let id = r.u8()?;
        match id {
            9 if self.state != SessionState::Connected => {
                if r.be64()? != self.client_id {
                    return Err(DecodeError::State);
                }
                let ping = r.be64()?;
                if r.u8()? != 0 {
                    return Err(DecodeError::Unsupported(1));
                }
                r.finish()?;
                let mut response = vec![0x10];
                write_address(&mut response, self.peer);
                response.extend([0, 0]);
                for index in 0..10 {
                    write_address(
                        &mut response,
                        if index == 0 {
                            "127.0.0.1:0".parse().expect("endereço estático")
                        } else {
                            "0.0.0.0:0".parse().expect("endereço estático")
                        },
                    );
                }
                response.extend(ping.to_be_bytes());
                response.extend(ping.saturating_add(1000).to_be_bytes());
                out.datagrams
                    .push(self.encode(&response, false, None, 0, now)?);
                self.state = SessionState::AwaitingHandshake;
            }
            0x13 if self.state == SessionState::AwaitingHandshake => {
                let server = r.address()?;
                if server.port() != self.server.port() {
                    return Err(DecodeError::State);
                }
                for _ in 0..10 {
                    r.address()?;
                }
                r.be64()?;
                r.be64()?;
                r.finish()?;
                self.state = SessionState::Connected;
            }
            0 if self.state == SessionState::Connected => {
                let ping = r.be64()?;
                r.finish()?;
                let mut pong = vec![3];
                pong.extend(ping.to_be_bytes());
                out.datagrams.push(self.encode(&pong, false, None, 0, now)?);
            }
            3 if self.state == SessionState::Connected => {
                r.be64()?;
                r.finish()?;
            }
            0x15 => {
                r.finish()?;
                out.disconnect = true;
            }
            0xfe if self.state == SessionState::Connected => {
                if out.application.len() >= 128 {
                    return Err(DecodeError::Limit);
                }
                out.application.push(payload.to_vec());
            }
            id => return Err(DecodeError::Unsupported(id)),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nack_recovers_a_missing_ordered_packet_before_the_full_retry_timeout() {
        let now = Instant::now();
        let mut sender = connected(now);
        let mut receiver = connected(now);
        let missing = sender.send_reliable(&[0xfe, 1], now).unwrap().remove(0);
        let later = sender.send_reliable(&[0xfe, 2], now).unwrap().remove(0);
        let output = receiver
            .receive(&later, now + Duration::from_millis(10))
            .unwrap();
        for packet in output.datagrams {
            sender
                .receive(&packet, now + Duration::from_millis(10))
                .unwrap();
        }
        assert!(
            sender
                .poll(now + Duration::from_millis(49))
                .unwrap()
                .is_empty()
        );
        let retry = sender.poll(now + FAST_RETRY).unwrap();
        assert_eq!(retry, vec![missing]);
        assert_eq!(
            receiver
                .receive(&retry[0], now + FAST_RETRY)
                .unwrap()
                .application,
            vec![vec![0xfe, 1], vec![0xfe, 2]]
        );
    }
    #[test]
    fn repeated_nacks_have_spacing_and_a_finite_fast_retry_budget() {
        let now = Instant::now();
        let mut sender = connected(now);
        sender.send_reliable(&[0xfe, 1], now).unwrap();
        let nack = vec![0xa0, 0, 1, 1, 0, 0, 0];
        for step in 0..25 {
            sender
                .receive(&nack, now + Duration::from_millis(step))
                .unwrap();
        }
        assert_eq!(sender.poll(now + FAST_RETRY).unwrap().len(), 1);
        sender.receive(&nack, now + FAST_RETRY).unwrap();
        assert!(
            sender
                .poll(now + Duration::from_millis(99))
                .unwrap()
                .is_empty()
        );
        assert_eq!(sender.poll(now + FAST_RETRY * 2).unwrap().len(), 1);
        sender.receive(&nack, now + FAST_RETRY * 2).unwrap();
        assert!(sender.poll(now + FAST_RETRY * 3).unwrap().is_empty());
        assert_eq!(sender.poll(now + FAST_RETRY * 2 + RETRY).unwrap().len(), 1);
    }
    fn session(now: Instant) -> Session {
        Session::new(
            "127.0.0.1:1234".parse().unwrap(),
            "127.0.0.1:19132".parse().unwrap(),
            1,
            1200,
            Duration::from_secs(10),
            now,
        )
        .unwrap()
    }
    #[test]
    fn incomplete_handshake_has_an_absolute_deadline() {
        let now = Instant::now();
        let mut s = session(now);
        s.receive(&single_ack(0).unwrap(), now + Duration::from_secs(9))
            .unwrap();
        assert!(s.poll(now + Duration::from_secs(10)).is_err());
    }
    #[test]
    fn fragmented_order_conflict_and_retry_exhaustion_fail_closed() {
        let now = Instant::now();
        let mut sender = connected(now);
        let mut receiver = connected(now);
        let packets = sender.send_reliable(&vec![0xfe; 3000], now).unwrap();
        receiver.receive(&packets[0], now).unwrap();
        let mut wrong = packets[1].clone();
        wrong[10] = 7;
        assert!(receiver.receive(&wrong, now).is_err());
        let mut sender = connected(now);
        sender.send_reliable(&[0xfe, 1], now).unwrap();
        for i in 1..=8 {
            assert!(!sender.poll(now + RETRY * i).unwrap().is_empty());
        }
        assert!(sender.poll(now + RETRY * 9).is_err());
    }
    fn connected(now: Instant) -> Session {
        let mut s = session(now);
        s.state = SessionState::Connected;
        s
    }
    #[test]
    fn large_fragmented_message_flows_through_a_bounded_window() {
        let now = Instant::now();
        let mut sender = connected(now);
        let mut receiver = connected(now);
        let mut payload = vec![9; 100000];
        payload[0] = 0xfe;
        sender.queue_reliable(payload.clone()).unwrap();
        let mut received = Vec::new();
        for round in 0..4 {
            let packets = sender
                .poll(now + Duration::from_millis(round * 100))
                .unwrap();
            assert!(packets.len() <= 64);
            assert!(sender.pending_count() <= 64);
            for packet in packets {
                let output = receiver
                    .receive(&packet, now + Duration::from_millis(round * 100))
                    .unwrap();
                for ack in output.datagrams {
                    sender.receive(&ack, now).unwrap();
                }
                received.extend(output.application);
            }
        }
        assert_eq!(received, vec![payload]);
        assert_eq!(sender.pending_count(), 0);
        assert_eq!(sender.queued_count(), 0);
    }
    #[test]
    fn handshake_and_duplicate_reack() {
        let now = Instant::now();
        let mut client = session(now);
        let mut server = session(now);
        let mut connect = vec![9];
        connect.extend(1u64.to_be_bytes());
        connect.extend(123u64.to_be_bytes());
        connect.push(0);
        let wire = client.send_reliable(&connect, now).unwrap().remove(0);
        let out = server.receive(&wire, now).unwrap();
        assert_eq!(out.datagrams.len(), 2);
        assert_eq!(server.state(), SessionState::AwaitingHandshake);
        assert_eq!(server.receive(&wire, now).unwrap().datagrams.len(), 1);
        let mut handshake = vec![0x13];
        write_address(&mut handshake, "127.0.0.1:19132".parse().unwrap());
        for _ in 0..10 {
            write_address(&mut handshake, "0.0.0.0:0".parse().unwrap());
        }
        handshake.extend([0; 16]);
        let wire = client.send_reliable(&handshake, now).unwrap().remove(0);
        server.receive(&wire, now).unwrap();
        assert_eq!(server.state(), SessionState::Connected);
    }
    #[test]
    fn out_of_order_delivery_and_nack() {
        let now = Instant::now();
        let mut sender = connected(now);
        let mut receiver = connected(now);
        let a = sender.send_reliable(&[0xfe, 1], now).unwrap().remove(0);
        let b = sender.send_reliable(&[0xfe, 2], now).unwrap().remove(0);
        let out = receiver.receive(&b, now).unwrap();
        assert!(out.application.is_empty());
        assert_eq!(out.datagrams[1][0], 0xa0);
        let out = receiver.receive(&a, now).unwrap();
        assert_eq!(out.application, vec![vec![0xfe, 1], vec![0xfe, 2]]);
        assert!(receiver.receive(&a, now).unwrap().application.is_empty());
    }
    #[test]
    fn fragmentation_reassembly_and_ack_cleanup() {
        let now = Instant::now();
        let mut sender = connected(now);
        let mut receiver = connected(now);
        let mut payload = vec![7; 6000];
        payload[0] = 0xfe;
        let packets = sender.send_reliable(&payload, now).unwrap();
        assert!(packets.len() > 1);
        let mut delivered = Vec::new();
        for packet in packets.iter().rev() {
            let output = receiver.receive(packet, now).unwrap();
            for ack in &output.datagrams {
                sender.receive(ack, now).unwrap();
            }
            delivered.extend(output.application);
        }
        assert_eq!(delivered, vec![payload]);
        assert!(sender.pending.is_empty());
        assert!(receiver.splits.is_empty());
        assert_eq!(receiver.split_bytes, 0);
    }
    #[test]
    fn retransmission_timeout_and_limits() {
        let now = Instant::now();
        let mut s = connected(now);
        let original = s.send_reliable(&[0xfe, 1], now).unwrap();
        assert!(s.poll(now + Duration::from_millis(100)).unwrap().is_empty());
        assert_eq!(s.poll(now + RETRY).unwrap(), original);
        s.receive(&single_ack(0).unwrap(), now + RETRY).unwrap();
        assert!(s.poll(now + RETRY * 2).unwrap().is_empty());
        assert!(s.poll(now + Duration::from_secs(11)).is_err());
        for _ in 0..64 {
            s.send_reliable(&[0xfe, 1], now).unwrap();
        }
        assert!(s.send_reliable(&[0xfe, 2], now).is_err());
    }
    #[test]
    fn sequenced_delivery_and_wraparound() {
        let now = Instant::now();
        let mut s = connected(now);
        let mut out = SessionOutput::default();
        for index in [2, 1, 3] {
            s.frame(
                Frame {
                    reliability: 1,
                    message: None,
                    order: Some((index, 0)),
                    split: None,
                    payload: &[0xfe, 9],
                },
                now,
                &mut out,
            )
            .unwrap();
        }
        assert_eq!(out.application.len(), 2);
        let mut w = Window::new();
        w.next = 0xffffff;
        assert!(w.receive(0xffffff).unwrap().is_some());
        assert!(w.receive(0).unwrap().is_some());
        assert!(w.receive(0xffffff).unwrap().is_none());
    }
    #[test]
    fn split_expiration_releases_resource_accounting() {
        let now = Instant::now();
        let mut sender = connected(now);
        let mut receiver = connected(now);
        let payload = vec![0xfe; 3000];
        let packets = sender.send_reliable(&payload, now).unwrap();
        receiver.receive(&packets[0], now).unwrap();
        assert!(receiver.split_bytes > 0);
        receiver.poll(now + Duration::from_secs(4)).unwrap();
        assert_eq!(receiver.split_bytes, 0);
    }
}
