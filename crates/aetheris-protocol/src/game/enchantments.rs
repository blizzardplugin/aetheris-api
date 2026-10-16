//! NBT LE estrito: somente lista ench de compostos com shorts id/lvl; no máximo 25 entradas.
use super::*;
pub(super) fn encode(levels: [u8; 25]) -> Vec<u8> {
    let entries = levels.iter().filter(|level| **level > 0).count();
    if entries == 0 {
        return Vec::new();
    }
    let mut out = vec![10, 0, 0, 9, 4, 0, b'e', b'n', b'c', b'h', 10];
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
    out.push(0);
    out
}
pub(super) fn decode(bytes: &[u8]) -> Result<[u8; 25], ProtocolError> {
    let mut result = [0; 25];
    if bytes.is_empty() {
        return Ok(result);
    }
    let mut at = 0;
    let mut take = |len: usize| {
        let data = bytes.get(at..at + len).ok_or(DecodeError::Truncated)?;
        at += len;
        Ok::<_, DecodeError>(data)
    };
    if take(11)? != [10, 0, 0, 9, 4, 0, b'e', b'n', b'c', b'h', 10] {
        return Err(DecodeError::Invalid.into());
    }
    let count = u32::from_le_bytes(take(4)?.try_into().expect("nbt count"));
    if !(1..=25).contains(&count) {
        return Err(DecodeError::Limit.into());
    }
    for _ in 0..count {
        if take(5)? != [2, 2, 0, b'i', b'd'] {
            return Err(DecodeError::Invalid.into());
        }
        let id = u16::from_le_bytes(take(2)?.try_into().expect("id")) as usize;
        if take(6)? != [2, 3, 0, b'l', b'v', b'l'] {
            return Err(DecodeError::Invalid.into());
        }
        let level = u16::from_le_bytes(take(2)?.try_into().expect("level"));
        if id >= 25 || !(1..=5).contains(&level) || result[id] != 0 || take(1)? != [0] {
            return Err(DecodeError::Invalid.into());
        }
        result[id] = level as u8;
    }
    if take(1)? != [0] || at != bytes.len() {
        return Err(DecodeError::Invalid.into());
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nbt_is_bounded_exact_and_rejects_opaque_tags() {
        let mut levels = [0; 25];
        levels[9] = 3;
        levels[17] = 2;
        let bytes = encode(levels);
        assert_eq!(decode(&bytes).unwrap(), levels);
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
}
