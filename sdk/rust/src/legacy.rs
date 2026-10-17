//! Imported PocketMine plugin files, isolated by manifest name and journaled by the host.
use crate::{HostError, accepted};
/// Access requires `permissions.legacy_data = true`; paths are relative to this plugin's name.
pub struct LegacyData;
impl LegacyData {
    fn path(path: &str) -> Result<(), HostError> {
        if path.is_empty()
            || path.len() > 255
            || path
                .bytes()
                .any(|b| b.is_ascii_control() || b == b'\\' || b == b':')
            || path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
        {
            return Err(HostError);
        }
        Ok(())
    }
    /// Returns file size, including zero for an existing empty file; missing files return an error.
    pub fn size(path: &str) -> Result<usize, HostError> {
        Self::path(path)?;
        accepted(unsafe { crate::legacy_data_size(path.as_ptr() as i32, path.len() as i32) })
            .map(|n| n as usize)
    }
    /// Copies up to 4096 exact bytes; offset at EOF returns zero.
    pub fn read(path: &str, offset: usize, buffer: &mut [u8]) -> Result<usize, HostError> {
        Self::path(path)?;
        if offset > 1024 * 1024 || buffer.len() > 4096 {
            return Err(HostError);
        }
        accepted(unsafe {
            crate::legacy_data_read(
                path.as_ptr() as i32,
                path.len() as i32,
                offset as i32,
                buffer.as_mut_ptr() as i32,
                buffer.len() as i32,
            )
        })
        .map(|n| n as usize)
    }
    /// Stages one whole replacement file (up to 1 MiB); applied only if the callback succeeds.
    /// Durability follows the world's ordinary journal; callback traps discard staged writes.
    pub fn write(path: &str, bytes: &[u8]) -> Result<(), HostError> {
        Self::path(path)?;
        if bytes.len() > 1024 * 1024 {
            return Err(HostError);
        }
        accepted(unsafe {
            crate::legacy_data_write(
                path.as_ptr() as i32,
                path.len() as i32,
                bytes.as_ptr() as i32,
                bytes.len() as i32,
            )
        })
        .map(|_| ())
    }
}

/// Read-only, indexed unknown historical fields; requires `permissions.historical_nbt`.
/// Keys: entity/EID, tile/x/y/z, player/domain-and-UUID-hex, map/ID, book/ID, world/level, item/hash-hex.
pub struct HistoricalNbt;
impl HistoricalNbt {
    /// Size of the canonical additional compound; missing records return an error.
    pub fn size(key: &str) -> Result<usize, HostError> {
        if key.is_empty() || key.len() > 256 {
            return Err(HostError);
        }
        accepted(unsafe { crate::historical_nbt_size(key.as_ptr() as i32, key.len() as i32) })
            .map(|n| n as usize)
    }
    /// Read at most 4096 bytes, preserving binary strings, arrays and numerical types.
    pub fn read(key: &str, offset: usize, buffer: &mut [u8]) -> Result<usize, HostError> {
        if key.is_empty() || key.len() > 256 || offset > 65535 || buffer.len() > 4096 {
            return Err(HostError);
        }
        accepted(unsafe {
            crate::historical_nbt_read(
                key.as_ptr() as i32,
                key.len() as i32,
                offset as i32,
                buffer.as_mut_ptr() as i32,
                buffer.len() as i32,
            )
        })
        .map(|n| n as usize)
    }
    /// Read additional item NBT using the key carried by its property record, without allocation.
    pub fn item(hash: [u8; 16], offset: usize, buffer: &mut [u8]) -> Result<usize, HostError> {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut key = *b"item/00000000000000000000000000000000";
        for (i, b) in hash.into_iter().enumerate() {
            key[5 + 2 * i] = HEX[(b >> 4) as usize];
            key[6 + 2 * i] = HEX[(b & 15) as usize];
        }
        Self::read(
            core::str::from_utf8(&key).map_err(|_| HostError)?,
            offset,
            buffer,
        )
    }
}
