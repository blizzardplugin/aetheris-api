//! SDK guest ABI v1, sem WASI, alocador, engine pointers, filesystem ou rede.
#![no_std]
#![deny(missing_docs)]
pub mod agriculture;
pub mod explosion;
mod inventory;
pub mod legacy;
pub mod mutations;
pub mod weather;
mod world_inventory;
pub use inventory::{
    InventoryAction, InventoryArea, InventoryChange, InventoryItem, InventoryTransaction,
    VehicleInteraction, VehicleTransaction,
};
pub use world_inventory::{WorldInventoryChange, WorldTransaction};
#[cfg(not(target_arch = "wasm32"))]
compile_error!("o SDK guest deve ser compilado para wasm32-unknown-unknown");
#[link(wasm_import_module = "aetheris")]
unsafe extern "C" {
    fn log(ptr: i32, len: i32) -> i32;
    fn register_command(ptr: i32, len: i32) -> i32;
    fn dispatch_command(ptr: i32, len: i32) -> i32;
    fn command_arg_count() -> i32;
    fn command_arg_read(index: i32, ptr: i32, capacity: i32) -> i32;
    fn subscribe_tick() -> i32;
    fn subscribe_event(kind: i32, priority: i32) -> i32;
    fn event_len() -> i32;
    fn event_read(ptr: i32, capacity: i32) -> i32;
    fn event_cancelled() -> i32;
    fn player_name(handle: i64, ptr: i32, capacity: i32) -> i32;
    fn player_position(handle: i64, ptr: i32, capacity: i32) -> i32;
    fn player_world(handle: i64) -> i64;
    fn world_block(world: i64, x: i32, y: i32, z: i32) -> i32;
    fn historical_nbt_size(ptr: i32, len: i32) -> i32;
    fn historical_nbt_read(ptr: i32, len: i32, offset: i32, destination: i32, capacity: i32)
    -> i32;
    fn legacy_data_size(ptr: i32, len: i32) -> i32;
    fn legacy_data_read(ptr: i32, len: i32, offset: i32, destination: i32, capacity: i32) -> i32;
    fn legacy_data_write(ptr: i32, len: i32, data: i32, size: i32) -> i32;
}
/// Operação rejeitada por capacidade, contexto, tamanho ou host.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct HostError;
fn accepted(value: i32) -> Result<i32, HostError> {
    if value < 0 { Err(HostError) } else { Ok(value) }
}
/// Logger com texto UTF-8 de até 1024 bytes.
pub struct Logger;
impl Logger {
    /// Copia texto validado para o host; não transfere referências ao engine.
    pub fn info(text: &str) -> Result<(), HostError> {
        if text.is_empty() || text.len() > 1024 {
            return Err(HostError);
        }
        // O slice está vivo durante a import síncrona; o host revalida a memória linear.
        accepted(unsafe { log(text.as_ptr() as i32, text.len() as i32) }).map(|_| ())
    }
}
/// Registro disponível somente em on_load/on_enable e com capability commands.
pub struct CommandMap;
impl CommandMap {
    /// Nome ASCII, sem slash/argumentos; retorna o ID para on_command.
    pub fn register(name: &str) -> Result<i32, HostError> {
        if name.is_empty()
            || name.len() > 32
            || !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        {
            return Err(HostError);
        }
        // Bytes emprestados válidos pela duração da chamada; host aplica quota e propriedade.
        accepted(unsafe { register_command(name.as_ptr() as i32, name.len() as i32) })
    }
}
/// Contexto emprestado do callback on_command; não concede privilégios administrativos.
pub struct CommandContext;
impl CommandContext {
    /// Quantidade de argumentos preservados pelo host.
    pub fn arg_count() -> Result<usize, HostError> {
        accepted(unsafe { command_arg_count() }).map(|n| n as usize)
    }
    /// Copia um argumento UTF-8 para buffer do guest; retorna bytes escritos.
    pub fn arg_read(index: usize, buffer: &mut [u8]) -> Result<usize, HostError> {
        if index > 255 || buffer.len() > 256 {
            return Err(HostError);
        }
        accepted(unsafe {
            command_arg_read(
                index as i32,
                buffer.as_mut_ptr() as i32,
                buffer.len() as i32,
            )
        })
        .map(|n| n as usize)
    }
    /// Solicita comando nativo em nome do jogador corrente, após o callback.
    /// Requer capability server_commands. O host revalida permissões; console não é delegado.
    pub fn dispatch(line: &str) -> Result<(), HostError> {
        if line.is_empty() || line.len() > 256 {
            return Err(HostError);
        }
        accepted(unsafe { dispatch_command(line.as_ptr() as i32, line.len() as i32) }).map(|_| ())
    }
}
/// Tipos de eventos síncronos implementados.
#[derive(Clone, Copy, Debug)]
#[repr(i32)]
pub enum EventKind {
    /// Entrada confirmada (notificação).
    Join = 13,
    /// Saída confirmada (notificação).
    Quit = 14,
    /// Dano candidato cancelável.
    Damage = 15,
    /// Morte confirmada (notificação).
    Death = 16,
    /// Interação com entidade.
    EntityInteract = 17,
    /// Reprodução antes de criar EID.
    EntityBreed = 18,
    /// Coleta física por mob.
    EntityPickup = 19,
    /// Edição de texto de placa.
    SignChange = 20,
    /// Viagem dimensional antes de mover qualquer custódia.
    DimensionTravel = 21,
    /// Chat.
    Chat = 1,
    /// Quebra de bloco.
    BlockBreak = 2,
    /// Colocação de bloco.
    BlockPlace = 3,
    /// Movimento candidato.
    Move = 4,
    /// Comando.
    Command = 5,
    /// Lote de inventário antes do commit.
    InventoryTransaction = 6,
    /// Automação do mundo, ator zero e diferenças position/slot/before/after.
    WorldTransaction = 7,
    /// Lote agrícola, ator zero nas atualizações naturais.
    Agriculture = 8,
    /// Mudança climática por mundo, sem jogador fictício.
    WeatherChange = 9,
    /// Inventário embarcado real.
    VehicleInventory = 10,
    /// Interação com veículo validada pelo host.
    VehicleInteract = 11,
    /// Explosão global antes de terreno, dano e impulso.
    Explosion = 12,
}
/// Registro determinístico de callbacks.
pub struct EventManager;
impl EventManager {
    /// Prioridade entre -1000 e 1000; menor executa primeiro.
    pub fn subscribe(kind: EventKind, priority: i32) -> Result<(), HostError> {
        if !(-1000..=1000).contains(&priority) {
            return Err(HostError);
        }
        // Somente inteiros ABI; nenhuma referência atravessa a import.
        accepted(unsafe { subscribe_event(kind as i32, priority) }).map(|_| ())
    }
    /// Notificação tick, sem tarefa arbitrária ou acesso a scheduler interno.
    pub fn subscribe_tick() -> Result<(), HostError> {
        // Import de contrato escalar, validada pelo runtime.
        accepted(unsafe { subscribe_tick() }).map(|_| ())
    }
}
/// Contexto atual expira ao retornar on_event; getters fora dele são rejeitados.
pub struct Event;
impl Event {
    /// Copia payload de até 32768 bytes para buffer guest.
    pub fn read(buffer: &mut [u8]) -> Result<&[u8], HostError> {
        // Consulta escalar e buffer exclusivo válido durante a chamada; limites reaplicados no host.
        let len = accepted(unsafe { event_len() })? as usize;
        if len > 32768 || buffer.len() < len {
            return Err(HostError);
        }
        let got = accepted(unsafe { event_read(buffer.as_mut_ptr() as i32, len as i32) })? as usize;
        if got != len {
            return Err(HostError);
        }
        Ok(&buffer[..got])
    }
    /// Cancelamento prévio é monotônico; callback retorna 0 (permitir) ou 1 (cancelar).
    pub fn cancelled() -> Result<bool, HostError> {
        // Retorno escalar; -1 indica contexto indisponível.
        accepted(unsafe { event_cancelled() }).map(|v| v != 0)
    }
}
/// Handle opaco recebido por on_event; não pode consultar outro jogador.
#[derive(Clone, Copy)]
pub struct Player(pub u64);
impl Player {
    /// Nome no snapshot corrente. Requer players_read.
    pub fn name(self, buffer: &mut [u8]) -> Result<&str, HostError> {
        if buffer.len() > 256 {
            return Err(HostError);
        }
        // Buffer exclusivo guest; o host valida handle, capacidade e faixa.
        let n = accepted(unsafe {
            player_name(
                self.0 as i64,
                buffer.as_mut_ptr() as i32,
                buffer.len() as i32,
            )
        })? as usize;
        core::str::from_utf8(buffer.get(..n).ok_or(HostError)?).map_err(|_| HostError)
    }
    /// Posição autoritativa dos pés antes da decisão, sem alterar o jogador.
    pub fn position(self) -> Result<[f32; 3], HostError> {
        let mut bytes = [0u8; 12];
        // Array guest de tamanho fixo; nenhuma referência ao estado autoritativo.
        if accepted(unsafe { player_position(self.0 as i64, bytes.as_mut_ptr() as i32, 12) })? != 12
        {
            return Err(HostError);
        }
        Ok(core::array::from_fn(|i| {
            f32::from_le_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("faixa fixa"))
        }))
    }
    /// Mundo associado ao callback, sem lookup global.
    pub fn world(self) -> Result<World, HostError> {
        // Import escalar; zero representa contexto indisponível.
        let handle = unsafe { player_world(self.0 as i64) } as u64;
        if handle == 0 {
            Err(HostError)
        } else {
            Ok(World(handle))
        }
    }
}
/// Mundo opaco; somente blocos da janela selecionada pelo engine estão disponíveis.
#[derive(Clone, Copy)]
pub struct World(pub u64);
/// ID/metadata de bloco legado.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Block {
    /// ID numérico 0..255.
    pub id: u8,
    /// Metadata 0..15.
    pub data: u8,
}
impl World {
    /// Ausência na janela retorna erro; não gera/carrega chunks nem bloqueia o tick.
    pub fn block(self, position: [i32; 3]) -> Result<Block, HostError> {
        // Coordenadas/handle escalares; o host valida o contexto e consulta cópia limitada.
        let v =
            accepted(unsafe { world_block(self.0 as i64, position[0], position[1], position[2]) })?;
        Ok(Block {
            id: v as u8,
            data: (v >> 8) as u8,
        })
    }
}

mod item_properties;
pub use item_properties::{
    DOCUMENT_PROPERTY_BYTES, EXTENDED_PROPERTY_BYTES, ItemProperties, MAX_ITEM_NBT, MAX_OPAQUE_NBT,
    PROPERTY_BYTES, block_id, block_name, opaque_nbt,
};

#[cfg(feature = "nbt-hash")]
pub use item_properties::nbt_key;

mod platform;
pub use platform::{CommandSender, Entity, EntityState, Inventory, TaskScheduler};

mod native_events;
pub use native_events::NativeEvent;
