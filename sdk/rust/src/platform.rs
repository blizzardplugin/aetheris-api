//! Extensões aditivas ABI v1: leituras limitadas, sender e tarefas por instância.
use crate::{HostError, accepted};
#[link(wasm_import_module = "aetheris")]
unsafe extern "C" {
    fn world_id() -> i64;
    fn entity_count() -> i32;
    fn entity_at(index: i32) -> i64;
    fn entity_read(world: i64, id: i64, ptr: i32, len: i32) -> i32;
    fn inventory_read(player: i64, area: i32, slot: i32, ptr: i32, len: i32) -> i32;
    fn sender_id() -> i64;
    fn sender_name(ptr: i32, len: i32) -> i32;
    fn sender_has_permission(ptr: i32, len: i32) -> i32;
    fn task_schedule(delay: i64, period: i64) -> i32;
    fn task_cancel(id: i32) -> i32;
}
/// EID opaco que só pode ser consultado na janela do callback.
#[derive(Clone, Copy, Debug)]
pub struct Entity(pub u64);
/// Cópia autoritativa de entidade residente; não contém referência ao engine.
#[derive(Clone, Copy, Debug)]
pub struct EntityState {
    /// EID único no mundo corrente.
    pub id: u64,
    /// Handle opaco do mundo.
    pub world: u64,
    /// Tipo legado.
    pub kind: u8,
    /// Posição dos pés.
    pub position: [f32; 3],
    /// Velocidade por tick.
    pub velocity: [f32; 3],
    /// Saúde corrente.
    pub health: f32,
}
impl Entity {
    /// Quantidade de entidades na janela, no máximo 32; requer entities_read.
    pub fn count() -> Result<usize, HostError> {
        accepted(unsafe { entity_count() }).map(|n| n as usize)
    }
    /// Índice zero-based; ausência retorna None.
    pub fn at(index: usize) -> Option<Self> {
        if index >= 32 {
            return None;
        }
        let id = unsafe { entity_at(index as i32) } as u64;
        (id != 0).then_some(Self(id))
    }
    /// Rejeita EID ou mundo fora da janela, sem carregar chunks.
    pub fn read(self, world: crate::World) -> Result<EntityState, HostError> {
        let mut b = [0; 45];
        // O buffer exclusivo permanece válido durante a cópia síncrona do host.
        if accepted(unsafe {
            entity_read(world.0 as i64, self.0 as i64, b.as_mut_ptr() as i32, 45)
        })? != 45
        {
            return Err(HostError);
        }
        Self::decode(&b)
    }
    /// Parser independente do host, usado também em ferramentas e testes.
    pub fn decode(b: &[u8]) -> Result<EntityState, HostError> {
        if b.len() != 45 {
            return Err(HostError);
        }
        let id = u64::from_le_bytes(b[0..8].try_into().map_err(|_| HostError)?);
        let world = u64::from_le_bytes(b[8..16].try_into().map_err(|_| HostError)?);
        let mut v = [0.0; 7];
        for (i, n) in v.iter_mut().enumerate() {
            *n = f32::from_le_bytes(
                b[17 + i * 4..21 + i * 4]
                    .try_into()
                    .map_err(|_| HostError)?,
            );
        }
        if id == 0 || world == 0 || v.iter().any(|n| !n.is_finite()) {
            return Err(HostError);
        }
        Ok(EntityState {
            id,
            world,
            kind: b[16],
            position: [v[0], v[1], v[2]],
            velocity: [v[3], v[4], v[5]],
            health: v[6],
        })
    }
}
/// Inventário somente leitura do jogador corrente, incluindo recipiente aberto.
pub struct Inventory(pub crate::Player);
impl Inventory {
    /// Área 0=mochila, 1=armadura, 2=recipiente; requer inventory_read.
    pub fn slot(&self, area: u8, slot: u8) -> Result<crate::InventoryItem, HostError> {
        if area > 2 || slot >= 54 {
            return Err(HostError);
        }
        let mut bytes = [0; 66 + crate::DOCUMENT_PROPERTY_BYTES];
        // Buffer com layout completo validado pelo host e interpretado pelo parser compartilhado.
        let n = accepted(unsafe {
            inventory_read(
                self.0.0 as i64,
                i32::from(area),
                i32::from(slot),
                bytes.as_mut_ptr() as i32,
                bytes.len() as i32,
            )
        })? as usize;
        if n != bytes.len() {
            return Err(HostError);
        }
        let item = crate::inventory::item(&bytes);
        if !crate::inventory::valid(item) {
            return Err(HostError);
        }
        Ok(item)
    }
}
/// Executor corrente autorizado pelo host; zero representa console local.
pub struct CommandSender;
impl CommandSender {
    /// Identidade corrente, válida somente dentro de on_command.
    pub fn id() -> u64 {
        (unsafe { sender_id() }) as u64
    }
    /// Nome público; o host rejeita chamadas fora de contexto.
    pub fn name(buffer: &mut [u8]) -> Result<&str, HostError> {
        if buffer.len() > 64 {
            return Err(HostError);
        }
        let n = accepted(unsafe { sender_name(buffer.as_mut_ptr() as i32, buffer.len() as i32) })?
            as usize;
        core::str::from_utf8(buffer.get(..n).ok_or(HostError)?).map_err(|_| HostError)
    }
    /// Consulta nós concedidos pelo host, sem elevar privilégios.
    pub fn has_permission(node: &str) -> Result<bool, HostError> {
        if node.is_empty() || node.len() > 128 {
            return Err(HostError);
        }
        accepted(unsafe { sender_has_permission(node.as_ptr() as i32, node.len() as i32) })
            .map(|n| n != 0)
    }
}
/// Tarefas limitadas à vida da instância; callbacks exportam on_task(i32).
pub struct TaskScheduler;
impl TaskScheduler {
    /// Delay zero significa próximo tick; period zero é execução única.
    pub fn schedule(delay: u32, period: u32) -> Result<u32, HostError> {
        let id = unsafe { task_schedule(i64::from(delay), i64::from(period)) } as u32;
        if id == 0 { Err(HostError) } else { Ok(id) }
    }
    /// Cancela um ID desta instância; não cancela tarefas de outros plugins.
    pub fn cancel(id: u32) -> Result<bool, HostError> {
        accepted(unsafe { task_cancel(id as i32) }).map(|n| n != 0)
    }
}

impl crate::World {
    /// Mundo corrente inclusive em decisões sem jogador; requer world_read.
    pub fn current() -> Option<Self> {
        let id = (unsafe { world_id() }) as u64;
        (id != 0).then_some(Self(id))
    }
}
