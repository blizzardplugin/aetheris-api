//! Contratos fixos de mapas MCPE 84, anteriores a VarLong e dimensionId.
use super::*;
/// Marcador histórico sem rótulos, texto interativo ou dimensões modernas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapMarker {
    /// Ícone legado, zero para jogador.
    pub icon: u8,
    /// Rotação de 0 a 15.
    pub rotation: u8,
    /// Deslocamento assinado em meio-pixels.
    pub x: i8,
    /// Deslocamento assinado em meio-pixels.
    pub z: i8,
}
/// Retângulo RGBA autoritativo de até 128 por 128; a simulação envia faixas limitadas.
pub fn map_item_data(
    id: u64,
    scale: u8,
    marker: Option<MapMarker>,
    offset: [u8; 2],
    size: [u8; 2],
    pixels: &[u32],
) -> Result<Vec<u8>, ProtocolError> {
    if id == 0
        || id > i64::MAX as u64
        || scale > 4
        || size.contains(&0)
        || u16::from(offset[0]) + u16::from(size[0]) > 128
        || u16::from(offset[1]) + u16::from(size[1]) > 128
        || pixels.len() != usize::from(size[0]) * usize::from(size[1])
        || marker.is_some_and(|m| m.icon > 15 || m.rotation > 15)
    {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![0x3b];
    out.extend(id.to_be_bytes());
    out.extend(6u32.to_be_bytes()); // textura (2) e decoração (4)
    out.push(scale);
    out.extend(u32::from(marker.is_some()).to_be_bytes());
    if let Some(m) = marker {
        out.extend([m.icon, m.rotation, m.x as u8, m.z as u8]);
    }
    for n in [size[0], size[1], offset[0], offset[1]] {
        out.extend(u32::from(n).to_be_bytes());
    }
    for p in pixels {
        out.extend(p.to_be_bytes());
    }
    Ok(out)
}
/// Tile de moldura com item completo e rotação; não abre uma janela fictícia de inventário.
pub fn item_frame(position: [i32; 3], item: ItemStack, rotation: u8) -> Vec<u8> {
    let mut out = block_entity_named(position, "ItemFrame", None);
    out.pop();
    fn key(out: &mut Vec<u8>, kind: u8, name: &str) {
        out.push(kind);
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(name.as_bytes());
    }
    key(&mut out, 1, "ItemRotation");
    out.push(rotation & 7);
    key(&mut out, 10, "Item");
    key(&mut out, 2, "id");
    out.extend(item.id.to_le_bytes());
    key(&mut out, 2, "Damage");
    out.extend(item.data.to_le_bytes());
    key(&mut out, 1, "Count");
    out.push(item.count);
    let tags = super::enchantments::encode_item(item);
    if !tags.is_empty() {
        key(&mut out, 10, "tag");
        out.extend(&tags[3..]);
    }
    out.extend([0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_map_wire_matches_protocol_84_and_rectangles_are_bounded() {
        assert_eq!(
            decode(&[0x3c, 0, 0, 0, 0, 0, 0, 0, 42]).unwrap(),
            ClientPacket::MapInfo(42)
        );
        assert_eq!(
            decode(&[0x3c, 0, 0, 0, 0, 0, 0, 0, 0]).unwrap(),
            ClientPacket::MapInfo(0)
        );
        for bad in [
            vec![0x3c, 42],
            vec![0x3c, 255, 0, 0, 0, 0, 0, 0, 0],
            vec![0x3c, 0, 0, 0, 0, 0, 0, 0, 42, 0],
        ] {
            assert!(decode(&bad).is_err());
        }
        let p = map_item_data(
            42,
            0,
            Some(MapMarker {
                icon: 0,
                rotation: 4,
                x: -2,
                z: 3,
            }),
            [0, 8],
            [1, 1],
            &[0x123456ff],
        )
        .unwrap();
        assert_eq!(
            &p[..22],
            &[
                0x3b, 0, 0, 0, 0, 0, 0, 0, 42, 0, 0, 0, 6, 0, 0, 0, 0, 1, 0, 4, 254, 3
            ]
        );
        assert_eq!(
            &p[22..],
            &[
                0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 8, 0x12, 0x34, 0x56, 0xff
            ]
        );
        assert!(map_item_data(42, 0, None, [127, 0], [2, 1], &[0; 2]).is_err());
    }
}
