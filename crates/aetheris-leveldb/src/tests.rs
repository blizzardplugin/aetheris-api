use super::*;
use rusty_leveldb::{DB, Options};
fn snapshot(options: Options, writer: impl FnOnce(&mut DB)) -> tempfile::TempDir {
    let temp = tempfile::tempdir().unwrap();
    let mut db = DB::open(temp.path(), options).unwrap();
    writer(&mut db);
    db.flush().unwrap();
    db.close().unwrap();
    temp
}
#[test]
fn independent_writer_wal_and_chunk_roundtrip_source_unchanged() {
    let pos = ChunkPos { x: -2, z: 3 };
    let chunk = Chunk::flat(pos);
    let mut key = Vec::new();
    key.extend(pos.x.to_le_bytes());
    key.extend(pos.z.to_le_bytes());
    let root = snapshot(Options::default(), |db| {
        let mut k = key.clone();
        k.push(b'0');
        db.put(&k, &chunk.columns()[..COLUMNS_BYTES - 4]).unwrap();
        k[8] = b'v';
        db.put(&k, &[2]).unwrap();
        db.put(b"deleted", b"old").unwrap();
        db.delete(b"deleted").unwrap();
    });
    let before: Vec<_> = fs::read_dir(root.path())
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.file_name(), fs::read(e.path()).unwrap())
        })
        .collect();
    let db = Database::open(root.path()).unwrap();
    assert_eq!(db.get(b"deleted").unwrap(), None);
    assert_eq!(
        db.read_chunk(pos).unwrap().unwrap().columns(),
        chunk.columns()
    );
    assert!(db.read_chunk(ChunkPos { x: 999, z: 0 }).unwrap().is_none());
    for (name, bytes) in before {
        assert_eq!(fs::read(root.path().join(name)).unwrap(), bytes);
    }
}
#[test]
fn sst_snappy_versions_tombstones_and_obsolete_files() {
    let options = Options {
        write_buffer_size: 4096,
        compressor: 1,
        ..Options::default()
    };
    let root = snapshot(options, |db| {
        for i in 0..500 {
            db.put(format!("key{i:04}").as_bytes(), &vec![b'A'; 256])
                .unwrap();
        }
        db.delete(b"key0010").unwrap();
        db.put(b"key0003", b"new").unwrap();
    });
    assert!(
        fs::read_dir(root.path()).unwrap().any(|e| e
            .unwrap()
            .path()
            .extension()
            .is_some_and(|s| s == "ldb"))
    );
    fs::write(
        root.path().join("999999.ldb"),
        b"obsolete malformed table ignored",
    )
    .unwrap();
    let db = Database::open(root.path()).unwrap();
    assert_eq!(db.get(b"key0010").unwrap(), None);
    assert_eq!(db.get(b"key0003").unwrap(), Some(b"new".to_vec()));
    assert_eq!(db.get(b"key0300").unwrap(), Some(vec![b'A'; 256]));
}
#[test]
fn corrupt_log_current_and_chunk_version_fail_closed() {
    let root = snapshot(Options::default(), |db| {
        db.put(b"key", b"value").unwrap();
    });
    let log = fs::read_dir(root.path())
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.extension().is_some_and(|s| s == "log"))
        .unwrap();
    let mut bytes = fs::read(&log).unwrap();
    bytes[0] ^= 1;
    fs::write(&log, bytes).unwrap();
    assert!(Database::open(root.path()).is_err());
    fs::write(root.path().join("CURRENT"), b"../bad\n").unwrap();
    assert!(Database::open(root.path()).is_err());
    let root = snapshot(Options::default(), |db| {
        let mut key = vec![0; 8];
        key.push(b'v');
        db.put(&key, &[9]).unwrap();
    });
    assert!(matches!(
        Database::open(root.path())
            .unwrap()
            .read_chunk(ChunkPos { x: 0, z: 0 }),
        Err(LevelDbError::Unsupported(_))
    ));
}
#[test]
fn parser_mutations_do_not_panic() {
    for size in 0..128 {
        let data = vec![0xff; size];
        assert!(std::panic::catch_unwind(|| records::logs(&data)).is_ok());
    }
    let mut c = records::Cursor::new(&[0xff; 10]);
    assert!(c.varint().is_err());
}

struct Zlib;
impl rusty_leveldb::Compressor for Zlib {
    fn encode(&self, block: Vec<u8>) -> rusty_leveldb::Result<Vec<u8>> {
        use std::io::Write;
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&block).unwrap();
        Ok(encoder.finish().unwrap())
    }
    fn decode(&self, block: Vec<u8>) -> rusty_leveldb::Result<Vec<u8>> {
        use std::io::Read;
        let mut output = Vec::new();
        flate2::read::ZlibDecoder::new(&block[..])
            .read_to_end(&mut output)
            .unwrap();
        Ok(output)
    }
}
#[test]
fn zlib_sst_corruption_and_footer_limits() {
    let mut list = rusty_leveldb::CompressorList::default();
    list.set_with_id(2, Zlib);
    let options = Options {
        write_buffer_size: 4096,
        compressor: 2,
        compressor_list: std::rc::Rc::new(list),
        ..Options::default()
    };
    let root = snapshot(options, |db| {
        for i in 0..500 {
            db.put(format!("z{i:04}").as_bytes(), &vec![b'Z'; 512])
                .unwrap();
        }
    });
    let db = Database::open(root.path()).unwrap();
    assert_eq!(db.get(b"z0030").unwrap(), Some(vec![b'Z'; 512]));
    let (number, _) = db.tables[0];
    let path = db.table_path(number).unwrap();
    let mut bytes = fs::read(&path).unwrap();
    let end = bytes.len();
    bytes[end - 1] ^= 1;
    fs::write(&path, &bytes).unwrap();
    assert!(Database::open(root.path()).is_err());
}
