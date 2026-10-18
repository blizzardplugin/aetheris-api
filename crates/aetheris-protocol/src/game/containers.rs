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
/// The legacy window can target an entity, using its real EID in the final field.
pub fn entity_container_open(
    window: u8,
    kind: u8,
    slots: u16,
    position: [i32; 3],
    entity: u64,
) -> Result<Vec<u8>, ProtocolError> {
    if entity < 1u64 << 63 {
        return Err(DecodeError::Invalid.into());
    }
    let mut packet = container_open(window, kind, slots, position)?;
    let len = packet.len();
    packet[len - 8..].copy_from_slice(&entity.to_be_bytes());
    Ok(packet)
}
/// Conteúdo de um recipiente, sem links de hotbar.
pub fn container_content(window: u8, items: &[ItemStack]) -> Result<Vec<u8>, ProtocolError> {
    if !(2..=99).contains(&window) || ![2, 3, 4, 5, 9, 17, 27, 54].contains(&items.len()) {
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
/// Historical MobSpawner visual, with the legacy integer EntityId (no modern SpawnData).
pub fn block_entity_spawner(position: [i32; 3], entity_type: u8) -> Vec<u8> {
    let mut out = block_entity_named(position, "MobSpawner", None);
    out.pop();
    out.extend([3, 8, 0]);
    out.extend(b"EntityId");
    out.extend(i32::from(entity_type).to_le_bytes());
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
    fn mob_spawner_uses_legacy_integer_entity_id_and_big_endian_packet_position() {
        let packet = block_entity_spawner([-17, 67, 31], 43);
        assert_eq!(packet[0], 0x32);
        assert_eq!(&packet[1..5], &(-17i32).to_be_bytes());
        assert!(packet.windows(10).any(|p| p == b"MobSpawner"));
        assert!(
            packet
                .windows(15)
                .any(|p| p == b"\x03\x08\x00EntityId\x2b\x00\x00\x00")
        );
        assert_eq!(packet.last(), Some(&0));
    }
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

/// BlockEvent historique: coordonnées et deux cas BE32 (notes/pistons).
pub fn block_event(position: [i32; 3], first: i32, second: i32) -> Vec<u8> {
    let mut out = vec![0x1a];
    for p in position {
        out.extend(p.to_be_bytes());
    }
    out.extend(first.to_be_bytes());
    out.extend(second.to_be_bytes());
    out
}
/// Final, recoverable piston-arm tile for protocol 84; coordinates are server-owned.
pub fn piston_arm(position: [i32; 3], sticky: bool, extended: bool) -> Vec<u8> {
    piston_arm_motion(
        position,
        sticky,
        extended,
        if extended { 1.0 } else { 0.0 },
        &[],
    )
}
/// Server-owned legacy piston arm half-step, with attached source coordinates.
pub fn piston_arm_motion(
    position: [i32; 3],
    sticky: bool,
    extending: bool,
    progress: f32,
    attached: &[[i32; 3]],
) -> Vec<u8> {
    let progress = if progress.is_finite() {
        progress.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let complete = if extending {
        progress == 1.0
    } else {
        progress == 0.0
    };
    let state = if complete {
        if extending { 2 } else { 0 }
    } else if extending {
        1
    } else {
        3
    };
    fn name(out: &mut Vec<u8>, s: &str) {
        out.extend((s.len() as u16).to_le_bytes());
        out.extend(s.as_bytes());
    }
    let mut out = block_entity_named(position, "PistonArm", None);
    out.pop();
    for (key, value) in [
        ("Progress", progress),
        (
            "LastProgress",
            if complete {
                progress
            } else {
                (progress + if extending { -0.5 } else { 0.5 }).clamp(0.0, 1.0)
            },
        ),
    ] {
        out.push(5);
        name(&mut out, key);
        out.extend(value.to_le_bytes());
    }
    for (key, value) in [
        ("State", state),
        ("NewState", if extending { 2 } else { 0 }),
        ("Sticky", u8::from(sticky)),
        ("isMovable", 0),
    ] {
        out.push(1);
        name(&mut out, key);
        out.push(value);
    }
    for key in ["AttachedBlocks", "BreakBlocks"] {
        out.push(9);
        name(&mut out, key);
        out.push(3);
        let coordinates = if key == "AttachedBlocks" {
            attached.len().min(12) * 3
        } else {
            0
        };
        out.extend((coordinates as i32).to_le_bytes());
        if coordinates > 0 {
            for p in attached.iter().take(12) {
                for v in p {
                    out.extend(v.to_le_bytes());
                }
            }
        }
    }
    out.push(0);
    out
}
#[cfg(test)]
mod redstone_codec_tests {
    use super::*;
    #[test]
    fn piston_arm_and_note_use_protocol84_headers_and_little_endian_nbt_values() {
        let p = [-2, 4, 3];
        let arm = piston_arm(p, true, true);
        assert_eq!(arm[0], 0x32);
        assert_eq!(&arm[1..5], &(-2i32).to_be_bytes());
        assert!(arm.windows(9).any(|w| w == b"PistonArm"));
        assert!(arm.windows(4).any(|w| w == 1.0f32.to_le_bytes()));
        assert_eq!(arm.last(), Some(&0));
        let moving = moving_block([-2, 4, 3], [-3, 4, 3], [35, 14]);
        let mut tag = vec![5, 13, 0];
        tag.extend(b"movingBlockId");
        tag.extend(35.0f32.to_le_bytes());
        assert!(moving.windows(tag.len()).any(|w| w == tag));
        let mut tag = vec![5, 15, 0];
        tag.extend(b"movingBlockData");
        tag.extend(14.0f32.to_le_bytes());
        assert!(moving.windows(tag.len()).any(|w| w == tag));
        let note = block_event(p, 4, 24);
        assert_eq!(note.len(), 21);
        assert_eq!(note[0], 0x1a);
        assert_eq!(&note[13..17], &4i32.to_be_bytes());
        assert_eq!(&note[17..21], &24i32.to_be_bytes());
    }
}

#[cfg(test)]
mod vehicle_window_tests {
    use super::*;
    #[test]
    fn cart_window_identifies_the_real_entity_and_historical_layout() {
        let id = 0x8877665544332211;
        let b = entity_container_open(2, 0, 27, [1, 4, 3], id).unwrap();
        assert_eq!(&b[b.len() - 8..], &id.to_be_bytes());
        let mut physical = container_open(2, 0, 27, [1, 4, 3]).unwrap();
        let n = physical.len();
        physical[n - 8..].copy_from_slice(&id.to_be_bytes());
        assert_eq!(b, physical);
    }
}

/// Legacy MovingBlock spawn tile. IDs/data use historical Float tags; coordinates use Int.
pub fn moving_block(position: [i32; 3], piston: [i32; 3], block: [u8; 2]) -> Vec<u8> {
    fn name(out: &mut Vec<u8>, key: &str) {
        out.extend((key.len() as u16).to_le_bytes());
        out.extend(key.as_bytes());
    }
    let mut out = block_entity_named(position, "MovingBlock", None);
    out.pop();
    for (key, value) in [
        ("movingBlockId", f32::from(block[0])),
        ("movingBlockData", f32::from(block[1])),
    ] {
        out.push(5);
        name(&mut out, key);
        out.extend(value.to_le_bytes());
    }
    for (key, value) in [
        ("pistonPosX", piston[0]),
        ("pistonPosY", piston[1]),
        ("pistonPosZ", piston[2]),
    ] {
        out.push(3);
        name(&mut out, key);
        out.extend(value.to_le_bytes());
    }
    out.push(1);
    name(&mut out, "isMovable");
    out.extend([1, 0]);
    out
}
/// Janela de equino ligada ao EID, com dois slots ou dois mais quinze de carga.
/// Tipo legado 12: inferência histórica explícita, aguardando captura original do alvo.
pub fn equine_open(window: u8, entity: u64, slots: u16) -> Result<Vec<u8>, ProtocolError> {
    if !(2..=99).contains(&window) || entity < (1 << 63) || !matches!(slots, 2 | 17) {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![0x2a, window, 12];
    out.extend(slots.to_be_bytes());
    out.extend([0u8; 12]);
    out.extend(entity.to_be_bytes());
    Ok(out)
}
#[cfg(test)]
mod equine_tests {
    use super::*;
    #[test]
    fn entity_window_uses_fixed_legacy_eid_and_content_has_no_hotbar_links() {
        let entity = 0x8000000000000001;
        let open = equine_open(2, entity, 17).unwrap();
        assert_eq!(&open[..5], &[0x2a, 2, 12, 0, 17]);
        assert_eq!(&open[5..17], &[0; 12]);
        assert_eq!(&open[17..], &entity.to_be_bytes());
        assert_eq!(equine_open(2, entity, 2).unwrap().len(), 25);
        assert!(equine_open(2, 0, 2).is_err());
        assert!(equine_open(0, entity, 2).is_err());
        assert!(equine_open(2, entity, 27).is_err());
        let contents = container_content(2, &[ItemStack::default(); 17]).unwrap();
        assert_eq!(contents.len(), 40);
        assert_eq!(&contents[38..], &[0, 0]);
        assert_eq!(
            equine_metadata(entity, true, true, true),
            [
                vec![0x22],
                entity.to_be_bytes().to_vec(),
                vec![0x50, 0, 0, 0, 14, 0x7f]
            ]
            .concat()
        );
    }
}

/// Texto de placa com quatro linhas UTF-8 limitadas, via BlockEntityData 0x32.
pub fn block_entity_sign(position: [i32; 3], lines: [&str; 4]) -> Option<Vec<u8>> {
    if !(1..128).contains(&position[1])
        || position[0].unsigned_abs() > 30_000_000
        || position[2].unsigned_abs() > 30_000_000
        || lines
            .iter()
            .any(|s| s.len() > 256 || s.chars().any(char::is_control))
    {
        return None;
    }
    let mut out = block_entity_named(position, "Sign", None);
    out.pop();
    for (n, text) in lines.into_iter().enumerate() {
        let key = format!("Text{}", n + 1);
        out.push(8);
        out.extend((key.len() as u16).to_le_bytes());
        out.extend(key.as_bytes());
        out.extend((text.len() as u16).to_le_bytes());
        out.extend(text.as_bytes());
    }
    out.push(0);
    Some(out)
}

#[cfg(test)]
mod migrated_sign_tests {
    use super::*;
    #[test]
    fn sign_text_is_little_endian_nbt_with_big_endian_packet_coordinates() {
        let p = block_entity_sign([1, 4, -2], ["Brasil", "", "", "Aetheris"]).unwrap();
        assert_eq!(
            &p[..13],
            &[0x32, 0, 0, 0, 1, 0, 0, 0, 4, 255, 255, 255, 254]
        );
        assert!(
            p.windows(16)
                .any(|v| v == b"\x08\x05\x00Text1\x06\x00Brasil")
        );
        assert_eq!(p.last(), Some(&0));
        assert!(block_entity_sign([0, 4, 0], ["\0", "", "", ""]).is_none());
    }
}
