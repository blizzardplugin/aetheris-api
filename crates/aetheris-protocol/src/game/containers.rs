//! Interfaces históricas do protocolo 84, sem estruturas Bedrock modernas.
use super::*;
/// Abre uma janela de bloco; IDs 2..99 são reservados por sessão do engine.
pub fn container_open(
    window: u8,
    kind: u8,
    slots: u16,
    position: [i32; 3],
) -> Result<Vec<u8>, ProtocolError> {
    if !(2..=99).contains(&window)
        || !matches!(
            (kind, slots),
            (0, 27) | (0, 54) | (2, 3) | (3, 2) | (4, 4) | (5, 3) | (6 | 7, 9) | (8, 5)
        )
        || !(1..128).contains(&position[1])
    {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![0x2a, window, kind];
    out.extend(slots.to_be_bytes());
    for p in position {
        out.extend(p.to_be_bytes());
    }
    out.extend(u64::MAX.to_be_bytes());
    Ok(out)
}
/// Conteúdo de um recipiente, sem links de hotbar.
pub fn container_content(window: u8, items: &[ItemStack]) -> Result<Vec<u8>, ProtocolError> {
    if !(2..=99).contains(&window) || ![2, 3, 4, 5, 9, 27, 54].contains(&items.len()) {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![0x2e, window];
    out.extend((items.len() as u16).to_be_bytes());
    for item in items {
        put_item(&mut out, *item);
    }
    out.extend(0u16.to_be_bytes());
    Ok(out)
}
/// Progresso de fundição (0) ou ícone de combustível (1), ambos em 0..200.
pub fn container_data(window: u8, property: u16, value: u16) -> Vec<u8> {
    let mut out = vec![0x2d, window];
    out.extend(property.to_be_bytes());
    out.extend(value.to_be_bytes());
    out
}
/// NBT little-endian mínimo de block entity, sem itens ou texto controlado pelo cliente.
pub fn block_entity(position: [i32; 3], furnace: bool, pair: Option<[i32; 2]>) -> Vec<u8> {
    block_entity_named(position, if furnace { "Furnace" } else { "Chest" }, pair)
}
/// Tile com nome interno validado pelo engine, sem NBT vindo do cliente.
pub fn block_entity_named(position: [i32; 3], kind: &str, pair: Option<[i32; 2]>) -> Vec<u8> {
    fn name(out: &mut Vec<u8>, name: &str) {
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name.as_bytes());
    }
    let mut out = vec![0x32];
    for p in position {
        out.extend(p.to_be_bytes());
    }
    out.extend([10, 0, 0]);
    out.push(8);
    name(&mut out, "id");
    name(&mut out, kind);
    for (name_, value) in ["x", "y", "z"].into_iter().zip(position) {
        out.push(3);
        name(&mut out, name_);
        out.extend(value.to_le_bytes());
    }
    if let Some([x, z]) = pair {
        for (name_, value) in [("pairx", x), ("pairz", z)] {
            out.push(3);
            name(&mut out, name_);
            out.extend(value.to_le_bytes());
        }
    }
    out.push(0);
    out
}
/// Animação de tampa do baú; os casos 1/2 e 1/0 são históricos.
pub fn chest_lid(position: [i32; 3], open: bool) -> Vec<u8> {
    let mut out = vec![0x1a];
    for p in position {
        out.extend(p.to_be_bytes());
    }
    out.extend(1i32.to_be_bytes());
    out.extend(if open { 2i32 } else { 0 }.to_be_bytes());
    out
}
fn attribute(name: &str, value: u8) -> Vec<u8> {
    let mut out = vec![0x1d];
    out.extend(0u64.to_be_bytes());
    out.extend(1u16.to_be_bytes());
    for v in [0.0f32, 20.0, f32::from(value)] {
        out.extend(v.to_be_bytes());
    }
    put_string(&mut out, name).expect("nome fixo");
    out
}
/// Saúde autoritativa via generic.health, conforme Attribute/UpdateAttributes históricos.
pub fn health(value: u8) -> Vec<u8> {
    attribute("generic.health", value)
}
/// Fome histórica player.hunger, sem namespace/default value das versões modernas.
pub fn food(value: u8) -> Vec<u8> {
    attribute("player.hunger", value)
}
/// Animação de dano/morte/consumo, com EID local zero quando enviada ao próprio jogador.
pub fn entity_event(entity: u64, event: u8) -> Vec<u8> {
    let mut out = vec![0x18];
    out.extend(entity.to_be_bytes());
    out.push(event);
    out
}
/// Posição dos pés no respawn histórico; MovePlayer usa eye height separadamente.
pub fn respawn(position: Position) -> Vec<u8> {
    let mut out = vec![0x28];
    put_position(&mut out, position);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn container_layout_uses_fixed_endian_fields_and_no_modern_headers() {
        let p = container_open(2, 0, 27, [-1, 4, 2]).unwrap();
        assert_eq!(p.len(), 25);
        assert_eq!(&p[..5], &[0x2a, 2, 0, 0, 27]);
        assert_eq!(&p[5..9], &(-1i32).to_be_bytes());
        assert_eq!(&p[17..], &[255; 8]);
        let content = container_content(2, &[ItemStack::default(); 27]).unwrap();
        assert_eq!(content.len(), 60);
        assert_eq!(&content[..4], &[0x2e, 2, 0, 27]);
        assert!(container_open(0, 0, 27, [0, 4, 0]).is_err());
        assert!(container_content(2, &[]).is_err());
    }
}

#[cfg(test)]
mod respawn_tests {
    use super::*;
    #[test]
    fn attributes_use_legacy_names_and_three_floats_without_modern_namespace() {
        let food = food(10);
        assert_eq!(&food[..11], &[0x1d, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        assert_eq!(food.len(), 38);
        assert_eq!(&food[23..], b"\x00\x0dplayer.hunger");
        assert_eq!(&food[19..23], &10.0f32.to_be_bytes());
        let health = health(3);
        assert_eq!(&health[23..], b"\x00\x0egeneric.health");
        assert_eq!(&health[19..23], &3.0f32.to_be_bytes());
    }
    #[test]
    fn survival_flags_preserve_historical_auto_jump_but_disable_flight_and_noclip() {
        let packets = initial_state_mode(
            Position {
                x: 0.5,
                y: 4.0,
                z: 0.5,
            },
            false,
        );
        let settings = packets.iter().find(|p| p[0] == 0x31).unwrap();
        assert_eq!(&settings[1..5], &[0, 0, 0, 0x6e]);
        assert_eq!(
            u32::from_be_bytes(settings[1..5].try_into().unwrap()) & 0x180,
            0
        );
        assert_ne!(settings[4] & 0x40, 0);
    }
    #[test]
    fn independent_respawn_golden_contains_feet_and_exact_client_event_layout() {
        assert_eq!(
            respawn(Position {
                x: 0.5,
                y: 4.0,
                z: 0.5
            }),
            [0x28, 0x3f, 0, 0, 0, 0x40, 0x80, 0, 0, 0x3f, 0, 0, 0]
        );
        assert_eq!(
            decode(&[0x18, 0, 0, 0, 0, 0, 0, 0, 0, 9]).unwrap(),
            ClientPacket::EntityEvent {
                entity: 0,
                event: 9
            }
        );
        assert!(decode(&[0x18, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0]).is_err());
    }
}
