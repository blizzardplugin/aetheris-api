use super::{LevelDbError as Error, MAX_RECORD_BYTES, Result};
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.offset
    }
    pub fn empty(&self) -> bool {
        self.offset == self.bytes.len()
    }
    pub fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self
            .offset
            .checked_add(n)
            .ok_or(Error::Invalid("overflow"))?;
        let value = self
            .bytes
            .get(self.offset..end)
            .ok_or(Error::Invalid("truncamento"))?;
        self.offset = end;
        Ok(value)
    }
    pub fn byte(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().expect("4")))
    }
    pub fn u64(&mut self) -> Result<u64> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().expect("8")))
    }
    pub fn varint(&mut self) -> Result<u64> {
        let mut result = 0;
        for i in 0..10 {
            let byte = self.byte()?;
            if i == 9 && byte > 1 {
                return Err(Error::Invalid("varint overflow"));
            }
            result |= (byte as u64 & 127) << (i * 7);
            if byte < 128 {
                return Ok(result);
            }
        }
        Err(Error::Invalid("varint"))
    }
    pub fn bytes(&mut self, max: usize) -> Result<&'a [u8]> {
        let n = usize::try_from(self.varint()?).map_err(|_| Error::Invalid("length"))?;
        if n > max {
            return Err(Error::Invalid("length excede cota"));
        }
        self.take(n)
    }
    pub fn level(&mut self) -> Result<()> {
        if self.varint()? > 6 {
            return Err(Error::Unsupported("nível LSM"));
        }
        Ok(())
    }
}
pub(crate) fn masked(bytes: &[u8]) -> u32 {
    crc32c::crc32c(bytes)
        .rotate_right(15)
        .wrapping_add(0xa282ead8)
}
pub(crate) fn logs(bytes: &[u8]) -> Result<Vec<Vec<u8>>> {
    let mut result = Vec::new();
    let mut fragmented: Option<Vec<u8>> = None;
    let mut offset = 0;
    while offset < bytes.len() {
        let remaining = 32768 - offset % 32768;
        if remaining < 7 {
            let end = (offset + remaining).min(bytes.len());
            if bytes[offset..end].iter().any(|b| *b != 0) {
                return Err(Error::Invalid("padding WAL"));
            }
            offset = end;
            continue;
        }
        let head = bytes
            .get(offset..offset + 7)
            .ok_or(Error::Invalid("header WAL truncado"))?;
        let crc = u32::from_le_bytes(head[..4].try_into().expect("4"));
        let size = u16::from_le_bytes(head[4..6].try_into().expect("2")) as usize;
        let kind = head[6];
        if kind == 0 && size == 0 && crc == 0 {
            let end = (offset + remaining).min(bytes.len());
            if bytes[offset..end].iter().any(|b| *b != 0) {
                return Err(Error::Invalid("padding não zero"));
            }
            offset = end;
            continue;
        }
        if size + 7 > remaining {
            return Err(Error::Invalid("registro cruza bloco WAL"));
        }
        let data = bytes
            .get(offset + 7..offset + 7 + size)
            .ok_or(Error::Invalid("payload WAL truncado"))?;
        let mut check = Vec::with_capacity(size + 1);
        check.push(kind);
        check.extend(data);
        if masked(&check) != crc {
            return Err(Error::Invalid("CRC WAL"));
        }
        match kind {
            1 if fragmented.is_none() => result.push(data.to_vec()),
            2 if fragmented.is_none() => fragmented = Some(data.to_vec()),
            3 | 4 if fragmented.is_some() => {
                let pending = fragmented.as_mut().expect("fragmentado");
                if pending.len() + size > MAX_RECORD_BYTES {
                    return Err(Error::Invalid("registro WAL excede cota"));
                }
                pending.extend(data);
                if kind == 4 {
                    result.push(fragmented.take().expect("fragmentado"));
                }
            }
            _ => return Err(Error::Invalid("ordem/tipo de fragmento WAL")),
        }
        if result.len() > 65536 {
            return Err(Error::Invalid("muitos registros WAL"));
        }
        offset += 7 + size;
    }
    if fragmented.is_some() {
        return Err(Error::Invalid("WAL incompleto"));
    }
    Ok(result)
}
