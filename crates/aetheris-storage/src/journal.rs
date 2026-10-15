//! Redo journal de lote fechado: recuperação integral antes de qualquer leitura do mundo.
use super::*;
use std::collections::BTreeSet;

const JOURNAL: &str = "pending.aetx";
const MAX_BYTES: usize = 192 * 1024 * 1024;
/// Snapshot consistente capturado por um único proprietário de simulação.
/// O lote inteiro é sincronizado antes de substituir qualquer arquivo de destino.
#[derive(Default)]
pub struct DurableBatch {
    /// Chunks alterados na mesma fronteira de simulação.
    pub chunks: Vec<Chunk>,
    /// Inventários alterados, inclusive de jogadores que já saíram.
    pub inventories: Vec<(InventoryKey, InventorySnapshot)>,
    /// Estado inteiro de block entities por chunk; lista vazia é tombstone.
    pub containers: Vec<(ChunkPos, Vec<BlockContainer>)>,
}
impl DurableBatch {
    /// Não há trabalho persistente nesta fronteira.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty() && self.inventories.is_empty() && self.containers.is_empty()
    }
    fn encode(&self) -> Result<Vec<u8>, StorageError> {
        if self.chunks.len() > 2048 || self.inventories.len() > 8192 || self.containers.len() > 2048
        {
            return Err(StorageError::Journal);
        }
        let mut bytes = b"AETX0001".to_vec();
        let mut seen = BTreeSet::new();
        bytes.extend((self.chunks.len() as u32).to_be_bytes());
        for chunk in &self.chunks {
            let pos = chunk.position();
            if !seen.insert(pos) {
                return Err(StorageError::Journal);
            }
            bytes.extend(pos.x.to_be_bytes());
            bytes.extend(pos.z.to_be_bytes());
            bytes.extend(chunk.columns());
        }
        bytes.extend((self.inventories.len() as u32).to_be_bytes());
        let mut keys = BTreeSet::new();
        for (key, state) in &self.inventories {
            if key[0] > 1 || !state.valid() || !keys.insert(*key) {
                return Err(StorageError::Journal);
            }
            bytes.extend(key);
            for item in state.slots.iter().chain(&state.armor) {
                bytes.extend(item.id.to_be_bytes());
                bytes.push(item.count);
                bytes.extend(item.data.to_be_bytes());
            }
            bytes.extend(state.hotbar.map(|i| i.unwrap_or(255)));
            bytes.push(state.selected);
            bytes.push(u8::from(state.vitals.is_some()));
            if let Some(vitals) = state.vitals {
                bytes.extend(vitals.bytes());
            }
        }
        seen.clear();
        bytes.extend((self.containers.len() as u32).to_be_bytes());
        for (pos, state) in &self.containers {
            if !seen.insert(*pos) {
                return Err(StorageError::Journal);
            }
            let data = containers::encode(*pos, state)?;
            bytes.extend(pos.x.to_be_bytes());
            bytes.extend(pos.z.to_be_bytes());
            bytes.extend((data.len() as u32).to_be_bytes());
            bytes.extend(data);
        }
        if bytes.len() + 4 > MAX_BYTES {
            return Err(StorageError::Journal);
        }
        bytes.extend(crc32fast::hash(&bytes).to_be_bytes());
        Ok(bytes)
    }
    fn decode(bytes: &[u8]) -> Result<Self, StorageError> {
        if bytes.len() < 24
            || bytes.len() > MAX_BYTES
            || &bytes[..8] != b"AETX0001"
            || crc32fast::hash(&bytes[..bytes.len() - 4])
                != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("CRC"))
        {
            return Err(StorageError::Journal);
        }
        let mut reader = Reader {
            bytes: &bytes[8..bytes.len() - 4],
            at: 0,
        };
        let mut result = Self::default();
        for _ in 0..reader.count(2048)? {
            let pos = reader.position()?;
            result.chunks.push(
                Chunk::from_columns(pos, reader.take(COLUMNS_BYTES)?.to_vec())
                    .map_err(|_| StorageError::Journal)?,
            );
        }
        for _ in 0..reader.count(8192)? {
            let key = reader.take(17)?.try_into().expect("chave");
            let items: Vec<_> = reader
                .take(200)?
                .as_chunks::<5>()
                .0
                .iter()
                .map(|i| StoredItem {
                    id: u16::from_be_bytes([i[0], i[1]]),
                    count: i[2],
                    data: u16::from_be_bytes([i[3], i[4]]),
                })
                .collect();
            let links = reader.take(9)?;
            let hotbar = std::array::from_fn(|i| {
                if links[i] == 255 {
                    None
                } else {
                    Some(links[i])
                }
            });
            let selected = reader.take(1)?[0];
            let vitals = match reader.take(1)?[0] {
                0 => None,
                1 => Some(Vitals::read(reader.take(6)?)),
                _ => return Err(StorageError::Journal),
            };
            result.inventories.push((
                key,
                InventorySnapshot {
                    slots: items[..36].try_into().expect("slots"),
                    armor: items[36..].try_into().expect("armadura"),
                    hotbar,
                    selected,
                    vitals,
                },
            ));
        }
        for _ in 0..reader.count(2048)? {
            let pos = reader.position()?;
            let len = reader.count(6000)? as usize;
            result
                .containers
                .push((pos, containers::decode(pos, reader.take(len)?)?));
        }
        if reader.at != reader.bytes.len() || result.encode()? != bytes {
            return Err(StorageError::Journal);
        }
        Ok(result)
    }
}
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], StorageError> {
        let result = self
            .bytes
            .get(self.at..self.at + n)
            .ok_or(StorageError::Journal)?;
        self.at += n;
        Ok(result)
    }
    fn count(&mut self, max: u32) -> Result<u32, StorageError> {
        let n = u32::from_be_bytes(self.take(4)?.try_into().expect("contagem"));
        if n > max {
            Err(StorageError::Journal)
        } else {
            Ok(n)
        }
    }
    fn position(&mut self) -> Result<ChunkPos, StorageError> {
        let b = self.take(8)?;
        Ok(ChunkPos {
            x: i32::from_be_bytes(b[..4].try_into().expect("x")),
            z: i32::from_be_bytes(b[4..].try_into().expect("z")),
        })
    }
}
impl ChunkStore {
    fn apply_batch(&self, batch: &DurableBatch) -> Result<(), StorageError> {
        for chunk in &batch.chunks {
            self.save(chunk)?;
        }
        for (pos, state) in &batch.containers {
            self.save_containers(*pos, state)?;
        }
        for (key, state) in &batch.inventories {
            self.save_inventory(*key, state)?;
        }
        std::fs::remove_file(self.root.join(JOURNAL))?;
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        Ok(())
    }
    /// Um erro impede novos commits: o journal é preservado para replay no próximo startup.
    pub fn commit(&self, batch: &DurableBatch) -> Result<(), StorageError> {
        if self.root.join(JOURNAL).try_exists()? {
            return Err(StorageError::Journal);
        }
        let bytes = batch.encode()?;
        atomic_write(&self.root, &self.root.join(JOURNAL), &bytes)?;
        self.apply_batch(batch)
    }
    pub(super) fn recover(&self) -> Result<(), StorageError> {
        let file = match File::open(self.root.join(JOURNAL)) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take((MAX_BYTES + 1) as u64).read_to_end(&mut bytes)?;
        let batch = DurableBatch::decode(&bytes)?;
        self.apply_batch(&batch)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn fixture() -> DurableBatch {
        let mut chunk = Chunk::flat(ChunkPos { x: 0, z: 0 });
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 54, data: 2 })
            .unwrap();
        let mut container = BlockContainer::empty([2, 4, 2], ContainerKind::Chest);
        container.items[0] = StoredItem {
            id: 264,
            count: 3,
            data: 0,
        };
        DurableBatch {
            chunks: vec![chunk],
            inventories: vec![(
                [0; 17],
                InventorySnapshot {
                    slots: [StoredItem::default(); 36],
                    armor: [StoredItem::default(); 4],
                    hotbar: [None; 9],
                    selected: 0,
                    vitals: None,
                },
            )],
            containers: vec![(ChunkPos { x: 0, z: 0 }, vec![container])],
        }
    }
    #[test]
    fn redo_after_partial_apply_is_integral_and_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let batch = fixture();
        {
            let store = ChunkStore::open(dir.path(), 1).unwrap();
            atomic_write(
                dir.path(),
                &dir.path().join(JOURNAL),
                &batch.encode().unwrap(),
            )
            .unwrap();
            store.save(&batch.chunks[0]).unwrap();
        }
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        assert_eq!(
            store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
            batch.containers[0].1
        );
        assert_eq!(
            store.load_inventory([0; 17]).unwrap(),
            Some(batch.inventories[0].1.clone())
        );
        assert!(!dir.path().join(JOURNAL).exists());
        store.commit(&batch).unwrap();
    }
    #[test]
    fn corrupt_or_incomplete_journal_blocks_startup_without_overwriting_files() {
        let dir = tempfile::tempdir().unwrap();
        drop(ChunkStore::open(dir.path(), 1).unwrap());
        let mut bytes = fixture().encode().unwrap();
        bytes[40] ^= 1;
        std::fs::write(dir.path().join(JOURNAL), &bytes).unwrap();
        assert!(ChunkStore::open(dir.path(), 1).is_err());
        assert_eq!(std::fs::read(dir.path().join(JOURNAL)).unwrap(), bytes);
        assert!(!dir.path().join("chunk_0_0.aech").exists());
    }
    #[test]
    fn actual_write_failure_leaves_a_replayable_journal_and_blocks_new_commits() {
        let dir = tempfile::tempdir().unwrap();
        let batch = fixture();
        {
            let store = ChunkStore::open(dir.path(), 1).unwrap();
            // Destino deliberadamente incompatível: chunks/tiles já foram aplicados quando inventário falha.
            std::fs::write(dir.path().join("players"), b"falha de destino").unwrap();
            assert!(store.commit(&batch).is_err());
            assert!(dir.path().join(JOURNAL).is_file());
            assert!(store.commit(&batch).is_err());
            assert_eq!(
                store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
                batch.containers[0].1
            );
        }
        std::fs::remove_file(dir.path().join("players")).unwrap();
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        assert_eq!(
            store.load_inventory([0; 17]).unwrap(),
            Some(batch.inventories[0].1.clone())
        );
        assert!(!dir.path().join(JOURNAL).exists());
    }
    #[test]
    fn malformed_containers_and_duplicate_batch_keys_fail_before_any_write() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        let mut batch = fixture();
        batch.containers[0].1[0].items[0].count = 65;
        assert!(store.commit(&batch).is_err());
        assert!(!dir.path().join(JOURNAL).exists());
        let mut batch = fixture();
        batch.inventories.push(batch.inventories[0].clone());
        assert!(store.commit(&batch).is_err());
    }
}
