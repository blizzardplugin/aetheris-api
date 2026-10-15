//! Discovery e negociação offline com expiração e cotas antes de criar estado.
use crate::{
    DecodeError, MAGIC, RAKNET_PROTOCOL, Reader, SUPPORTED_RAKNET_PROTOCOLS, write_address,
};
use aetheris_core::config::NetworkConfig;
use std::{
    collections::HashMap,
    net::{IpAddr, SocketAddrV4},
    time::{Duration, Instant},
};
/// Request histórico offline validado.
#[derive(Debug, PartialEq, Eq)]
pub enum OfflinePacket {
    /// Ping 0x01 ou 0x02, com GUID opcional compatível com clientes históricos.
    Ping {
        /// Timestamp devolvido sem interpretação.
        time: u64,
    },
    /// Request 1, MTU expressa pelo comprimento de UDP observado no fork.
    Request1 {
        /// Versão do transporte.
        protocol: u8,
        /// Comprimento total do datagrama.
        mtu: u16,
    },
    /// Request 2 após negociação inicial.
    Request2 {
        /// Endereço do servidor enviado pelo cliente.
        server: SocketAddrV4,
        /// MTU escolhida.
        mtu: u16,
        /// GUID declarado pelo cliente.
        client_id: u64,
    },
}
impl OfflinePacket {
    /// Parsing sem buffers dimensionados por campos do cliente.
    pub fn decode(bytes: &[u8]) -> Result<Self, DecodeError> {
        if bytes.len() > 1492 {
            return Err(DecodeError::Limit);
        }
        let mut r = Reader::new(bytes);
        match r.u8()? {
            1 | 2 => {
                let time = r.be64()?;
                r.magic()?;
                if r.remaining() == 8 {
                    r.be64()?;
                }
                r.finish()?;
                Ok(Self::Ping { time })
            }
            5 => {
                r.magic()?;
                let protocol = r.u8()?;
                let mtu = bytes.len() as u16;
                if r.take(r.remaining())?.iter().any(|b| *b != 0) {
                    return Err(DecodeError::Invalid);
                }
                Ok(Self::Request1 { protocol, mtu })
            }
            7 => {
                r.magic()?;
                let server = r.address()?;
                let mtu = r.be16()?;
                let client_id = r.be64()?;
                r.finish()?;
                Ok(Self::Request2 {
                    server,
                    mtu,
                    client_id,
                })
            }
            id => Err(DecodeError::Unsupported(id)),
        }
    }
}
#[derive(Clone)]
struct Pending {
    mtu: u16,
    expires: Instant,
    negotiated: bool,
    client_id: Option<u64>,
}
struct Rate {
    started: Instant,
    count: u32,
}
/// Estado finito; negociações não são jogadores nem sessões conectadas.
pub struct OfflineServer {
    config: NetworkConfig,
    advertisement: Vec<u8>,
    pending: HashMap<SocketAddrV4, Pending>,
    rates: HashMap<IpAddr, Rate>,
    global: Rate,
    name: String,
    online: usize,
}
impl OfflineServer {
    /// Parâmetros de uma negociação offline ainda válida.
    pub fn negotiation(&self, peer: SocketAddrV4, now: Instant) -> Option<(u64, u16)> {
        let p = self.pending.get(&peer)?;
        if p.negotiated && p.expires > now {
            Some((p.client_id?, p.mtu))
        } else {
            None
        }
    }
    /// Usa a mesma cota por IP para tráfego conectado.
    pub fn allow_connected(&mut self, peer: SocketAddrV4, now: Instant) -> bool {
        self.allow(IpAddr::V4(*peer.ip()), now)
    }
    /// Limpa negociação quando a sessão é destruída.
    pub fn remove(&mut self, peer: SocketAddrV4) {
        self.pending.remove(&peer);
    }
    /// Config deve ter passado por validação. Cotas permanecem verificadas no hot path.
    pub fn new(config: NetworkConfig, name: &str, now: Instant) -> Self {
        let advertisement = format!("MCPE;{name};84;0.15.10;0;{}", config.max_players).into_bytes();
        Self {
            config,
            advertisement,
            pending: HashMap::new(),
            rates: HashMap::new(),
            global: Rate {
                started: now,
                count: 0,
            },
            name: name.to_owned(),
            online: 0,
        }
    }
    /// Anuncia jogadores aceitos pela simulação; sockets/handshakes não contam.
    pub fn set_online(&mut self, count: usize) {
        let count = count.min(self.config.max_players as usize);
        if count != self.online {
            self.online = count;
            self.advertisement = format!(
                "MCPE;{};84;0.15.10;{count};{}",
                self.name, self.config.max_players
            )
            .into_bytes();
        }
    }
    /// Total de negociações ainda retidas.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
    /// Remove estado expirado, chamada por timer mesmo sem tráfego.
    pub fn expire(&mut self, now: Instant) {
        self.pending.retain(|_, p| p.expires > now);
        self.rates
            .retain(|_, r| now.duration_since(r.started) < Duration::from_secs(2));
    }
    fn allow(&mut self, ip: IpAddr, now: Instant) -> bool {
        if now.duration_since(self.global.started) >= Duration::from_secs(1) {
            self.global = Rate {
                started: now,
                count: 0,
            };
        }
        // Cota global impede churn de IPs e trabalho ilimitado por flood distribuído.
        if self.global.count >= self.config.packets_per_second.saturating_mul(32) {
            return false;
        }
        self.global.count += 1;
        if !self.rates.contains_key(&ip) && self.rates.len() >= self.config.max_rate_entries {
            return false;
        }
        let rate = self.rates.entry(ip).or_insert(Rate {
            started: now,
            count: 0,
        });
        if now.duration_since(rate.started) >= Duration::from_secs(1) {
            *rate = Rate {
                started: now,
                count: 0,
            };
        }
        if rate.count >= self.config.packets_per_second {
            return false;
        }
        rate.count += 1;
        true
    }
    /// Processa request e devolve resposta, ou rejeição explícita para métricas.
    pub fn handle(
        &mut self,
        peer: SocketAddrV4,
        bytes: &[u8],
        now: Instant,
    ) -> Result<Vec<u8>, DecodeError> {
        if !self.allow(IpAddr::V4(*peer.ip()), now) {
            return Err(DecodeError::Limit);
        }
        let packet = OfflinePacket::decode(bytes)?;
        let mut out = Vec::with_capacity(160);
        match packet {
            OfflinePacket::Ping { time } => {
                out.push(0x1c);
                out.extend(time.to_be_bytes());
                out.extend(self.config.server_id.to_be_bytes());
                out.extend(MAGIC);
                out.extend((self.advertisement.len() as u16).to_be_bytes());
                out.extend(&self.advertisement);
            }
            OfflinePacket::Request1 { protocol, mtu } => {
                if !SUPPORTED_RAKNET_PROTOCOLS.contains(&protocol) {
                    out.extend([0x19, RAKNET_PROTOCOL]);
                    out.extend(MAGIC);
                    out.extend(self.config.server_id.to_be_bytes());
                    return Ok(out);
                }
                if mtu < self.config.min_mtu || mtu > self.config.max_mtu {
                    return Err(DecodeError::Limit);
                }
                if !self.pending.contains_key(&peer)
                    && (self.pending.len() >= self.config.max_sessions
                        || self.pending.keys().filter(|p| p.ip() == peer.ip()).count() >= 8)
                {
                    return Err(DecodeError::Limit);
                }
                self.pending.insert(
                    peer,
                    Pending {
                        mtu,
                        expires: now + Duration::from_secs(self.config.session_timeout_seconds),
                        negotiated: false,
                        client_id: None,
                    },
                );
                out.push(6);
                out.extend(MAGIC);
                out.extend(self.config.server_id.to_be_bytes());
                out.push(0);
                out.extend(mtu.to_be_bytes());
            }
            OfflinePacket::Request2 {
                server,
                mtu,
                client_id,
            } => {
                let p = self.pending.get_mut(&peer).ok_or(DecodeError::State)?;
                if p.expires <= now
                    || server.port() != self.config.bind.port()
                    || mtu < self.config.min_mtu
                    || mtu > p.mtu
                    || client_id == 0
                {
                    return Err(DecodeError::State);
                }
                if p.negotiated && (p.mtu != mtu || p.client_id != Some(client_id)) {
                    return Err(DecodeError::State);
                }
                p.mtu = mtu;
                p.negotiated = true;
                p.client_id = Some(client_id);
                out.push(8);
                out.extend(MAGIC);
                out.extend(self.config.server_id.to_be_bytes());
                write_address(&mut out, peer);
                out.extend(mtu.to_be_bytes());
                out.push(0);
            }
        }
        Ok(out)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn config() -> NetworkConfig {
        toml_config().network
    }
    fn toml_config() -> aetheris_core::config::Config {
        aetheris_core::config::Config::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../config/server.toml"
        )))
        .unwrap()
    }
    #[test]
    fn golden_discovery_and_negotiation() {
        let now = Instant::now();
        let mut s = OfflineServer::new(config(), "Brasil", now);
        let peer = "127.0.0.1:12345".parse().unwrap();
        let mut ping = vec![1];
        ping.extend(123u64.to_be_bytes());
        ping.extend(MAGIC);
        let pong = s.handle(peer, &ping, now).unwrap();
        assert_eq!(pong[0], 0x1c);
        assert_eq!(&pong[1..9], &123u64.to_be_bytes());
        assert_eq!(&pong[35..], b"MCPE;Brasil;84;0.15.10;0;20");
        let mut first = vec![5];
        first.extend(MAGIC);
        first.push(6);
        first.resize(1200, 0);
        let reply = s.handle(peer, &first, now).unwrap();
        assert_eq!(&reply[26..], &1200u16.to_be_bytes());
        let mut second = vec![7];
        second.extend(MAGIC);
        write_address(&mut second, "127.0.0.1:19132".parse().unwrap());
        second.extend(1200u16.to_be_bytes());
        second.extend(456u64.to_be_bytes());
        let reply = s.handle(peer, &second, now).unwrap();
        assert_eq!(reply.len(), 35);
        assert_eq!(reply[0], 8);
        assert_eq!(&reply[25..32], &[4, 128, 255, 255, 254, 48, 57]);
        assert_eq!(s.handle(peer, &second, now).unwrap(), reply);
        s.expire(now + Duration::from_secs(11));
        assert_eq!(s.pending_count(), 0);
        assert_eq!(
            s.handle(peer, &second, now + Duration::from_secs(11)),
            Err(DecodeError::State)
        );
    }
    #[test]
    fn ios_raknet8_request_is_accepted_without_relaxing_unknown_versions() {
        let now = Instant::now();
        let peer = "127.0.0.1:12345".parse().unwrap();
        for version in [6, 8, 7, 9, 0, 255] {
            let mut server = OfflineServer::new(config(), "Brasil", now);
            // A captura iOS contém request 0x05, magic, versão 0x08 e padding.
            let mut request = vec![5];
            request.extend(MAGIC);
            request.push(version);
            request.resize(1464, 0);
            let reply = server.handle(peer, &request, now).unwrap();
            if matches!(version, 6 | 8) {
                assert_eq!(reply[0], 6);
                assert_eq!(&reply[26..], &1464u16.to_be_bytes());
                assert_eq!(server.pending_count(), 1);
                let mut second = vec![7];
                second.extend(MAGIC);
                write_address(&mut second, "127.0.0.1:19132".parse().unwrap());
                second.extend(1464u16.to_be_bytes());
                second.extend(456u64.to_be_bytes());
                assert_eq!(server.handle(peer, &second, now).unwrap()[0], 8);
            } else {
                assert_eq!(&reply[..2], &[0x19, 8]);
                assert_eq!(server.pending_count(), 0);
            }
        }
    }
    #[test]
    fn malformed_truncated_and_out_of_order_packets() {
        let mut request = vec![7];
        request.extend(MAGIC);
        write_address(&mut request, "127.0.0.1:19132".parse().unwrap());
        request.extend(1200u16.to_be_bytes());
        request.extend(1u64.to_be_bytes());
        for n in 0..request.len() {
            assert!(OfflinePacket::decode(&request[..n]).is_err());
        }
        let now = Instant::now();
        let mut s = OfflineServer::new(config(), "Brasil", now);
        assert_eq!(
            s.handle("127.0.0.1:1234".parse().unwrap(), &request, now),
            Err(DecodeError::State)
        );
        request[3] = 0;
        assert!(OfflinePacket::decode(&request).is_err());
    }
    #[test]
    fn rate_and_resource_limits() {
        let mut c = config();
        c.packets_per_second = 2;
        c.max_rate_entries = 1;
        let now = Instant::now();
        let mut s = OfflineServer::new(c, "Brasil", now);
        for _ in 0..2 {
            assert_eq!(
                s.handle("127.0.0.1:1".parse().unwrap(), &[], now),
                Err(DecodeError::Truncated)
            );
        }
        assert_eq!(
            s.handle("127.0.0.1:1".parse().unwrap(), &[], now),
            Err(DecodeError::Limit)
        );
        assert_eq!(
            s.handle("127.0.0.2:1".parse().unwrap(), &[], now),
            Err(DecodeError::Limit)
        );
        s.expire(now + Duration::from_secs(3));
        assert_eq!(
            s.handle(
                "127.0.0.2:1".parse().unwrap(),
                &[],
                now + Duration::from_secs(3)
            ),
            Err(DecodeError::Truncated)
        );
    }
}
