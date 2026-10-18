use super::*;

fn mob(kind: &str, extra: Vec<(&str, N)>) -> N {
    let mut fields = vec![
        ("id", s(kind)),
        (
            "Pos",
            N::List(6, vec![N::Double(5.5), N::Double(4.), N::Double(5.5)]),
        ),
        ("Health", N::Short(10)),
    ];
    fields.extend(extra);
    c(fields)
}
fn snapshot(world: &Path) -> SimulationSnapshot {
    ChunkStore::open_existing(world)
        .unwrap()
        .load_simulation()
        .unwrap()
}
fn palette_map(root: &Path, id: u32, dimension: i32, color: u8) {
    fs::create_dir_all(root.join("data")).unwrap();
    let raw = c(vec![(
        "data",
        c(vec![
            ("dimension", N::Int(dimension)),
            ("scale", N::Byte(0)),
            ("colors", N::Bytes(vec![color; 16384])),
        ]),
    )])
    .bytes(false);
    let mut zip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    zip.write_all(&raw).unwrap();
    fs::write(
        root.join(format!("data/map_{id}.dat")),
        zip.finish().unwrap(),
    )
    .unwrap();
}
fn add_dimension(db: &mut DB, dimension: i32) {
    let mut key = vec![0; 8];
    key.extend(dimension.to_le_bytes());
    key.push(b'v');
    db.put(&key, &[2]).unwrap();
    key[12] = b'0';
    db.put(&key, &chunk().columns()[..COLUMNS_BYTES - 4])
        .unwrap();
}
fn global_player(dimension: i32, id: i64, item: i16) -> N {
    c(vec![
        ("UniqueID", N::Long(id)),
        ("DimensionId", N::Int(dimension)),
        (
            "Inventory",
            N::List(10, vec![historical_item(0, item, None)]),
        ),
        ("PlayerLevel", N::Int(2)),
        ("PlayerLevelProgress", N::Float(0.5)),
        ("Health", N::Float(17.)),
        ("EnchantmentSeed", N::Int(-12345)),
    ])
}

#[test]
fn anvil_dimensions_preserve_isolation_palette_maps_preview_and_archives() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![mob("Cow", vec![])], vec![], vec![]);
    let nether = src.join("DIM-1");
    fs::create_dir(&nether).unwrap();
    anvil(
        &nether,
        vec![mob("Rabbit", vec![("RabbitType", N::Byte(5))])],
        vec![tile()],
        vec![],
    );
    palette_map(&src, 0, -1, 6);
    let before = inventory(&src, &Limits::default()).unwrap();
    let mut opt = opts(&src, &temp.path().join("out"), Format::Anvil);
    opt.check_only = true;
    let preview = migrate(&opt).unwrap();
    assert_eq!(preview.dimensions.len(), 1);
    assert!(!opt.destination.exists());
    opt.check_only = false;
    let report = migrate(&opt).unwrap();
    assert_eq!(
        (report.chunks, report.entities, report.containers),
        (2, 2, 1)
    );
    let dimension = &report.dimensions[0];
    assert_eq!((&*dimension.source_id, &*dimension.name), ("-1", "nether"));
    let main = snapshot(&opt.destination.join("world"));
    let extra = snapshot(&dimension.world);
    assert_eq!((main.entities[0].kind, extra.entities[0].kind), (11, 18));
    assert!(main.documents.maps[0].locked);
    assert!(!extra.documents.maps[0].locked);
    assert_ne!(main.documents.maps[0].id, extra.documents.maps[0].id);
    assert_eq!(extra.documents.maps[0].pixels[0], 0x7fb238ff);
    assert_eq!(extra.legacy.entities[0].variant, Some(5));
    assert!(dimension.spawn[1] >= 4.);
    assert!(opt.destination.join("dimensions/nether.toml").is_file());
    let config: toml::Value = toml::from_str(
        &fs::read_to_string(opt.destination.join("dimensions/nether.toml")).unwrap(),
    )
    .unwrap();
    assert_eq!(dimension.network_dimension, 1);
    assert_eq!(config["world"]["dimension"].as_str(), Some("nether"));
    assert_eq!(config["world"]["portal_target"].as_str(), Some("default"));
    assert_eq!(config["world"]["generator"].as_str(), Some("imported"));
    assert_eq!(config["world"]["path"].as_str(), dimension.world.to_str());
    assert!(
        fs::read_to_string(opt.destination.join("aetheris-worlds.yml"))
            .unwrap()
            .contains("nether:")
    );
    assert_eq!(inventory(&src, &Limits::default()).unwrap(), before);
    assert_eq!(
        inventory(&opt.destination.join("archive"), &Limits::default()).unwrap(),
        before
    );
    assert!(!dimension.world.join("MIGRATION_INCOMPLETE").exists());
}

#[test]
fn namespaced_anvil_dimensions_are_discovered_without_inventing_another_loader() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![], vec![], vec![]);
    let dimension = src.join("dimensions/custom/islands/upper");
    fs::create_dir_all(&dimension).unwrap();
    anvil(
        &dimension,
        vec![mob("Skeleton", vec![("SkeletonType", N::Byte(1))])],
        vec![],
        vec![],
    );
    let report = migrate(&opts(&src, &temp.path().join("out"), Format::Anvil)).unwrap();
    assert_eq!(report.dimensions[0].source_id, "custom:islands/upper");
    assert_eq!(snapshot(&report.dimensions[0].world).entities[0].kind, 48);
}

#[test]
fn leveldb_global_players_route_inventory_once_and_resolve_player_launcher_identity() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    leveldb(
        &src,
        vec![mob(
            "Arrow",
            vec![("UniqueID", N::Long(77)), ("OwnerID", N::Long(123))],
        )],
        vec![],
        vec![],
    );
    {
        let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
        add_dimension(&mut db, 1);
        db.put(b"~local_player", &global_player(0, 123, 264).bytes(true))
            .unwrap();
        db.put(b"player_456", &global_player(1, 456, 265).bytes(true))
            .unwrap();
        db.put(b"player_deleted", b"invalid stale player").unwrap();
        db.delete(b"player_deleted").unwrap();
        db.flush().unwrap();
        db.close().unwrap();
    }
    let mut opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
    let local = [0; 17];
    let mut remote = [1; 17];
    remote[16] = 2;
    opt.identities = BTreeMap::from([
        ("leveldb:~local_player".into(), local),
        ("leveldb:player_456".into(), remote),
    ]);
    let before = inventory(&src, &Limits::default()).unwrap();
    let report = migrate(&opt).unwrap();
    assert_eq!((report.players, report.chunks), (2, 2));
    assert_eq!(report.dimensions[0].players, 1);
    assert_eq!(report.dimensions[0].network_dimension, 1);
    let child: toml::Value = toml::from_str(
        &fs::read_to_string(opt.destination.join("dimensions/nether.toml")).unwrap(),
    )
    .unwrap();
    assert_eq!(child["world"]["dimension"].as_str(), Some("nether"));
    assert_eq!(child["world"]["portal_target"].as_str(), Some("default"));
    let main = ChunkStore::open_existing(&report.world).unwrap();
    let extra = ChunkStore::open_existing(&report.dimensions[0].world).unwrap();
    let inv = main.load_inventory(local).unwrap().unwrap();
    assert_eq!(inv.slots[0].id, 264);
    assert_eq!(inv.hotbar[0], Some(0));
    assert_eq!(inv.vitals.unwrap().health, 17);
    assert_eq!(
        extra.load_inventory(remote).unwrap().unwrap().slots[0].id,
        265
    );
    assert!(main.load_inventory(remote).unwrap().is_none());
    assert!(extra.load_inventory(local).unwrap().is_none());
    let s = main.load_simulation().unwrap();
    assert_eq!(s.players[0].experience, 22);
    assert_eq!(s.players[0].enchanting_seed, (1u64 << 32) - 12345);
    assert_eq!(s.entities[0].owner_key, Some(local));
    assert_eq!(s.entities[0].owner, 0);
    assert_eq!(inventory(&src, &Limits::default()).unwrap(), before);
}

#[test]
fn global_profiles_require_identity_and_terrain_and_reject_duplicate_ownership() {
    for mode in 0..4 {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        leveldb(&src, vec![], vec![], vec![]);
        let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
        db.put(
            b"~local_player",
            &global_player(if mode == 1 { 99 } else { 0 }, 1, 264).bytes(true),
        )
        .unwrap();
        if mode == 2 {
            db.put(b"player_two", &global_player(0, 2, 265).bytes(true))
                .unwrap();
        }
        if mode == 3 {
            db.put(b"player_two", &global_player(0, 1, 265).bytes(true))
                .unwrap();
        }
        db.close().unwrap();
        let mut opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
        if mode != 0 {
            opt.identities
                .insert("leveldb:~local_player".into(), [0; 17]);
            opt.identities.insert("leveldb:player_two".into(), [0; 17]);
        }
        assert!(migrate(&opt).is_err(), "mode {mode}");
        assert!(!opt.destination.exists());
    }
}

#[test]
fn direct_hotbar_armor_and_unknown_player_nbt_survive() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    leveldb(&src, vec![], vec![], vec![]);
    let mut profile = global_player(0, 10, 264);
    if let N::Compound(fields) = &mut profile {
        fields.push((
            "Armor".into(),
            N::List(
                10,
                vec![
                    historical_item(0, 310, None),
                    c(vec![("id", N::Short(0)), ("Count", N::Byte(0))]),
                    c(vec![("id", N::Short(0)), ("Count", N::Byte(0))]),
                    c(vec![("id", N::Short(0)), ("Count", N::Byte(0))]),
                ],
            ),
        ));
        fields.push((
            "Hotbar".into(),
            N::List(
                3,
                vec![
                    N::Int(-1),
                    N::Int(0),
                    N::Int(-1),
                    N::Int(-1),
                    N::Int(-1),
                    N::Int(-1),
                    N::Int(-1),
                    N::Int(-1),
                    N::Int(-1),
                ],
            ),
        ));
        fields.push(("SelectedInventorySlot".into(), N::Int(1)));
        fields.push(("PluginProfile".into(), s("Brasil")));
    }
    let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
    db.put(b"~local_player", &profile.bytes(true)).unwrap();
    db.close().unwrap();
    let mut opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
    opt.identities
        .insert("leveldb:~local_player".into(), [0; 17]);
    let report = migrate(&opt).unwrap();
    let store = ChunkStore::open_existing(&report.world).unwrap();
    let inv = store.load_inventory([0; 17]).unwrap().unwrap();
    assert_eq!(inv.armor[0].id, 310);
    assert_eq!(
        inv.hotbar,
        [None, Some(0), None, None, None, None, None, None, None]
    );
    assert_eq!(inv.selected, 1);
    assert!(
        store
            .load_simulation()
            .unwrap()
            .legacy
            .nbt_records
            .iter()
            .any(|r| r.bytes.windows(6).any(|w| w == b"Brasil"))
    );
}

#[test]
fn native_vehicle_nested_riding_passengers_and_stable_launchers_remap_after_all_entities() {
    for riding in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        let rider = mob("Cow", vec![("UniqueID", N::Long(20))]);
        let mut boat = mob(
            "Boat",
            vec![("UniqueID", N::Long(10)), ("woodID", N::Byte(5))],
        );
        let root = if riding {
            let mut rider = rider;
            if let N::Compound(fields) = &mut rider {
                fields.push(("Riding".into(), boat));
            }
            rider
        } else {
            if let N::Compound(fields) = &mut boat {
                fields.push(("Passengers".into(), N::List(10, vec![rider])));
            }
            boat
        };
        let arrow = mob("Arrow", vec![("OwnerID", N::Long(20))]);
        // Launcher resolves forward, even though it is serialized before the owner.
        anvil(&src, vec![arrow, root], vec![], vec![]);
        let report = migrate(&opts(&src, &temp.path().join("out"), Format::Anvil)).unwrap();
        let state = snapshot(&report.world);
        let boat = state.entities.iter().find(|e| e.kind == 90).unwrap();
        let cow = state.entities.iter().find(|e| e.kind == 11).unwrap();
        assert_eq!(boat.item.data, 5);
        assert_eq!(boat.vehicle.as_ref().unwrap().passenger, Some(cow.id));
        assert_eq!(state.entities[0].owner, cow.id);
        assert!(state.entities[0].owner >= 1u64 << 63);
    }
}

#[test]
fn persisted_links_work_and_dangling_duplicate_or_unsupported_links_abort_destination() {
    for mode in 0..5 {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        let link = c(vec![
            ("entityID", N::Long(if mode == 1 { 999 } else { 20 })),
            ("linkID", N::Int(1)),
        ]);
        let vehicle = mob(
            if mode == 4 { "Arrow" } else { "Boat" },
            vec![
                ("UniqueID", N::Long(10)),
                ("Links", N::List(10, vec![link])),
            ],
        );
        let mut entities = vec![vehicle, mob("Cow", vec![("UniqueID", N::Long(20))])];
        if mode == 2 {
            entities.push(mob("Pig", vec![("UniqueID", N::Long(20))]));
        }
        if mode == 3 {
            entities.push(mob("Arrow", vec![("OwnerID", N::Long(999))]));
        }
        anvil(&src, entities, vec![], vec![]);
        let opt = opts(&src, &temp.path().join("out"), Format::Anvil);
        let result = migrate(&opt);
        if mode == 0 {
            let report = result.unwrap();
            let state = snapshot(&report.world);
            assert_eq!(
                state.entities[0].vehicle.as_ref().unwrap().passenger,
                Some(state.entities[1].id)
            );
        } else {
            assert!(result.is_err(), "mode {mode}");
            assert!(!opt.destination.exists());
        }
    }
}

#[test]
fn variants_use_real_native_species_and_profession_rabbit_metadata_with_downgrade_guard() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(
        &src,
        vec![
            mob("Horse", vec![("Type", N::Byte(4))]),
            mob("Skeleton", vec![("SkeletonType", N::Byte(1))]),
            mob("Zombie", vec![("IsVillager", N::Byte(1))]),
            mob("Minecart", vec![("Type", N::Int(1))]),
            mob(
                "Villager",
                vec![("Profession", N::Byte(4)), ("Age", N::Int(-120))],
            ),
            mob("Rabbit", vec![("RabbitType", N::Byte(5))]),
        ],
        vec![],
        vec![],
    );
    let report = migrate(&opts(&src, &temp.path().join("out"), Format::Anvil)).unwrap();
    let state = snapshot(&report.world);
    assert_eq!(
        state.entities.iter().map(|e| e.kind).collect::<Vec<_>>(),
        [26, 48, 44, 98, 15, 18]
    );
    assert_eq!(
        state.entities[4]
            .mob
            .as_ref()
            .unwrap()
            .villager
            .as_ref()
            .unwrap()
            .growth_ticks,
        120
    );
    assert_eq!(
        state
            .legacy
            .entities
            .iter()
            .map(|e| e.variant)
            .collect::<Vec<_>>(),
        [Some(4), Some(5)]
    );
    let path = report.world.join("simulation.aesm");
    let mut bytes = fs::read(&path).unwrap();
    assert_eq!(&bytes[..8], b"AESM0013");
    bytes[..8].copy_from_slice(b"AESM0012");
    let n = bytes.len() - 4;
    let crc = crc32fast::hash(&bytes[..n]);
    bytes[n..].copy_from_slice(&crc.to_be_bytes());
    fs::write(path, bytes).unwrap();
    assert!(
        ChunkStore::open_existing(&report.world)
            .unwrap()
            .load_simulation()
            .is_err()
    );
}

#[test]
fn aggregate_chunk_quota_applies_across_dimensions_without_publishing_half_a_world() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    leveldb(&src, vec![], vec![], vec![]);
    let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
    add_dimension(&mut db, 1);
    db.close().unwrap();
    let mut opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
    opt.limits.chunks = 1;
    assert!(migrate(&opt).is_err());
    assert!(!opt.destination.exists());
}

#[test]
fn uuid_launchers_and_mob_mounts_have_native_identity_and_cycle_detection() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    let horse = mob(
        "Horse",
        vec![
            ("UniqueID", N::Long(9)),
            (
                "Passengers",
                N::List(
                    10,
                    vec![mob(
                        "Skeleton",
                        vec![("UUIDMost", N::Long(0)), ("UUIDLeast", N::Long(11))],
                    )],
                ),
            ),
        ],
    );
    let arrow = mob(
        "Arrow",
        vec![("OwnerUUID", s("00000000-0000-0000-0000-00000000000b"))],
    );
    anvil(&src, vec![arrow, horse], vec![], vec![]);
    let report = migrate(&opts(&src, &temp.path().join("out"), Format::Anvil)).unwrap();
    let state = snapshot(&report.world);
    let horse = state.entities.iter().find(|e| e.kind == 23).unwrap();
    let rider = state.entities.iter().find(|e| e.kind == 34).unwrap();
    assert_eq!(state.entities[0].owner, rider.id);
    assert_eq!(
        state
            .legacy
            .entities
            .iter()
            .find(|e| e.id == rider.id)
            .unwrap()
            .riding,
        Some(horse.id)
    );
    for runtime_only in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        let link = |id| N::List(10, vec![c(vec![("entityID", N::Long(id))])]);
        let entities = if runtime_only {
            vec![
                mob("Cow", vec![("RuntimeID", N::Long(1))]),
                mob("Arrow", vec![("OwnerID", N::Long(1))]),
            ]
        } else {
            vec![
                mob("Horse", vec![("UniqueID", N::Long(1)), ("Links", link(2))]),
                mob("Cow", vec![("UniqueID", N::Long(2)), ("Links", link(1))]),
            ]
        };
        anvil(&src, entities, vec![], vec![]);
        let opt = opts(&src, &temp.path().join("out"), Format::Anvil);
        assert!(migrate(&opt).is_err());
        assert!(!opt.destination.exists());
    }
}

#[test]
fn modern_terrain_and_ambiguous_zero_dimensions_are_never_guessed() {
    for mode in 0..3 {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        leveldb(&src, vec![], vec![], vec![]);
        let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
        if mode == 0 {
            add_dimension(&mut db, 0);
        } else if mode == 1 {
            add_dimension(&mut db, 1);
            let mut key = vec![0; 8];
            key.extend(1i32.to_le_bytes());
            key.push(b'v');
            db.put(&key, &[9]).unwrap();
        } else {
            for n in 1..=9 {
                add_dimension(&mut db, n);
            }
        }
        db.close().unwrap();
        let opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
        assert!(migrate(&opt).is_err());
        assert!(!opt.destination.exists());
    }
}

#[test]
fn java_map_dimension_ids_translate_to_bedrock_nether_and_end() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    leveldb(&src, vec![], vec![], vec![]);
    let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
    add_dimension(&mut db, 1);
    add_dimension(&mut db, 2);
    db.close().unwrap();
    palette_map(&src, 0, -1, 6);
    palette_map(&src, 1, 1, 14);
    let report = migrate(&opts(&src, &temp.path().join("out"), Format::Leveldb)).unwrap();
    let main = snapshot(&report.world);
    assert!(main.documents.maps.iter().all(|m| m.locked));
    for dimension in &report.dimensions {
        let s = snapshot(&dimension.world);
        assert_eq!(s.documents.maps.iter().filter(|m| !m.locked).count(), 1);
        let active = s.documents.maps.iter().find(|m| !m.locked).unwrap();
        assert_eq!(
            active.pixels[0],
            if dimension.source_id == "1" {
                0x7fb238ff
            } else {
                0xc7c7c7ff
            }
        );
        assert!(
            s.documents
                .maps
                .iter()
                .all(|m| !main.documents.maps.iter().any(|old| old.id == m.id))
        );
    }
}

#[test]
fn documents_and_frame_custody_commit_together_before_reopen_validation() {
    for book in [false, true] {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        leveldb(&src, vec![], vec![], vec![]);
        palette_map(&src, 0, 0, 6);
        let item = historical_item(
            0,
            if book { 340 } else { 358 },
            book.then(|| c(vec![("pages", N::List(8, vec![s("Página no journal")]))])),
        );
        let frame = c(vec![
            ("id", s("ItemFrame")),
            ("x", N::Int(2)),
            ("y", N::Int(4)),
            ("z", N::Int(2)),
            ("Item", item),
        ]);
        let mut terrain = chunk();
        terrain
            .set_block(2, 4, 2, Block { id: 199, data: 0 })
            .unwrap();
        terrain
            .set_block(2, 4, 1, Block { id: 1, data: 0 })
            .unwrap();
        let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
        let mut key = vec![0; 8];
        key.push(b'0');
        db.put(&key, &terrain.columns()[..COLUMNS_BYTES - 4])
            .unwrap();
        key[8] = b'1';
        db.put(&key, &frame.bytes(true)).unwrap();
        db.close().unwrap();
        let report = migrate(&opts(&src, &temp.path().join("out"), Format::Leveldb)).unwrap();
        let store = ChunkStore::open_existing(&report.world).unwrap();
        let state = store.load_simulation().unwrap();
        let container = store.load_containers(ChunkPos { x: 0, z: 0 }).unwrap();
        assert!(state.documents.contains(container[0].items[0].properties));
        if book {
            assert_eq!(state.documents.books[0].pages[0], "Página no journal");
        } else {
            assert_eq!(
                container[0].items[0].properties.map_id,
                state.documents.maps[0].id
            );
        }
        store.check_integrity().unwrap();
    }
}

#[test]
fn global_player_seed_preserves_64_bits_without_changing_php_32_bit_semantics() {
    for seed in [i64::MIN, -1, i64::MAX] {
        let temp = tempfile::tempdir().unwrap();
        let src = source(temp.path());
        leveldb(&src, vec![], vec![], vec![]);
        let mut player = global_player(0, 1, 264);
        if let N::Compound(fields) = &mut player {
            fields.retain(|(k, _)| k != "EnchantmentSeed");
            fields.push(("EnchantmentSeed".into(), N::Long(seed)));
        }
        let mut db = DB::open(src.join("db"), DbOptions::default()).unwrap();
        db.put(b"~local_player", &player.bytes(true)).unwrap();
        db.close().unwrap();
        let mut opt = opts(&src, &temp.path().join("out"), Format::Leveldb);
        opt.identities
            .insert("leveldb:~local_player".into(), [0; 17]);
        let report = migrate(&opt).unwrap();
        assert_eq!(
            snapshot(&report.world).players[0].enchanting_seed,
            seed as u64
        );
    }
}

#[test]
fn java_end_id_one_is_not_mistaken_for_bedrock_nether_id_one() {
    let temp = tempfile::tempdir().unwrap();
    let src = source(temp.path());
    anvil(&src, vec![], vec![], vec![]);
    let end = src.join("DIM1");
    fs::create_dir(&end).unwrap();
    anvil(&end, vec![], vec![], vec![]);
    let opt = opts(&src, &temp.path().join("out"), Format::Anvil);
    let report = migrate(&opt).unwrap();
    assert_eq!(report.dimensions[0].source_id, "1");
    assert_eq!(report.dimensions[0].network_dimension, 0);
    let child: toml::Value = toml::from_str(
        &fs::read_to_string(opt.destination.join("dimensions/the-end.toml")).unwrap(),
    )
    .unwrap();
    assert!(child["world"].get("dimension").is_none());
    assert!(child["world"].get("portal_target").is_none());
    let main: toml::Value =
        toml::from_str(&fs::read_to_string(opt.destination.join("world-config.toml")).unwrap())
            .unwrap();
    assert!(main["world"].get("portal_target").is_none());
}
