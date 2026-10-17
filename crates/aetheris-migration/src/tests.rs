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
        b"AESM0010"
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
            v.push(("PluginSecret".into(), N::Int(42)));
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
            id: (1 << 63) + 1,
            kind: 13,
            position: [5., 4., 5.],
            motion: [0.; 3],
            health: 8,
            age: 0,
            item: StoredItem::default(),
            owner: 0,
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
    let item = convert::item(&tag).unwrap();
    assert_eq!(item.enchantments[9], 3);
    for id in [511, 999] {
        let bad = c(vec![("id", N::Short(id)), ("Count", N::Byte(1))]).bytes(false);
        assert!(convert::item(&parse(&bad).unwrap()).is_err());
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
            &mut state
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
    assert!(matches!(migrate(&opt), Err(Error::Leveldb(_))));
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
