//! Leitura limitada de snapshot LevelDB parado, seguindo CURRENT e MANIFEST.
//! Nenhum LOCK, recovery, compactação ou escrita é realizado na origem.
mod records;
mod table;
use aetheris_world::{COLUMNS_BYTES, Chunk, ChunkPos};
use records::{Cursor, logs};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// Limite de um arquivo de log/manifesto e de um bloco expandido.
pub const MAX_RECORD_BYTES: usize = 1024 * 1024;
const MAX_LOG_BYTES: usize = 16 * 1024 * 1024;
const MAX_FILES: usize = 128;
/// Erro de formato, limite, recurso incompatível ou E/S.
#[derive(Debug, thiserror::Error)]
pub enum LevelDbError {
    /// Erro de arquivo; não é interpretado como ausência de chunk.
    #[error("E/S LevelDB: {0}")]
    Io(#[from] std::io::Error),
    /// Estrutura inconsistente, checksum inválido ou limite excedido.
    #[error("snapshot LevelDB inválido: {0}")]
    Invalid(&'static str),
    /// Recurso não representável pelo modelo atual, rejeitado sem perda silenciosa.
    #[error("LevelDB histórico não suportado: {0}")]
    Unsupported(&'static str),
}
type Result<T> = std::result::Result<T, LevelDbError>;
type Entry = (u64, Option<Vec<u8>>);
/// Visão somente leitura dos arquivos vivos de um snapshot consistente.
pub struct Database {
    root: PathBuf,
    tables: Vec<(u64, u64)>,
    wal: BTreeMap<Vec<u8>, Entry>,
}
fn bounded(path: &Path, max: usize) -> Result<Vec<u8>> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.len() > max as u64 {
        return Err(LevelDbError::Invalid("tipo/tamanho de arquivo"));
    }
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path)?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(LevelDbError::Invalid("arquivo cresceu"));
    }
    Ok(bytes)
}
fn merge(current: &mut Option<Entry>, candidate: Entry) -> Result<()> {
    match current {
        Some((sequence, value)) if *sequence == candidate.0 && *value != candidate.1 => {
            return Err(LevelDbError::Invalid("sequência conflitante"));
        }
        Some((sequence, _)) if *sequence >= candidate.0 => {}
        _ => *current = Some(candidate),
    }
    Ok(())
}
impl Database {
    /// Resolve apenas arquivos vivos. A origem deve ser uma cópia com o escritor parado.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = fs::canonicalize(root)?;
        let current = bounded(&root.join("CURRENT"), 128)?;
        let name =
            std::str::from_utf8(&current).map_err(|_| LevelDbError::Invalid("CURRENT UTF-8"))?;
        let name = name
            .strip_suffix('\n')
            .ok_or(LevelDbError::Invalid("CURRENT sem newline"))?;
        let suffix = name
            .strip_prefix("MANIFEST-")
            .ok_or(LevelDbError::Invalid("nome de manifesto"))?;
        if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            return Err(LevelDbError::Invalid("nome de manifesto"));
        }
        let mut tables = BTreeMap::new();
        let mut log_number = 0;
        let mut previous_log = 0;
        let mut comparator = false;
        for edit in logs(&bounded(&root.join(name), MAX_LOG_BYTES)?)? {
            let mut c = Cursor::new(&edit);
            while !c.empty() {
                match c.varint()? {
                    1 => {
                        if c.bytes(256)? != b"leveldb.BytewiseComparator" {
                            return Err(LevelDbError::Unsupported("comparador"));
                        }
                        comparator = true;
                    }
                    2 => log_number = c.varint()?,
                    3 | 4 => {
                        c.varint()?;
                    }
                    5 => {
                        c.level()?;
                        c.bytes(256)?;
                    }
                    6 => {
                        c.level()?;
                        tables.remove(&c.varint()?);
                    }
                    7 => {
                        c.level()?;
                        let number = c.varint()?;
                        let size = c.varint()?;
                        if number == 0 || !(48..=64 * 1024 * 1024).contains(&size) {
                            return Err(LevelDbError::Invalid("tamanho/número SST"));
                        }
                        c.bytes(256)?;
                        c.bytes(256)?;
                        tables.insert(number, size);
                        if tables.len() > MAX_FILES {
                            return Err(LevelDbError::Invalid("muitos SST"));
                        }
                    }
                    9 => previous_log = c.varint()?,
                    _ => return Err(LevelDbError::Unsupported("tag de VersionEdit")),
                }
            }
        }
        if !comparator {
            return Err(LevelDbError::Invalid("comparador ausente"));
        }
        let mut wal: BTreeMap<Vec<u8>, Entry> = BTreeMap::new();
        let mut count = 0;
        let mut wal_bytes = 0;
        for entry in fs::read_dir(&root)? {
            count += 1;
            if count > 4096 {
                return Err(LevelDbError::Invalid("muitos arquivos"));
            }
            let entry = entry?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let Some(number) = name
                .strip_suffix(".log")
                .and_then(|n| n.parse::<u64>().ok())
            else {
                continue;
            };
            if number < log_number && number != previous_log {
                continue;
            }
            let bytes = bounded(&entry.path(), MAX_LOG_BYTES)?;
            wal_bytes += bytes.len();
            if wal_bytes > MAX_LOG_BYTES {
                return Err(LevelDbError::Invalid("logs acumulados"));
            }
            for record in logs(&bytes)? {
                let mut c = Cursor::new(&record);
                let sequence = c.u64()?;
                let entries = c.u32()?;
                if entries > 65536
                    || sequence
                        .checked_add(entries as u64)
                        .is_none_or(|v| v >= 1 << 56)
                {
                    return Err(LevelDbError::Invalid("WriteBatch sequence/count"));
                }
                for i in 0..entries {
                    let kind = c.byte()?;
                    let key = c.bytes(256)?.to_vec();
                    let value = match kind {
                        0 => None,
                        1 => Some(c.bytes(256 * 1024)?.to_vec()),
                        _ => return Err(LevelDbError::Invalid("tipo WriteBatch")),
                    };
                    let mut old = wal.remove(&key);
                    merge(&mut old, (sequence + i as u64, value))?;
                    wal.insert(key, old.expect("merge insere candidato"));
                    if wal.len() > 65536 {
                        return Err(LevelDbError::Invalid("muitas keys WAL"));
                    }
                }
                if !c.empty() {
                    return Err(LevelDbError::Invalid("WriteBatch trailing"));
                }
            }
        }
        if tables.values().copied().sum::<u64>() > 512 * 1024 * 1024 {
            return Err(LevelDbError::Invalid("SST acumulados excedem 512 MiB"));
        }
        let db = Self {
            root,
            tables: tables.into_iter().collect(),
            wal,
        };
        for (number, size) in &db.tables {
            table::validate_file(&db.table_path(*number)?, *size)?;
        }
        Ok(db)
    }
    fn table_path(&self, number: u64) -> Result<PathBuf> {
        let ldb = self.root.join(format!("{number:06}.ldb"));
        let sst = self.root.join(format!("{number:06}.sst"));
        match (ldb.exists(), sst.exists()) {
            (true, false) => Ok(ldb),
            (false, true) => Ok(sst),
            _ => Err(LevelDbError::Invalid("SST ausente/ambíguo")),
        }
    }
    /// Retorna o valor mais recente; tombstones prevalecem sobre SST e WAL antigos.
    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        if key.len() > 256 {
            return Err(LevelDbError::Invalid("key longa"));
        }
        let mut best = self.wal.get(key).cloned();
        for (number, size) in &self.tables {
            if let Some(candidate) = table::lookup(&self.table_path(*number)?, *size, key)? {
                merge(&mut best, candidate)?;
            }
        }
        Ok(best.and_then(|(_, value)| value))
    }
    /// Layout PMMP 2.x: x/z LE + tags ASCII v/f/0/1/2/3/4, terrain 83.200 bytes.
    pub fn read_chunk(&self, pos: ChunkPos) -> Result<Option<Chunk>> {
        self.read_chunk_data(pos, false)
    }
    /// Terreno e registros NBT concatenados, sem ativação nem descarte de estado.
    /// A ordem dos registros retornados é entities, tiles, ticks e extra-data.
    pub fn read_chunk_with_history(&self, pos: ChunkPos) -> Result<Option<(Chunk, [Vec<u8>; 4])>> {
        self.read_dimension_chunk_with_history(pos, 0)
    }
    /// Live keys after SST/WAL/tombstone reconciliation, with the same reader quotas.
    pub fn live_keys(&self) -> Result<Vec<Vec<u8>>> {
        let mut keys = std::collections::BTreeSet::new();
        let mut add = |key: &[u8]| -> Result<()> {
            if key.len() > 256 || keys.len() >= 262144 {
                return Err(LevelDbError::Invalid("key limit"));
            }
            keys.insert(key.to_vec());
            Ok(())
        };
        for key in self.wal.keys() {
            add(key)?;
        }
        for (number, size) in &self.tables {
            table::visit_keys(&self.table_path(*number)?, *size, &mut add)?;
        }
        let mut out = Vec::new();
        for key in keys {
            if self.get(&key)?.is_some() {
                out.push(key);
            }
        }
        Ok(out)
    }
    /// Recognized global maps and player records; never invents an authenticated identity.
    pub fn global_keys(&self) -> Result<Vec<Vec<u8>>> {
        Ok(self
            .live_keys()?
            .into_iter()
            .filter(|k| k.starts_with(b"map_") || player_key(k))
            .collect())
    }
    /// Offline migration coordinates, including dimension-prefixed terrain-v2 keys.
    /// Subchunk/palette terrain remains a separate format and is rejected.
    pub fn migration_chunks(&self) -> Result<Vec<(i32, ChunkPos)>> {
        let mut positions = std::collections::BTreeMap::new();
        for key in self.live_keys()? {
            if key.starts_with(b"map_") || player_key(&key) {
                continue;
            }
            let offset = match key.len() {
                9 => 8,
                13 => 12,
                _ => {
                    return Err(LevelDbError::Unsupported(
                        "unrecognized global/chunk record",
                    ));
                }
            };
            if !b"vf01234".contains(&key[offset]) {
                return Err(LevelDbError::Unsupported(
                    "chunk tag outside terrain-v2 contract",
                ));
            }
            let dimension = if offset == 12 {
                i32::from_le_bytes(key[8..12].try_into().expect("4"))
            } else {
                0
            };
            let x = i32::from_le_bytes(key[..4].try_into().expect("4"));
            let z = i32::from_le_bytes(key[4..8].try_into().expect("4"));
            if let Some(old) = positions.insert((dimension, x, z), offset)
                && old != offset
            {
                return Err(LevelDbError::Invalid(
                    "ambiguous duplicate dimension-zero chunk",
                ));
            }
            let mut version = key;
            version[offset] = b'v';
            if self.get(&version)?.is_none() {
                return Err(LevelDbError::Invalid("orphan record without version"));
            }
            if positions.len() > 65536 {
                return Err(LevelDbError::Invalid("chunk limit"));
            }
        }
        Ok(positions
            .into_keys()
            .map(|(d, x, z)| (d, ChunkPos { x, z }))
            .collect())
    }
    fn dimension_key(&self, pos: ChunkPos, dimension: i32, tag: u8) -> Result<Vec<u8>> {
        let mut key = Vec::from(pos.x.to_le_bytes());
        key.extend(pos.z.to_le_bytes());
        let mut legacy = key.clone();
        legacy.push(b'v');
        if dimension != 0 || self.get(&legacy)?.is_none() {
            key.extend(dimension.to_le_bytes());
        }
        key.push(tag);
        Ok(key)
    }
    /// Offline terrain-v2 dimension reader; returns entities, tiles, ticks and extra-data.
    pub fn read_dimension_chunk_with_history(
        &self,
        pos: ChunkPos,
        dimension: i32,
    ) -> Result<Option<(Chunk, [Vec<u8>; 4])>> {
        let Some(chunk) = self.read_dimension_data(pos, dimension, true)? else {
            return Ok(None);
        };
        let mut records = std::array::from_fn(|_| Vec::new());
        for (n, tag) in b"2134".iter().enumerate() {
            records[n] = self
                .get(&self.dimension_key(pos, dimension, *tag)?)?
                .unwrap_or_default();
        }
        Ok(Some((chunk, records)))
    }
    /// Enumera chunks vivos; tombstones e arquivos obsoletos não ressuscitam terreno.
    pub fn chunk_positions(&self) -> Result<Vec<ChunkPos>> {
        let mut keys = std::collections::BTreeSet::new();
        let mut add = |key: &[u8]| -> Result<()> {
            if key.len() > 256 || keys.len() >= 262144 {
                return Err(LevelDbError::Invalid("cota de keys"));
            }
            keys.insert(key.to_vec());
            Ok(())
        };
        for key in self.wal.keys() {
            add(key)?;
        }
        for (number, size) in &self.tables {
            table::visit_keys(&self.table_path(*number)?, *size, &mut add)?;
        }
        let mut positions = std::collections::BTreeSet::new();
        for key in keys {
            if key.len() == 9 && b"vf01234".contains(&key[8]) {
                if self.get(&key)?.is_none() {
                    continue;
                }
                let mut version_key = key.clone();
                version_key[8] = b'v';
                if self.get(&version_key)?.is_none() {
                    return Err(LevelDbError::Invalid("registro órfão sem versão"));
                }
                positions.insert(ChunkPos {
                    x: i32::from_le_bytes(key[..4].try_into().expect("4")),
                    z: i32::from_le_bytes(key[4..8].try_into().expect("4")),
                });
            } else if key.len() == 13 && b"vf01234".contains(&key[12]) {
                if self.get(&key)?.is_some() {
                    return Err(LevelDbError::Unsupported("dimensões LevelDB modernas"));
                }
            } else if key.starts_with(b"map_") && self.get(&key)?.is_some() {
                continue;
            } else if self.get(&key)?.is_some() {
                return Err(LevelDbError::Unsupported(
                    "registro global ou chave de chunk sem conversão; inclui dados de jogador local",
                ));
            }
            if positions.len() > 65536 {
                return Err(LevelDbError::Invalid("cota de chunks"));
            }
        }
        Ok(positions.into_iter().collect())
    }
    fn read_chunk_data(&self, pos: ChunkPos, history: bool) -> Result<Option<Chunk>> {
        self.read_dimension_data(pos, 0, history)
    }
    fn read_dimension_data(
        &self,
        pos: ChunkPos,
        dimension: i32,
        history: bool,
    ) -> Result<Option<Chunk>> {
        let mut key = self.dimension_key(pos, dimension, b'v')?;
        let tag_offset = key.len() - 1;
        let Some(version) = self.get(&key)? else {
            return Ok(None);
        };
        if version != [2] {
            return Err(LevelDbError::Unsupported("versão terrain diferente de 2"));
        }
        for tag in *b"1234" {
            key[tag_offset] = tag;
            if self
                .get(&key)?
                .is_some_and(|v| !v.is_empty() && !(tag == b'4' && v == [0; 4]))
                && !history
            {
                return Err(LevelDbError::Unsupported("entities/tiles/ticks/extra-data"));
            }
        }
        key[tag_offset] = b'f';
        let flags = self.get(&key)?.unwrap_or_else(|| vec![3]);
        if flags.len() != 1 || flags[0] & !7 != 0 || flags[0] & 3 != 3 {
            return Err(LevelDbError::Unsupported("flags/terreno não populado"));
        }
        key[tag_offset] = b'0';
        let mut terrain = self
            .get(&key)?
            .ok_or(LevelDbError::Invalid("terrain ausente"))?;
        if terrain.len() != COLUMNS_BYTES - 4 {
            return Err(LevelDbError::Invalid("tamanho terrain"));
        }
        terrain.extend([0; 4]);
        Ok(Some(
            Chunk::from_columns(pos, terrain).map_err(|_| LevelDbError::Invalid("columns"))?,
        ))
    }
}
#[cfg(test)]
mod tests;

fn player_key(key: &[u8]) -> bool {
    key == b"~local_player" || key.starts_with(b"player_")
}
