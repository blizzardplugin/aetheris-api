//! Offline generation/export and independent columns comparison; never opens a live store.
use crate::CliError;
use aetheris_world::{BLOCKS, COLUMNS_BYTES, Chunk, ChunkPos};
use serde::Serialize;
use std::{
    ffi::OsString,
    io::{Read, Write},
    path::PathBuf,
};
#[derive(Serialize)]
struct Difference {
    position: [i32; 3],
    generated: [u8; 2],
    reference: [u8; 2],
}
#[derive(Serialize)]
struct Comparison {
    blocks_different: usize,
    metadata_different: usize,
    biomes_different: usize,
    sky_light_bytes_different: usize,
    block_light_bytes_different: usize,
    columns_equal: bool,
    first_differences: Vec<Difference>,
    reference_provenance: &'static str,
}
#[derive(Serialize)]
struct Report {
    operation: &'static str,
    generator: String,
    seed: i32,
    chunk: [i32; 2],
    dimension: u8,
    certified_vanilla_parity: bool,
    blocks: Vec<(u8, usize)>,
    features: Option<FeatureReport>,
    comparison: Option<Comparison>,
}
#[derive(Serialize)]
struct FeatureReport {
    chests: Vec<[i32; 3]>,
    blaze_spawners: Vec<[i32; 3]>,
    nearby_fortresses: Vec<FortressReport>,
}
#[derive(Serialize)]
struct FortressReport {
    start_chunk: [i32; 2],
    pieces: usize,
    chests: Vec<[i64; 3]>,
    blaze_spawners: Vec<[i64; 3]>,
}
fn compare(a: &Chunk, b: &Chunk) -> Comparison {
    let pos = a.position();
    let mut report = Comparison {
        blocks_different: 0,
        metadata_different: 0,
        biomes_different: 0,
        sky_light_bytes_different: 0,
        block_light_bytes_different: 0,
        columns_equal: a.columns() == b.columns(),
        first_differences: Vec::new(),
        reference_provenance: "operator_supplied_unverified",
    };
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..128 {
                let aa = a.block(x, y, z).unwrap();
                let bb = b.block(x, y, z).unwrap();
                report.blocks_different += usize::from(aa.id != bb.id);
                report.metadata_different += usize::from(aa.data != bb.data);
                if aa != bb && report.first_differences.len() < 8 {
                    report.first_differences.push(Difference {
                        position: [
                            pos.x * 16 + i32::from(x),
                            i32::from(y),
                            pos.z * 16 + i32::from(z),
                        ],
                        generated: [aa.id, aa.data],
                        reference: [bb.id, bb.data],
                    });
                }
            }
            let offset =
                BLOCKS + 3 * (BLOCKS / 2) + 256 + (usize::from(z) * 16 + usize::from(x)) * 4;
            report.biomes_different +=
                usize::from(a.columns()[offset..offset + 4] != b.columns()[offset..offset + 4]);
        }
    }
    let sky = BLOCKS + BLOCKS / 2;
    report.sky_light_bytes_different = a.columns()[sky..sky + BLOCKS / 2]
        .iter()
        .zip(&b.columns()[sky..sky + BLOCKS / 2])
        .filter(|(a, b)| a != b)
        .count();
    let light = sky + BLOCKS / 2;
    report.block_light_bytes_different = a.columns()[light..light + BLOCKS / 2]
        .iter()
        .zip(&b.columns()[light..light + BLOCKS / 2])
        .filter(|(a, b)| a != b)
        .count();
    report
}
pub(super) fn run(input: impl IntoIterator<Item = OsString>) -> Result<u8, CliError> {
    let mut input = input.into_iter();
    input.next();
    input.next();
    let mut args = std::collections::BTreeMap::new();
    for _ in 0..8 {
        let Some(key) = input.next() else {
            break;
        };
        if key == "--help" {
            println!(
                "world generate --generator nether|flat|terrain|biomes|underground|nature|landscape|climate --seed N --chunk-x X --chunk-z Z [--output-columns NEW_FILE] [--reference-columns FILE]"
            );
            return Ok(0);
        }
        let key = key.to_str().ok_or(CliError::Arguments)?.to_owned();
        if !matches!(
            key.as_str(),
            "--generator"
                | "--seed"
                | "--chunk-x"
                | "--chunk-z"
                | "--output-columns"
                | "--reference-columns"
        ) || args
            .insert(key, input.next().ok_or(CliError::Arguments)?)
            .is_some()
        {
            return Err(CliError::Arguments);
        }
    }
    if input.next().is_some() {
        return Err(CliError::Arguments);
    }
    let number = |key: &str| {
        args.get(key)
            .and_then(|s| s.to_str())
            .and_then(|s| s.parse::<i32>().ok())
            .ok_or(CliError::Arguments)
    };
    let seed = number("--seed")?;
    let pos = ChunkPos {
        x: number("--chunk-x")?,
        z: number("--chunk-z")?,
    };
    pos.block_origin().map_err(|_| CliError::Arguments)?;
    let generator = args
        .get("--generator")
        .and_then(|s| s.to_str())
        .ok_or(CliError::Arguments)?;
    let mut features = None;
    let chunk = match generator {
        "nether" => {
            let g = aetheris_world::nether::NetherGenerator::new(seed);
            let f = g.features(pos);
            features = Some(FeatureReport {
                chests: f.chests.into_iter().map(|c| c.position).collect(),
                blaze_spawners: f.spawners,
                nearby_fortresses: g
                    .fortresses(pos)
                    .into_iter()
                    .map(|f| FortressReport {
                        start_chunk: [f.start.x, f.start.z],
                        pieces: f.pieces.len(),
                        chests: f.pieces.iter().filter_map(|p| p.chest_position()).collect(),
                        blaze_spawners: f
                            .pieces
                            .iter()
                            .filter_map(|p| p.spawner_position())
                            .collect(),
                    })
                    .collect(),
            });
            g.generate(pos)
        }
        "flat" => Chunk::flat(pos),
        "terrain" => aetheris_world::terrain::TerrainGenerator::new(seed).generate(pos),
        "biomes" => aetheris_world::biomes::BiomeGenerator::new(seed).generate(pos),
        "underground" => aetheris_world::underground::UndergroundGenerator::new(seed).generate(pos),
        "nature" => aetheris_world::nature::NatureGenerator::new(seed).generate(pos),
        "landscape" => aetheris_world::landscape::LandscapeGenerator::new(seed).generate(pos),
        "climate" => aetheris_world::climate::ClimateGenerator::new(seed).generate(pos),
        _ => return Err(CliError::Arguments),
    };
    let comparison = if let Some(path) = args.get("--reference-columns") {
        let mut bytes = Vec::new();
        std::fs::File::open(PathBuf::from(path))?
            .take(COLUMNS_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        let reference = Chunk::from_columns(pos, bytes).map_err(|_| CliError::Config)?;
        Some(compare(&chunk, &reference))
    } else {
        None
    };
    if let Some(path) = args.get("--output-columns") {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(PathBuf::from(path))?;
        file.write_all(chunk.columns())?;
        file.sync_all()?;
    }
    let mut counts = [0usize; 256];
    for &id in &chunk.columns()[..BLOCKS] {
        counts[usize::from(id)] += 1;
    }
    let failed = comparison.as_ref().is_some_and(|c| !c.columns_equal);
    let report = Report {
        operation: "world_generate",
        generator: format!("{generator}-v1"),
        seed,
        chunk: [pos.x, pos.z],
        dimension: u8::from(generator == "nether"),
        certified_vanilla_parity: false,
        blocks: counts
            .into_iter()
            .enumerate()
            .filter(|(_, n)| *n > 0)
            .map(|(id, n)| (id as u8, n))
            .collect(),
        features,
        comparison,
    };
    println!(
        "{}",
        serde_json::to_string(&report).map_err(|_| CliError::Output)?
    );
    Ok(if failed { 2 } else { 0 })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comparison_reports_actual_voxels_metadata_biomes_and_lights() {
        let p = ChunkPos { x: -1, z: 0 };
        let a = Chunk::flat(p);
        let mut b = a.clone();
        assert!(compare(&a, &b).columns_equal);
        b.set_block(15, 5, 0, aetheris_world::Block { id: 54, data: 3 })
            .unwrap();
        let diff = compare(&a, &b);
        assert_eq!(diff.blocks_different, 1);
        assert_eq!(diff.metadata_different, 1);
        assert_eq!(diff.first_differences[0].position, [-1, 5, 0]);
        assert_eq!(diff.biomes_different, 0);
        assert!(!diff.columns_equal);
    }
}
