//! Codecs factuais do protocolo 84 para entidades e efeitos.
use super::*;
/// Entidade de item no formato histórico, sem metadata de versões novas.
pub fn add_item_entity(
    entity: u64,
    item: ItemStack,
    position: Position,
    motion: [f32; 3],
) -> Vec<u8> {
    let mut out = vec![0x0d];
    out.extend(entity.to_be_bytes());
    put_item(&mut out, item);
    put_position(&mut out, position);
    for v in motion {
        out.extend(v.to_be_bytes());
    }
    out
}
/// Entidade não humana; metadata legada vazia e nenhuma ligação.
pub fn add_entity(entity: u64, kind: u8, position: Position, motion: [f32; 3]) -> Vec<u8> {
    let mut out = vec![0x0b];
    out.extend(entity.to_be_bytes());
    out.extend(i32::from(kind).to_be_bytes());
    put_position(&mut out, position);
    for v in motion {
        out.extend(v.to_be_bytes());
    }
    out.extend([0u8; 12]);
    out.push(0x7f);
    out.extend(0u16.to_be_bytes());
    out
}
/// MoveEntity histórico, ângulos de um byte.
pub fn move_entity(entity: u64, position: Position, yaw: f32) -> Vec<u8> {
    let mut out = vec![0x0f];
    out.extend(entity.to_be_bytes());
    put_position(&mut out, position);
    out.extend([
        0,
        (yaw.rem_euclid(360.0) * 256.0 / 360.0) as u8,
        (yaw.rem_euclid(360.0) * 256.0 / 360.0) as u8,
    ]);
    out
}
/// Velocidade de entidade, sem contador nem varints modernos.
pub fn entity_motion(entity: u64, motion: [f32; 3]) -> Vec<u8> {
    let mut out = vec![0x23];
    out.extend(entity.to_be_bytes());
    for v in motion {
        out.extend(v.to_be_bytes());
    }
    out
}
/// Animação de coleta: EID do item antes do EID do coletor.
pub fn take_item(item: u64, collector: u64) -> Vec<u8> {
    let mut out = vec![0x0e];
    out.extend(item.to_be_bytes());
    out.extend(collector.to_be_bytes());
    out
}
/// Efeito com evento 1 adicionar, 2 modificar, 3 remover; duração em ticks.
pub fn mob_effect(entity: u64, event: u8, effect: u8, amplifier: u8, ticks: u32) -> Vec<u8> {
    let mut out = vec![0x19];
    out.extend(entity.to_be_bytes());
    out.extend([event, effect, amplifier, 1]);
    out.extend(ticks.to_be_bytes());
    out
}

/// Atributo numérico histórico com nome interno limitado.
pub fn dynamic_attribute(name: &str, min: f32, max: f32, value: f32) -> Vec<u8> {
    let mut out = vec![0x1d];
    out.extend(0u64.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    for f in [min, max, value] {
        out.extend(f.to_be_bytes());
    }
    put_string(&mut out, name).expect("nome interno limitado");
    out
}

/// Evento de nível histórico com dados BE32.
pub fn level_event(event: u16, at: Position, data: i32) -> Vec<u8> {
    let mut out = vec![0x16];
    out.extend(event.to_be_bytes());
    put_position(&mut out, at);
    out.extend(data.to_be_bytes());
    out
}
/// Relógio de mundo legado, ativo no cliente e limitado ao ciclo de um dia.
pub fn world_time(ticks: u32, running: bool) -> Vec<u8> {
    let mut out = vec![8];
    out.extend((ticks as i32).to_be_bytes());
    out.push(u8::from(running));
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn stopped_world_clock_is_not_animated_by_the_client() {
        assert_eq!(super::world_time(6000, false), vec![8, 0, 0, 23, 112, 0]);
        assert_eq!(super::world_time(6000, true), vec![8, 0, 0, 23, 112, 1]);
    }
    use super::*;
    #[test]
    fn legacy_entities_and_effects_have_exact_fixed_width_layouts() {
        let p = Position {
            x: 1.0,
            y: 4.0,
            z: -2.0,
        };
        let item = ItemStack {
            enchantments: [0; 25],
            id: 264,
            count: 1,
            data: 0,
        };
        let packet = add_item_entity(0x1122334455667788, item, p, [0.0; 3]);
        assert_eq!(packet[0], 0x0d);
        assert_eq!(&packet[1..9], &0x1122334455667788u64.to_be_bytes());
        assert_eq!(packet.len(), 40);
        let packet = add_entity(1, 12, p, [0.0; 3]);
        assert_eq!(packet.len(), 52);
        assert_eq!(packet[49], 0x7f);
        assert_eq!(move_entity(1, p, 90.0).len(), 24);
        assert_eq!(entity_motion(1, [0.0; 3]).len(), 21);
        assert_eq!(take_item(2, 3).len(), 17);
        assert_eq!(mob_effect(0, 1, 19, 0, 900).len(), 17);
    }
}
