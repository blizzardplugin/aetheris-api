//! NBT LE tipado e limitado: ench, display.Name e RepairCost consultivo do cliente.
use super::*;
pub(super) fn encode(levels: [u8; 25], name: [u8; 32]) -> Vec<u8> {
    let entries = levels.iter().filter(|level| **level > 0).count();
    let size = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    if entries == 0 && size == 0 {
        return Vec::new();
    }
    let mut out = vec![10, 0, 0];
    if entries > 0 {
        out.extend([9, 4, 0, b'e', b'n', b'c', b'h', 10]);
        out.extend((entries as u32).to_le_bytes());
        for (id, level) in levels.into_iter().enumerate() {
            if level == 0 {
                continue;
            }
            out.extend([2, 2, 0, b'i', b'd']);
            out.extend((id as u16).to_le_bytes());
            out.extend([2, 3, 0, b'l', b'v', b'l']);
            out.extend(u16::from(level).to_le_bytes());
            out.push(0);
        }
    }
    if size > 0 {
        out.extend([10, 7, 0]);
        out.extend(b"display");
        out.extend([8, 4, 0]);
        out.extend(b"Name");
        out.extend((size as u16).to_le_bytes());
        out.extend(&name[..size]);
        out.push(0);
    }
    out.push(0);
    out
}
struct Nbt<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Nbt<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], ProtocolError> {
        let bytes = self
            .bytes
            .get(self.at..self.at + len)
            .ok_or(DecodeError::Truncated)?;
        self.at += len;
        Ok(bytes)
    }
    fn byte(&mut self) -> Result<u8, ProtocolError> {
        Ok(self.take(1)?[0])
    }
    fn short(&mut self) -> Result<u16, ProtocolError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().expect("short")))
    }
    fn string(&mut self, max: usize) -> Result<&'a [u8], ProtocolError> {
        let n = self.short()? as usize;
        if n > max {
            return Err(DecodeError::Limit.into());
        }
        self.take(n)
    }
}
pub(super) fn decode(bytes: &[u8]) -> Result<([u8; 25], [u8; 32]), ProtocolError> {
    let mut levels = [0; 25];
    let mut name = [0; 32];
    if bytes.is_empty() {
        return Ok((levels, name));
    }
    let mut r = Nbt { bytes, at: 0 };
    if r.take(3)? != [10, 0, 0] {
        return Err(DecodeError::Invalid.into());
    }
    let mut seen = [false; 3];
    loop {
        let kind = r.byte()?;
        if kind == 0 {
            break;
        }
        let key = r.string(10)?;
        let index = match (kind, key) {
            (9, b"ench") => 0,
            (10, b"display") => 1,
            (3, b"RepairCost") => 2,
            _ => return Err(DecodeError::Invalid.into()),
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(DecodeError::Invalid.into());
        }
        match index {
            0 => {
                if r.byte()? != 10 {
                    return Err(DecodeError::Invalid.into());
                }
                let count = u32::from_le_bytes(r.take(4)?.try_into().expect("count"));
                if count > 25 {
                    return Err(DecodeError::Limit.into());
                }
                for _ in 0..count {
                    let mut id = None;
                    let mut level = None;
                    for _ in 0..2 {
                        if r.byte()? != 2 {
                            return Err(DecodeError::Invalid.into());
                        }
                        let key = r.string(3)?;
                        let value = r.short()?;
                        match key {
                            b"id" if id.is_none() => id = Some(value),
                            b"lvl" if level.is_none() => level = Some(value),
                            _ => return Err(DecodeError::Invalid.into()),
                        }
                    }
                    let id = id.ok_or(DecodeError::Invalid)? as usize;
                    let level = level.ok_or(DecodeError::Invalid)?;
                    if id >= 25 || !(1..=5).contains(&level) || levels[id] != 0 || r.byte()? != 0 {
                        return Err(DecodeError::Invalid.into());
                    }
                    levels[id] = level as u8;
                }
            }
            1 => {
                if r.byte()? != 8 || r.string(4)? != b"Name" {
                    return Err(DecodeError::Invalid.into());
                }
                let value = r.string(32)?;
                let text = std::str::from_utf8(value).map_err(|_| DecodeError::Invalid)?;
                if text.chars().any(char::is_control) || r.byte()? != 0 {
                    return Err(DecodeError::Invalid.into());
                }
                name[..value.len()].copy_from_slice(value);
            }
            _ => {
                // Nunca usamos este custo para cobrar XP ou autorizar uma operação.
                let cost = i32::from_le_bytes(r.take(4)?.try_into().expect("cost"));
                if !(0..=1024).contains(&cost) {
                    return Err(DecodeError::Invalid.into());
                }
            }
        }
    }
    if r.at != bytes.len() {
        return Err(DecodeError::Invalid.into());
    }
    Ok((levels, name))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nbt_is_bounded_exact_and_rejects_opaque_tags() {
        let mut levels = [0; 25];
        levels[9] = 3;
        levels[17] = 2;
        let bytes = encode(levels, [0; 32]);
        assert_eq!(decode(&bytes).unwrap(), (levels, [0; 32]));
        for n in 1..bytes.len() {
            assert!(decode(&bytes[..n]).is_err());
        }
        let mut bad = bytes.clone();
        bad[4] = 3;
        assert!(decode(&bad).is_err());
        let mut bad = bytes;
        bad.push(0);
        assert!(decode(&bad).is_err());
    }
    #[test]
    fn names_are_utf8_bounded_and_preserve_enchantments_but_client_cost_is_not_authority() {
        let mut name = [0; 32];
        let value = "Espada brasileira".as_bytes();
        name[..value.len()].copy_from_slice(value);
        let mut levels = [0; 25];
        levels[9] = 2;
        let mut bytes = encode(levels, name);
        assert_eq!(decode(&bytes).unwrap(), (levels, name));
        bytes.pop();
        bytes.extend([3, 10, 0]);
        bytes.extend(b"RepairCost");
        bytes.extend(0i32.to_le_bytes());
        bytes.push(0);
        assert_eq!(decode(&bytes).unwrap(), (levels, name));
        let mut duplicate = bytes.clone();
        duplicate.pop();
        duplicate.extend([3, 10, 0]);
        duplicate.extend(b"RepairCost");
        duplicate.extend(0i32.to_le_bytes());
        duplicate.push(0);
        assert!(decode(&duplicate).is_err());
        let mut invalid = name;
        invalid[0] = 0xff;
        assert!(decode(&encode(levels, invalid)).is_err());
        invalid = name;
        invalid[0] = b'\n';
        assert!(decode(&encode(levels, invalid)).is_err());
    }
}
