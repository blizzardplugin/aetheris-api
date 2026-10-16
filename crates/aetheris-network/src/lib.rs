//! UDP/RakNet separado da simulação; input/output finitos e handles contra stale messages.
pub mod bridge;
use aetheris_core::config::NetworkConfig;
use aetheris_observability::Metrics;
use aetheris_raknet::{
    offline::OfflineServer,
    session::{Session, SessionState},
};
use bridge::{ConnectionId, NetworkCommand, NetworkEvent, NetworkSide};
use std::{
    collections::HashMap,
    net::{SocketAddr, SocketAddrV4},
    time::{Duration, Instant},
};
use tokio::{net::UdpSocket, sync::watch};
struct Live {
    id: ConnectionId,
    transport: Session,
    opened: bool,
    closing: Option<Instant>,
}
async fn send(
    socket: &UdpSocket,
    peer: SocketAddrV4,
    datagrams: Vec<Vec<u8>>,
    metrics: &Metrics,
) -> std::io::Result<()> {
    for bytes in datagrams {
        let sent = socket.send_to(&bytes, peer).await?;
        metrics.packets_sent.inc();
        metrics.network_bytes.inc_by(sent as u64);
    }
    Ok(())
}
async fn close(
    peer: SocketAddrV4,
    sessions: &mut HashMap<SocketAddrV4, Live>,
    offline: &mut OfflineServer,
    events: &tokio::sync::mpsc::Sender<NetworkEvent>,
) {
    if let Some(session) = sessions.remove(&peer)
        && session.opened
    {
        let _ = events.send(NetworkEvent::Disconnected(session.id)).await;
    }
    offline.remove(peer);
}
/// Mantém apenas estado de transporte. Gameplay pertence à extremidade GameSide.
pub async fn serve(
    socket: UdpSocket,
    mut config: NetworkConfig,
    name: String,
    metrics: Metrics,
    mut shutdown: watch::Receiver<bool>,
    mut side: NetworkSide,
) -> std::io::Result<()> {
    config.bind = socket.local_addr()?;
    let SocketAddr::V4(address) = config.bind else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "IPv4 obrigatório",
        ));
    };
    let mut server = OfflineServer::new(config.clone(), &name, Instant::now());
    let mut sessions: HashMap<SocketAddrV4, Live> = HashMap::new();
    let mut next_id = 1u64;
    let mut buffer = [0u8; 2048];
    let mut cleanup = tokio::time::interval(Duration::from_millis(10));
    cleanup.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            changed=shutdown.changed()=>{if changed.is_err() || *shutdown.borrow() {break;}},
            _=cleanup.tick()=>{
                let now=Instant::now();server.expire(now);server.set_online(metrics.players_online.get().max(0) as usize);let mut expired=Vec::new();
                for (peer,live) in &mut sessions {
                    if live.closing.is_some_and(|deadline|now>=deadline||(live.transport.pending_count()==0&&live.transport.queued_count()==0)) {expired.push(*peer);continue;}
                    match live.transport.poll(now) {Ok(datagrams)=>send(&socket,*peer,datagrams,&metrics).await?,Err(_)=>expired.push(*peer)}
                }
                for peer in expired {close(peer,&mut sessions,&mut server,&side.events).await;}
            },
            command=side.commands.recv()=>{
                let Some(command)=command else {break;};
                let (id,packet,disconnect)=match command {NetworkCommand::Send{id,packet}=>(id,packet,false),NetworkCommand::Disconnect{id,packet}=>(id,packet,true)};
                let found=sessions.iter_mut().find(|(_,live)|live.id==id);
                if let Some((peer,live))=found {
                    let peer=*peer;
                    if live.closing.is_some() {continue;}
                    let mut bytes=Vec::with_capacity(packet.len()+1);bytes.push(0xfe);bytes.extend(&*packet);
                    if live.transport.queue_reliable(bytes).is_err() {metrics.packets_rejected.inc();close(peer,&mut sessions,&mut server,&side.events).await;}
                    else if disconnect {live.closing=Some(Instant::now()+Duration::from_secs(2));}
                }
            },
            packet=socket.recv_from(&mut buffer)=>{
                let (size,peer)=packet?;metrics.packets_received.inc();metrics.network_bytes.inc_by(size as u64);
                let SocketAddr::V4(peer)=peer else {metrics.packets_rejected.inc();continue;};let bytes=&buffer[..size];let now=Instant::now();let id=bytes.first().copied().unwrap_or(0xff);
                if id<0x80 {
                    match server.handle(peer,bytes,now) {
                        Ok(reply)=>{
                            if reply.first()==Some(&0x19) {metrics.packets_rejected.inc();}
                            if id==5
                                && let Some(old)=sessions.remove(&peer) && old.opened {let _=side.events.send(NetworkEvent::Disconnected(old.id)).await;}
                            if id==7 && !sessions.contains_key(&peer) {
                                if sessions.len()>=config.max_sessions {metrics.packets_rejected.inc();server.remove(peer);continue;}
                                if let Some((client_id,mtu))=server.negotiation(peer,now) {
                                    let transport=Session::new(peer,address,client_id,mtu,Duration::from_secs(config.session_timeout_seconds),now).map_err(|e|std::io::Error::new(std::io::ErrorKind::InvalidData,e))?;
                                    let allocated=ConnectionId(next_id);next_id=next_id.checked_add(1).ok_or_else(||std::io::Error::other("identificadores de conexão esgotados"))?;
                                    sessions.insert(peer,Live {id:allocated,transport,opened:false,closing:None});
                                }
                            }
                            send(&socket,peer,vec![reply],&metrics).await?;
                        },Err(_)=>{metrics.packets_rejected.inc();},
                    }
                } else if server.allow_connected(peer,now) {
                    let Some(live)=sessions.get_mut(&peer) else {metrics.packets_rejected.inc();continue;};
                    let remove=match live.transport.receive(bytes,now) {
                        Ok(output)=>{
                            send(&socket,peer,output.datagrams,&metrics).await?;
                            let mut invalid=false;
                            if !live.opened && live.transport.state()==SessionState::Connected {
                                if side.events.capacity() >= 2 && side.events.try_send(NetworkEvent::Address {id:live.id,address:std::net::IpAddr::V4(*peer.ip())}).is_ok() && side.events.try_send(NetworkEvent::Connected(live.id)).is_ok() {live.opened=true;}else {invalid=true;}
                            }
                            for bytes in output.application {
                                if live.closing.is_some() {continue;}
                                if side.events.try_send(NetworkEvent::Packet {id:live.id,bytes}).is_err() {metrics.packets_rejected.inc();invalid=true;break;}
                            }
                            output.disconnect||invalid
                        },Err(_)=>{metrics.packets_rejected.inc();true},
                    };
                    if remove {close(peer,&mut sessions,&mut server,&side.events).await;}
                } else {metrics.rate_limited_packets.inc();metrics.packets_rejected.inc();}
            }
        }
        metrics.pending_handshakes.set(
            sessions
                .values()
                .filter(|s| s.transport.state() != SessionState::Connected)
                .count() as i64,
        );
        metrics.active_connections.set(
            sessions
                .values()
                .filter(|s| s.transport.state() == SessionState::Connected)
                .count() as i64,
        );
    }
    metrics.pending_handshakes.set(0);
    metrics.active_connections.set(0);
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn real_udp_discovery_and_shutdown() {
        let config = aetheris_core::config::Config::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../config/server.toml"
        )))
        .unwrap();
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let address = socket.local_addr().unwrap();
        let metrics = Metrics::new().unwrap();
        let m = metrics.clone();
        let (tx, rx) = watch::channel(false);
        let (side, _game) = bridge::bridge();
        let task = tokio::spawn(serve(socket, config.network, "Brasil".into(), m, rx, side));
        let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut ping = vec![1];
        ping.extend(123u64.to_be_bytes());
        ping.extend(aetheris_raknet::MAGIC);
        client.send_to(&ping, address).await.unwrap();
        let mut buf = [0; 256];
        let (n, _) = tokio::time::timeout(Duration::from_secs(2), client.recv_from(&mut buf))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(&buf[35..n], b"MCPE;Brasil;84;0.15.10;0;20");
        assert_eq!(metrics.packets_received.get(), 1);
        assert_eq!(metrics.packets_sent.get(), 1);
        tx.send(true).unwrap();
        tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
    }
}
