//! Exercita leitura da CLI com regiões independentes, sem modificar os bytes de origem.
use serde_json::Value;
use std::{
    io::Write,
    path::Path,
    process::{Command, Output},
};

fn named_tag(out: &mut Vec<u8>, kind: u8, name: &str, payload: &[u8]) {
    out.push(kind);
    out.extend_from_slice(&(name.len() as u16).to_be_bytes());
    out.extend_from_slice(name.as_bytes());
    out.extend_from_slice(payload);
}
fn array(out: &mut Vec<u8>, name: &str, bytes: &[u8]) {
    let mut payload = (bytes.len() as i32).to_be_bytes().to_vec();
    payload.extend_from_slice(bytes);
    named_tag(out, 7, name, &payload);
}
fn historical_region() -> Vec<u8> {
    // NBT construído diretamente: nenhuma função do reader gera esta fixture.
    let mut level = Vec::new();
    named_tag(&mut level, 3, "xPos", &(-1i32).to_be_bytes());
    named_tag(&mut level, 3, "zPos", &(-1i32).to_be_bytes());
    let mut sections = vec![10];
    sections.extend_from_slice(&8i32.to_be_bytes());
    for y in 0..8u8 {
        named_tag(&mut sections, 1, "Y", &[y]);
        let mut blocks = vec![0; 4096];
        let mut block_light = vec![0; 2048];
        if y == 0 {
            blocks[0] = 7;
            blocks[2 * 256 + 3 * 16 + 1] = 1;
            block_light[0] = 5;
        }
        array(&mut sections, "Blocks", &blocks);
        array(&mut sections, "Data", &[0; 2048]);
        array(&mut sections, "SkyLight", &[0xff; 2048]);
        array(&mut sections, "BlockLight", &block_light);
        sections.push(0);
    }
    named_tag(&mut level, 9, "Sections", &sections);
    let mut heights = 256i32.to_be_bytes().to_vec();
    let mut biomes = 256i32.to_be_bytes().to_vec();
    for column in 0..256 {
        heights.extend_from_slice(&(if column == 49 { 2i32 } else { 0i32 }).to_be_bytes());
        biomes.extend_from_slice(&0x01020304i32.to_be_bytes());
    }
    named_tag(&mut level, 11, "HeightMap", &heights);
    named_tag(&mut level, 11, "BiomeColors", &biomes);
    named_tag(&mut level, 4, "LastUpdate", &123i64.to_be_bytes());
    named_tag(&mut level, 4, "InhabitedTime", &456i64.to_be_bytes());
    for flag in ["TerrainPopulated", "TerrainGenerated", "LightPopulated"] {
        named_tag(&mut level, 1, flag, &[1]);
    }
    level.push(0);
    let mut nbt = vec![10, 0, 0];
    named_tag(&mut nbt, 10, "Level", &level);
    nbt.push(0);
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&nbt).unwrap();
    let compressed = encoder.finish().unwrap();
    let sectors = (compressed.len() + 5).div_ceil(4096);
    assert!(sectors <= 255);
    let mut region = vec![0; 8192 + sectors * 4096];
    region[4092..4096].copy_from_slice(&((2u32 << 8) | sectors as u32).to_be_bytes());
    region[8188..8192].copy_from_slice(&1234u32.to_be_bytes());
    region[8192..8196].copy_from_slice(&((compressed.len() + 1) as u32).to_be_bytes());
    region[8196] = 2;
    region[8197..8197 + compressed.len()].copy_from_slice(&compressed);
    region
}

fn inspect(path: &Path, chunk_x: &str, chunk_z: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aetheris-cli"))
        .args(["world", "inspect", "--region"])
        .arg(path)
        .args([
            "--region-x",
            "-1",
            "--region-z",
            "-1",
            "--chunk-x",
            chunk_x,
            "--chunk-z",
            chunk_z,
            "--json",
        ])
        .output()
        .unwrap()
}
#[test]
fn empty_historical_region_is_reported_missing_without_modification() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("r.-1.-1.mca");
    let original = vec![0u8; 8192];
    std::fs::write(&path, &original).unwrap();
    let inspected = inspect(&path, "-1", "-1");
    assert!(
        inspected.status.success(),
        "{}",
        String::from_utf8_lossy(&inspected.stderr)
    );
    let report: Value = serde_json::from_slice(&inspected.stdout).unwrap();
    assert_eq!(report["operation"], "world_inspect");
    assert_eq!(report["read_only"], true);
    assert_eq!(report["server_world_loading_implemented"], false);
    assert_eq!(report["chunk_present"], false);
    assert_eq!(report["chunk_x"], -1);
    assert_eq!(report["chunk_z"], -1);
    assert!(report["chunk"].is_null());
    assert!(report["format"].is_null());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let english = Command::new(env!("CARGO_BIN_EXE_aetheris-cli"))
        .args(["world", "inspect", "--region"])
        .arg(&path)
        .args([
            "--region-x",
            "-1",
            "--region-z",
            "-1",
            "--chunk-x",
            "-1",
            "--chunk-z",
            "-1",
            "--language",
            "en-US",
        ])
        .output()
        .unwrap();
    assert!(english.status.success());
    assert!(String::from_utf8_lossy(&english.stdout).contains("Historical Anvil region"));
    assert!(String::from_utf8_lossy(&english.stdout).contains("Missing"));
    let wrong_region = inspect(&path, "0", "0");
    assert_eq!(wrong_region.status.code(), Some(1));
    assert!(wrong_region.stdout.is_empty());
    assert_eq!(std::fs::read(&path).unwrap(), original);
}
#[test]
fn malformed_and_unsupported_regions_are_not_accepted() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("r.-1.-1.mca");
    std::fs::write(&path, b"invalid-region").unwrap();
    let malformed = inspect(&path, "-1", "-1");
    assert_eq!(malformed.status.code(), Some(1));
    assert!(malformed.stdout.is_empty());
    let mut unsupported = vec![0u8; 12288];
    // Última entrada da região (-1,-1) representa o chunk global (-1,-1).
    unsupported[4092..4096].copy_from_slice(&[0, 0, 2, 1]);
    // Dois bytes: tipo de compressão desconhecido seguido de um byte de payload.
    unsupported[8192..8198].copy_from_slice(&[0, 0, 0, 2, 9, 0]);
    std::fs::write(&path, &unsupported).unwrap();
    let result = inspect(&path, "-1", "-1");
    assert_eq!(result.status.code(), Some(1));
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("suportad"));
    assert_eq!(std::fs::read(&path).unwrap(), unsupported);
}

#[test]
fn populated_legacy_sections_are_inspected_without_source_changes() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("r.-1.-1.mca");
    let original = historical_region();
    std::fs::write(&path, &original).unwrap();
    let result = inspect(&path, "-1", "-1");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["chunk_present"], true);
    assert_eq!(report["server_world_loading_implemented"], false);
    assert_eq!(report["format"], "pocketmine_legacy_anvil_columns");
    let chunk = &report["chunk"];
    assert_eq!(chunk["timestamp"], 1234);
    assert_eq!(chunk["last_update"], 123);
    assert_eq!(chunk["inhabited_time"], 456);
    assert_eq!(chunk["terrain_populated"], true);
    assert_eq!(chunk["height"], 128);
    assert_eq!(chunk["blocks_total"], 32768);
    assert_eq!(
        chunk["block_counts"],
        serde_json::json!([
            {"id": 0, "count": 32766}, {"id": 1, "count": 1}, {"id": 7, "count": 1}
        ])
    );
    assert_eq!(
        chunk["sky_light"],
        serde_json::json!({"minimum": 15, "maximum": 15, "non_zero_blocks": 32768})
    );
    assert_eq!(
        chunk["block_light"],
        serde_json::json!({"minimum": 0, "maximum": 5, "non_zero_blocks": 1})
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
}
