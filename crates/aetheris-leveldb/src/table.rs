use super::{
    Entry, LevelDbError as Error, MAX_RECORD_BYTES, Result, merge,
    records::{Cursor, masked},
};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};
const MAGIC: u64 = 0xdb4775248b80fb57;
#[derive(Clone, Copy)]
struct Handle {
    offset: u64,
    size: u64,
}
fn handle(bytes: &[u8]) -> Result<Handle> {
    let mut cursor = Cursor::new(bytes);
    let value = Handle {
        offset: cursor.varint()?,
        size: cursor.varint()?,
    };
    if !cursor.empty() {
        return Err(Error::Invalid("BlockHandle trailing"));
    }
    Ok(value)
}
fn handles(bytes: &[u8]) -> Result<(Handle, Handle)> {
    let mut cursor = Cursor::new(bytes);
    let meta = Handle {
        offset: cursor.varint()?,
        size: cursor.varint()?,
    };
    let index = Handle {
        offset: cursor.varint()?,
        size: cursor.varint()?,
    };
    if cursor.take(cursor.remaining())?.iter().any(|b| *b != 0) {
        return Err(Error::Invalid("padding footer"));
    }
    Ok((meta, index))
}
fn footer(file: &mut File, size: u64) -> Result<Handle> {
    if size < 48 {
        return Err(Error::Invalid("SST curto"));
    }
    let mut bytes = [0; 48];
    file.seek(SeekFrom::Start(size - 48))?;
    file.read_exact(&mut bytes)?;
    if u64::from_le_bytes(bytes[40..].try_into().expect("8")) != MAGIC {
        return Err(Error::Invalid("magic SST"));
    }
    let (_, index) = handles(&bytes[..40])?;
    Ok(index)
}
pub(crate) fn validate_file(path: &Path, size: u64) -> Result<()> {
    let meta = std::fs::symlink_metadata(path)?;
    if !meta.is_file() || meta.len() != size {
        return Err(Error::Invalid("SST tamanho/tipo divergente"));
    }
    let mut file = File::open(path)?;
    let index = footer(&mut file, size)?;
    block(&mut file, size, index)?;
    Ok(())
}
fn block(file: &mut File, file_size: u64, h: Handle) -> Result<Vec<u8>> {
    if h.size > MAX_RECORD_BYTES as u64
        || h.offset
            .checked_add(h.size)
            .and_then(|v| v.checked_add(5))
            .is_none_or(|end| end > file_size - 48)
    {
        return Err(Error::Invalid("offset/tamanho de bloco"));
    }
    let mut bytes = vec![0; h.size as usize + 5];
    file.seek(SeekFrom::Start(h.offset))?;
    file.read_exact(&mut bytes)?;
    let crc = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().expect("4"));
    bytes.truncate(bytes.len() - 4);
    if masked(&bytes) != crc {
        return Err(Error::Invalid("CRC SST"));
    }
    let compression = bytes.pop().expect("type");
    let expanded = match compression {
        0 => bytes,
        1 => {
            let len =
                snap::raw::decompress_len(&bytes).map_err(|_| Error::Invalid("Snappy length"))?;
            if len > MAX_RECORD_BYTES {
                return Err(Error::Invalid("Snappy expandido"));
            }
            snap::raw::Decoder::new()
                .decompress_vec(&bytes)
                .map_err(|_| Error::Invalid("Snappy"))?
        }
        2 | 4 => {
            let mut decoder = flate2::Decompress::new(compression == 2);
            let mut output = vec![0; MAX_RECORD_BYTES + 1];
            let status = decoder
                .decompress(&bytes, &mut output, flate2::FlushDecompress::Finish)
                .map_err(|_| Error::Invalid("zlib/deflate"))?;
            if status != flate2::Status::StreamEnd
                || decoder.total_in() != bytes.len() as u64
                || decoder.total_out() > MAX_RECORD_BYTES as u64
            {
                return Err(Error::Invalid("stream comprimido truncado/trailing/limite"));
            }
            output.truncate(decoder.total_out() as usize);
            output
        }
        _ => return Err(Error::Unsupported("compressão SST")),
    };
    Ok(expanded)
}
fn entries(bytes: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
    if bytes.len() < 8 {
        return Err(Error::Invalid("bloco sem restarts"));
    }
    let n = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().expect("4")) as usize;
    let end = bytes
        .len()
        .checked_sub(
            4 + n
                .checked_mul(4)
                .ok_or(Error::Invalid("restarts overflow"))?,
        )
        .ok_or(Error::Invalid("restarts tamanho"))?;
    if n == 0 || n > 65536 {
        return Err(Error::Invalid("restarts count"));
    }
    let mut restarts = Vec::with_capacity(n);
    for offset in bytes[end..bytes.len() - 4].as_chunks::<4>().0 {
        let value = u32::from_le_bytes(*offset) as usize;
        if value > end || restarts.last().is_some_and(|old| *old >= value) {
            return Err(Error::Invalid("restarts ordem"));
        }
        restarts.push(value);
    }
    if restarts[0] != 0 {
        return Err(Error::Invalid("primeiro restart"));
    }
    let mut cursor = Cursor::new(&bytes[..end]);
    let mut offset = 0;
    let mut restart_index = 0;
    let mut key = Vec::new();
    let mut result = Vec::new();
    while !cursor.empty() {
        let start = offset;
        let shared = cursor.varint()? as usize;
        let non_shared = cursor.varint()? as usize;
        let len = cursor.varint()? as usize;
        if shared > key.len()
            || shared.checked_add(non_shared).is_none_or(|v| v > 256)
            || len > 256 * 1024
        {
            return Err(Error::Invalid("entrada SST length/prefix"));
        }
        if restart_index < n && restarts[restart_index] == start {
            if shared != 0 {
                return Err(Error::Invalid("restart compartilhado"));
            }
            restart_index += 1;
        }
        key.truncate(shared);
        key.extend(cursor.take(non_shared)?);
        let value = cursor.take(len)?.to_vec();
        result.push((key.clone(), value));
        if result.len() > 65536 {
            return Err(Error::Invalid("muitas entradas SST"));
        }
        // A posição evita interpretar um restart no meio de uma entrada como válido.
        offset = bytes[..end].len() - cursor.remaining();
    }
    if end != 0 && restart_index != n {
        return Err(Error::Invalid("restart fora de entrada"));
    }
    Ok(result)
}
pub(crate) fn lookup(path: &Path, size: u64, wanted: &[u8]) -> Result<Option<Entry>> {
    validate_file(path, size)?;
    let mut file = File::open(path)?;
    let index = footer(&mut file, size)?;
    let index = entries(&block(&mut file, size, index)?)?;
    if index.len() > 16384 {
        return Err(Error::Invalid("índice longo"));
    }
    let mut previous: Option<Vec<u8>> = None;
    let mut best = None;
    for (last, encoded_handle) in index {
        if last.len() < 8 {
            return Err(Error::Invalid("key interna de índice"));
        }
        let user = &last[..last.len() - 8];
        if previous.as_deref().is_some_and(|p| p > user) {
            return Err(Error::Invalid("índice fora de ordem"));
        }
        let candidate = user >= wanted && previous.as_deref().is_none_or(|p| p <= wanted);
        if candidate {
            let data = block(&mut file, size, handle(&encoded_handle)?)?;
            let mut prior: Option<(Vec<u8>, u64)> = None;
            for (key, value) in entries(&data)? {
                if key.len() < 8 {
                    return Err(Error::Invalid("key interna curta"));
                }
                let length = key.len() - 8;
                let internal = u64::from_le_bytes(key[length..].try_into().expect("8"));
                let user = &key[..length];
                if prior.as_ref().is_some_and(|(k, seq)| {
                    k.as_slice() > user || (k.as_slice() == user && *seq <= internal)
                }) {
                    return Err(Error::Invalid("keys SST fora de ordem"));
                }
                prior = Some((user.to_vec(), internal));
                if internal & 255 > 1 {
                    return Err(Error::Unsupported("tipo de key interna"));
                }
                if user == wanted {
                    merge(
                        &mut best,
                        (
                            internal >> 8,
                            if internal & 255 == 0 {
                                None
                            } else {
                                Some(value)
                            },
                        ),
                    )?;
                }
            }
        }
        previous = Some(user.to_vec());
    }
    Ok(best)
}

/// Visita somente as chaves internas, com os mesmos limites e CRC do lookup.
pub(crate) fn visit_keys(
    path: &Path,
    size: u64,
    mut visit: impl FnMut(&[u8]) -> Result<()>,
) -> Result<()> {
    let mut file = File::open(path)?;
    let index = footer(&mut file, size)?;
    let index = entries(&block(&mut file, size, index)?)?;
    if index.len() > 16384 {
        return Err(Error::Invalid("índice longo"));
    }
    let mut previous: Option<Vec<u8>> = None;
    for (_, h) in index {
        for (key, _) in entries(&block(&mut file, size, handle(&h)?)?)? {
            if key.len() < 8 || key.len() > 264 {
                return Err(Error::Invalid("key interna"));
            }
            let n = key.len() - 8;
            if previous.as_deref().is_some_and(|p| p > &key[..n]) {
                return Err(Error::Invalid("ordem global SST"));
            }
            if key[n] > 1 {
                return Err(Error::Unsupported("tipo de key interna"));
            }
            visit(&key[..n])?;
            previous = Some(key[..n].to_vec());
        }
    }
    Ok(())
}
