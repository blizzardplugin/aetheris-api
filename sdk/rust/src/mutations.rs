//! Escritas controladas ABI v1. Admissão é assíncrona; o host revalida antes de aplicar.
use crate::{Entity, HostError, Inventory, InventoryChange, Player, World, accepted};
#[link(wasm_import_module = "aetheris")]
unsafe extern "C" {
    fn mutation_write(ptr: i32, len: i32) -> i32;
}
fn submit(code: u8, world: World, target: u64, data: &[u8]) -> Result<(), HostError> {
    let mut b = [0u8; 32768];
    if data.len() > b.len() - 17 {
        return Err(HostError);
    }
    b[0] = code;
    b[1..9].copy_from_slice(&world.0.to_le_bytes());
    b[9..17].copy_from_slice(&target.to_le_bytes());
    b[17..17 + data.len()].copy_from_slice(data);
    accepted(unsafe { mutation_write(b.as_ptr() as i32, (17 + data.len()) as i32) }).map(|_| ())
}
fn vector(v: [f32; 3]) -> Result<[u8; 12], HostError> {
    if v.iter().any(|v| !v.is_finite()) {
        return Err(HostError);
    }
    let mut b = [0; 12];
    for (i, v) in v.into_iter().enumerate() {
        b[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    Ok(b)
}
impl Player {
    /// Define saúde; reduções passam pelos eventos de dano e absorção normais.
    pub fn set_health(self, world: World, health: f32) -> Result<(), HostError> {
        submit(1, world, self.0, &health.to_le_bytes())
    }
    /// Define fome de 0 a 20, limitando também a saturação.
    pub fn set_food(self, world: World, food: u8) -> Result<(), HostError> {
        submit(2, world, self.0, &[food])
    }
    /// Define survival (0) ou creative (1).
    pub fn set_gamemode(self, world: World, mode: u8) -> Result<(), HostError> {
        submit(3, world, self.0, &[mode])
    }
    /// Teleporta dentro do mundo para destino residente sem colisão; sujeito a veto.
    pub fn teleport(self, world: World, pos: [f32; 3]) -> Result<(), HostError> {
        submit(4, world, self.0, &vector(pos)?)
    }
    /// Impulso finito de até quatro blocos por eixo/tick.
    pub fn set_motion(self, world: World, motion: [f32; 3]) -> Result<(), HostError> {
        submit(5, world, self.0, &vector(motion)?)
    }
    /// Aplica efeito legado 1..23, amplificador 0..4 e duração até 72000 ticks.
    pub fn add_effect(
        self,
        world: World,
        id: u8,
        ticks: u32,
        amplifier: u8,
    ) -> Result<(), HostError> {
        let mut d = [id, amplifier, 0, 0, 0, 0];
        d[2..].copy_from_slice(&ticks.to_le_bytes());
        submit(6, world, self.0, &d)
    }
    /// Remove efeitos e sincroniza atributos/propriedades.
    pub fn clear_effects(self, world: World) -> Result<(), HostError> {
        submit(7, world, self.0, &[])
    }
    /// Envia mensagem UTF-8 ao jogador corrente, até 256 bytes sem controles.
    pub fn send_message(self, world: World, text: &str) -> Result<(), HostError> {
        submit(16, world, self.0, text.as_bytes())
    }
}
impl Entity {
    /// Saúde positiva limitada pelo máximo real da espécie; reduções podem ser vetadas.
    pub fn set_health(self, world: World, health: f32) -> Result<(), HostError> {
        submit(8, world, self.0, &health.to_le_bytes())
    }
    /// Movimento finito limitado por eixo.
    pub fn set_motion(self, world: World, motion: [f32; 3]) -> Result<(), HostError> {
        submit(9, world, self.0, &vector(motion)?)
    }
    /// Teleporte residente com colisão validada e desligamento de vínculos antigos.
    pub fn teleport(self, world: World, pos: [f32; 3]) -> Result<(), HostError> {
        submit(10, world, self.0, &vector(pos)?)
    }
    /// Remove entidade e vínculos, sem fabricar loot.
    pub fn close(self, world: World) -> Result<(), HostError> {
        submit(11, world, self.0, &[])
    }
}
fn item(value: crate::InventoryItem, b: &mut [u8]) {
    b[..2].copy_from_slice(&value.id.to_le_bytes());
    b[2] = value.count;
    b[3..5].copy_from_slice(&value.data.to_le_bytes());
    b[5..30].copy_from_slice(&value.enchantments);
    b[30..62].copy_from_slice(&value.name);
    b[62..66].copy_from_slice(&value.repair_cost.to_le_bytes());
    b[66..].copy_from_slice(&value.properties.to_document_bytes());
}
impl Inventory {
    /// Lote indivisível de até dezesseis slots de mochila/armadura com estado anterior exato.
    /// Referências históricas novas não podem ser fabricadas pelo guest.
    pub fn set_slots(&self, world: World, changes: &[InventoryChange]) -> Result<(), HostError> {
        if changes.is_empty() || changes.len() > 16 {
            return Err(HostError);
        }
        let size = 66 + crate::DOCUMENT_PROPERTY_BYTES;
        let stride = 2 + size * 2;
        let mut d = [0u8; 32751];
        d[0] = changes.len() as u8;
        for (i, c) in changes.iter().enumerate() {
            let b = &mut d[1 + i * stride..1 + (i + 1) * stride];
            b[0] = match c.area {
                crate::InventoryArea::Backpack => 0,
                crate::InventoryArea::Armor => 1,
                _ => return Err(HostError),
            };
            b[1] = c.slot;
            item(c.before, &mut b[2..2 + size]);
            item(c.after, &mut b[2 + size..]);
        }
        submit(12, world, self.0.0, &d[..1 + changes.len() * stride])
    }
}
impl World {
    /// Substitui bloco na janela somente se ID/metadata anteriores ainda coincidirem.
    pub fn compare_set_block(
        self,
        pos: [i32; 3],
        before: [u8; 2],
        after: [u8; 2],
    ) -> Result<(), HostError> {
        let mut d = [0; 16];
        for (i, v) in pos.into_iter().enumerate() {
            d[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
        }
        d[12..14].copy_from_slice(&before);
        d[14..].copy_from_slice(&after);
        submit(13, self, 0, &d)
    }
    /// Define tempo de 0 a 23999 no mundo capturado.
    pub fn set_time(self, time: u32) -> Result<(), HostError> {
        submit(14, self, 0, &time.to_le_bytes())
    }
    /// Define clima 0..3 por 1..1728000 ticks, sujeito aos eventos e restrições dimensionais.
    pub fn set_weather(self, kind: u8, ticks: u32) -> Result<(), HostError> {
        let mut d = [kind, 0, 0, 0, 0];
        d[1..].copy_from_slice(&ticks.to_le_bytes());
        submit(15, self, 0, &d)
    }
}
impl World {
    /// Cria uma criatura suportada em destino residente livre; sujeita à cota global.
    pub fn spawn_mob(self, kind: u8, pos: [f32; 3]) -> Result<(), HostError> {
        let mut d = [0; 13];
        d[0] = kind;
        d[1..].copy_from_slice(&vector(pos)?);
        submit(17, self, 0, &d)
    }
}
impl Player {
    /// Edita placa existente na janela com quatro linhas de até 96 bytes e veto nativo.
    pub fn set_sign(self, world: World, pos: [i32; 3], lines: [&str; 4]) -> Result<(), HostError> {
        let mut d = [0; 404];
        for (i, n) in pos.into_iter().enumerate() {
            d[i * 4..i * 4 + 4].copy_from_slice(&n.to_le_bytes());
        }
        let mut at = 12;
        for line in lines {
            if line.len() > 96 {
                return Err(HostError);
            }
            d[at..at + 2].copy_from_slice(&(line.len() as u16).to_le_bytes());
            at += 2;
            d[at..at + line.len()].copy_from_slice(line.as_bytes());
            at += line.len();
        }
        submit(18, world, self.0, &d[..at])
    }
}
impl Entity {
    /// Aplica efeito validado à entidade da janela.
    pub fn add_effect(
        self,
        world: World,
        id: u8,
        ticks: u32,
        amplifier: u8,
    ) -> Result<(), HostError> {
        let mut d = [id, amplifier, 0, 0, 0, 0];
        d[2..].copy_from_slice(&ticks.to_le_bytes());
        submit(19, world, self.0, &d)
    }
    /// Remove efeitos temporizados e envia as notificações correspondentes.
    pub fn clear_effects(self, world: World) -> Result<(), HostError> {
        submit(20, world, self.0, &[])
    }
}
