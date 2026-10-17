//! Only sign text may arrive through legacy BlockEntityData; tile state stays server-owned.
use super::*;
pub(super) fn decode(position: [i32; 3], nbt: &[u8]) -> Result<ClientPacket, ProtocolError> {
    if nbt.len() > 1536
        || !aetheris_items::opaque_nbt::valid(nbt)
        || !(1..128).contains(&position[1])
        || position[0].unsigned_abs() > 30_000_000
        || position[2].unsigned_abs() > 30_000_000
    {
        return Err(DecodeError::Invalid.into());
    }
    let mut lines: [Option<String>; 4] = Default::default();
    let mut sign = false;
    for field in aetheris_items::opaque_nbt::fields(nbt) {
        match field.name {
            "id" if field.kind == 8 => {
                sign = field.payload.get(2..) == Some(b"Sign");
            }
            "x" | "y" | "z" if field.kind == 3 => {
                let axis = match field.name {
                    "x" => 0,
                    "y" => 1,
                    _ => 2,
                };
                if field.number() != Some(f64::from(position[axis])) {
                    return Err(DecodeError::Invalid.into());
                }
            }
            "Text1" | "Text2" | "Text3" | "Text4" if field.kind == 8 => {
                let value =
                    std::str::from_utf8(&field.payload[2..]).map_err(|_| ProtocolError::Text)?;
                if value.len() > 256 || value.chars().any(char::is_control) {
                    return Err(DecodeError::Limit.into());
                }
                lines[(field.name.as_bytes()[4] - b'1') as usize] = Some(value.to_owned());
            }
            _ => return Err(DecodeError::Invalid.into()),
        }
    }
    if !sign || lines.iter().any(Option::is_none) {
        return Err(DecodeError::Invalid.into());
    }
    Ok(ClientPacket::SignEdit {
        position,
        lines: lines.map(Option::unwrap),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_sign_codec_rejects_truncation_coordinates_duplicate_tags_and_tile_injection() {
        let packet = block_entity_sign([2, 4, -1], ["Olá", "segunda", "", "Aetheris"]).unwrap();
        assert_eq!(
            super::super::decode(&packet).unwrap(),
            ClientPacket::SignEdit {
                position: [2, 4, -1],
                lines: ["Olá".into(), "segunda".into(), "".into(), "Aetheris".into()]
            }
        );
        for n in 0..packet.len() {
            assert!(super::super::decode(&packet[..n]).is_err());
        }
        let mut bad = packet.clone();
        bad[4] = 3;
        assert!(super::super::decode(&bad).is_err());
        let mut duplicate = packet.clone();
        duplicate.pop();
        duplicate.extend([8, 5, 0]);
        duplicate.extend(b"Text1");
        duplicate.extend([1, 0, b'x', 0]);
        assert!(super::super::decode(&duplicate).is_err());
        let mut extra = packet;
        extra.pop();
        extra.extend([1, 5, 0]);
        extra.extend(b"Items");
        extra.extend([0, 0]);
        assert!(super::super::decode(&extra).is_err());
    }
}
