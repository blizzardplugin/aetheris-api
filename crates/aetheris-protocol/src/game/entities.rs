//! Codecs factuais do protocolo 84 para entidades e efeitos.
use super::*;
/// SetEntityLink 0x24 legado: veículo BE64, passageiro BE64 e tipo 0/1/2.
pub fn try_entity_link(vehicle: u64, rider: u64, kind: u8) -> Result<Vec<u8>, ProtocolError> {
    if kind > 2 || vehicle == rider || vehicle == 0 {
        return Err(DecodeError::Invalid.into());
    }
    Ok(entity_link(vehicle, rider, kind))
}
/// Codificador infalível preservado da API publicada; os IDs são de propriedade do servidor.
pub fn entity_link(vehicle: u64, rider: u64, kind: u8) -> Vec<u8> {
    let mut out = vec![0x24];
    out.extend(vehicle.to_be_bytes());
    out.extend(rider.to_be_bytes());
    out.push(kind);
    out
}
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
/// Boat wood metadata uses legacy byte index 20, not modern runtime properties.
pub fn boat_wood(entity: u64, wood: u8) -> Vec<u8> {
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.extend([20, wood.min(5), 0x7f]);
    out
}
/// DATA_AGEABLE_FLAGS histórico: índice 14, tipo byte, bit zero para o filhote.
pub fn animal_age(entity: u64, baby: bool) -> Vec<u8> {
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.extend([14, u8::from(baby), 0x7f]);
    out
}
/// Um campo byte legado, com índices restritos aos estados de criaturas utilizados.
pub fn creature_byte(entity: u64, index: u8, value: u8) -> Result<Vec<u8>, ProtocolError> {
    if !matches!(index, 16 | 18) {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.extend([index, value, 0x7f]);
    Ok(out)
}
/// Explosão histórica sem registros de blocos; UpdateBlock transmite o lote autoritativo.
pub fn creature_explosion(at: Position) -> Vec<u8> {
    let mut out = vec![0x15];
    put_position(&mut out, at);
    out.extend(3.0f32.to_be_bytes());
    out.extend(0i32.to_be_bytes());
    out
}
/// Oferta histórica: nível mínimo, um encantamento e nome rúnico.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnchantmentOffer {
    /// Additional compatible enchantments in the same offer (primary remains above).
    pub additional: [u8; 25],
    /// Nível mínimo exigido, distinto dos níveis cobrados.
    pub cost: u32,
    /// ID histórico 0..24.
    pub enchantment: u8,
    /// Nível oferecido, limitado pelo host conforme o tipo.
    pub level: u8,
}
/// CraftingData ENTRY_ENCHANT_LIST=4 com tamanho e cleanRecipes=false.
pub fn enchantment_offers(offers: &[EnchantmentOffer]) -> Result<Vec<u8>, ProtocolError> {
    if ![0, 3].contains(&offers.len())
        || offers.iter().any(|o| {
            o.cost > 30
                || (o.cost == 0 && (o.level != 0 || o.enchantment != 0 || o.additional != [0; 25]))
                || (o.cost > 0 && !(1..=5).contains(&o.level))
                || o.enchantment > 24
                || o.additional.iter().any(|l| *l > 5)
                || o.additional[usize::from(o.enchantment.min(24))] > 0
        })
    {
        return Err(DecodeError::Invalid.into());
    }
    let mut entry = vec![offers.len() as u8];
    for (index, offer) in offers.iter().enumerate() {
        entry.extend(offer.cost.to_be_bytes());
        entry.push(
            u8::from(offer.level > 0) + offer.additional.iter().filter(|l| **l > 0).count() as u8,
        );
        if offer.level > 0 {
            entry.extend(u32::from(offer.enchantment).to_be_bytes());
            entry.extend(u32::from(offer.level).to_be_bytes());
        }
        for (id, level) in offer
            .additional
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, l)| *l > 0)
        {
            entry.extend((id as u32).to_be_bytes());
            entry.extend(u32::from(level).to_be_bytes());
        }
        put_string(
            &mut entry,
            ["Aetheris I", "Aetheris II", "Aetheris III"][index],
        )?;
    }
    let mut out = vec![0x2f];
    out.extend(1u32.to_be_bytes());
    out.extend(4u32.to_be_bytes());
    out.extend((entry.len() as u32).to_be_bytes());
    out.extend(entry);
    out.push(0);
    Ok(out)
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
/// Chuva/trovões legados; inclui os STOPs ao limpar ou transferir de mundo.
pub fn weather_state(rain: bool, thunder: bool) -> [Vec<u8>; 2] {
    let origin = Position {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };
    [
        level_event(
            if rain { 3001 } else { 3003 },
            origin,
            if rain { 100000 } else { 0 },
        ),
        level_event(
            if thunder { 3002 } else { 3004 },
            origin,
            if thunder { 35000 } else { 0 },
        ),
    ]
}
/// Som histórico do raio: Explode com raio visual 10 e zero registros/blocos.
pub fn lightning_sound(at: Position) -> Vec<u8> {
    let mut out = vec![0x15];
    put_position(&mut out, at);
    out.extend(10.0f32.to_be_bytes());
    out.extend(0i32.to_be_bytes());
    out
}
/// Relógio de mundo legado, ativo no cliente e limitado ao ciclo de um dia.
pub fn world_time(ticks: u32, running: bool) -> Vec<u8> {
    let mut out = vec![8];
    out.extend((ticks as i32).to_be_bytes());
    out.push(u8::from(running));
    out
}

/// TNT audiovisual event, radius four; block updates remain authoritative separate packets.
pub fn explosion_effect(at: Position) -> Vec<u8> {
    explosion_effect_blocks(at, &[]).expect("finite explosion center")
}
/// Complete protocol84 block records, relative to floor(center), without a modern count varint.
pub fn explosion_effect_blocks(
    at: Position,
    blocks: &[[i32; 3]],
) -> Result<Vec<u8>, ProtocolError> {
    explosion_effect_strength(at, 4.0, blocks)
}
/// Explode 0x15 com força explícita; preserva o layout fixo do protocolo 84.
pub fn explosion_effect_strength(
    at: Position,
    strength: f32,
    blocks: &[[i32; 3]],
) -> Result<Vec<u8>, ProtocolError> {
    if !(0.1..=5.0).contains(&strength) {
        return Err(DecodeError::Invalid.into());
    }
    if [at.x, at.y, at.z]
        .iter()
        .any(|v| !v.is_finite() || v.abs() > 30_000_000.0)
        || blocks.len() > 4096
    {
        return Err(DecodeError::Limit.into());
    }
    let origin = [at.x, at.y, at.z].map(|v| v.floor() as i32);
    let mut out = vec![0x15];
    put_position(&mut out, at);
    out.extend(strength.to_be_bytes());
    out.extend((blocks.len() as i32).to_be_bytes());
    for p in blocks {
        for i in 0..3 {
            let delta = i64::from(p[i]) - i64::from(origin[i]);
            let value = i8::try_from(delta).map_err(|_| DecodeError::Invalid)?;
            out.push(value as u8);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn creature_metadata_keeps_protocol84_byte_types_and_explosion_uses_fixed_width() {
        assert_eq!(
            super::creature_byte(5, 16, 0x1b).unwrap(),
            vec![0x22, 0, 0, 0, 0, 0, 0, 0, 5, 16, 0x1b, 0x7f]
        );
        assert_eq!(
            &super::creature_byte(9, 18, 3).unwrap()[9..],
            &[18, 3, 0x7f]
        );
        assert!(super::creature_byte(9, 31, 3).is_err());
        let bytes = super::creature_explosion(super::Position {
            x: 1.0,
            y: 4.0,
            z: -2.0,
        });
        assert_eq!(bytes.len(), 21);
        assert_eq!(bytes[0], 0x15);
        assert_eq!(&bytes[13..17], &3.0f32.to_be_bytes());
        assert_eq!(&bytes[17..], &[0; 4]);
    }
    #[test]
    fn weather_golden_packets_match_historical_fixed_width_level_events() {
        let clear = super::weather_state(false, false);
        assert_eq!(clear[0], [vec![0x16, 0x0b, 0xbb], vec![0; 16]].concat());
        assert_eq!(clear[1], [vec![0x16, 0x0b, 0xbc], vec![0; 16]].concat());
        let storm = super::weather_state(true, true);
        assert_eq!(
            storm[0],
            [
                vec![0x16, 0x0b, 0xb9],
                vec![0; 12],
                100000i32.to_be_bytes().to_vec()
            ]
            .concat()
        );
        assert_eq!(
            storm[1],
            [
                vec![0x16, 0x0b, 0xba],
                vec![0; 12],
                35000i32.to_be_bytes().to_vec()
            ]
            .concat()
        );
        let sound = super::lightning_sound(super::Position {
            x: 1.0,
            y: 5.0,
            z: -2.0,
        });
        assert_eq!(sound.len(), 21);
        assert_eq!(sound[0], 0x15);
        assert_eq!(&sound[13..17], &10f32.to_be_bytes());
        assert_eq!(&sound[17..], &[0; 4]);
    }

    #[test]
    fn stopped_world_clock_is_not_animated_by_the_client() {
        assert_eq!(super::world_time(6000, false), vec![8, 0, 0, 23, 112, 0]);
        assert_eq!(super::world_time(6000, true), vec![8, 0, 0, 23, 112, 1]);
    }
    #[test]
    fn baby_metadata_uses_legacy_byte_index_fourteen_and_fixed_be64() {
        assert_eq!(
            super::animal_age(0x0102030405060708, true),
            vec![0x22, 1, 2, 3, 4, 5, 6, 7, 8, 14, 1, 0x7f]
        );
        assert_eq!(super::animal_age(7, false)[9..], [14, 0, 0x7f]);
    }
    #[test]
    fn enchantment_list_has_bounded_three_offers_entry_size_and_does_not_clean_recipes() {
        let offers = [EnchantmentOffer {
            additional: [0; 25],
            cost: 3,
            enchantment: 9,
            level: 1,
        }; 3];
        let packet = enchantment_offers(&offers).unwrap();
        assert_eq!(&packet[..9], &[0x2f, 0, 0, 0, 1, 0, 0, 0, 4]);
        assert_eq!(
            u32::from_be_bytes(packet[9..13].try_into().unwrap()) as usize,
            packet.len() - 14
        );
        assert_eq!(packet[13], 3);
        assert_eq!(&packet[14..27], &[0, 0, 0, 3, 1, 0, 0, 0, 9, 0, 0, 0, 1]);
        assert_eq!(packet.last(), Some(&0));
        assert!(enchantment_offers(&offers[..2]).is_err());
        assert_eq!(
            enchantment_offers(&[]).unwrap(),
            vec![0x2f, 0, 0, 0, 1, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0]
        );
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
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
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

#[cfg(test)]
mod vehicle_codecs {
    use super::*;
    #[test]
    fn historical_vehicle_link_and_wood_metadata_match_fixed_width_protocol84() {
        let id = 0x1122334455667788;
        let rider = 0x8877665544332211;
        for kind in 0..=2 {
            let b = entity_link(id, rider, kind);
            assert_eq!(b.len(), 18);
            assert_eq!(b[0], 0x24);
            assert_eq!(&b[1..9], &id.to_be_bytes());
            assert_eq!(&b[9..17], &rider.to_be_bytes());
            assert_eq!(b[17], kind);
        }
        let wood = boat_wood(id, 4);
        assert_eq!(
            wood,
            [vec![0x22], id.to_be_bytes().to_vec(), vec![20, 4, 0x7f]].concat()
        );
    }
}

#[cfg(test)]
mod explosion_records_tests {
    use super::*;
    #[test]
    fn explosion_records_preserve_negative_coordinates_and_fixed_signed_byte_offsets() {
        let p = Position {
            x: -1.5,
            y: 4.5,
            z: 3.5,
        };
        let b = explosion_effect_blocks(p, &[[-3, 4, 4], [0, 3, 2]]).unwrap();
        assert_eq!(b[0], 0x15);
        assert_eq!(&b[17..21], &2i32.to_be_bytes());
        assert_eq!(&b[21..], &[255, 0, 1, 2, 255, 255]);
        assert!(explosion_effect_blocks(p, &[[1000, 4, 4]]).is_err());
    }
}

#[cfg(test)]
mod mobility_tests {
    use super::*;
    #[test]
    fn legacy_link_golden_and_vehicle_move_decode_are_fixed_width() {
        let packet = try_entity_link(0x8000000000000001, 0, 1).unwrap();
        assert_eq!(
            packet,
            vec![0x24, 0x80, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1]
        );
        assert!(try_entity_link(1, 1, 1).is_err());
        assert!(try_entity_link(1, 0, 3).is_err());
        let movement = move_entity(
            0x8000000000000001,
            Position {
                x: 1.5,
                y: 4.0,
                z: 2.5,
            },
            90.0,
        );
        assert!(matches!(
            decode(&movement),
            Ok(ClientPacket::VehicleMove {
                entity: 0x8000000000000001,
                yaw: 90.0,
                ..
            })
        ));
        for n in 0..movement.len() {
            assert!(decode(&movement[..n]).is_err());
        }
        let mut invalid = movement.clone();
        invalid.push(0);
        assert!(decode(&invalid).is_err());
        invalid = movement;
        invalid[9..13].copy_from_slice(&f32::NAN.to_be_bytes());
        assert!(decode(&invalid).is_err());
        assert!(matches!(decode(&[0x11]), Ok(ClientPacket::RiderJump)));
        assert!(decode(&[0x11, 0]).is_err());
    }
}

/// Flags de equino no layout legado: índice 16, inteiro BE32 (não o bitset Bedrock moderno).
/// A correlação com o cliente 0.15.10 exige captura original; ver EQUINE_EQUIPMENT.md.
pub fn equine_metadata(entity: u64, tamed: bool, saddled: bool, chested: bool) -> Vec<u8> {
    let flags = (i32::from(tamed) << 1) | (i32::from(saddled) << 2) | (i32::from(chested) << 3);
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.push((2 << 5) | 16);
    out.extend(flags.to_be_bytes());
    out.push(0x7f);
    out
}

/// Enderman legado: ID short BE no índice 16 e metadata byte no índice 17.
/// A apresentação no cliente original permanece uma verificação separada do codec.
pub fn enderman_carried(entity: u64, block: [u8; 2]) -> Vec<u8> {
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.push((1 << 5) | 16);
    out.extend(u16::from(block[0]).to_be_bytes());
    out.extend([17, block[1] & 15, 0x7f]);
    out
}

#[cfg(test)]
mod ecology_tests {
    use super::*;
    #[test]
    fn explosion_strength_and_carried_metadata_use_fixed_legacy_widths() {
        for strength in [1.0f32, 3.0, 4.0, 5.0] {
            let p = explosion_effect_strength(
                Position {
                    x: 8.5,
                    y: 4.0,
                    z: 8.5,
                },
                strength,
                &[[9, 4, 8]],
            )
            .unwrap();
            assert_eq!(&p[13..17], &strength.to_be_bytes());
            assert_eq!(&p[17..21], &1i32.to_be_bytes());
            assert_eq!(&p[21..], &[1, 0, 0]);
            assert_eq!(p.len(), 24);
        }
        for strength in [0.0f32, 6.0, f32::NAN, f32::INFINITY] {
            assert!(
                explosion_effect_strength(
                    Position {
                        x: 0.0,
                        y: 4.0,
                        z: 0.0
                    },
                    strength,
                    &[]
                )
                .is_err()
            );
        }
        assert_eq!(
            &enderman_carried(5, [12, 1])[9..],
            &[0x30, 0, 12, 17, 1, 0x7f]
        );
        assert_eq!(
            &enderman_carried(5, [0, 0])[9..],
            &[0x30, 0, 0, 17, 0, 0x7f]
        );
    }
}
/// Historical Projectile::DATA_SHOOTER_ID (17), metadata type LONG (7), little endian.
pub fn projectile_owner(entity: u64, owner: u64) -> Vec<u8> {
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.push((7 << 5) | 17);
    out.extend(owner.to_le_bytes());
    out.push(0x7f);
    out
}
