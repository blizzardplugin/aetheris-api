use super::*;
use aetheris_storage::{BlockContainer, ContainerKind, StoredEntity, StoredItem};
use aetheris_world::{Block, COLUMNS_BYTES};
use rusty_leveldb::{DB, Options as DbOptions};

#[derive(Clone)]
enum N {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Text(String),
    Bytes(Vec<u8>),
    Ints(Vec<i32>),
    List(u8, Vec<N>),
    Compound(Vec<(String, N)>),
}
impl N {
    fn kind(&self) -> u8 {
        match self {
            Self::Byte(_) => 1,
            Self::Short(_) => 2,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::Float(_) => 5,
            Self::Double(_) => 6,
            Self::Bytes(_) => 7,
            Self::Text(_) => 8,
            Self::List(..) => 9,
            Self::Compound(_) => 10,
            Self::Ints(_) => 11,
        }
    }
    fn string(s: &str, le: bool, out: &mut Vec<u8>) {
        let n = s.len() as u16;
        out.extend(if le { n.to_le_bytes() } else { n.to_be_bytes() });
        out.extend(s.as_bytes());
    }
    fn int(n: i32, le: bool, out: &mut Vec<u8>) {
        out.extend(if le { n.to_le_bytes() } else { n.to_be_bytes() });
    }
    fn payload(&self, le: bool, out: &mut Vec<u8>) {
        match self {
            Self::Byte(n) => out.push(*n as u8),
            Self::Short(n) => out.extend(if le { n.to_le_bytes() } else { n.to_be_bytes() }),
            Self::Int(n) => Self::int(*n, le, out),
            Self::Long(n) => out.extend(if le { n.to_le_bytes() } else { n.to_be_bytes() }),
            Self::Float(n) => Self::Int(n.to_bits() as i32).payload(le, out),
            Self::Double(n) => Self::Long(n.to_bits() as i64).payload(le, out),
            Self::Text(s) => Self::string(s, le, out),
            Self::Bytes(b) => {
                Self::int(b.len() as i32, le, out);
                out.extend(b);
            }
            Self::Ints(v) => {
                Self::int(v.len() as i32, le, out);
                for n in v {
                    Self::int(*n, le, out);
                }
            }
            Self::List(k, v) => {
                out.push(*k);
                Self::int(v.len() as i32, le, out);
                for n in v {
                    assert_eq!(n.kind(), *k);
                    n.payload(le, out);
                }
            }
            Self::Compound(v) => {
                for (k, n) in v {
                    out.push(n.kind());
                    Self::string(k, le, out);
                    n.payload(le, out);
                }
                out.push(0);
            }
        }
    }
    fn bytes(&self, le: bool) -> Vec<u8> {
        let mut out = vec![self.kind(), 0, 0];
        self.payload(le, &mut out);
        out
    }
}
fn c(fields: Vec<(&str, N)>) -> N {
    N::Compound(fields.into_iter().map(|(k, v)| (k.into(), v)).collect())
}
fn s(v: &str) -> N {
    N::Text(v.into())
}
fn metadata() -> N {
    c(vec![
        ("RandomSeed", N::Long(19)),
        ("SpawnX", N::Int(0)),
        ("SpawnY", N::Int(4)),
        ("SpawnZ", N::Int(0)),
        ("Time", N::Long(25000)),
        ("raining", N::Byte(1)),
        ("rainTime", N::Int(1200)),
    ])
}
fn write_metadata(root: &Path, format: Format) {
    let data = metadata();
    if format == Format::Anvil {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder
            .write_all(&c(vec![("Data", data)]).bytes(false))
            .unwrap();
        fs::write(root.join("level.dat"), encoder.finish().unwrap()).unwrap();
    } else {
        let bytes = data.bytes(true);
        let mut header = 3u32.to_le_bytes().to_vec();
        header.extend((bytes.len() as u32).to_le_bytes());
        header.extend(bytes);
        fs::write(root.join("level.dat"), header).unwrap();
    }
}
fn tile() -> N {
    c(vec![
        ("id", s("Chest")),
        ("x", N::Int(2)),
        ("y", N::Int(4)),
        ("z", N::Int(2)),
        (
            "Items",
            N::List(
                10,
                vec![c(vec![
                    ("Slot", N::Byte(3)),
                    ("id", N::Short(264)),
                    ("Count", N::Byte(2)),
                    ("Damage", N::Short(0)),
                    (
                        "tag",
                        c(vec![(
                            "display",
                            c(vec![("Name", s("Diamante brasileiro"))]),
                        )]),
                    ),
                ])],
            ),
        ),
    ])
}
fn entity() -> N {
    c(vec![
        ("id", s("Sheep")),
        (
            "Pos",
            N::List(6, vec![N::Double(5.5), N::Double(4.), N::Double(5.5)]),
        ),
        ("Motion", N::List(6, vec![N::Double(0.); 3])),
        ("Rotation", N::List(5, vec![N::Float(180.), N::Float(0.)])),
        ("Health", N::Short(8)),
        ("Age", N::Int(-120)),
        ("Color", N::Byte(6)),
        ("Sheared", N::Byte(1)),
    ])
}
fn tick() -> N {
    c(vec![
        ("x", N::Int(8)),
        ("y", N::Int(4)),
        ("z", N::Int(8)),
        ("i", N::Int(8)),
        ("t", N::Int(500)),
    ])
}
fn chunk() -> Chunk {
    let mut chunk = Chunk::flat(ChunkPos { x: 0, z: 0 });
    chunk.set_block(2, 4, 2, Block { id: 54, data: 2 }).unwrap();
    chunk.set_block(8, 4, 8, Block { id: 8, data: 0 }).unwrap();
    chunk
}
fn anvil(root: &Path, entities: Vec<N>, tiles: Vec<N>, ticks: Vec<N>) {
    write_metadata(root, Format::Anvil);
    fs::create_dir(root.join("region")).unwrap();
    let chunk = chunk();
    let mut blocks = vec![0; 4096];
    let mut data = vec![0; 2048];
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                let b = chunk.block(x, y, z).unwrap();
                let i = (usize::from(y) << 8) | (usize::from(z) << 4) | usize::from(x);
                blocks[i] = b.id;
                data[i / 2] |= b.data << (4 * (i % 2));
            }
        }
    }
    let section = c(vec![
        ("Y", N::Byte(0)),
        ("Blocks", N::Bytes(blocks)),
        ("Data", N::Bytes(data)),
        ("SkyLight", N::Bytes(vec![255; 2048])),
        ("BlockLight", N::Bytes(vec![0; 2048])),
    ]);
    let nbt = c(vec![(
        "Level",
        c(vec![
            ("xPos", N::Int(0)),
            ("zPos", N::Int(0)),
            ("HeightMap", N::Ints(vec![5; 256])),
            ("BiomeColors", N::Ints(vec![0x7f85b24a; 256])),
            ("Sections", N::List(10, vec![section])),
            ("Entities", N::List(10, entities)),
            ("TileEntities", N::List(10, tiles)),
            ("TileTicks", N::List(10, ticks)),
            ("TerrainPopulated", N::Byte(1)),
        ]),
    )])
    .bytes(false);
    let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    zip.write_all(&nbt).unwrap();
    let zip = zip.finish().unwrap();
    let size = zip.len() + 5;
    let sectors = size.div_ceil(4096);
    let mut file = vec![0; 8192 + sectors * 4096];
    file[2] = 2;
    file[3] = sectors as u8;
    file[8192..8196].copy_from_slice(&((zip.len() + 1) as u32).to_be_bytes());
    file[8196] = 2;
    file[8197..8197 + zip.len()].copy_from_slice(&zip);
    fs::write(root.join("region/r.0.0.mca"), file).unwrap();
}
fn leveldb(root: &Path, entities: Vec<N>, tiles: Vec<N>, ticks: Vec<N>) {
    write_metadata(root, Format::Leveldb);
    let mut db = DB::open(root.join("db"), DbOptions::default()).unwrap();
    let mut key = vec![0; 8];
    key.push(b'v');
    db.put(&key, &[2]).unwrap();
    key[8] = b'0';
    db.put(&key, &chunk().columns()[..COLUMNS_BYTES - 4])
        .unwrap();
    for (tag, values) in [(b'2', entities), (b'1', tiles), (b'3', ticks)] {
        if !values.is_empty() {
            key[8] = tag;
            let bytes: Vec<_> = values.iter().flat_map(|t| t.bytes(true)).collect();
            db.put(&key, &bytes).unwrap();
        }
    }
    db.flush().unwrap();
    db.close().unwrap();
}
fn opts(source: &Path, destination: &Path, format: Format) -> Options {
    Options {
        source: source.into(),
        destination: destination.into(),
        format,
        check_only: false,
        identities: BTreeMap::new(),
        players: None,
        plugin_data: None,
        limits: Limits::default(),
    }
}
fn source(temp: &Path) -> PathBuf {
    let p = temp.join("source");
    fs::create_dir(&p).unwrap();
    p
}
fn assert_world(report: &Report) {
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let p = ChunkPos { x: 0, z: 0 };
    assert_eq!(
        store.load(p).unwrap().unwrap().block(2, 4, 2).unwrap(),
        Block { id: 54, data: 2 }
    );
    let c = store.load_containers(p).unwrap();
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].items[3].id, 264);
    assert_eq!(c[0].items[3].count, 2);
    assert_eq!(&c[0].items[3].name[..19], b"Diamante brasileiro");
    let sim = store.load_simulation().unwrap();
    assert_eq!(sim.entities[0].kind, 13);
    assert_eq!(sim.entities[0].animal.unwrap().growth_ticks, 120);
    assert_eq!(
        sim.entities[0].mob.as_ref().unwrap().fleece.unwrap().color,
        6
    );
    assert_eq!(sim.time, 1000);
    assert_eq!(sim.weather.unwrap().kind, 1);
    assert_eq!(sim.scheduled_ticks[0].ticks, 500);
    assert_eq!(
        &fs::read(report.world.join("simulation.aesm")).unwrap()[..8],
        b"AESM0011"
    );
    store.check_integrity().unwrap();
}
#[test]
fn anvil_entities_containers_ticks_metadata_and_archive_roundtrip() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![entity()], vec![tile()], vec![tick()]);
    let before = inventory(&src, &Limits::default()).unwrap();
    let report = migrate(&opts(&src, &temp.path().join("converted"), Format::Anvil)).unwrap();
    assert!(report.published);
    assert_eq!(
        (
            report.chunks,
            report.entities,
            report.containers,
            report.ticks
        ),
        (1, 1, 1, 1)
    );
    assert_eq!(report.seed, 19);
    assert_world(&report);
    assert_eq!(inventory(&src, &Limits::default()).unwrap(), before);
    assert_eq!(
        report.archive,
        inventory(&temp.path().join("converted/archive"), &Limits::default()).unwrap()
    );
    assert!(migrate(&opts(&src, &temp.path().join("converted"), Format::Anvil)).is_err());
}
#[test]
fn leveldb_entities_containers_ticks_metadata_and_archive_roundtrip() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    leveldb(&src, vec![entity()], vec![tile()], vec![tick()]);
    let before = inventory(&src, &Limits::default()).unwrap();
    let report = migrate(&opts(&src, &temp.path().join("converted"), Format::Leveldb)).unwrap();
    assert_world(&report);
    assert_eq!(inventory(&src, &Limits::default()).unwrap(), before);
}
#[test]
fn check_runs_full_conversion_without_publishing() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![entity()], vec![tile()], vec![tick()]);
    let mut opt = opts(&src, &temp.path().join("checked"), Format::Anvil);
    opt.check_only = true;
    let report = migrate(&opt).unwrap();
    assert!(!report.published);
    assert_eq!(report.entities, 1);
    assert!(!opt.destination.exists());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
}
#[test]
fn unsupported_tiles_unknown_fields_and_tick_limits_never_publish() {
    for bad in 0..5 {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        let mut tiles = vec![tile()];
        let mut entities = vec![entity()];
        let mut ticks = vec![tick()];
        if bad == 0
            && let N::Compound(v) = &mut tiles[0]
        {
            v[0].1 = s("Sign");
        }
        if bad == 1
            && let N::Compound(v) = &mut tiles[0]
        {
            v.push(("BurnTime".into(), N::Int(-1)));
        }
        if bad == 2
            && let N::Compound(v) = &mut ticks[0]
        {
            v[4].1 = N::Int(1_728_001);
        }
        if bad == 3
            && let N::Compound(v) = &mut entities[0]
        {
            v[0].1 = s("EnderDragon");
        }
        if bad == 4 {
            tiles.push(tile());
        }
        anvil(&src, entities, tiles, ticks);
        let before = inventory(&src, &Limits::default()).unwrap();
        let opt = opts(&src, &temp.path().join("bad"), Format::Anvil);
        assert!(migrate(&opt).is_err(), "case {bad}");
        assert!(!opt.destination.exists());
        assert_eq!(inventory(&src, &Limits::default()).unwrap(), before);
    }
}
#[test]
fn native_upgrade_preserves_old_state_items_chunks_metadata_and_unknown_files() {
    for modern in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        let p = ChunkPos { x: 0, z: 0 };
        let store = ChunkStore::open(&src, 7).unwrap();
        let mut c = BlockContainer::empty([2, 4, 2], ContainerKind::Chest);
        c.items[1] = StoredItem {
            id: 264,
            count: 7,
            ..Default::default()
        };
        let e = StoredEntity {
            health_debt: 0,
            id: (1 << 63) + 1,
            kind: 13,
            position: [5., 4., 5.],
            motion: [0.; 3],
            health: 8,
            age: 0,
            item: StoredItem::default(),
            experience: None,
            owner: 0,
            portal_cooldown: 0,
            owner_key: None,
            delay: 0,
            hurt_ticks: 0,
            effects: Vec::new(),
            fire_ticks: 0,
            flags: 0,
            animal: None,
            armor: Default::default(),
            vehicle: None,
            mob: None,
        };
        let mut sim = SimulationSnapshot {
            entities: vec![e],
            ..Default::default()
        };
        if modern {
            sim.documents.books.push(aetheris_storage::BookDocument {
                id: 1,
                owner: [0; 17],
                author: "Brasil".into(),
                title: "Migração".into(),
                pages: vec!["Preservar integralmente".into()],
                signed: true,
                generation: 0,
                revision: 2,
            });
            sim.documents.maps.push(aetheris_storage::MapDocument {
                dimension: None,
                locked: false,
                id: 2,
                center: [0, 0],
                scale: 1,
                pixels: vec![0x123456ff; 16384],
                cursor: 27,
            });
            sim.signs.push(aetheris_storage::StoredSign {
                position: [3, 4, 3],
                block: 63,
                lines: ["Brasil".into(), "".into(), "".into(), "".into()],
            });
            c.items[2] = StoredItem {
                id: 340,
                count: 1,
                ..Default::default()
            };
            c.items[2].properties.book_id = 1;
            c.items[2].properties.book_revision = 2;
            c.items[3] = StoredItem {
                id: 358,
                count: 1,
                ..Default::default()
            };
            c.items[3].properties.map_id = 2;
            c.items[4] = StoredItem {
                id: 299,
                count: 1,
                repair_cost: 7,
                ..Default::default()
            };
            c.items[4].properties.color = Some(0x123456);
            assert!(c.items[4].properties.set_lore("Engenharia brasileira"));
        }
        let expected = c.clone();
        store
            .commit(&DurableBatch {
                chunks: vec![chunk()],
                containers: vec![(p, vec![c])],
                simulation: Some(sim.clone()),
                ..Default::default()
            })
            .unwrap();
        drop(store);
        fs::write(src.join("operador.txt"), b"preservar").unwrap();
        let before = inventory(&src, &Limits::default()).unwrap();
        let report = migrate(&opts(&src, &temp.path().join("upgraded"), Format::Aetheris)).unwrap();
        let new = ChunkStore::open_existing(&report.world).unwrap();
        assert_eq!(new.load_simulation().unwrap(), sim);
        assert_eq!(new.load_containers(p).unwrap(), vec![expected]);
        assert_eq!(
            &fs::read(report.world.join("simulation.aesm")).unwrap()[..8],
            b"AESM0010"
        );
        assert_eq!(
            fs::read(report.world.join("operador.txt")).unwrap(),
            b"preservar"
        );
        assert_eq!(inventory(&src, &Limits::default()).unwrap(), before);
    }
}
#[test]
fn native_in_use_corruption_and_incomplete_markers_fail_closed() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    let store = ChunkStore::open(&src, 0).unwrap();
    let opt = opts(&src, &temp.path().join("out"), Format::Aetheris);
    assert!(matches!(
        migrate(&opt),
        Err(Error::Storage(aetheris_storage::StorageError::Locked))
    ));
    drop(store);
    fs::write(src.join("simulation.aesm"), b"bad checksum").unwrap();
    assert!(migrate(&opt).is_err());
    assert!(!opt.destination.exists());
    fs::write(src.join("MIGRATION_INCOMPLETE"), b"incomplete").unwrap();
    assert!(ChunkStore::open_existing(&src).is_err());
}
#[test]
fn overlap_existing_empty_destination_and_quotas_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![], vec![], vec![]);
    for dest in [src.clone(), src.join("inside")] {
        assert!(migrate(&opts(&src, &dest, Format::Anvil)).is_err());
    }
    let dest = temp.path().join("out");
    fs::create_dir(&dest).unwrap();
    assert!(migrate(&opts(&src, &dest, Format::Anvil)).is_err());
    fs::remove_dir(&dest).unwrap();
    let mut opt = opts(&src, &dest, Format::Anvil);
    opt.limits.source_bytes = 16;
    assert!(migrate(&opt).is_err());
    assert!(!dest.exists());
}
#[cfg(unix)]
#[test]
fn source_symlinks_and_destination_symlink_parents_cannot_escape() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![], vec![], vec![]);
    std::os::unix::fs::symlink("/etc/passwd", src.join("leak")).unwrap();
    let opt = opts(&src, &temp.path().join("out"), Format::Anvil);
    assert!(migrate(&opt).is_err());
    fs::remove_file(src.join("leak")).unwrap();
    std::os::unix::fs::symlink(&src, temp.path().join("link")).unwrap();
    assert!(migrate(&opts(&src, &temp.path().join("link/nested"), Format::Anvil)).is_err());
}
#[test]
fn nbt_endianness_concatenated_roots_duplicates_and_nonfinite_values() {
    let n = c(vec![
        ("name", s("Brasil")),
        ("double", N::Double(-3.5)),
        ("short", N::Short(412)),
    ]);
    for le in [false, true] {
        let mut raw = n.bytes(le);
        raw.extend(n.bytes(le));
        assert_eq!(parse_many(&raw, le).unwrap().len(), 2);
        assert!(parse(&raw).is_err());
    }
    let duplicate = c(vec![("x", N::Int(1)), ("x", N::Int(2))]);
    assert!(parse_many(&duplicate.bytes(true), true).is_err());
    assert!(nbt::number(&Tag::Float(f32::NAN)).is_err());
}
#[test]
fn item_tags_equipment_identity_and_catalog_are_validated() {
    let base = c(vec![
        ("id", N::Short(276)),
        ("Count", N::Byte(1)),
        ("Damage", N::Short(4)),
        (
            "tag",
            c(vec![(
                "ench",
                N::List(10, vec![c(vec![("id", N::Short(9)), ("lvl", N::Short(3))])]),
            )]),
        ),
    ]);
    let raw = base.bytes(false);
    let tag = parse(&raw).unwrap();
    let item = convert::item(&tag, &mut SimulationSnapshot::default(), &BTreeMap::new()).unwrap();
    assert_eq!(item.enchantments[9], 3);
    for id in [511, 999] {
        let bad = c(vec![("id", N::Short(id)), ("Count", N::Byte(1))]).bytes(false);
        assert!(
            convert::item(
                &parse(&bad).unwrap(),
                &mut SimulationSnapshot::default(),
                &BTreeMap::new()
            )
            .is_err()
        );
    }
}

#[test]
fn native_headers_one_to_eight_upgrade_without_changing_state() {
    for version in b'1'..=b'8' {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        let store = ChunkStore::open(&src, 4).unwrap();
        let state = SimulationSnapshot::default();
        store
            .commit(&DurableBatch {
                simulation: Some(state.clone()),
                ..Default::default()
            })
            .unwrap();
        drop(store);
        let path = src.join("simulation.aesm");
        let mut bytes = fs::read(&path).unwrap();
        bytes[7] = version;
        let n = bytes.len() - 4;
        let crc = crc32fast::hash(&bytes[..n]);
        bytes[n..].copy_from_slice(&crc.to_be_bytes());
        fs::write(&path, &bytes).unwrap();
        let report = migrate(&opts(&src, &temp.path().join("out"), Format::Aetheris)).unwrap();
        assert_eq!(
            ChunkStore::open_existing(&report.world)
                .unwrap()
                .load_simulation()
                .unwrap(),
            state
        );
        assert_eq!(fs::read(path).unwrap(), bytes);
    }
}
#[test]
fn pending_redo_journal_recovers_only_the_copy_and_counts_recovered_chunks() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    drop(ChunkStore::open(&src, 3).unwrap());
    let state = SimulationSnapshot::default();
    let payload = serde_json::to_vec(&state).unwrap();
    let mut sim = b"AESM0001".to_vec();
    sim.extend((payload.len() as u32).to_be_bytes());
    sim.extend(payload);
    sim.extend(crc32fast::hash(&sim).to_be_bytes());
    let p = ChunkPos { x: 0, z: 0 };
    let mut journal = b"AETX0002".to_vec();
    journal.extend(1u32.to_be_bytes());
    journal.extend(p.x.to_be_bytes());
    journal.extend(p.z.to_be_bytes());
    journal.extend(chunk().columns());
    journal.extend(0u32.to_be_bytes());
    journal.extend(0u32.to_be_bytes());
    journal.extend((sim.len() as u32).to_be_bytes());
    journal.extend(sim);
    journal.extend(crc32fast::hash(&journal).to_be_bytes());
    fs::write(src.join("pending.aetx"), &journal).unwrap();
    let report = migrate(&opts(&src, &temp.path().join("out"), Format::Aetheris)).unwrap();
    assert_eq!(report.chunks, 1);
    assert_eq!(fs::read(src.join("pending.aetx")).unwrap(), journal);
    assert!(!report.world.join("pending.aetx").exists());
    assert!(
        ChunkStore::open_existing(&report.world)
            .unwrap()
            .load(p)
            .unwrap()
            .is_some()
    );
    assert!(!src.join("chunk_0_0.aech").exists());
}
#[test]
fn signs_and_note_tiles_activate_and_nbt_rejects_mismatched_blocks() {
    let mut chunk = chunk();
    chunk.set_block(3, 4, 2, Block { id: 63, data: 0 }).unwrap();
    chunk.set_block(4, 4, 2, Block { id: 25, data: 0 }).unwrap();
    let raw = c(vec![
        ("id", s("Sign")),
        ("x", N::Int(3)),
        ("y", N::Int(4)),
        ("z", N::Int(2)),
        ("Text1", s("Brasil")),
    ])
    .bytes(false);
    let note = c(vec![
        ("id", s("Music")),
        ("x", N::Int(4)),
        ("y", N::Int(4)),
        ("z", N::Int(2)),
        ("note", N::Byte(12)),
    ])
    .bytes(false);
    let mut state = SimulationSnapshot::default();
    assert!(
        convert::containers(
            &[parse(&raw).unwrap(), parse(&note).unwrap()],
            &chunk,
            &mut state,
            &BTreeMap::new()
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(state.signs[0].lines[0], "Brasil");
    assert_eq!(state.circuits[0].input, 12);
    assert!(state.valid());
}
#[test]
fn enderman_and_tamed_horse_keep_exclusive_custody() {
    let mut end = entity();
    if let N::Compound(fields) = &mut end {
        fields.retain(|(n, _)| !matches!(n.as_str(), "Color" | "Sheared" | "Age"));
        fields[0].1 = s("Enderman");
        fields.push(("carried".into(), N::Short(12)));
        fields.push(("carriedData".into(), N::Short(1)));
    }
    let raw = end.bytes(false);
    let mut state = SimulationSnapshot::default();
    convert::entities(
        &[parse(&raw).unwrap()],
        ChunkPos { x: 0, z: 0 },
        &mut state,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(
        state.entities[0].mob.as_ref().unwrap().carried,
        Some([12, 1])
    );
    let mut horse = end;
    if let N::Compound(fields) = &mut horse {
        fields.retain(|(n, _)| !n.starts_with("carried"));
        fields[0].1 = s("Horse");
        fields.push(("OwnerUUID".into(), s("dono")));
        fields.push(("Saddle".into(), N::Byte(1)));
        fields.push((
            "SaddleItem".into(),
            c(vec![("id", N::Short(329)), ("Count", N::Byte(1))]),
        ));
    }
    let raw = horse.bytes(false);
    assert!(
        convert::entities(
            &[parse(&raw).unwrap()],
            ChunkPos { x: 0, z: 0 },
            &mut state,
            &BTreeMap::new()
        )
        .is_err()
    );
    let map = BTreeMap::from([("dono".into(), [0; 17])]);
    convert::entities(
        &[parse(&raw).unwrap()],
        ChunkPos { x: 0, z: 0 },
        &mut state,
        &map,
    )
    .unwrap();
    assert_eq!(
        state.entities[1]
            .mob
            .as_ref()
            .unwrap()
            .equipment
            .as_ref()
            .unwrap()
            .saddle
            .id,
        329
    );
    assert!(state.valid());
}

#[test]
fn active_player_records_and_extra_dimensions_cannot_disappear_into_an_archive() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    leveldb(&src, vec![], vec![], vec![]);
    {
        let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
        db.put(b"~local_player", b"unmapped player state").unwrap();
        db.close().unwrap();
    }
    let opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
    assert!(migrate(&opt).is_err());
    assert!(!opt.destination.exists());
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![], vec![], vec![]);
    fs::create_dir(src.join("DIM-1")).unwrap();
    fs::write(src.join("DIM-1/level.dat"), b"dimension").unwrap();
    assert!(matches!(
        migrate(&opts(&src, &temp.path().join("out"), Format::Anvil)),
        Err(Error::Unsupported(_))
    ));
}

fn historical_item(slot: i8, id: i16, tag: Option<N>) -> N {
    let mut fields = vec![
        ("Slot", N::Byte(slot)),
        ("id", N::Short(id)),
        ("Count", N::Byte(1)),
        ("Damage", N::Short(0)),
    ];
    if let Some(tag) = tag {
        fields.push(("tag", tag));
    }
    c(fields)
}
fn write_php_profile(path: &Path, inventory: Vec<N>) {
    let profile = c(vec![
        ("Inventory", N::List(10, inventory)),
        ("SelectedInventorySlot", N::Int(0)),
        ("Health", N::Short(17)),
        ("foodLevel", N::Int(15)),
        ("foodSaturationLevel", N::Float(3.5)),
        ("foodExhaustionLevel", N::Float(1.25)),
        ("XpTotal", N::Int(42)),
        ("XpSeed", N::Int(12345)),
    ]);
    let mut zip = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    zip.write_all(&profile.bytes(false)).unwrap();
    fs::write(path, zip.finish().unwrap()).unwrap();
}
#[test]
fn php_profile_true_slots_armor_xp_plugin_data_and_opaque_nbt_are_active_not_just_archived() {
    let t = tempfile::tempdir().unwrap();
    let src = source(t.path());
    anvil(&src, vec![], vec![], vec![]);
    let players = t.path().join("players");
    fs::create_dir(&players).unwrap();
    let extra = c(vec![
        ("RepairCost", N::Int(7)),
        ("PluginOwner", s("Brasil")),
        (
            "display",
            c(vec![
                ("Name", s("Espada")),
                ("Lore", N::List(8, vec![s("Linha")])),
                ("PluginColor", N::Int(9)),
            ]),
        ),
    ]);
    let real = historical_item(9, 267, Some(extra.clone()));
    let mut mirror = historical_item(0, 267, Some(extra));
    if let N::Compound(f) = &mut mirror {
        f.push(("TrueSlot".into(), N::Byte(0)));
    }
    write_php_profile(
        &players.join("cliente.dat"),
        vec![mirror, real, historical_item(100, 310, None)],
    );
    let plugins = t.path().join("plugins");
    fs::create_dir_all(plugins.join("Slapper")).unwrap();
    fs::write(plugins.join("Slapper/config.yml"), b"cooldown: 1\n").unwrap();
    let key = [0x11; 17];
    let mut key = key;
    key[0] = 1;
    let mut opt = opts(&src, &t.path().join("out"), Format::Anvil);
    opt.players = Some(players.clone());
    opt.plugin_data = Some(plugins.clone());
    opt.identities.insert("Cliente".into(), key);
    let report = migrate(&opt).unwrap();
    assert_eq!((report.players, report.plugin_files), (1, 1));
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let inv = store.load_inventory(key).unwrap().unwrap();
    assert_eq!(inv.slots[0].id, 267);
    assert_eq!(inv.slots[0].repair_cost, 7);
    assert_eq!(inv.hotbar[0], Some(0));
    assert_eq!(inv.armor[0].id, 310);
    assert!(inv.slots[0].properties.opaque_len > 0);
    assert!(inv.slots[1..].iter().all(|i| i.id == 0));
    assert_eq!(inv.vitals.unwrap().saturation, 350);
    let state = store.load_simulation().unwrap();
    assert_eq!(state.players[0].experience, 42);
    assert_eq!(state.players[0].enchanting_seed, 12345);
    assert_eq!(state.legacy.plugins[0].bytes, b"cooldown: 1\n");
    assert_eq!(
        fs::read(opt.destination.join("archive/players/cliente.dat")).unwrap(),
        fs::read(players.join("cliente.dat")).unwrap()
    );
    assert_eq!(
        &fs::read(report.world.join("simulation.aesm")).unwrap()[..8],
        b"AESM0011"
    );
    store.check_integrity().unwrap();
}
#[test]
fn historical_players_without_identity_or_with_conflicting_mirrors_never_publish() {
    let t = tempfile::tempdir().unwrap();
    let src = source(t.path());
    anvil(&src, vec![], vec![], vec![]);
    fs::create_dir(src.join("players")).unwrap();
    let real = historical_item(9, 264, None);
    let mut mirror = historical_item(0, 265, None);
    if let N::Compound(v) = &mut mirror {
        v.push(("TrueSlot".into(), N::Byte(0)));
    }
    write_php_profile(&src.join("players/cliente.dat"), vec![mirror, real]);
    let mut opt = opts(&src, &t.path().join("out"), Format::Anvil);
    assert!(matches!(migrate(&opt), Err(Error::Unsupported(_))));
    assert!(!opt.destination.exists());
    opt.identities.insert("cliente".into(), [0; 17]);
    assert!(migrate(&opt).is_err());
    assert!(!opt.destination.exists());
}
#[test]
fn slapper_api_two_npcs_preserve_skin_names_rotation_commands_and_inventory() {
    for format in [Format::Anvil, Format::Leveldb] {
        let t = tempfile::tempdir().unwrap();
        let src = source(t.path());
        let npc = c(vec![
            ("id", s("SlapperHuman")),
            (
                "Pos",
                N::List(6, vec![N::Double(2.5), N::Double(4.), N::Double(2.5)]),
            ),
            ("Rotation", N::List(5, vec![N::Float(90.), N::Float(15.)])),
            ("CustomName", s("Olá {player}")),
            ("MenuName", s("")),
            ("NameVisibility", N::Int(2)),
            ("Scale", N::Float(1.)),
            (
                "Commands",
                c(vec![
                    ("0", s("say Bem-vindo {player}")),
                    ("1", s("rca {player} /status")),
                ]),
            ),
            (
                "Skin",
                c(vec![
                    ("Name", s("Standard_Custom")),
                    ("Data", N::Bytes(vec![128; 8192])),
                ]),
            ),
            (
                "Inventory",
                N::List(
                    10,
                    vec![
                        historical_item(100, 310, None),
                        historical_item(20, 264, None),
                    ],
                ),
            ),
        ]);
        match format {
            Format::Anvil => anvil(&src, vec![npc], vec![], vec![]),
            Format::Leveldb => leveldb(&src, vec![npc], vec![], vec![]),
            _ => unreachable!(),
        }
        let report = migrate(&opts(&src, &t.path().join("out"), format)).unwrap();
        assert_eq!(report.npcs, 1);
        assert_eq!(report.entities, 0);
        let state = ChunkStore::open_existing(&report.world)
            .unwrap()
            .load_simulation()
            .unwrap();
        let n = &state.legacy.npcs[0];
        assert_eq!(n.skin, vec![128; 8192]);
        assert_eq!(n.rotation, [90., 15.]);
        assert_eq!(n.equipment[1].id, 310);
        assert_eq!(n.inventory[11].id, 264);
        assert_eq!(n.commands.len(), 2);
        assert_eq!(n.name, "Olá {player}");
        assert!(state.valid());
    }
}
#[test]
fn spawner_and_entity_state_are_validated_and_stored_in_v11() {
    let mut state = SimulationSnapshot::default();
    let raw = c(vec![
        ("EntityId", N::Int(13)),
        ("Delay", N::Int(17)),
        ("MinSpawnDelay", N::Int(20)),
        ("MaxSpawnDelay", N::Int(40)),
        ("SpawnCount", N::Int(2)),
    ])
    .bytes(true);
    let tag = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    crate::historical::spawner(&tag[0], [2, 4, 2], 52, &mut state).unwrap();
    assert_eq!(state.legacy.spawners[0].delay, 17);
    assert!(crate::historical::spawner(&tag[0], [3, 4, 2], 54, &mut state).is_err());
    let mut mob = entity();
    if let N::Compound(f) = &mut mob {
        f.extend([
            ("CustomName".into(), s("Companhia")),
            ("Air".into(), N::Short(120)),
            ("Invulnerable".into(), N::Byte(1)),
            ("FallDistance".into(), N::Float(3.5)),
            ("OnGround".into(), N::Byte(1)),
        ]);
    }
    let raw = mob.bytes(true);
    let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    convert::entities(&tags, ChunkPos { x: 0, z: 0 }, &mut state, &BTreeMap::new()).unwrap();
    assert_eq!(state.legacy.entities[0].air, 120);
    assert!(state.legacy.entities[0].invulnerable);
    assert!(state.valid());
}
#[test]
fn historical_books_and_zero_map_id_convert_to_resolved_native_documents() {
    let t = tempfile::tempdir().unwrap();
    let src = source(t.path());
    anvil(&src, vec![], vec![], vec![]);
    fs::create_dir(src.join("data")).unwrap();
    let map = c(vec![(
        "data",
        c(vec![
            ("xCenter", N::Int(32)),
            ("zCenter", N::Int(48)),
            ("scale", N::Byte(1)),
            ("colors", N::Bytes([0x12, 0x34, 0x56, 0xff].repeat(16384))),
        ]),
    )]);
    let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    zip.write_all(&map.bytes(false)).unwrap();
    fs::write(src.join("data/map_0.dat"), zip.finish().unwrap()).unwrap();
    fs::create_dir(src.join("players")).unwrap();
    let book = c(vec![
        ("title", s("Livro histórico")),
        ("author", s("Cliente")),
        (
            "pages",
            N::List(8, vec![s("Primeira página"), s("Segunda página")]),
        ),
        ("generation", N::Int(1)),
    ]);
    write_php_profile(
        &src.join("players/cliente.dat"),
        vec![
            historical_item(9, 387, Some(book)),
            historical_item(10, 358, None),
        ],
    );
    let mut opt = opts(&src, &t.path().join("out"), Format::Anvil);
    opt.identities.insert("Cliente".into(), [0; 17]);
    let report = migrate(&opt).unwrap();
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let state = store.load_simulation().unwrap();
    let inv = store.load_inventory([0; 17]).unwrap().unwrap();
    assert_eq!(inv.slots[0].id, 340);
    assert_eq!(state.documents.books[0].pages[0], "Primeira página");
    assert!(state.documents.books[0].signed);
    assert_eq!(state.documents.books[0].generation, 1);
    assert_eq!(state.documents.maps[0].pixels[0], 0x123456ff);
    assert_eq!(state.legacy.map_ids[&0], state.documents.maps[0].id);
    assert_eq!(inv.slots[1].properties.map_id, state.documents.maps[0].id);
    store.check_integrity().unwrap();
}

#[test]
fn php_fractional_vitals_and_seed_cannot_silently_wrap_or_clamp() {
    for value in [-1., f32::NAN, 700., f32::INFINITY] {
        let raw = c(vec![("foodSaturationLevel", N::Float(value))]).bytes(true);
        let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
        assert!(
            crate::historical::inventory(&tags[0], &mut Default::default(), &BTreeMap::new())
                .is_err()
        );
    }
    let raw = c(vec![("EntityId", N::Int(0))]).bytes(true);
    let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    let mut state = SimulationSnapshot::default();
    crate::historical::spawner(&tags[0], [3, 4, 3], 52, &mut state).unwrap();
    assert!(state.legacy.spawners[0].valid());
    assert_eq!(state.legacy.spawners[0].kind, 0);
}

#[test]
fn spent_php_levels_do_not_restore_lifetime_xp_and_case_aliases_are_ambiguous() {
    let raw = c(vec![
        ("XpTotal", N::Int(5000)),
        ("XpLevel", N::Int(2)),
        ("XpP", N::Float(0.5)),
    ])
    .bytes(true);
    let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    assert_eq!(crate::historical::player_experience(&tags[0]).unwrap(), 22);
    for (level, progress) in [(-1, 0.), (21864, 0.), (1, -0.5), (1, 1.5)] {
        let raw = c(vec![
            ("XpLevel", N::Int(level)),
            ("XpP", N::Float(progress)),
        ])
        .bytes(true);
        let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
        assert!(crate::historical::player_experience(&tags[0]).is_err());
    }
    let t = tempfile::tempdir().unwrap();
    let src = source(t.path());
    anvil(&src, vec![], vec![], vec![]);
    let mut opt = opts(&src, &t.path().join("out"), Format::Anvil);
    opt.identities.insert("Cliente".into(), [0; 17]);
    opt.identities.insert("cliente".into(), [1; 17]);
    assert!(migrate(&opt).is_err());
    assert!(!opt.destination.exists());
}

#[test]
fn unsigned_php_book_without_author_stays_editable_by_its_explicit_profile_identity() {
    let t = tempfile::tempdir().unwrap();
    let src = source(t.path());
    anvil(&src, vec![], vec![], vec![]);
    fs::create_dir(src.join("players")).unwrap();
    write_php_profile(
        &src.join("players/cliente.dat"),
        vec![historical_item(
            9,
            386,
            Some(c(vec![("pages", N::List(8, vec![s("Rascunho")]))])),
        )],
    );
    let mut opt = opts(&src, &t.path().join("out"), Format::Anvil);
    let mut key = [0x11; 17];
    key[0] = 1;
    opt.identities.insert("Cliente".into(), key);
    let report = migrate(&opt).unwrap();
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let state = store.load_simulation().unwrap();
    let book = &state.documents.books[0];
    assert!(!book.signed);
    assert_eq!(book.owner, key);
    assert_eq!(book.author, "Cliente");
    assert_eq!(book.pages, ["Rascunho"]);
    assert_eq!(
        store.load_inventory(key).unwrap().unwrap().slots[0]
            .properties
            .book_id,
        book.id
    );
    store.check_integrity().unwrap();
}

#[test]
fn large_php_nbt_is_live_deduplicated_and_survives_independent_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let source = source(dir.path());
    anvil(&source, vec![], vec![], vec![]);
    let players = source.join("players");
    fs::create_dir(&players).unwrap();
    let extra = c(vec![
        ("PluginPayload", s(&"abcdef".repeat(4000))),
        (
            "display",
            c(vec![("Name", s("Historical")), ("PluginColor", N::Int(42))]),
        ),
    ]);
    write_php_profile(
        &players.join("brasil.dat"),
        vec![
            historical_item(9, 267, Some(extra.clone())),
            historical_item(10, 267, Some(extra)),
        ],
    );
    let mut opts = opts(&source, &dir.path().join("destination"), Format::Anvil);
    opts.identities.insert("Brasil".into(), [0; 17]);
    let report = migrate(&opts).unwrap();
    assert_eq!(report.item_nbt_documents, 1);
    // Reopen only the new world after the complete historical source is unavailable.
    fs::rename(&source, dir.path().join("source-offline")).unwrap();
    fs::rename(
        dir.path().join("destination/archive"),
        dir.path().join("archive-offline"),
    )
    .unwrap();
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let state = store.load_simulation().unwrap();
    let inventory = store.load_inventory([0; 17]).unwrap().unwrap();
    assert_eq!(
        inventory.slots[0].properties.external_nbt,
        inventory.slots[1].properties.external_nbt
    );
    assert_ne!(inventory.slots[0].properties.external_nbt, [0; 16]);
    assert!(state.documents.contains(inventory.slots[0].properties));
    assert!(
        state.documents.item_nbt[0]
            .bytes
            .windows(24)
            .any(|b| b == b"abcdefabcdefabcdefabcdef")
    );
    store.check_integrity().unwrap();
}
#[test]
fn reference_tiles_and_frame_item_rotation_drop_chance_are_converted() {
    let pos = ChunkPos { x: 0, z: 0 };
    let mut chunk = aetheris_world::Chunk::flat(pos);
    let mut raw = Vec::new();
    for (x, block, name, extra) in [
        (
            1,
            140,
            "FlowerPot",
            vec![("item", N::Short(38)), ("mData", N::Int(4))],
        ),
        (
            2,
            144,
            "Skull",
            vec![("SkullType", N::Byte(3)), ("Rot", N::Byte(12))],
        ),
        (
            3,
            118,
            "Cauldron",
            vec![
                ("PotionId", N::Short(5)),
                ("SplashPotion", N::Byte(1)),
                ("CustomColor", N::Int(0x123456)),
            ],
        ),
        (4, 151, "DLDetector", vec![]),
        (
            5,
            116,
            "EnchantTable",
            vec![("CustomName", s("Mesa histórica"))],
        ),
        (
            6,
            199,
            "ItemFrame",
            vec![
                ("Item", historical_item(0, 264, None)),
                ("ItemRotation", N::Byte(7)),
                ("ItemDropChance", N::Float(0.)),
            ],
        ),
    ] {
        chunk
            .set_block(x, 4, 2, Block { id: block, data: 0 })
            .unwrap();
        let mut fields = vec![
            ("id", s(name)),
            ("x", N::Int(i32::from(x))),
            ("y", N::Int(4)),
            ("z", N::Int(2)),
        ];
        fields.extend(extra);
        raw.extend(c(fields).bytes(true));
    }
    let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    let mut state = SimulationSnapshot::default();
    let containers = convert::containers(&tags, &chunk, &mut state, &BTreeMap::new()).unwrap();
    assert_eq!(containers.len(), 2);
    let frame = containers
        .iter()
        .find(|c| c.kind == ContainerKind::ItemFrame)
        .unwrap();
    assert_eq!(frame.burn, 7);
    assert_eq!(frame.items[0].id, 264);
    assert_eq!(state.legacy.tiles.len(), 6);
    assert!(state.valid());
}
#[test]
fn falling_blocks_xp_and_potions_are_not_misclassified_and_php_name_visibility_is_text() {
    let mut raw = Vec::new();
    for (name, extra) in [
        (
            "FallingSand",
            vec![("TileID", N::Int(12)), ("Data", N::Byte(1))],
        ),
        ("XPOrb", vec![("Experience", N::Int(5000))]),
        ("ThrownPotion", vec![("PotionId", N::Short(5))]),
        ("Arrow", vec![("Potion", N::Short(0))]),
    ] {
        let mut fields = vec![
            ("id", s(name)),
            (
                "Pos",
                N::List(6, vec![N::Double(2.5), N::Double(6.), N::Double(2.5)]),
            ),
            (
                "Motion",
                N::List(6, vec![N::Double(0.), N::Double(-0.1), N::Double(0.)]),
            ),
            ("CustomName", s("Historical")),
            ("CustomNameVisible", s("")),
        ];
        fields.extend(extra);
        raw.extend(c(fields).bytes(true));
    }
    let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    let mut state = SimulationSnapshot::default();
    convert::entities(&tags, ChunkPos { x: 0, z: 0 }, &mut state, &BTreeMap::new()).unwrap();
    assert_eq!(
        state.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [66, 69, 86, 80]
    );
    assert_eq!(state.entities[0].item.id, 12);
    assert_eq!(state.entities[1].experience, Some(5000));
    assert_eq!(state.entities[2].item.id, 438);
    assert_eq!(state.entities[3].item.id, 262);
    assert!(state.legacy.entities.iter().all(|e| !e.name_visible));
    assert!(state.valid());
}

#[test]
fn unknown_plugin_nbt_and_item_provenance_are_indexed_without_authentication_or_silent_drop() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path());
    let mut item_entity = entity();
    if let N::Compound(fields) = &mut item_entity {
        fields.retain(|(name, _)| {
            !matches!(name.as_str(), "id" | "Health" | "Age" | "Color" | "Sheared")
        });
        fields.extend([
            ("id".into(), s("Item")),
            ("Health".into(), N::Short(5)),
            ("Age".into(), N::Int(0)),
            ("Item".into(), historical_item(0, 264, None)),
        ]);
        fields.extend([
            ("Owner".into(), s("Brasil")),
            ("Thrower".into(), s("Historical")),
            (
                "PluginState".into(),
                c(vec![
                    ("indices", N::Ints(vec![1, 0x12345678, -42])),
                    ("binary", N::Bytes(vec![0, 128, 255])),
                ]),
            ),
        ]);
    }
    let mut chest = tile();
    if let N::Compound(fields) = &mut chest {
        fields.push(("PluginSecret".into(), N::Int(42)));
    }
    anvil(&src, vec![item_entity], vec![chest], vec![]);
    let report = migrate(&opts(&src, &dir.path().join("out"), Format::Anvil)).unwrap();
    assert_eq!(report.retained_nbt_records, 2);
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let state = store.load_simulation().unwrap();
    assert_eq!(state.entities.len(), 1);
    assert!(state.entities[0].owner_key.is_none());
    let record = state
        .legacy
        .nbt_records
        .iter()
        .find(|r| r.key.starts_with("entity/"))
        .unwrap();
    let parsed = aetheris_anvil::nbt::parse_many(&record.bytes, true).unwrap();
    assert_eq!(
        crate::nbt::text(crate::nbt::required(&parsed[0], "Owner").unwrap()).unwrap(),
        "Brasil"
    );
    assert!(
        record
            .bytes
            .windows(4)
            .any(|b| b == 0x12345678i32.to_le_bytes())
    );
    assert!(
        state
            .legacy
            .nbt_records
            .iter()
            .any(|r| r.key == "tile/2/4/2")
    );
    store.check_integrity().unwrap();
}

#[test]
fn book_page_compound_extensions_are_available_without_the_source_archive() {
    let root = historical_item(
        9,
        387,
        Some(c(vec![
            ("author", s("Brasil")),
            ("title", s("Memórias")),
            ("generation", N::Int(1)),
            (
                "pages",
                N::List(
                    10,
                    vec![c(vec![
                        ("text", s("Legenda")),
                        ("PluginPhoto", s("historical-photo")),
                        ("Flags", N::Ints(vec![1, 0x12345678])),
                    ])],
                ),
            ),
        ])),
    )
    .bytes(true);
    let tags = aetheris_anvil::nbt::parse_many(&root, true).unwrap();
    let mut state = SimulationSnapshot::default();
    let book = crate::historical::item(&tags[0], &mut state, &BTreeMap::new()).unwrap();
    assert_eq!(state.documents.books[0].pages, ["Legenda"]);
    let key = format!("book/{}", book.properties.book_id);
    let retained = state
        .legacy
        .nbt_records
        .iter()
        .find(|r| r.key == key)
        .unwrap();
    assert!(retained.bytes.windows(16).any(|b| b == b"historical-photo"));
    assert!(
        retained
            .bytes
            .windows(4)
            .any(|b| b == 0x12345678i32.to_le_bytes())
    );
    assert!(state.valid());
    let draft = historical_item(
        9,
        340,
        Some(c(vec![
            ("title", s("")),
            ("author", s("")),
            ("pages", N::List(8, vec![s("Draft")])),
        ])),
    )
    .bytes(true);
    let draft = aetheris_anvil::nbt::parse_many(&draft, true).unwrap();
    crate::historical::item(&draft[0], &mut state, &BTreeMap::new()).unwrap();
    assert!(!state.documents.books[1].signed);
    assert_eq!(state.documents.books[1].author, "Historical author");
}
#[test]
fn unmodeled_world_metadata_is_indexed_with_correct_integer_array_endianness() {
    let dir = tempfile::tempdir().unwrap();
    let src = source(dir.path());
    let mut metadata = metadata();
    if let N::Compound(fields) = &mut metadata {
        fields.push((
            "PluginWorld".into(),
            c(vec![("values", N::Ints(vec![0x12345678]))]),
        ));
    }
    let root = c(vec![("Data", metadata)]).bytes(false);
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(&root).unwrap();
    fs::write(src.join("level.dat"), gzip.finish().unwrap()).unwrap();
    let mut state = SimulationSnapshot::default();
    world_metadata(&src, Format::Anvil, &mut state).unwrap();
    let record = &state.legacy.nbt_records[0];
    assert_eq!(record.key, "world/level");
    assert!(
        record
            .bytes
            .windows(4)
            .any(|b| b == 0x12345678i32.to_le_bytes())
    );
    assert!(state.valid());
}

mod dimension_completion;

#[test]
fn historical_health_preserves_fraction_and_rejects_invalid_values() {
    let raw = c(vec![("Health", N::Float(17.875))]).bytes(true);
    let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
    let inventory =
        crate::historical::inventory(&tags[0], &mut Default::default(), &BTreeMap::new()).unwrap();
    assert_eq!(inventory.vitals.unwrap().precise_health(), 17.875);
    for value in [-1., f32::NAN, f32::INFINITY, 201.] {
        let raw = c(vec![("Health", N::Float(value))]).bytes(true);
        let tags = aetheris_anvil::nbt::parse_many(&raw, true).unwrap();
        assert!(
            crate::historical::inventory(&tags[0], &mut Default::default(), &BTreeMap::new())
                .is_err()
        );
    }
}
