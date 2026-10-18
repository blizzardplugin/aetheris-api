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
    /// Estado dinâmico capturado na mesma fronteira dos inventários e blocos.
    pub simulation: Option<SimulationSnapshot>,
}
impl DurableBatch {
    /// Não há trabalho persistente nesta fronteira.
    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
            && self.inventories.is_empty()
            && self.containers.is_empty()
            && self.simulation.is_none()
    }
    pub(crate) fn encode(&self) -> Result<Vec<u8>, StorageError> {
        if self.chunks.len() > 2048 || self.inventories.len() > 8192 || self.containers.len() > 2048
        {
            return Err(StorageError::Journal);
        }
        let precise = self
            .inventories
            .iter()
            .any(|(_, s)| s.vitals.is_some_and(|v| v.health_debt != 0));
        let properties = precise
            || self.inventories.iter().any(|(_, s)| {
                s.slots
                    .iter()
                    .chain(&s.armor)
                    .any(|i| i.properties != Default::default())
            });
        let worked = properties
            || self
                .inventories
                .iter()
                .any(|(_, s)| s.slots.iter().chain(&s.armor).any(|i| i.repair_cost > 0));
        let named = worked
            || self
                .inventories
                .iter()
                .any(|(_, s)| s.slots.iter().chain(&s.armor).any(|i| i.name != [0; 32]));
        let extended = named
            || self.inventories.iter().any(|(_, s)| {
                if s.vitals.is_some_and(|v| v.health > 20) {
                    return true;
                }
                s.slots
                    .iter()
                    .chain(&s.armor)
                    .any(|i| i.enchantments != [0; 25])
            });
        let opaque = self
            .inventories
            .iter()
            .flat_map(|(_, s)| s.slots.iter().chain(&s.armor))
            .any(|i| i.properties.opaque_len > 0);
        let document = precise
            || self
                .inventories
                .iter()
                .flat_map(|(_, s)| s.slots.iter().chain(&s.armor))
                .any(|i| i.properties.external_nbt != [0; 16]);
        let mut bytes = if precise {
            b"AETX0009".to_vec()
        } else if document {
            b"AETX0008".to_vec()
        } else if opaque {
            b"AETX0007".to_vec()
        } else if properties {
            b"AETX0006".to_vec()
        } else if worked {
            b"AETX0005".to_vec()
        } else if named {
            b"AETX0004".to_vec()
        } else if extended {
            b"AETX0003".to_vec()
        } else if self.simulation.is_some() {
            b"AETX0002".to_vec()
        } else {
            b"AETX0001".to_vec()
        };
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
                if extended {
                    bytes.extend(item.enchantments);
                }
                if named {
                    bytes.extend(item.name);
                }
                if worked {
                    bytes.extend(item.repair_cost.to_be_bytes());
                }
                if properties {
                    if document {
                        bytes.extend(item.properties.to_document_bytes());
                    } else if opaque {
                        bytes.extend(item.properties.to_extended_bytes());
                    } else {
                        bytes.extend(item.properties.to_bytes());
                    }
                }
            }
            bytes.extend(state.hotbar.map(|i| i.unwrap_or(255)));
            bytes.push(state.selected);
            bytes.push(u8::from(state.vitals.is_some()));
            if let Some(vitals) = state.vitals {
                bytes.extend(vitals.bytes());
                if precise {
                    bytes.extend(vitals.health_debt.to_be_bytes());
                }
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
        if extended {
            bytes.push(u8::from(self.simulation.is_some()));
        }
        if let Some(state) = &self.simulation {
            let data = state.encode()?;
            bytes.extend((data.len() as u32).to_be_bytes());
            bytes.extend(data);
        }
        if bytes.len() + 4 > MAX_BYTES {
            return Err(StorageError::Journal);
        }
        bytes.extend(crc32fast::hash(&bytes).to_be_bytes());
        Ok(bytes)
    }
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, StorageError> {
        if bytes.len() < 24
            || bytes.len() > MAX_BYTES
            || (&bytes[..8] != b"AETX0001"
                && &bytes[..8] != b"AETX0002"
                && &bytes[..8] != b"AETX0003"
                && &bytes[..8] != b"AETX0004"
                && &bytes[..8] != b"AETX0005"
                && &bytes[..8] != b"AETX0006"
                && &bytes[..8] != b"AETX0007"
                && &bytes[..8] != b"AETX0008"
                && &bytes[..8] != b"AETX0009")
            || crc32fast::hash(&bytes[..bytes.len() - 4])
                != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("CRC"))
        {
            return Err(StorageError::Journal);
        }
        let precise = &bytes[..8] == b"AETX0009";
        let document = precise || &bytes[..8] == b"AETX0008";
        let opaque = document || &bytes[..8] == b"AETX0007";
        let properties = opaque || &bytes[..8] == b"AETX0006";
        let worked = properties || &bytes[..8] == b"AETX0005";
        let named = worked || &bytes[..8] == b"AETX0004";
        let extended = named || &bytes[..8] == b"AETX0003";
        let stride = if document {
            66 + aetheris_items::DOCUMENT_PROPERTY_BYTES
        } else if opaque {
            66 + aetheris_items::EXTENDED_PROPERTY_BYTES
        } else if properties {
            66 + aetheris_items::PROPERTY_BYTES
        } else if worked {
            66
        } else if named {
            62
        } else if extended {
            30
        } else {
            5
        };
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
                .take(40 * stride)?
                .chunks_exact(stride)
                .map(|i| {
                    Ok(StoredItem {
                        properties: if properties {
                            aetheris_items::ItemProperties::from_bytes(&i[66..])
                                .ok_or(StorageError::Journal)?
                        } else {
                            Default::default()
                        },
                        repair_cost: if worked {
                            u32::from_be_bytes(i[62..66].try_into().expect("work"))
                        } else {
                            0
                        },
                        name: if named {
                            i[30..62].try_into().expect("nome")
                        } else {
                            [0; 32]
                        },
                        id: u16::from_be_bytes([i[0], i[1]]),
                        count: i[2],
                        data: u16::from_be_bytes([i[3], i[4]]),
                        enchantments: if extended {
                            i[5..30].try_into().expect("níveis")
                        } else {
                            [0; 25]
                        },
                    })
                })
                .collect::<Result<Vec<_>, StorageError>>()?;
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
                1 => Some(Vitals::read(reader.take(if precise { 8 } else { 6 })?)),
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
            let len = reader.count(1048576)? as usize;
            result
                .containers
                .push((pos, containers::decode(pos, reader.take(len)?)?));
        }
        let has_simulation = if extended {
            match reader.take(1)?[0] {
                0 => false,
                1 => true,
                _ => return Err(StorageError::Journal),
            }
        } else {
            &bytes[..8] == b"AETX0002"
        };
        if has_simulation {
            let len = reader.count((simulation::MAX_BYTES + 16) as u32)?;
            result.simulation = Some(SimulationSnapshot::decode(reader.take(len as usize)?)?);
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
    pub(crate) fn validate_batch_documents(
        &self,
        batch: &DurableBatch,
    ) -> Result<(), StorageError> {
        let items = batch
            .inventories
            .iter()
            .flat_map(|(_, s)| s.slots.iter().chain(&s.armor))
            .chain(
                batch
                    .containers
                    .iter()
                    .flat_map(|(_, cs)| cs.iter().flat_map(|c| &c.items)),
            );
        let referenced: Vec<_> = items
            .filter(|i| {
                i.properties.book_id != 0
                    || i.properties.map_id != 0
                    || i.properties.external_nbt != [0; 16]
            })
            .collect();
        if referenced.is_empty() {
            return Ok(());
        }
        let existing;
        let simulation = if let Some(s) = &batch.simulation {
            s
        } else {
            existing = self.load_simulation()?;
            &existing
        };
        if referenced
            .iter()
            .any(|i| !simulation.documents.contains(i.properties))
        {
            return Err(StorageError::Simulation);
        }
        Ok(())
    }
    fn apply_batch(&self, batch: &DurableBatch) -> Result<(), StorageError> {
        self.validate_batch_documents(batch)?;
        for chunk in &batch.chunks {
            self.save(chunk)?;
        }
        for (pos, state) in &batch.containers {
            self.save_containers(*pos, state)?;
        }
        for (key, state) in &batch.inventories {
            self.save_inventory(*key, state)?;
        }
        if let Some(state) = &batch.simulation {
            self.save_simulation(state)?;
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
        self.validate_batch_documents(batch)?;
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
    pub(super) fn fixture() -> DurableBatch {
        let mut chunk = Chunk::flat(ChunkPos { x: 0, z: 0 });
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 54, data: 2 })
            .unwrap();
        let mut container = BlockContainer::empty([2, 4, 2], ContainerKind::Chest);
        container.items[0] = StoredItem {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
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
            simulation: None,
        }
    }
    #[test]
    fn weather_recovers_with_inventory_from_interrupted_joint_commit() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let state = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            circuits: vec![],
            weather: Some(StoredWeather {
                kind: 2,
                remaining_ticks: 321,
            }),
            ..Default::default()
        };
        let inv = InventorySnapshot {
            slots: [StoredItem::default(); 36],
            armor: [StoredItem::default(); 4],
            hotbar: [None; 9],
            selected: 0,
            vitals: Some(Vitals::default()),
        };
        let batch = DurableBatch {
            simulation: Some(state.clone()),
            inventories: vec![([0; 17], inv.clone())],
            ..Default::default()
        };
        std::fs::write(dir.path().join("pending.aetx"), batch.encode().unwrap()).unwrap();
        store.save_inventory([0; 17], &inv).unwrap();
        drop(store);
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap(), state);
        assert_eq!(store.load_inventory([0; 17]).unwrap(), Some(inv));
        assert!(!dir.path().join("pending.aetx").exists());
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
    fn named_inventory_and_container_recover_together_and_keep_old_formats_readable() {
        let dir = tempfile::tempdir().unwrap();
        let mut batch = fixture();
        let mut name = [0; 32];
        name[..6].copy_from_slice(b"Brasil");
        batch.inventories[0].1.slots[0] = StoredItem {
            id: 267,
            count: 1,
            name,
            ..Default::default()
        };
        batch.containers[0].1[0].items[0].name = name;
        let encoded = batch.encode().unwrap();
        assert_eq!(&encoded[..8], b"AETX0004");
        assert_eq!(
            DurableBatch::decode(&encoded).unwrap().inventories,
            batch.inventories
        );
        {
            let store = ChunkStore::open(dir.path(), 1).unwrap();
            atomic_write(dir.path(), &dir.path().join(JOURNAL), &encoded).unwrap();
            store
                .save_inventory([0; 17], &batch.inventories[0].1)
                .unwrap();
        }
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        assert_eq!(
            store.load_inventory([0; 17]).unwrap().unwrap(),
            batch.inventories[0].1
        );
        assert_eq!(
            store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
            batch.containers[0].1
        );
        let old = fixture().encode().unwrap();
        assert_eq!(&old[..8], b"AETX0001");
        assert!(DurableBatch::decode(&old).is_ok());
        let mut corrupt = batch.inventories[0].1.clone();
        corrupt.slots[0].name[0] = 0xff;
        assert!(!corrupt.valid());
        corrupt = batch.inventories[0].1.clone();
        corrupt.slots[0].name[0] = 0;
        assert!(!corrupt.valid());
    }
    #[test]
    fn interrupted_station_transfer_recovers_inventory_and_private_custody_together() {
        let dir = tempfile::tempdir().unwrap();
        let mut batch = fixture();
        batch.containers.clear();
        batch.chunks.clear();
        let station = StationInventory {
            kind: 7,
            items: vec![
                StoredItem {
                    id: 267,
                    count: 1,
                    ..Default::default()
                },
                StoredItem::default(),
            ],
        };
        let player = PlayerExtras {
            enchanting_seed: 0,
            key: [0; 17],
            effects: Vec::new(),
            experience: 250,
            absorption: 0,
            absorption_debt: 0,
            fire_ticks: 0,
            station: Some(station),
        };
        batch.simulation = Some(SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            players: vec![player.clone()],
            ..Default::default()
        });
        let encoded = batch.simulation.as_ref().unwrap().encode().unwrap();
        assert_eq!(&encoded[..8], b"AESM0002");
        let mut wrong = encoded.clone();
        wrong[..8].copy_from_slice(b"AESM0001");
        let len = wrong.len();
        let crc = crc32fast::hash(&wrong[..len - 4]);
        wrong[len - 4..].copy_from_slice(&crc.to_be_bytes());
        assert!(SimulationSnapshot::decode(&wrong).is_err());
        {
            let store = ChunkStore::open(dir.path(), 1).unwrap();
            atomic_write(
                dir.path(),
                &dir.path().join(JOURNAL),
                &batch.encode().unwrap(),
            )
            .unwrap();
            // Injeção de interrupção após somente a metade inventário ter sido aplicada.
            store
                .save_inventory([0; 17], &batch.inventories[0].1)
                .unwrap();
        }
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        assert_eq!(
            store.load_inventory([0; 17]).unwrap(),
            Some(batch.inventories[0].1.clone())
        );
        assert_eq!(store.load_simulation().unwrap().players, vec![player]);
        assert!(!dir.path().join(JOURNAL).exists());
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

#[cfg(test)]
mod dynamic_recovery_tests {
    use super::*;
    fn entity() -> StoredEntity {
        StoredEntity {
            health_debt: 0,
            id: 1 << 63,
            kind: 0,
            position: [0.5, 4.0, 0.5],
            motion: [0.0; 3],
            health: 0,
            age: 0,
            item: StoredItem {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 1,
                data: 0,
            },
            experience: None,
            owner: 0,
            portal_cooldown: 0,
            owner_key: None,
            delay: 10,
            hurt_ticks: 0,
            effects: vec![],
            fire_ticks: 0,
            flags: 0,
            animal: None,
            armor: Default::default(),
            vehicle: None,
            mob: None,
        }
    }
    fn inventory() -> InventorySnapshot {
        InventorySnapshot {
            slots: [StoredItem::default(); 36],
            armor: [StoredItem::default(); 4],
            hotbar: [None; 9],
            selected: 0,
            vitals: Some(Vitals::default()),
        }
    }
    fn envelope(state: &SimulationSnapshot, version: &[u8; 8]) -> Vec<u8> {
        let mut bytes = state.encode().unwrap();
        bytes[..8].copy_from_slice(version);
        let n = bytes.len() - 4;
        let crc = crc32fast::hash(&bytes[..n]);
        bytes[n..].copy_from_slice(&crc.to_be_bytes());
        bytes
    }
    pub(super) fn equipped_horse() -> StoredEntity {
        let mut horse = entity();
        horse.kind = 23;
        horse.health = 30;
        horse.item = StoredItem::default();
        horse.mob = Some(MobState {
            equipment: Some(EquineEquipment {
                armor: StoredItem {
                    id: 419,
                    count: 1,
                    ..Default::default()
                },
                ..Default::default()
            }),
            companion: Some(CompanionState {
                owner: [0; 17],
                sitting: false,
                collar: 14,
                cat_type: 0,
            }),
            ..Default::default()
        });
        horse
    }
    pub(super) fn loaded_cart() -> StoredEntity {
        let mut cart = entity();
        cart.id += 1;
        cart.kind = 98;
        cart.item = StoredItem::default();
        cart.vehicle = VehicleState::new(98);
        cart.vehicle.as_mut().unwrap().items[0] = StoredItem {
            id: 264,
            count: 11,
            ..Default::default()
        };
        cart
    }

    #[test]
    fn reads_both_historical_snapshot_branches_and_refuses_mixed_downgrades() {
        let mut state = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            entities: vec![equipped_horse()],
            ..Default::default()
        };
        let mut fireball = entity();
        fireball.id += 2;
        fireball.kind = 94;
        fireball.item = Default::default();
        fireball.health = 1;
        state.entities.push(fireball);
        assert_eq!(
            SimulationSnapshot::decode(&envelope(&state, b"AESM0006")).unwrap(),
            state
        );
        state.entities[0].mob.as_mut().unwrap().equipment = None;
        state.entities[0].mob.as_mut().unwrap().saddled = Some(true);
        assert_eq!(
            SimulationSnapshot::decode(&envelope(&state, b"AESM0005")).unwrap(),
            state
        );
        state.entities[0].mob.as_mut().unwrap().saddled = None;
        assert_eq!(
            SimulationSnapshot::decode(&envelope(&state, b"AESM0004")).unwrap(),
            state
        );
        let published = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            entities: vec![loaded_cart()],
            fluid_random: Some(123),
            ..Default::default()
        };
        assert_eq!(&published.encode().unwrap()[..8], b"AESM0005");
        assert_eq!(
            SimulationSnapshot::decode(&published.encode().unwrap()).unwrap(),
            published
        );
        state.entities[0] = equipped_horse();
        state.entities.push(loaded_cart());
        state.fluid_random = Some(123);
        let encoded = state.encode().unwrap();
        assert_eq!(&encoded[..8], b"AESM0007");
        assert_eq!(SimulationSnapshot::decode(&encoded).unwrap(), state);
        assert_eq!(
            SimulationSnapshot::decode(&envelope(&state, b"AESM0008")).unwrap(),
            state
        );
        for version in [
            b"AESM0001",
            b"AESM0002",
            b"AESM0003",
            b"AESM0004",
            b"AESM0005",
            b"AESM0006",
            b"AESM0016",
        ] {
            assert!(
                SimulationSnapshot::decode(&envelope(&state, version)).is_err(),
                "{version:?}"
            );
        }
    }

    #[test]
    fn mixed_equipment_cart_and_circuit_recover_together_after_partial_apply() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let state = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            entities: vec![equipped_horse(), loaded_cart()],
            circuits: vec![StoredCircuit {
                position: [2, 4, 3],
                family: 93,
                output: 15,
                ticks: 7,
                ..Default::default()
            }],
            fluid_random: Some(123),
            fluid_ticks: vec![StoredFluidTick {
                kind: 1,
                position: [3, 4, 3],
                ticks: 12,
            }],
            ..Default::default()
        };
        let mut inv = inventory();
        inv.slots[0] = StoredItem {
            id: 329,
            count: 1,
            ..Default::default()
        };
        let batch = DurableBatch {
            inventories: vec![([0; 17], inv.clone())],
            simulation: Some(state.clone()),
            ..Default::default()
        };
        std::fs::write(dir.path().join("pending.aetx"), batch.encode().unwrap()).unwrap();
        store.save_inventory([0; 17], &inv).unwrap();
        drop(store);
        for _ in 0..2 {
            let store = ChunkStore::open(dir.path(), 0).unwrap();
            assert_eq!(store.load_simulation().unwrap(), state);
            assert_eq!(store.load_inventory([0; 17]).unwrap(), Some(inv.clone()));
            assert!(!dir.path().join("pending.aetx").exists());
        }
    }
    #[test]
    fn equine_equipment_and_backpack_recover_atomically_after_partial_apply() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let mut horse = entity();
        horse.kind = 23;
        horse.health = 30;
        horse.item = StoredItem::default();
        let mut armor = StoredItem {
            id: 419,
            count: 1,
            ..Default::default()
        };
        armor.name[..4].copy_from_slice(b"Azul");
        horse.mob = Some(MobState {
            equipment: Some(EquineEquipment {
                armor,
                ..Default::default()
            }),
            companion: Some(CompanionState {
                owner: [0; 17],
                sitting: false,
                collar: 14,
                cat_type: 0,
            }),
            ..Default::default()
        });
        let state = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            entities: vec![horse],
            ..Default::default()
        };
        let inv = inventory();
        let batch = DurableBatch {
            inventories: vec![([0; 17], inv.clone())],
            simulation: Some(state.clone()),
            ..Default::default()
        };
        let encoded = state.encode().unwrap();
        assert_eq!(&encoded[..8], b"AESM0007");
        for version in [
            b"AESM0001",
            b"AESM0002",
            b"AESM0003",
            b"AESM0004",
            b"AESM0005",
        ] {
            let mut downgraded = encoded.clone();
            downgraded[..8].copy_from_slice(version);
            let end = downgraded.len() - 4;
            let crc = crc32fast::hash(&downgraded[..end]);
            downgraded[end..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&downgraded).is_err());
        }
        std::fs::write(dir.path().join("pending.aetx"), batch.encode().unwrap()).unwrap();
        store.save_inventory([0; 17], &inv).unwrap();
        drop(store);
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap(), state);
        assert_eq!(store.load_inventory([0; 17]).unwrap(), Some(inv));
        assert!(!dir.path().join("pending.aetx").exists());
        drop(store);
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap(), state);
    }
    #[test]
    fn enchanted_inventory_journal_without_dynamic_snapshot_cannot_erase_entities() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let state = SimulationSnapshot {
            legacy: Default::default(),
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            mob_doors: Vec::new(),
            documents: Default::default(),
            block_updates: Vec::new(),
            fluid_random: None,
            fluid_ticks: Vec::new(),
            pistons: Vec::new(),
            circuits: vec![],
            weather: None,
            time: 6000,
            entities: vec![entity()],
            players: vec![],
        };
        store
            .commit(&DurableBatch {
                simulation: Some(state.clone()),
                ..Default::default()
            })
            .unwrap();
        let mut inv = inventory();
        inv.slots[0] = StoredItem {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 267,
            count: 1,
            data: 5,
        };
        inv.slots[0].enchantments[9] = 2;
        let batch = DurableBatch {
            inventories: vec![([0; 17], inv.clone())],
            ..Default::default()
        };
        let bytes = batch.encode().unwrap();
        assert_eq!(&bytes[..8], b"AETX0003");
        std::fs::write(dir.path().join("pending.aetx"), bytes).unwrap();
        store.save_inventory([0; 17], &inv).unwrap();
        drop(store);
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap(), state);
        assert_eq!(store.load_inventory([0; 17]).unwrap(), Some(inv));
    }
    #[test]
    fn item_pickup_replay_restores_item_removal_and_inventory_as_one_state() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        store
            .commit(&DurableBatch {
                simulation: Some(SimulationSnapshot {
                    legacy: Default::default(),
                    signs: Vec::new(),
                    scheduled_ticks: Vec::new(),
                    mob_doors: Vec::new(),
                    documents: Default::default(),
                    block_updates: Vec::new(),
                    fluid_random: None,
                    fluid_ticks: Vec::new(),
                    pistons: Vec::new(),
                    circuits: vec![],
                    weather: None,
                    time: 6000,
                    entities: vec![entity()],
                    players: vec![],
                }),
                ..Default::default()
            })
            .unwrap();
        let mut inv = inventory();
        inv.slots[0] = entity().item;
        let batch = DurableBatch {
            simulation: Some(SimulationSnapshot::default()),
            inventories: vec![([0; 17], inv.clone())],
            ..Default::default()
        };
        std::fs::write(dir.path().join("pending.aetx"), batch.encode().unwrap()).unwrap();
        store.save_inventory([0; 17], &inv).unwrap();
        drop(store);
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert!(store.load_simulation().unwrap().entities.is_empty());
        assert_eq!(store.load_inventory([0; 17]).unwrap(), Some(inv));
        assert!(!dir.path().join("pending.aetx").exists());
    }
    #[test]
    fn invalid_dynamic_payload_with_valid_outer_crc_preserves_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let state = SimulationSnapshot {
            legacy: Default::default(),
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            mob_doors: Vec::new(),
            documents: Default::default(),
            block_updates: Vec::new(),
            fluid_random: None,
            fluid_ticks: Vec::new(),
            pistons: Vec::new(),
            circuits: vec![],
            weather: None,
            time: 6000,
            entities: vec![entity()],
            players: vec![],
        };
        store
            .commit(&DurableBatch {
                simulation: Some(state.clone()),
                ..Default::default()
            })
            .unwrap();
        let before = std::fs::read(dir.path().join("simulation.aesm")).unwrap();
        let mut bytes = DurableBatch {
            simulation: Some(SimulationSnapshot::default()),
            ..Default::default()
        }
        .encode()
        .unwrap();
        let at = bytes.windows(8).position(|b| b == b"AESM0001").unwrap();
        bytes[at + 12] ^= 1;
        let end = bytes.len() - 4;
        let crc = crc32fast::hash(&bytes[..end]);
        bytes[end..].copy_from_slice(&crc.to_be_bytes());
        std::fs::write(dir.path().join("pending.aetx"), &bytes).unwrap();
        drop(store);
        assert!(ChunkStore::open(dir.path(), 0).is_err());
        assert_eq!(
            std::fs::read(dir.path().join("simulation.aesm")).unwrap(),
            before
        );
        assert_eq!(
            std::fs::read(dir.path().join("pending.aetx")).unwrap(),
            bytes
        );
    }
    #[test]
    fn new_inventory_layout_persists_enchantments_and_health_boost_and_rejects_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let mut inv = inventory();
        inv.slots[0] = StoredItem {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 276,
            count: 1,
            data: 100,
        };
        inv.slots[0].enchantments[9] = 5;
        inv.vitals.as_mut().unwrap().health = 28;
        store.save_inventory([0; 17], &inv).unwrap();
        assert_eq!(store.load_inventory([0; 17]).unwrap(), Some(inv));
        let file = dir.path().join("players").join("00".repeat(17) + ".aein");
        let bytes = std::fs::read(&file).unwrap();
        assert_eq!(&bytes[..8], b"AEIN0003");
        std::fs::write(&file, &bytes[..bytes.len() - 1]).unwrap();
        assert!(store.load_inventory([0; 17]).is_err());
    }
    #[test]
    fn ecology_v8_recovers_carried_blocks_doors_and_family_with_one_journal() {
        let dir = tempfile::tempdir().unwrap();
        let pos = ChunkPos { x: 0, z: 0 };
        let mut chunk = Chunk::flat(pos);
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 0, data: 0 })
            .unwrap();
        let mut enderman = entity();
        enderman.kind = 38;
        enderman.health = 40;
        enderman.item = StoredItem::default();
        enderman.mob = Some(crate::MobState {
            carried: Some([12, 1]),
            ..Default::default()
        });
        let mut villager = enderman.clone();
        villager.id += 1;
        villager.kind = 15;
        villager.health = 20;
        villager.mob = Some(crate::MobState {
            villager: Some(crate::VillagerState {
                home: Some([6, 4, 6]),
                food: 12,
                growth_ticks: 23000,
                ..Default::default()
            }),
            ..Default::default()
        });
        let state = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            entities: vec![enderman, villager],
            mob_doors: vec![crate::MobDoorClose {
                position: [6, 4, 6],
                lower: [64, 4],
                upper: [64, 8],
                ticks: 37,
            }],
            ..Default::default()
        };
        let encoded = state.encode().unwrap();
        assert_eq!(&encoded[..8], b"AESM0010");
        let mut legacy = encoded.clone();
        legacy[..8].copy_from_slice(b"AESM0008");
        let n = legacy.len() - 4;
        let crc = crc32fast::hash(&legacy[..n]);
        legacy[n..].copy_from_slice(&crc.to_be_bytes());
        assert_eq!(SimulationSnapshot::decode(&legacy).unwrap(), state);
        for version in b'1'..=b'7' {
            let mut old = encoded.clone();
            old[..8].copy_from_slice(b"AESM0001");
            old[7] = version;
            let n = old.len() - 4;
            let crc = crc32fast::hash(&old[..n]);
            old[n..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&old).is_err());
        }
        let batch = DurableBatch {
            chunks: vec![chunk.clone()],
            simulation: Some(state.clone()),
            ..Default::default()
        };
        {
            let store = ChunkStore::open(dir.path(), 0).unwrap();
            std::fs::write(dir.path().join("pending.aetx"), batch.encode().unwrap()).unwrap();
            store.save(&chunk).unwrap();
        }
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(store.load_simulation().unwrap(), state);
        assert_eq!(
            store.load(pos).unwrap().unwrap().block(2, 4, 2).unwrap().id,
            0
        );
        assert!(!dir.path().join("pending.aetx").exists());
    }
}
#[cfg(test)]
mod redstone_recovery_tests {
    use super::*;
    #[test]
    fn redo_recovery_joins_piston_terrain_container_and_timer_after_partial_disk_apply() {
        let dir = tempfile::tempdir().unwrap();
        let pos = aetheris_world::ChunkPos { x: 0, z: 0 };
        let mut chunk = aetheris_world::Chunk::flat(pos);
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 33, data: 13 })
            .unwrap();
        chunk
            .set_block(3, 4, 2, aetheris_world::Block { id: 34, data: 5 })
            .unwrap();
        chunk
            .set_block(4, 4, 2, aetheris_world::Block { id: 54, data: 0 })
            .unwrap();
        let mut chest = BlockContainer::empty([4, 4, 2], ContainerKind::Chest);
        chest.items[0] = StoredItem {
            id: 264,
            count: 23,
            ..Default::default()
        };
        let state = SimulationSnapshot {
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            fluid_ticks: vec![crate::StoredFluidTick {
                kind: 1,
                position: [8, 4, 8],
                ticks: 17,
            }],
            pistons: vec![crate::StoredPistonMotion {
                base: [2, 4, 2],
                facing: 5,
                extending: true,
                progress: 1,
                blocks: vec![crate::StoredMovingBlock {
                    from: [3, 4, 2],
                    to: [4, 4, 2],
                    block: [54, 0],
                }],
            }],
            circuits: vec![crate::StoredCircuit {
                position: [6, 4, 2],
                family: 93,
                pending: 15,
                ticks: 7,
                ..Default::default()
            }],
            ..Default::default()
        };
        let batch = DurableBatch {
            chunks: vec![chunk.clone()],
            containers: vec![(pos, vec![chest.clone()])],
            simulation: Some(state.clone()),
            ..Default::default()
        };
        {
            let store = ChunkStore::open(dir.path(), 0).unwrap();
            std::fs::write(dir.path().join("pending.aetx"), batch.encode().unwrap()).unwrap();
            store.save(&chunk).unwrap();
        }
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(store.load_containers(pos).unwrap(), vec![chest]);
        assert_eq!(store.load_simulation().unwrap(), state);
        assert_eq!(
            store.load(pos).unwrap().unwrap().block(3, 4, 2).unwrap().id,
            34
        );
        assert!(!dir.path().join("pending.aetx").exists());
    }
    #[test]
    fn prior_work_recovers_across_inventory_armor_containers_drops_vehicle_and_equipment() {
        let dir = tempfile::tempdir().unwrap();
        let mut batch = super::tests::fixture();
        let worked = StoredItem {
            id: 267,
            count: 1,
            data: 90,
            repair_cost: 31,
            ..Default::default()
        };
        batch.inventories[0].1.slots[0] = worked;
        batch.inventories[0].1.armor[0] = StoredItem {
            id: 306,
            repair_cost: 7,
            ..worked
        };
        batch.containers[0].1[0].items[0] = worked;
        let mut cart = super::dynamic_recovery_tests::loaded_cart();
        cart.vehicle.as_mut().unwrap().items[0] = worked;
        let mut horse = super::dynamic_recovery_tests::equipped_horse();
        horse.id += 100;
        horse
            .mob
            .as_mut()
            .unwrap()
            .equipment
            .as_mut()
            .unwrap()
            .armor
            .repair_cost = 3;
        let mut dropped = cart.clone();
        dropped.id += 200;
        dropped.kind = 0;
        dropped.vehicle = None;
        dropped.mob = None;
        dropped.item = worked;
        batch.simulation = Some(SimulationSnapshot {
            entities: vec![cart, horse, dropped],
            ..Default::default()
        });
        let encoded = batch.encode().unwrap();
        assert_eq!(&encoded[..8], b"AETX0005");
        assert_eq!(
            DurableBatch::decode(&encoded).unwrap().inventories,
            batch.inventories
        );
        {
            let store = ChunkStore::open(dir.path(), 0).unwrap();
            std::fs::write(dir.path().join(JOURNAL), &encoded).unwrap();
            store.save(&batch.chunks[0]).unwrap();
        }
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        assert_eq!(
            store.load_inventory([0; 17]).unwrap().unwrap(),
            batch.inventories[0].1
        );
        assert_eq!(
            store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
            batch.containers[0].1
        );
        assert_eq!(
            store.load_simulation().unwrap(),
            batch.simulation.clone().unwrap()
        );
        assert!(!dir.path().join(JOURNAL).exists());
        let file = std::fs::read_dir(dir.path().join("players"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(&std::fs::read(file).unwrap()[..8], b"AEIN0005");
        let mut downgraded = encoded.clone();
        downgraded[..8].copy_from_slice(b"AETX0004");
        let n = downgraded.len();
        let crc = crc32fast::hash(&downgraded[..n - 4]);
        downgraded[n - 4..].copy_from_slice(&crc.to_be_bytes());
        assert!(DurableBatch::decode(&downgraded).is_err());
    }
    #[test]
    fn simulation_version_check_is_semantic_even_with_escaped_json_keys() {
        let mut cart = super::dynamic_recovery_tests::loaded_cart();
        cart.vehicle.as_mut().unwrap().items[0].repair_cost = 7;
        let state = SimulationSnapshot {
            entities: vec![cart],
            ..Default::default()
        };
        let encoded = state.encode().unwrap();
        assert_eq!(&encoded[..8], b"AESM0008");
        assert_eq!(SimulationSnapshot::decode(&encoded).unwrap(), state);
        let payload = String::from_utf8(serde_json::to_vec(&state).unwrap())
            .unwrap()
            .replace("\"repair_cost\":", "\"\\u0072epair_cost\" :");
        let mut downgrade = b"AESM0007".to_vec();
        downgrade.extend((payload.len() as u32).to_be_bytes());
        downgrade.extend(payload.as_bytes());
        downgrade.extend(crc32fast::hash(&downgrade).to_be_bytes());
        assert!(SimulationSnapshot::decode(&downgrade).is_err());
    }
}
#[cfg(test)]
mod document_recovery_tests {
    use super::*;
    fn fixture() -> DurableBatch {
        let mut book = StoredItem {
            id: 340,
            count: 1,
            ..Default::default()
        };
        book.properties.book_id = 1;
        book.properties.book_revision = 2;
        let mut map = StoredItem {
            id: 358,
            count: 1,
            ..Default::default()
        };
        map.properties.map_id = 2;
        let mut coat = StoredItem {
            id: 299,
            count: 1,
            repair_cost: 3,
            ..Default::default()
        };
        coat.properties.color = Some(0x123456);
        coat.properties.unbreakable = true;
        assert!(coat.properties.set_lore("Brasil\nAPI"));
        let inv = InventorySnapshot {
            slots: core::array::from_fn(|i| if i == 0 { book } else { StoredItem::default() }),
            armor: [
                StoredItem::default(),
                coat,
                StoredItem::default(),
                StoredItem::default(),
            ],
            hotbar: [Some(0), None, None, None, None, None, None, None, None],
            selected: 0,
            vitals: Some(Vitals::default()),
        };
        let pos = ChunkPos { x: 0, z: 0 };
        let mut chunk = Chunk::flat(pos);
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 199, data: 0 })
            .unwrap();
        let mut frame = BlockContainer::empty([2, 4, 2], ContainerKind::ItemFrame);
        frame.items[0] = map;
        frame.burn = 6;
        let documents = Documents {
            item_nbt: Vec::new(),
            books: vec![BookDocument {
                id: 1,
                owner: [0; 17],
                author: "Brasil".into(),
                title: "Diário".into(),
                pages: vec!["Texto persistente 🇧🇷".into()],
                signed: true,
                generation: 0,
                revision: 2,
            }],
            maps: vec![MapDocument {
                dimension: None,
                locked: false,
                id: 2,
                center: [0, 0],
                scale: 0,
                pixels: vec![0x123456ff; 16384],
                cursor: 17,
            }],
        };
        DurableBatch {
            chunks: vec![chunk],
            inventories: vec![([0; 17], inv)],
            containers: vec![(pos, vec![frame])],
            simulation: Some(SimulationSnapshot {
                documents,
                ..Default::default()
            }),
        }
    }
    #[test]
    fn combined_documents_ecology_and_historical_timers_recover_without_schema_collision() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("world");
        let mut batch = fixture();
        let state = batch.simulation.as_mut().unwrap();
        state.signs.push(StoredSign {
            position: [3, 4, 3],
            block: 63,
            lines: ["Brasil".into(), "".into(), "".into(), "".into()],
        });
        state.scheduled_ticks.push(ScheduledBlockTick {
            position: [4, 4, 4],
            block: 8,
            ticks: 12345,
        });
        state.mob_doors.push(MobDoorClose {
            position: [6, 4, 6],
            lower: [64, 4],
            upper: [64, 8],
            ticks: 37,
        });
        let bytes = state.encode().unwrap();
        assert_eq!(&bytes[..8], b"AESM0010");
        for header in [b"AESM0008", b"AESM0009"] {
            let mut bad = bytes.clone();
            bad[..8].copy_from_slice(header);
            let n = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..n]);
            bad[n..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&bad).is_err());
        }
        {
            let store = ChunkStore::open(&root, 0).unwrap();
            std::fs::write(root.join(JOURNAL), batch.encode().unwrap()).unwrap();
            store.save(&batch.chunks[0]).unwrap();
        }
        let store = ChunkStore::open(&root, 0).unwrap();
        assert_eq!(
            store.load_simulation().unwrap(),
            batch.simulation.clone().unwrap()
        );
        assert_eq!(
            store.load_inventory([0; 17]).unwrap().unwrap(),
            batch.inventories[0].1
        );
        assert_eq!(
            store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
            batch.containers[0].1
        );
        store.upgrade_simulation().unwrap();
        assert_eq!(store.load_simulation().unwrap(), batch.simulation.unwrap());
    }
    #[test]
    fn interrupted_journal_recovers_book_pages_map_pixels_and_all_item_properties_together() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("world");
        let batch = fixture();
        let encoded = batch.encode().unwrap();
        assert_eq!(&encoded[..8], b"AETX0006");
        {
            let store = ChunkStore::open(&root, 0).unwrap();
            std::fs::write(root.join(JOURNAL), &encoded).unwrap();
            store.save(&batch.chunks[0]).unwrap();
        }
        let store = ChunkStore::open(&root, 0).unwrap();
        assert!(!root.join(JOURNAL).exists());
        assert_eq!(
            store.load_inventory([0; 17]).unwrap().unwrap(),
            batch.inventories[0].1
        );
        assert_eq!(
            store.load_simulation().unwrap(),
            batch.simulation.clone().unwrap()
        );
        assert_eq!(
            store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap(),
            batch.containers[0].1
        );
        let inv =
            std::fs::read(root.join("players/0000000000000000000000000000000000.aein")).unwrap();
        assert_eq!(&inv[..8], b"AEIN0006");
        let tile = std::fs::read(root.join("containers_0_0.aect")).unwrap();
        assert_eq!(&tile[..8], b"AECT0005");
        assert_eq!(
            &std::fs::read(root.join("simulation.aesm")).unwrap()[..8],
            b"AESM0009"
        );
        store.backup_command("create").unwrap();
        let backup = std::fs::read_dir(root.with_extension("backups"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .file_name()
            .into_string()
            .unwrap();
        assert!(store.backup_command(&format!("verify {backup}")).is_ok());
    }
    #[test]
    fn schema_downgrades_and_missing_document_references_fail_closed() {
        let batch = fixture();
        let bytes = batch.encode().unwrap();
        for header in [b"AETX0005", b"AETX0004", b"AETX0003"] {
            let mut bad = bytes.clone();
            bad[..8].copy_from_slice(header);
            let at = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..at]);
            bad[at..].copy_from_slice(&crc.to_be_bytes());
            assert!(DurableBatch::decode(&bad).is_err());
        }
        let mut state = batch.simulation.unwrap();
        let bytes = state.encode().unwrap();
        for header in [b"AESM0008", b"AESM0007", b"AESM0001"] {
            let mut bad = bytes.clone();
            bad[..8].copy_from_slice(header);
            let at = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..at]);
            bad[at..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&bad).is_err());
        }
        let entity = StoredEntity {
            health_debt: 0,
            id: 1 << 63,
            kind: 0,
            position: [2.5, 4.0, 2.5],
            motion: [0.; 3],
            health: 5,
            age: 0,
            item: batch.inventories[0].1.slots[0],
            experience: None,
            owner: 0,
            portal_cooldown: 0,
            owner_key: None,
            delay: 10,
            hurt_ticks: 0,
            effects: vec![],
            fire_ticks: 0,
            flags: 0,
            animal: None,
            armor: Default::default(),
            vehicle: None,
            mob: None,
        };
        state.entities.push(entity.clone());
        assert!(state.valid());
        state.documents.books.clear();
        assert!(!state.valid());
    }
}

#[cfg(test)]
mod opaque_recovery_tests {
    use super::*;
    #[test]
    fn opaque_inventory_container_entity_and_legacy_recover_as_one_v11_batch() {
        let t = tempfile::tempdir().unwrap();
        let key = [0; 17];
        let pos = ChunkPos { x: 0, z: 0 };
        let root = t.path().join("world");
        let store = ChunkStore::open(&root, 0).unwrap();
        let mut item = StoredItem {
            id: 264,
            count: 1,
            ..Default::default()
        };
        assert!(
            item.properties
                .set_opaque(&[10, 0, 0, 3, 1, 0, b'x', 42, 0, 0, 0, 0])
        );
        let inv = InventorySnapshot {
            slots: [item; 36],
            armor: [StoredItem::default(); 4],
            hotbar: std::array::from_fn(|n| Some(n as u8)),
            selected: 0,
            vitals: None,
        };
        let mut chunk = Chunk::flat(pos);
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 54, data: 0 })
            .unwrap();
        let mut c = BlockContainer::empty([2, 4, 2], ContainerKind::Chest);
        c.items[0] = item;
        let mut state = SimulationSnapshot::default();
        state.legacy.plugins.push(LegacyPluginFile {
            path: "Slapper/config.yml".into(),
            bytes: b"native data".to_vec(),
        });
        let batch = DurableBatch {
            chunks: vec![chunk],
            inventories: vec![(key, inv.clone())],
            containers: vec![(pos, vec![c.clone()])],
            simulation: Some(state.clone()),
        };
        let encoded = batch.encode().unwrap();
        assert_eq!(&encoded[..8], b"AETX0007");
        std::fs::write(root.join("pending.aetx"), &encoded).unwrap();
        drop(store);
        let store = ChunkStore::open(&root, 0).unwrap();
        assert_eq!(store.load_inventory(key).unwrap().unwrap(), inv);
        assert_eq!(store.load_containers(pos).unwrap(), vec![c]);
        assert_eq!(store.load_simulation().unwrap(), state);
        store.check_integrity().unwrap();
        let saved = std::fs::read(root.join("simulation.aesm")).unwrap();
        assert_eq!(&saved[..8], b"AESM0011");
        let mut downgrade = saved;
        downgrade[..8].copy_from_slice(b"AESM0010");
        let n = downgrade.len() - 4;
        let crc = crc32fast::hash(&downgrade[..n]);
        downgrade[n..].copy_from_slice(&crc.to_be_bytes());
        assert!(SimulationSnapshot::decode(&downgrade).is_err());
        assert!(!root.join("pending.aetx").exists());
    }
}

#[cfg(test)]
mod large_nbt_recovery_tests {
    use super::*;
    #[test]
    fn large_item_documents_recover_all_slots_atomically_and_reject_missing_content_and_downgrades()
    {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("world");
        let store = ChunkStore::open(&root, 0).unwrap();
        let pos = ChunkPos { x: 0, z: 0 };
        let mut raw = vec![10, 0, 0, 8, 1, 0, b'p'];
        raw.extend(24000u16.to_le_bytes());
        raw.extend(vec![128; 24000]);
        raw.push(0);
        let doc = NbtDocument {
            key: aetheris_items::nbt_key(&raw),
            bytes: raw,
        };
        assert!(doc.valid());
        let mut item = StoredItem {
            id: 267,
            count: 1,
            ..Default::default()
        };
        item.properties.external_nbt = doc.key;
        let mut inv = InventorySnapshot {
            slots: [StoredItem::default(); 36],
            armor: [StoredItem::default(); 4],
            hotbar: [None; 9],
            selected: 0,
            vitals: None,
        };
        inv.slots[0] = item;
        let mut chunk = Chunk::flat(pos);
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 54, data: 0 })
            .unwrap();
        let mut chest = BlockContainer::empty([2, 4, 2], ContainerKind::Chest);
        chest.items[0] = item;
        let mut state = SimulationSnapshot::default();
        state.documents.item_nbt.push(doc.clone());
        let batch = DurableBatch {
            chunks: vec![chunk],
            inventories: vec![([0; 17], inv.clone())],
            containers: vec![(pos, vec![chest.clone()])],
            simulation: Some(state.clone()),
        };
        let encoded = batch.encode().unwrap();
        assert_eq!(&encoded[..8], b"AETX0008");
        std::fs::write(root.join("pending.aetx"), &encoded).unwrap();
        drop(store);
        let store = ChunkStore::open(&root, 0).unwrap();
        assert_eq!(store.load_inventory([0; 17]).unwrap().unwrap(), inv);
        assert_eq!(store.load_containers(pos).unwrap(), vec![chest]);
        assert_eq!(store.load_simulation().unwrap(), state);
        assert_eq!(
            &std::fs::read(root.join("containers_0_0.aect")).unwrap()[..8],
            b"AECT0007"
        );
        assert_eq!(
            &std::fs::read(root.join("simulation.aesm")).unwrap()[..8],
            b"AESM0012"
        );
        store.check_integrity().unwrap();
        let simulation = state.encode().unwrap();
        for (bytes, header) in [(encoded, b"AETX0007"), (simulation, b"AESM0011")] {
            let mut bad = bytes;
            bad[..8].copy_from_slice(header);
            let n = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..n]);
            bad[n..].copy_from_slice(&crc.to_be_bytes());
            if header == b"AETX0007" {
                assert!(DurableBatch::decode(&bad).is_err());
            } else {
                assert!(SimulationSnapshot::decode(&bad).is_err());
            }
        }
        let mut broken = state.clone();
        broken.documents.item_nbt[0].bytes[10] ^= 1;
        assert!(!broken.valid());
        store
            .save_simulation(&SimulationSnapshot::default())
            .unwrap();
        assert!(store.check_integrity().is_err());
        assert!(doc.bytes.len() > 512);
    }
}

#[cfg(test)]
mod nbt_snapshot_size_tests {
    use super::*;
    #[test]
    fn a_valid_nbt_library_larger_than_sixteen_megabytes_recovers_from_its_journal() {
        let mut state = SimulationSnapshot::default();
        for index in 0..150u8 {
            let mut bytes = vec![10, 0, 0, 7, 1, 0, b'p'];
            bytes.extend(32000u32.to_le_bytes());
            bytes.extend(vec![255; 32000]);
            bytes[11] = index;
            bytes.push(0);
            state.documents.item_nbt.push(NbtDocument {
                key: aetheris_items::nbt_key(&bytes),
                bytes,
            });
        }
        assert!(state.valid());
        assert!(state.encode().unwrap().len() > 16 * 1024 * 1024);
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("world");
        let store = ChunkStore::open(&root, 0).unwrap();
        let bytes = DurableBatch {
            simulation: Some(state.clone()),
            ..Default::default()
        }
        .encode()
        .unwrap();
        std::fs::write(root.join("pending.aetx"), bytes).unwrap();
        drop(store);
        let store = ChunkStore::open(&root, 0).unwrap();
        assert_eq!(store.load_simulation().unwrap(), state);
        assert!(!root.join("pending.aetx").exists());
        store.check_integrity().unwrap();
    }
}
