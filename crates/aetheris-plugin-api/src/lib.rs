//! Contrato ABI v1: handles opacos, capacidades explícitas e limites finitos.
pub mod access;
pub mod command_manifest;
pub mod commands;
pub mod guest_tasks;
pub mod mutations;
pub mod native;
pub mod permissions;
use serde::{Deserialize, Serialize};
pub mod block_updates;
mod inventory;
pub mod weather;
pub mod wire_bytes;
mod world_inventory;
pub use inventory::{
    InventoryAction, InventoryArea, InventoryChange, ItemSnapshot, MAX_INVENTORY_CHANGES,
};
pub use world_inventory::WorldInventoryChange;

/// Versão do ABI, independente da versão do produto.
pub const API_VERSION: u32 = 1;

/// Identidade de proprietário atribuída pelo servidor, nunca pelo módulo.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PluginId(pub u64);

/// Identidade opaca de jogador, atribuída pelo servidor e não reutilizada nesta instância.
/// Não é endereço de memória e não concede acesso a estado fora do callback corrente.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub struct PlayerHandle(std::num::NonZeroU64);
/// Identificador opaco do mundo carregado nesta instância (não é ponteiro).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct WorldHandle(pub std::num::NonZeroU64);
/// Snapshot do jogador do callback corrente, sem consulta a outro jogador.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PlayerSnapshot {
    /// Handle autoritativo associado ao evento.
    pub handle: PlayerHandle,
    /// Nome validado e limitado pelo login.
    pub name: String,
    /// Posição autoritativa dos pés antes da decisão.
    pub position: [f32; 3],
    /// Mundo da instância.
    pub world: WorldHandle,
}
/// Bloco disponível na janela de leitura explícita do callback.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BlockSnapshot {
    /// Coordenadas globais.
    pub position: [i32; 3],
    /// ID legado.
    pub id: u8,
    /// Metadata nibble.
    pub data: u8,
}
/// Contexto somente leitura; validade termina no retorno do callback.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EngineSnapshot {
    /// Dados limitados da janela autoritativa, válidos só nesta chamada.
    #[serde(default)]
    pub access: access::AccessSnapshot,
    /// Apenas o jogador corrente.
    pub player: PlayerSnapshot,
    /// Até 32 blocos selecionados pelo engine; ausência retorna -1.
    pub blocks: Vec<BlockSnapshot>,
}
impl EngineSnapshot {
    /// Fronteira comum dos runtimes: contexto, nomes, mundo e janelas limitados.
    pub fn valid_for(&self, player: Option<PlayerHandle>) -> bool {
        Some(self.player.handle) == player
            && !self.player.name.is_empty()
            && self.player.name.len() <= 64
            && !self.player.name.chars().any(char::is_control)
            && self.player.position.iter().all(|n| n.is_finite())
            && self.blocks.len() <= 32
            && self
                .blocks
                .iter()
                .all(|b| (0..128).contains(&b.position[1]) && b.data < 16)
            && self.access.valid()
            && self
                .access
                .entities
                .iter()
                .all(|e| e.world == self.player.world.0.get())
            && self
                .access
                .sender
                .as_ref()
                .is_none_or(|s| s.player == self.player.handle.get())
    }
}
impl PlayerHandle {
    /// Constrói um handle a partir do ConnectionId autoritativo; zero não representa jogador.
    pub fn new(connection_id: u64) -> Option<Self> {
        std::num::NonZeroU64::new(connection_id).map(Self)
    }
    /// Valor opaco transportado por i64 Wasm; seus bits nunca representam um ponteiro.
    pub fn get(self) -> u64 {
        self.0.get()
    }
}

/// Discriminantes estáveis da extensão síncrona de gameplay do ABI v1.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
#[repr(i32)]
pub enum GameplayEventKind {
    /// Notificações e decisões nativas, com payload binário versionado.
    Join = 13,
    /// Saída confirmada; não cancelável.
    Quit = 14,
    /// Dano antes da confirmação.
    Damage = 15,
    /// Morte confirmada; não cancelável.
    Death = 16,
    /// Interação com entidade antes da mutação.
    EntityInteract = 17,
    /// Reprodução antes de criar a entidade.
    EntityBreed = 18,
    /// Coleta física de item por criatura.
    EntityPickup = 19,
    /// Texto proposto para placa antes de persistir.
    SignChange = 20,
    /// Viagem dimensional antes de mover qualquer custódia.
    DimensionTravel = 21,
    /// Explosão inteira antes de terreno, dano ou impulso.
    Explosion = 12,
    /// Inventário embarcado, com ou sem jogador.
    VehicleInventory = 10,
    /// Embarque, abertura ou desembarque validado.
    VehicleInteract = 11,
    /// Mudança climática por mundo, antes da confirmação.
    WeatherChange = 9,
    /// Lote agrícola validado; sem ator fictício nas atualizações naturais.
    Agriculture = 8,
    /// Chat UTF-8 validado, antes do broadcast.
    Chat = 1,
    /// Coordenadas do bloco antes da quebra.
    BlockBreak = 2,
    /// Coordenadas e ID legado antes da colocação.
    BlockPlace = 3,
    /// Posição candidata dos pés, antes de publicar o movimento.
    Move = 4,
    /// Nome de comando antes de executar seu callback.
    Command = 5,
    /// Lote de alterações de inventário antes do commit.
    InventoryTransaction = 6,
    /// Automação de recipientes sem ator jogador; actor escalar zero.
    WorldTransaction = 7,
}
impl GameplayEventKind {
    /// Rejeita discriminantes desconhecidos, sem reinterpretar valores arbitrários.
    pub fn from_id(id: i32) -> Option<Self> {
        match id {
            1 => Some(Self::Chat),
            2 => Some(Self::BlockBreak),
            3 => Some(Self::BlockPlace),
            4 => Some(Self::Move),
            5 => Some(Self::Command),
            6 => Some(Self::InventoryTransaction),
            7 => Some(Self::WorldTransaction),
            8 => Some(Self::Agriculture),
            9 => Some(Self::WeatherChange),
            10 => Some(Self::VehicleInventory),
            11 => Some(Self::VehicleInteract),
            12 => Some(Self::Explosion),
            13 => Some(Self::Join),
            14 => Some(Self::Quit),
            15 => Some(Self::Damage),
            16 => Some(Self::Death),
            17 => Some(Self::EntityInteract),
            18 => Some(Self::EntityBreed),
            19 => Some(Self::EntityPickup),
            20 => Some(Self::SignChange),
            21 => Some(Self::DimensionTravel),
            _ => None,
        }
    }
}

/// Snapshot somente leitura de uma decisão autoritativa; nenhum estado mutável é exportado.
#[derive(Clone, Copy, Debug)]
pub enum GameplayEvent<'a> {
    /// Extensão tipada dos eventos nativos; códigos anteriores permanecem estáveis.
    Native {
        /// Mundo autoritativo da notificação/decisão.
        world: WorldHandle,
        /// Payload tipado.
        event: native::NativeEvent<'a>,
    },
    /// Decisão global, inclusive explosões no ar sem alterações de blocos.
    Explosion {
        /// Mundo corrente, sem ambiguidade entre EIDs de mundos diferentes.
        world: WorldHandle,
        /// Centro finito no mundo corrente.
        center: [f32; 3],
        /// Intensidade TNT, limitada pelo host.
        strength: f32,
    },
    /// Inventário real de um veículo.
    VehicleInventory {
        /// Mundo corrente, sem ambiguidade entre EIDs de mundos diferentes.
        world: WorldHandle,
        /// Ator opcional, ausente na automação.
        player: Option<PlayerHandle>,
        /// EID persistente do veículo.
        entity: u64,
        /// Diferenças somente leitura na área Container.
        changes: &'a [InventoryChange],
    },
    /// Interação autoritativa antes de vincular jogador e veículo.
    VehicleInteract {
        /// Mundo corrente, sem ambiguidade entre EIDs de mundos diferentes.
        world: WorldHandle,
        /// Jogador atual.
        player: PlayerHandle,
        /// Veículo validado.
        entity: u64,
        /// 1=embarque, 2=inventário, 3=desembarque.
        action: u8,
    },
    /// Proposta de clima sem ator; o payload identifica o mundo.
    WeatherChange {
        /// Mundo da decisão corrente.
        world: WorldHandle,
        /// Estado anterior.
        before: weather::WeatherKind,
        /// Estado proposto.
        after: weather::WeatherKind,
        /// Ticks restantes do novo período.
        duration_ticks: u32,
        /// Causa verificável pelo listener.
        cause: weather::WeatherCause,
    },
    /// Plantio, solo e crescimento, antes de alterar blocos/itens.
    Agriculture {
        /// Jogador causador, ausente no tick natural.
        player: Option<PlayerHandle>,
        /// Razão e diferenças verificadas pelo owner.
        cause: block_updates::BlockUpdateCause,
        /// Lote somente leitura.
        changes: &'a [block_updates::BlockChange],
    },
    /// Operação autoritativa entre slots de recipientes do mundo.
    WorldTransaction {
        /// Diferenças limitadas e somente leitura.
        changes: &'a [WorldInventoryChange],
    },
    /// Decisão síncrona de inventário, sem setters ou acesso a outros jogadores.
    InventoryTransaction {
        /// Jogador da decisão corrente.
        player: PlayerHandle,
        /// Origem autoritativa da operação.
        action: InventoryAction,
        /// Até dezesseis diferenças, sem slots duplicados.
        changes: &'a [InventoryChange],
    },
    /// Texto original do chat, no máximo 256 bytes UTF-8 e sem controles.
    Chat {
        /// Jogador associado ao snapshot corrente.
        player: PlayerHandle,
        /// Texto validado antes de broadcast.
        message: &'a str,
    },
    /// Bloco alcançável a ser quebrado; payload de três i32 little-endian.
    BlockBreak {
        /// Jogador associado ao snapshot corrente.
        player: PlayerHandle,
        /// Coordenadas globais xyz.
        position: [i32; 3],
    },
    /// Bloco a colocar; payload xyz little-endian seguido de ID u8 legado.
    BlockPlace {
        /// Jogador associado ao snapshot corrente.
        player: PlayerHandle,
        /// Coordenadas globais xyz.
        position: [i32; 3],
        /// ID legado sem ar.
        block: u8,
    },
    /// Posição candidata finita dos pés; três f32 little-endian.
    Move {
        /// Jogador associado ao snapshot corrente.
        player: PlayerHandle,
        /// Coordenadas xyz finitas dos pés.
        position: [f32; 3],
    },
    /// Nome de comando, no máximo 32 bytes ASCII, sem barra ou argumentos.
    Command {
        /// Jogador associado ao snapshot corrente; console não usa esta variante.
        player: PlayerHandle,
        /// Nome ASCII limitado, sem argumentos.
        command: &'a str,
    },
}

/// Snapshot inválido deve cancelar a operação em vez de entregar bytes ambíguos ao módulo.
#[derive(Debug, thiserror::Error)]
#[error("snapshot de gameplay inválido ou fora da cota")]
pub struct GameplayEventError;

impl GameplayEvent<'_> {
    /// Discriminante estável recebido por on_event.
    pub fn kind(&self) -> GameplayEventKind {
        match self {
            Self::Native { event, .. } => event.kind(),
            Self::Explosion { .. } => GameplayEventKind::Explosion,
            Self::VehicleInventory { .. } => GameplayEventKind::VehicleInventory,
            Self::VehicleInteract { .. } => GameplayEventKind::VehicleInteract,
            Self::WeatherChange { .. } => GameplayEventKind::WeatherChange,
            Self::Agriculture { .. } => GameplayEventKind::Agriculture,
            Self::WorldTransaction { .. } => GameplayEventKind::WorldTransaction,
            Self::Chat { .. } => GameplayEventKind::Chat,
            Self::BlockBreak { .. } => GameplayEventKind::BlockBreak,
            Self::BlockPlace { .. } => GameplayEventKind::BlockPlace,
            Self::Move { .. } => GameplayEventKind::Move,
            Self::Command { .. } => GameplayEventKind::Command,
            Self::InventoryTransaction { .. } => GameplayEventKind::InventoryTransaction,
        }
    }
    /// Mundo explícito quando o evento não depende da conexão de jogador.
    pub fn world(&self) -> Option<WorldHandle> {
        match self {
            Self::Native { world, .. }
            | Self::Explosion { world, .. }
            | Self::VehicleInventory { world, .. }
            | Self::VehicleInteract { world, .. }
            | Self::WeatherChange { world, .. } => Some(*world),
            _ => None,
        }
    }
    /// Handle da conexão corrente, sem referência ao Player do servidor.
    pub fn player(&self) -> Option<PlayerHandle> {
        match self {
            Self::Native { event, .. } => event.player(),
            Self::Chat { player, .. }
            | Self::BlockBreak { player, .. }
            | Self::BlockPlace { player, .. }
            | Self::Move { player, .. }
            | Self::Command { player, .. } => Some(*player),
            Self::InventoryTransaction { player, .. } => Some(*player),
            Self::Agriculture { player, .. } | Self::VehicleInventory { player, .. } => *player,
            Self::VehicleInteract { player, .. } => Some(*player),
            Self::WorldTransaction { .. } | Self::WeatherChange { .. } | Self::Explosion { .. } => {
                None
            }
        }
    }
    /// Valida na fronteira e serializa somente o snapshot, limitado a 256 bytes.
    pub fn payload(&self) -> Result<Vec<u8>, GameplayEventError> {
        match self {
            Self::Native { world, event } => {
                if matches!(event, native::NativeEvent::DimensionTravel { target, .. } if target == world)
                {
                    return Err(GameplayEventError);
                }
                let mut bytes = world.0.get().to_le_bytes().to_vec();
                bytes.extend(event.payload()?);
                Ok(bytes)
            }
            Self::Explosion {
                world,
                center,
                strength,
            } => {
                if center
                    .iter()
                    .any(|v| !v.is_finite() || v.abs() > 30_000_000.0)
                    || !strength.is_finite()
                    || !(0.1..=5.0).contains(strength)
                {
                    return Err(GameplayEventError);
                }
                let mut out = world.0.get().to_le_bytes().to_vec();
                for v in center.iter().chain(std::iter::once(strength)) {
                    out.extend(v.to_le_bytes());
                }
                Ok(out)
            }
            Self::VehicleInventory {
                world,
                entity,
                changes,
                ..
            } => {
                if *entity < 1u64 << 63
                    || changes
                        .iter()
                        .any(|c| c.area != InventoryArea::Container || c.slot >= 27)
                {
                    return Err(GameplayEventError);
                }
                let mut out = world.0.get().to_le_bytes().to_vec();
                out.extend(entity.to_le_bytes());
                out.extend(inventory::payload(InventoryAction::Transfer, changes)?);
                Ok(out)
            }
            Self::VehicleInteract {
                world,
                entity,
                action,
                ..
            } => {
                if *entity < 1u64 << 63 || !(1..=3).contains(action) {
                    return Err(GameplayEventError);
                }
                let mut out = world.0.get().to_le_bytes().to_vec();
                out.extend(entity.to_le_bytes());
                out.push(*action);
                Ok(out)
            }
            Self::WeatherChange {
                world,
                before,
                after,
                duration_ticks,
                cause,
            } => {
                if !(1..=weather::MAX_WEATHER_TICKS).contains(duration_ticks) {
                    return Err(GameplayEventError);
                }
                let mut bytes = Vec::with_capacity(15);
                bytes.extend(world.0.get().to_le_bytes());
                bytes.extend([*before as u8, *after as u8, *cause as u8]);
                bytes.extend(duration_ticks.to_le_bytes());
                Ok(bytes)
            }
            Self::Agriculture { cause, changes, .. } => block_updates::payload(*cause, changes),
            Self::WorldTransaction { changes } => world_inventory::world_inventory_payload(changes),
            Self::InventoryTransaction {
                action, changes, ..
            } => inventory::payload(*action, changes),
            Self::Chat { message, .. }
                if !message.is_empty()
                    && message.len() <= 256
                    && !message.chars().any(char::is_control) =>
            {
                Ok(message.as_bytes().to_vec())
            }
            Self::BlockBreak { position, .. } | Self::BlockPlace { position, .. }
                if (1..128).contains(&position[1]) =>
            {
                let mut data = Vec::with_capacity(13);
                for coordinate in position {
                    data.extend_from_slice(&coordinate.to_le_bytes());
                }
                if let Self::BlockPlace { block, .. } = self {
                    if *block == 0 {
                        return Err(GameplayEventError);
                    }
                    data.push(*block);
                }
                Ok(data)
            }
            Self::Move { position, .. } if position.iter().all(|p| p.is_finite()) => {
                Ok(position.iter().flat_map(|p| p.to_le_bytes()).collect())
            }
            Self::Command { command, .. }
                if !command.is_empty()
                    && command.len() <= 32
                    && command.bytes().all(|c| {
                        c.is_ascii_lowercase() || b"_-?".contains(&c) || c.is_ascii_digit()
                    }) =>
            {
                Ok(command.as_bytes().to_vec())
            }
            _ => Err(GameplayEventError),
        }
    }
}

/// Capacidades inicialmente implementadas; filesystem e rede não são concedidas.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capabilities {
    /// Escritas limitadas ao jogador do callback, negadas por padrão.
    pub players_write: bool,
    /// Escritas em entidades da janela, negadas por padrão.
    pub entities_write: bool,
    /// Lotes CAS de mochila/armadura, negados por padrão.
    pub inventory_write: bool,
    /// Blocos CAS, tempo e clima do mundo capturado.
    pub world_write: bool,
    /// Leitura de entidades residentes na janela do callback.
    pub entities_read: bool,
    /// Leitura dos slots autoritativos do jogador corrente.
    pub inventory_read: bool,
    /// Tarefas limitadas, pertencentes à instância do plugin.
    pub tasks: bool,
    /// Leitura do jogador corrente durante um evento.
    pub players_read: bool,
    /// Leitura dos blocos no snapshot corrente, sem I/O nem geração sob demanda.
    pub world_read: bool,
    /// Read/write imported data only within the module's own historical plugin namespace.
    pub legacy_data: bool,
    /// Read indexed historical NBT extensions and content-addressed item documents.
    pub historical_nbt: bool,
    /// Autoriza registro e execução de comandos.
    pub commands: bool,
    /// Permite solicitar comandos nativos em nome do jogador corrente, sem elevar privilégios.
    pub server_commands: bool,
    /// Autoriza assinatura de ServerTickEvent e snapshots síncronos de gameplay.
    pub events: bool,
    /// Solicitação não suportada nesta versão.
    pub filesystem: bool,
    /// Solicitação não suportada nesta versão.
    pub network: bool,
}

/// Cotas validadas antes de criar a instância.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Memória linear máxima, em MiB.
    pub memory_mb: u32,
    /// Combustível renovado para cada chamada.
    pub execution_fuel: u64,
}

/// Manifesto obrigatório, sem concessões implícitas.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Nome estável do plugin.
    pub name: String,
    /// Versão de distribuição.
    pub version: String,
    /// Autoria declarada.
    pub author: String,
    /// Descrição do módulo.
    pub description: String,
    /// ABI requerido.
    pub api_version: u32,
    /// Runtime selecionado explicitamente pelo supervisor: wasm ou lua.
    pub runtime: String,
    /// Nomes exatos de plugins necessários; ausência, duplicação e ciclos falham no startup.
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Metadados de comandos opcionais, aplicadas pelo host a callbacks registrados.
    #[serde(default)]
    pub commands: std::collections::BTreeMap<String, command_manifest::CommandDeclaration>,
    /// Capacidades solicitadas.
    pub permissions: Capabilities,
    /// Cotas de execução.
    pub limits: Limits,
}

/// Erro de contrato antes da execução.
#[derive(Debug, thiserror::Error)]
#[error("manifesto incompatível ou fora dos limites")]
pub struct ManifestError;

impl Manifest {
    /// Verifica limites e capacidades; permissões não suportadas são rejeitadas.
    pub fn validate(&self) -> Result<(), ManifestError> {
        self.validate_for("wasm")
    }
    /// Validação comum; o supervisor escolhe o runtime explicitamente.
    pub fn validate_for(&self, runtime: &str) -> Result<(), ManifestError> {
        let valid = !self.name.is_empty()
            && self.name.len() <= 64
            && self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            && !self.version.is_empty()
            && self.author.len() <= 128
            && self.description.len() <= 1024
            && self.api_version == API_VERSION
            && matches!(runtime, "wasm" | "lua")
            && self.runtime == runtime
            && (!self.permissions.server_commands || self.permissions.commands)
            && !self.permissions.filesystem
            && self.dependencies.len() <= 16
            && self
                .dependencies
                .iter()
                .all(|n| !n.is_empty() && n.len() <= 64)
            && self.validate_command_declarations().is_ok()
            && !self.permissions.network
            && (1..=64).contains(&self.limits.memory_mb)
            && (1..=1_000_000).contains(&self.limits.execution_fuel);
        if valid { Ok(()) } else { Err(ManifestError) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_and_snapshots_reject_ambiguous_data() {
        assert!(PlayerHandle::new(0).is_none());
        let player = PlayerHandle::new(u64::MAX).unwrap();
        assert_eq!(player.get(), u64::MAX);
        assert_eq!(
            GameplayEventKind::from_id(8),
            Some(GameplayEventKind::Agriculture)
        );
        assert_eq!(
            GameplayEventKind::from_id(9),
            Some(GameplayEventKind::WeatherChange)
        );
        assert_eq!(
            GameplayEventKind::from_id(21),
            Some(GameplayEventKind::DimensionTravel)
        );
        assert!(GameplayEventKind::from_id(22).is_none());
        assert!(
            GameplayEvent::Chat {
                player,
                message: "linha\nnova"
            }
            .payload()
            .is_err()
        );
        assert!(
            GameplayEvent::Command {
                player,
                command: "stop argument"
            }
            .payload()
            .is_err()
        );
        assert!(
            GameplayEvent::Move {
                player,
                position: [f32::NAN, 4.0, 0.0]
            }
            .payload()
            .is_err()
        );
        assert!(
            GameplayEvent::BlockPlace {
                player,
                position: [0, 128, 0],
                block: 1
            }
            .payload()
            .is_err()
        );
        let payload = GameplayEvent::BlockPlace {
            player,
            position: [-1, 3, 2],
            block: 7,
        }
        .payload()
        .unwrap();
        assert_eq!(payload, [255, 255, 255, 255, 3, 0, 0, 0, 2, 0, 0, 0, 7]);
    }
}
