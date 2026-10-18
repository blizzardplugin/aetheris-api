//! Cross-world custody transfer. Both stores remain exclusively locked and are leased by
//! their workers. A synced redo intent precedes either mutation; startup replays it before login.
use super::*;
const OUT: &str = "pending.aetr";
const IN: &str = "incoming.aetr";
const LIMIT: usize = 96 * 1024 * 1024;
/// Persistent redirect for an inventory whose custody moved to another configured world.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traveler {
    /// Catalog name, never a client-supplied filesystem path.
    pub world: String,
    /// Modo individual preservado através das dimensões.
    pub survival: bool,
    /// Feet at the safe arrival location.
    pub position: [f32; 3],
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Intent {
    source: PathBuf,
    destination: PathBuf,
    key: Option<InventoryKey>,
    arrival: Option<Traveler>,
    source_before: [u8; 16],
    destination_before: [u8; 16],
}
fn name(key: InventoryKey) -> String {
    key.iter().map(|v| format!("{v:02x}")).collect()
}
fn valid(t: &Traveler) -> bool {
    !t.world.is_empty()
        && t.world.len() <= 32
        && t.world
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
        && t.position.iter().all(|v| v.is_finite())
        && (1.0..=126.2).contains(&t.position[1])
        && t.position[0].abs() <= 30_000_000.0
        && t.position[2].abs() <= 30_000_000.0
}
fn remove(root: &Path, filename: &str) -> Result<(), StorageError> {
    match std::fs::remove_file(root.join(filename)) {
        Ok(()) => File::open(root)?.sync_all()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.into()),
    }
    Ok(())
}
fn state_hash(s: &ChunkStore, key: Option<InventoryKey>) -> Result<[u8; 16], StorageError> {
    let mut b = s.load_simulation()?.encode()?;
    if let Some(key) = key
        && let Some(i) = s.load_inventory(key)?
    {
        b.extend(
            DurableBatch {
                inventories: vec![(key, i)],
                ..Default::default()
            }
            .encode()?,
        );
    }
    Ok(aetheris_items::nbt_key(&b))
}
fn after_hash(b: &DurableBatch) -> Result<[u8; 16], StorageError> {
    let mut bytes = b
        .simulation
        .as_ref()
        .ok_or(StorageError::Journal)?
        .encode()?;
    if !b.inventories.is_empty() {
        bytes.extend(
            DurableBatch {
                inventories: b.inventories.clone(),
                ..Default::default()
            }
            .encode()?,
        );
    }
    Ok(aetheris_items::nbt_key(&bytes))
}
fn encode(i: &Intent, a: &DurableBatch, b: &DurableBatch) -> Result<Vec<u8>, StorageError> {
    let mut out = b"AETR0001".to_vec();
    for part in [
        serde_json::to_vec(i).map_err(|_| StorageError::Journal)?,
        a.encode()?,
        b.encode()?,
    ] {
        out.extend((part.len() as u32).to_be_bytes());
        out.extend(part);
    }
    if out.len() > LIMIT - 4 {
        return Err(StorageError::Journal);
    }
    out.extend(crc32fast::hash(&out).to_be_bytes());
    Ok(out)
}
fn decode(b: &[u8]) -> Result<(Intent, DurableBatch, DurableBatch), StorageError> {
    if b.len() < 24
        || b.len() > LIMIT
        || &b[..8] != b"AETR0001"
        || crc32fast::hash(&b[..b.len() - 4])
            != u32::from_be_bytes(b[b.len() - 4..].try_into().unwrap())
    {
        return Err(StorageError::Journal);
    }
    let mut at = 8;
    let mut part = || -> Result<&[u8], StorageError> {
        let n = u32::from_be_bytes(
            b.get(at..at + 4)
                .ok_or(StorageError::Journal)?
                .try_into()
                .unwrap(),
        ) as usize;
        at += 4;
        let value = b
            .get(at..at.checked_add(n).ok_or(StorageError::Journal)?)
            .ok_or(StorageError::Journal)?;
        at += n;
        Ok(value)
    };
    let meta = part()?;
    if meta.len() > 8192 {
        return Err(StorageError::Journal);
    }
    let i: Intent = serde_json::from_slice(meta).map_err(|_| StorageError::Journal)?;
    let a = DurableBatch::decode(part()?)?;
    let c = DurableBatch::decode(part()?)?;
    if at != b.len() - 4
        || i.arrival.as_ref().is_some_and(|t| !valid(t))
        || i.key.is_some() != i.arrival.is_some()
        || i.source == i.destination
    {
        return Err(StorageError::Journal);
    }
    for s in [&a, &c] {
        if !s.chunks.is_empty()
            || !s.containers.is_empty()
            || s.inventories.len() != usize::from(i.key.is_some())
            || s.inventories.first().is_some_and(|v| Some(v.0) != i.key)
            || s.simulation.is_none()
        {
            return Err(StorageError::Journal);
        }
    }
    if let Some(key) = i.key
        && (a.inventories[0]
            .1
            .slots
            .iter()
            .chain(&a.inventories[0].1.armor)
            .any(|s| s.id != 0)
            || a.simulation
                .as_ref()
                .unwrap()
                .players
                .iter()
                .any(|p| p.key == key))
    {
        return Err(StorageError::Journal);
    }
    Ok((i, a, c))
}
fn read(p: &Path) -> Result<Vec<u8>, StorageError> {
    let mut b = Vec::new();
    File::open(p)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut b)?;
    if b.len() > LIMIT {
        return Err(StorageError::Journal);
    }
    Ok(b)
}
fn apply(
    source: &ChunkStore,
    destination: &ChunkStore,
    i: &Intent,
    a: &DurableBatch,
    b: &DurableBatch,
) -> Result<(), StorageError> {
    for (s, before, after) in [
        (source, i.source_before, a),
        (destination, i.destination_before, b),
    ] {
        let current = state_hash(s, i.key)?;
        if current != before && current != after_hash(after)? {
            return Err(StorageError::Metadata);
        }
        s.validate_batch_documents(after)?;
    }
    source.commit(a)?;
    destination.commit(b)?;
    if let (Some(key), Some(arrival)) = (i.key, &i.arrival) {
        atomic_write(
            &source.root,
            &source.root.join(format!("traveler_{}.aetr", name(key))),
            &serde_json::to_vec(arrival).map_err(|_| StorageError::Journal)?,
        )?;
        remove(&destination.root, &format!("traveler_{}.aetr", name(key)))?;
    }
    remove(&destination.root, IN)?;
    remove(&source.root, OUT)?;
    Ok(())
}
impl ChunkStore {
    /// Bind immutable dimensional rules without changing the terrain generator identity.
    pub fn bind_dimension(&self, dimension: u8) -> Result<(), StorageError> {
        if dimension > 1 {
            return Err(StorageError::Metadata);
        }
        let p = self.root.join("dimension.aerd");
        let value = [b'A', b'E', b'R', b'D', b'0', b'0', b'0', b'1', dimension];
        match std::fs::read(&p) {
            Ok(b) if b == value => Ok(()),
            Ok(_) => Err(StorageError::Metadata),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                atomic_write(&self.root, &p, &value)
            }
            Err(e) => Err(e.into()),
        }
    }

    /// Whether a stopped world's custody must be recovered before any worker opens it.
    pub fn has_pending_transit(root: &Path) -> bool {
        root.join(OUT).exists() || root.join(IN).exists()
    }
    /// Follow the persistent custody chain without trusting paths from the network.
    pub fn traveler(&self, key: InventoryKey) -> Result<Option<Traveler>, StorageError> {
        let p = self.root.join(format!("traveler_{}.aetr", name(key)));
        if !p.exists() {
            return Ok(None);
        }
        let mut b = Vec::new();
        File::open(&p)?.take(4097).read_to_end(&mut b)?;
        if b.len() > 4096 {
            return Err(StorageError::Journal);
        }
        let t: Traveler = serde_json::from_slice(&b).map_err(|_| StorageError::Journal)?;
        if !valid(&t) {
            return Err(StorageError::Journal);
        }
        Ok(Some(t))
    }
    /// Execute one transfer off the simulation thread, with both stores leased and frozen.
    pub fn transit_to(
        &self,
        destination: &Self,
        key: InventoryKey,
        arrival: Traveler,
        source: &DurableBatch,
        target: &DurableBatch,
    ) -> Result<(), StorageError> {
        self.transit_inner(destination, Some(key), Some(arrival), source, target)
    }
    /// Entity/item custody uses the same two-world redo protocol, without a player redirect.
    pub fn transit_entity_to(
        &self,
        destination: &Self,
        source: &DurableBatch,
        target: &DurableBatch,
    ) -> Result<(), StorageError> {
        self.transit_inner(destination, None, None, source, target)
    }
    fn transit_inner(
        &self,
        destination: &Self,
        key: Option<InventoryKey>,
        arrival: Option<Traveler>,
        source: &DurableBatch,
        target: &DurableBatch,
    ) -> Result<(), StorageError> {
        if Self::has_pending_transit(&self.root) || Self::has_pending_transit(&destination.root) {
            return Err(StorageError::Journal);
        }
        let i = Intent {
            source: std::fs::canonicalize(&self.root)?,
            destination: std::fs::canonicalize(&destination.root)?,
            key,
            arrival,
            source_before: state_hash(self, key)?,
            destination_before: state_hash(destination, key)?,
        };
        let bytes = encode(&i, source, target)?;
        let (i, a, b) = decode(&bytes)?;
        self.validate_batch_documents(&a)?;
        destination.validate_batch_documents(&b)?;
        atomic_write(&self.root, &self.root.join(OUT), &bytes)?;
        atomic_write(&destination.root, &destination.root.join(IN), &bytes)?;
        apply(self, destination, &i, &a, &b)
    }
    /// Startup-only recovery, before opening any world workers. Paths must belong to the
    /// operator's validated catalog; an unrelated/newer snapshot is never overwritten.
    pub fn recover_transits(roots: &[PathBuf]) -> Result<(), StorageError> {
        let roots: Vec<_> = roots
            .iter()
            .filter(|p| p.exists())
            .map(std::fs::canonicalize)
            .collect::<Result<_, _>>()?;
        for root in &roots {
            let p = if root.join(OUT).exists() {
                root.join(OUT)
            } else if root.join(IN).exists() {
                root.join(IN)
            } else {
                continue;
            };
            let bytes = read(&p)?;
            let (i, a, b) = decode(&bytes)?;
            if !roots.contains(&i.source)
                || !roots.contains(&i.destination)
                || (root != &i.source && root != &i.destination)
            {
                return Err(StorageError::Metadata);
            }
            let source = Self::open_existing(&i.source)?;
            let destination = Self::open_existing(&i.destination)?;
            apply(&source, &destination, &i, &a, &b)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn inventory(count: u8) -> InventorySnapshot {
        let mut s = InventorySnapshot {
            slots: [StoredItem::default(); 36],
            armor: [StoredItem::default(); 4],
            hotbar: std::array::from_fn(|i| Some(i as u8)),
            selected: 0,
            vitals: Some(Vitals::default()),
        };
        if count > 0 {
            s.slots[0] = StoredItem {
                id: 264,
                count,
                ..Default::default()
            };
        }
        s
    }
    fn extra(key: InventoryKey) -> PlayerExtras {
        PlayerExtras {
            key,
            effects: vec![],
            experience: 123,
            enchanting_seed: 99,
            absorption: 0,
            absorption_debt: 0,
            fire_ticks: 0,
            station: None,
        }
    }
    #[test]
    fn every_interrupted_cross_world_phase_recovers_exactly_one_custody() {
        for stage in 0..=5 {
            let d = tempfile::tempdir().unwrap();
            let a = d.path().join("a");
            let b = d.path().join("b");
            let key = [0; 17];
            let source = ChunkStore::open(&a, 0).unwrap();
            let target = ChunkStore::open(&b, 0).unwrap();
            let mut source_state = SimulationSnapshot::default();
            source_state.players.push(extra(key));
            source
                .commit(&DurableBatch {
                    inventories: vec![(key, inventory(7))],
                    simulation: Some(source_state),
                    ..Default::default()
                })
                .unwrap();
            let before_a = state_hash(&source, Some(key)).unwrap();
            let before_b = state_hash(&target, Some(key)).unwrap();
            let source_batch = DurableBatch {
                inventories: vec![(key, inventory(0))],
                simulation: Some(SimulationSnapshot::default()),
                ..Default::default()
            };
            let mut dest_state = SimulationSnapshot::default();
            dest_state.players.push(extra(key));
            let target_batch = DurableBatch {
                inventories: vec![(key, inventory(7))],
                simulation: Some(dest_state),
                ..Default::default()
            };
            let intent = Intent {
                source: std::fs::canonicalize(&a).unwrap(),
                destination: std::fs::canonicalize(&b).unwrap(),
                key: Some(key),
                arrival: Some(Traveler {
                    world: "nether".into(),
                    survival: true,
                    position: [1.5, 4.0, 1.5],
                }),
                source_before: before_a,
                destination_before: before_b,
            };
            let bytes = encode(&intent, &source_batch, &target_batch).unwrap();
            atomic_write(&a, &a.join(OUT), &bytes).unwrap();
            if stage >= 1 {
                atomic_write(&b, &b.join(IN), &bytes).unwrap();
            }
            if stage >= 2 {
                source.commit(&source_batch).unwrap();
            }
            if stage >= 3 {
                target.commit(&target_batch).unwrap();
            }
            if stage >= 4 {
                remove(&b, IN).unwrap();
            }
            drop(source);
            drop(target);
            ChunkStore::recover_transits(&[a.clone(), b.clone()]).unwrap();
            let source = ChunkStore::open_existing(&a).unwrap();
            let target = ChunkStore::open_existing(&b).unwrap();
            assert_eq!(source.load_inventory(key).unwrap().unwrap(), inventory(0));
            assert_eq!(target.load_inventory(key).unwrap().unwrap(), inventory(7));
            assert!(source.load_simulation().unwrap().players.is_empty());
            assert_eq!(target.load_simulation().unwrap().players[0].experience, 123);
            assert_eq!(source.traveler(key).unwrap().unwrap().world, "nether");
            assert!(target.traveler(key).unwrap().is_none());
            assert!(!ChunkStore::has_pending_transit(&a));
            assert!(!ChunkStore::has_pending_transit(&b));
        }
    }
    #[test]
    fn corrupt_unconfigured_or_newer_destination_never_gets_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        let b = d.path().join("b");
        let key = [0; 17];
        let source = ChunkStore::open(&a, 0).unwrap();
        let target = ChunkStore::open(&b, 0).unwrap();
        let source_batch = DurableBatch {
            inventories: vec![(key, inventory(0))],
            simulation: Some(SimulationSnapshot::default()),
            ..Default::default()
        };
        let target_batch = DurableBatch {
            inventories: vec![(key, inventory(7))],
            simulation: Some(SimulationSnapshot::default()),
            ..Default::default()
        };
        let i = Intent {
            source: std::fs::canonicalize(&a).unwrap(),
            destination: std::fs::canonicalize(&b).unwrap(),
            key: Some(key),
            arrival: Some(Traveler {
                world: "nether".into(),
                survival: true,
                position: [1.0, 4.0, 1.0],
            }),
            source_before: state_hash(&source, Some(key)).unwrap(),
            destination_before: state_hash(&target, Some(key)).unwrap(),
        };
        let valid = encode(&i, &source_batch, &target_batch).unwrap();
        let mut broken = valid.clone();
        broken[20] ^= 1;
        assert!(decode(&broken).is_err());
        atomic_write(&a, &a.join(OUT), &valid).unwrap();
        drop(source);
        assert!(ChunkStore::recover_transits(std::slice::from_ref(&a)).is_err());
        target
            .commit(&DurableBatch {
                inventories: vec![(key, inventory(3))],
                ..Default::default()
            })
            .unwrap();
        drop(target);
        assert!(ChunkStore::recover_transits(&[a, b.clone()]).is_err());
        assert_eq!(
            ChunkStore::open_existing(&b)
                .unwrap()
                .load_inventory(key)
                .unwrap()
                .unwrap()
                .slots[0]
                .count,
            3
        );
    }
    #[test]
    fn dimensions_bind_once_and_backups_include_departure_routes() {
        let d = tempfile::tempdir().unwrap();
        let source = ChunkStore::open(&d.path().join("a"), 0).unwrap();
        let destination = ChunkStore::open(&d.path().join("b"), 0).unwrap();
        let key = [0; 17];
        source.bind_dimension(0).unwrap();
        assert!(source.bind_dimension(1).is_err());
        destination.bind_dimension(1).unwrap();
        let a = DurableBatch {
            inventories: vec![(key, inventory(0))],
            simulation: Some(SimulationSnapshot::default()),
            ..Default::default()
        };
        let b = DurableBatch {
            inventories: vec![(key, inventory(7))],
            simulation: Some(SimulationSnapshot::default()),
            ..Default::default()
        };
        source
            .transit_to(
                &destination,
                key,
                Traveler {
                    world: "nether".into(),
                    survival: true,
                    position: [1.0, 4.0, 1.0],
                },
                &a,
                &b,
            )
            .unwrap();
        source.backup_command("create").unwrap();
        let root = source.root.with_extension("backups");
        let backup = std::fs::read_dir(root)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(backup.join("dimension.aerd").is_file());
        assert!(
            backup
                .join(format!("traveler_{}.aetr", name(key)))
                .is_file()
        );
    }
}
