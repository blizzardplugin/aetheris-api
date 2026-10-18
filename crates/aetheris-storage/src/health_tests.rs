//! Saúde decimal precisa sobreviver tanto ao save direto quanto à recuperação do journal.
use super::*;
fn inventory(value: f32) -> InventorySnapshot {
    let mut vitals = Vitals::default();
    assert!(vitals.set_health(value));
    InventorySnapshot {
        slots: [StoredItem::default(); 36],
        armor: [StoredItem::default(); 4],
        hotbar: [None; 9],
        selected: 0,
        vitals: Some(vitals),
    }
}
fn entity() -> StoredEntity {
    let mut e:StoredEntity=serde_json::from_value(serde_json::json!({"id":(1u64<<63),"kind":11,"position":[0.5,4.0,0.5],"motion":[0.0,0.0,0.0],"health":10,"age":0,"item":{"id":0,"count":0,"data":0},"owner":0,"delay":0})).unwrap();
    assert!(e.set_health(9.125));
    e
}
#[test]
fn fractional_health_inventory_and_redo_recovery_are_exact() {
    let dir = tempfile::tempdir().unwrap();
    let store = ChunkStore::open(dir.path(), 0).unwrap();
    let key = [0u8; 17];
    let snapshot = inventory(19.9375);
    store.save_inventory(key, &snapshot).unwrap();
    assert_eq!(store.load_inventory(key).unwrap().unwrap(), snapshot);
    let bytes = std::fs::read(
        dir.path()
            .join("players")
            .join(format!("{}.aein", "00".repeat(17))),
    )
    .unwrap();
    assert_eq!(&bytes[..8], b"AEIN0009");
    let state = SimulationSnapshot {
        entities: vec![entity()],
        ..Default::default()
    };
    assert!(state.valid());
    let batch = DurableBatch {
        inventories: vec![(key, snapshot.clone())],
        simulation: Some(state.clone()),
        ..Default::default()
    };
    let bytes = batch.encode().unwrap();
    assert_eq!(&bytes[..8], b"AETX0009");
    let recovered = DurableBatch::decode(&bytes).unwrap();
    assert_eq!(recovered.inventories[0].1, snapshot);
    // Simula interrupção após fsync do redo, antes da publicação dos destinos.
    std::fs::write(dir.path().join("pending.aetx"), bytes).unwrap();
    drop(store);
    let store = ChunkStore::open_existing(dir.path()).unwrap();
    assert_eq!(store.load_inventory(key).unwrap().unwrap(), snapshot);
    assert_eq!(store.load_simulation().unwrap(), state);
    assert!(!dir.path().join("pending.aetx").exists());
}
#[test]
fn fractional_simulation_rejects_crc_valid_downgrade() {
    let s = SimulationSnapshot {
        entities: vec![entity()],
        ..Default::default()
    };
    let mut bytes = s.encode().unwrap();
    assert_eq!(&bytes[..8], b"AESM0015");
    assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), s);
    bytes[..8].copy_from_slice(b"AESM0014");
    let n = bytes.len() - 4;
    let crc = crc32fast::hash(&bytes[..n]);
    bytes[n..].copy_from_slice(&crc.to_be_bytes());
    assert!(SimulationSnapshot::decode(&bytes).is_err());
}
#[test]
fn zero_dead_health_is_canonical_and_old_integer_saves_stay_readable() {
    let mut v = Vitals::default();
    assert!(!v.set_health(f32::NAN));
    assert!(!v.set_health(-1.0));
    assert_eq!(v.precise_health(), 20.0);
    v.health = 0;
    v.health_debt = 1;
    assert!(!v.valid());
    let dir = tempfile::tempdir().unwrap();
    let store = ChunkStore::open(dir.path(), 0).unwrap();
    let snapshot = inventory(17.0);
    store.save_inventory([0; 17], &snapshot).unwrap();
    let bytes = std::fs::read(
        dir.path()
            .join("players")
            .join(format!("{}.aein", "00".repeat(17))),
    )
    .unwrap();
    assert_eq!(&bytes[..8], b"AEIN0002");
    assert_eq!(store.load_inventory([0; 17]).unwrap().unwrap(), snapshot);
}

#[test]
fn resting_bat_requires_v15_even_without_fractional_health() {
    let mut e = entity();
    e.kind = 19;
    e.set_health(6.0);
    e.mob = Some(MobState {
        resting: true,
        ..Default::default()
    });
    let state = SimulationSnapshot {
        entities: vec![e],
        ..Default::default()
    };
    assert!(state.valid());
    let mut bytes = state.encode().unwrap();
    assert_eq!(&bytes[..8], b"AESM0015");
    assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
    bytes[..8].copy_from_slice(b"AESM0014");
    let end = bytes.len() - 4;
    let crc = crc32fast::hash(&bytes[..end]);
    bytes[end..].copy_from_slice(&crc.to_be_bytes());
    assert!(SimulationSnapshot::decode(&bytes).is_err());
    let mut invalid = state;
    invalid.entities[0].kind = 11;
    assert!(!invalid.valid());
}
