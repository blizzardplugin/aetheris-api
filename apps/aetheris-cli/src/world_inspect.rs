//! Inspeção somente leitura de uma coluna Anvil histórica, separada do mundo ativo.
use crate::{Catalog, CliError};
use aetheris_anvil::{ImportedChunk, Region};
use aetheris_world::{BLOCKS, ChunkPos, HEIGHT};
use serde::Serialize;
use std::{ffi::OsString, path::PathBuf};

struct Arguments {
    region: PathBuf,
    region_x: i32,
    region_z: i32,
    chunk_x: i32,
    chunk_z: i32,
    json: bool,
    language: String,
}
#[derive(Serialize)]
struct BlockCount {
    id: u8,
    count: u32,
}
#[derive(Serialize)]
struct LightSummary {
    minimum: u8,
    maximum: u8,
    non_zero_blocks: u32,
}
#[derive(Serialize)]
struct ChunkSummary {
    height: usize,
    timestamp: u32,
    last_update: Option<i64>,
    inhabited_time: Option<i64>,
    terrain_populated: Option<bool>,
    terrain_generated: Option<bool>,
    light_populated: Option<bool>,
    blocks_total: usize,
    block_counts: Vec<BlockCount>,
    sky_light: LightSummary,
    block_light: LightSummary,
}
#[derive(Serialize)]
struct Report {
    operation: &'static str,
    read_only: bool,
    server_world_loading_implemented: bool,
    region_x: i32,
    region_z: i32,
    chunk_x: i32,
    chunk_z: i32,
    chunk_present: bool,
    format: Option<&'static str>,
    chunk: Option<ChunkSummary>,
}

fn coordinate(value: OsString) -> Result<i32, CliError> {
    let value = value
        .to_str()
        .filter(|value| value.len() <= 11)
        .ok_or(CliError::Arguments)?;
    value.parse().map_err(|_| CliError::Arguments)
}
fn arguments(input: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, CliError> {
    let mut args = input.into_iter();
    if args.next().as_deref().and_then(|arg| arg.to_str()) != Some("world") {
        return Err(CliError::Arguments);
    }
    match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("inspect") => {}
        Some("--help" | "-h") | None => return Ok(None),
        _ => return Err(CliError::Arguments),
    }
    let (mut region, mut region_x, mut region_z, mut chunk_x, mut chunk_z) =
        (None, None, None, None, None);
    let mut json = false;
    let mut language = None;
    let mut count = 0;
    while let Some(arg) = args.next() {
        count += 1;
        if count > 7 {
            return Err(CliError::Arguments);
        }
        match arg.to_str() {
            Some("--region") if region.is_none() => {
                let path = PathBuf::from(args.next().ok_or(CliError::Arguments)?);
                if path.as_os_str().is_empty() {
                    return Err(CliError::Arguments);
                }
                region = Some(path);
            }
            Some("--region-x") if region_x.is_none() => {
                region_x = Some(coordinate(args.next().ok_or(CliError::Arguments)?)?)
            }
            Some("--region-z") if region_z.is_none() => {
                region_z = Some(coordinate(args.next().ok_or(CliError::Arguments)?)?)
            }
            Some("--chunk-x") if chunk_x.is_none() => {
                chunk_x = Some(coordinate(args.next().ok_or(CliError::Arguments)?)?)
            }
            Some("--chunk-z") if chunk_z.is_none() => {
                chunk_z = Some(coordinate(args.next().ok_or(CliError::Arguments)?)?)
            }
            Some("--json") if !json => json = true,
            Some("--language") if language.is_none() => {
                let value = args.next().ok_or(CliError::Arguments)?;
                language = Some(match value.to_str() {
                    Some("pt-BR") => "pt-BR".to_owned(),
                    Some("en-US") => "en-US".to_owned(),
                    _ => return Err(CliError::Arguments),
                });
            }
            Some("--help" | "-h") => return Ok(None),
            _ => return Err(CliError::Arguments),
        }
    }
    Ok(Some(Arguments {
        region: region.ok_or(CliError::Arguments)?,
        region_x: region_x.ok_or(CliError::Arguments)?,
        region_z: region_z.ok_or(CliError::Arguments)?,
        chunk_x: chunk_x.ok_or(CliError::Arguments)?,
        chunk_z: chunk_z.ok_or(CliError::Arguments)?,
        json,
        language: language.unwrap_or_else(|| "pt-BR".to_owned()),
    }))
}

fn light_summary(bytes: &[u8]) -> LightSummary {
    let mut histogram = [0u32; 16];
    for byte in bytes {
        histogram[(byte & 15) as usize] += 1;
        histogram[(byte >> 4) as usize] += 1;
    }
    LightSummary {
        minimum: histogram.iter().position(|count| *count > 0).unwrap_or(0) as u8,
        maximum: histogram.iter().rposition(|count| *count > 0).unwrap_or(0) as u8,
        non_zero_blocks: histogram.iter().skip(1).sum(),
    }
}
fn chunk_summary(imported: ImportedChunk) -> ChunkSummary {
    let columns = imported.chunk.columns();
    let mut blocks = [0u32; 256];
    for id in &columns[..BLOCKS] {
        blocks[*id as usize] += 1;
    }
    let sky_start = BLOCKS + BLOCKS / 2;
    let block_start = sky_start + BLOCKS / 2;
    ChunkSummary {
        height: HEIGHT,
        timestamp: imported.metadata.timestamp,
        last_update: imported.metadata.last_update,
        inhabited_time: imported.metadata.inhabited_time,
        terrain_populated: imported.metadata.terrain_populated,
        terrain_generated: imported.metadata.terrain_generated,
        light_populated: imported.metadata.light_populated,
        blocks_total: BLOCKS,
        block_counts: blocks
            .into_iter()
            .enumerate()
            .filter(|(_, count)| *count > 0)
            .map(|(id, count)| BlockCount {
                id: id as u8,
                count,
            })
            .collect(),
        sky_light: light_summary(&columns[sky_start..block_start]),
        block_light: light_summary(&columns[block_start..block_start + BLOCKS / 2]),
    }
}
pub(super) fn run(input: impl IntoIterator<Item = OsString>) -> Result<u8, CliError> {
    let Some(arguments) = arguments(input)? else {
        println!("{}", Catalog::new("pt-BR").get("world_usage"));
        return Ok(0);
    };
    let catalog = Catalog::new(&arguments.language);
    let mut region = Region::open(&arguments.region, arguments.region_x, arguments.region_z)?;
    let imported = region.read_chunk(ChunkPos {
        x: arguments.chunk_x,
        z: arguments.chunk_z,
    })?;
    let report = Report {
        operation: "world_inspect",
        read_only: true,
        server_world_loading_implemented: false,
        region_x: arguments.region_x,
        region_z: arguments.region_z,
        chunk_x: arguments.chunk_x,
        chunk_z: arguments.chunk_z,
        chunk_present: imported.is_some(),
        format: imported.as_ref().map(|_| "pocketmine_legacy_anvil_columns"),
        chunk: imported.map(chunk_summary),
    };
    if arguments.json {
        println!(
            "{}",
            serde_json::to_string(&report).map_err(|_| CliError::Output)?
        );
    } else {
        println!(
            "{}\n{}: {}, {}\n{}: {}, {}\n{}: {}",
            catalog.get("world_inspected"),
            catalog.get("world_region"),
            report.region_x,
            report.region_z,
            catalog.get("world_chunk"),
            report.chunk_x,
            report.chunk_z,
            catalog.get("state"),
            catalog.get(if report.chunk_present {
                "world_present"
            } else {
                "world_missing"
            })
        );
        if let Some(chunk) = report.chunk {
            println!(
                "{}: {}\n{}: {}",
                catalog.get("world_timestamp"),
                chunk.timestamp,
                catalog.get("world_blocks"),
                chunk.blocks_total
            );
            for block in chunk.block_counts {
                println!("  ID {}: {}", block.id, block.count);
            }
            println!(
                "{}: {}..{}, {}\n{}: {}..{}, {}",
                catalog.get("world_sky_light"),
                chunk.sky_light.minimum,
                chunk.sky_light.maximum,
                chunk.sky_light.non_zero_blocks,
                catalog.get("world_block_light"),
                chunk.block_light.minimum,
                chunk.block_light.maximum,
                chunk.block_light.non_zero_blocks
            );
        }
        println!("{}", catalog.get("world_read_only"));
    }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn negative_coordinates_and_parser_bounds() {
        let valid = [
            "world",
            "inspect",
            "--region",
            "r.-1.-1.mca",
            "--region-x",
            "-1",
            "--region-z",
            "-1",
            "--chunk-x",
            "-1",
            "--chunk-z",
            "-32",
            "--json",
        ];
        let parsed = arguments(valid.iter().map(OsString::from))
            .unwrap()
            .unwrap();
        assert_eq!(
            (
                parsed.region_x,
                parsed.region_z,
                parsed.chunk_x,
                parsed.chunk_z
            ),
            (-1, -1, -1, -32)
        );
        assert!(parsed.json);
        assert_eq!(parsed.language, "pt-BR");
        let mut duplicate = valid.to_vec();
        duplicate.extend(["--chunk-x", "1"]);
        assert!(arguments(duplicate.iter().map(OsString::from)).is_err());
        let mut overflow = valid;
        overflow[9] = "2147483648";
        assert!(arguments(overflow.iter().map(OsString::from)).is_err());
        assert!(
            arguments(
                ["world", "inspect", "--region", "r.mca"]
                    .iter()
                    .map(OsString::from)
            )
            .is_err()
        );
    }
    #[test]
    fn light_summary_decodes_both_nibbles() {
        let summary = light_summary(&[0x20, 0xf1]);
        assert_eq!(
            (summary.minimum, summary.maximum, summary.non_zero_blocks),
            (0, 15, 3)
        );
    }
}
