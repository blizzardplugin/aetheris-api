//! Handles geracionais e canais finitos entre socket e proprietário de simulação.
use std::sync::Arc;
use tokio::sync::mpsc;
/// Identidade de conexão atribuída pelo servidor, nunca reutilizada na mesma instância.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct ConnectionId(pub u64);
/// Entradas autoritativas do transporte, sem referências a structs mutáveis.
#[derive(Debug)]
pub enum NetworkEvent {
    /// Endereço observado pelo socket, antes do handshake conectado.
    Address {
        /// Conexão autoritativa.
        id: ConnectionId,
        /// IP de origem, nunca fornecido pelo cliente de aplicação.
        address: std::net::IpAddr,
    },
    /// Handshake conectado concluído; ainda sem login de jogador.
    Connected(ConnectionId),
    /// Pacote com prefixo 0xfe; validação de aplicação é feita fora do socket.
    Packet {
        /// Destino geracional.
        id: ConnectionId,
        /// Payload limitado pelo transporte.
        bytes: Vec<u8>,
    },
    /// Cleanup em disconnect/timeout/erro. Delivery não é descartado por fila cheia.
    Disconnected(ConnectionId),
}
/// Saídas do motor. Packets são immutable e podem compartilhar chunks entre clientes.
#[derive(Debug)]
pub enum NetworkCommand {
    /// Reliable ordered para uma conexão atual.
    Send {
        /// Identificador geracional.
        id: ConnectionId,
        /// Pacote MCPE, sem prefixo 0xfe.
        packet: Arc<[u8]>,
    },
    /// Disconnect MCPE, com fechamento após ACKs ou prazo de dois segundos.
    Disconnect {
        /// Identificador geracional.
        id: ConnectionId,
        /// Pacote MCPE Disconnect.
        packet: Arc<[u8]>,
    },
}
/// Extremidade exclusiva da tarefa UDP.
pub struct NetworkSide {
    /// Inputs finitos para simulação.
    pub events: mpsc::Sender<NetworkEvent>,
    /// Outputs finitos recebidos do proprietário de simulação.
    pub commands: mpsc::Receiver<NetworkCommand>,
}
/// Extremidade exclusiva do proprietário de simulação.
pub struct GameSide {
    /// Inputs finitos; usar try_recv no thread do tick.
    pub events: mpsc::Receiver<NetworkEvent>,
    /// Outputs finitos; usar try_send no thread do tick.
    pub commands: mpsc::Sender<NetworkCommand>,
}
/// Cria filas fixas: 256 eventos e 256 comandos. Payloads têm cotas adicionais por sessão.
pub fn bridge() -> (NetworkSide, GameSide) {
    let (events, event_rx) = mpsc::channel(256);
    let (command_tx, commands) = mpsc::channel(256);
    (
        NetworkSide { events, commands },
        GameSide {
            events: event_rx,
            commands: command_tx,
        },
    )
}
