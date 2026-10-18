//! Ensaio offline limitado de expansão, cache, persistência e recuperação.
use aetheris_storage::{ChunkStore, DurableBatch, StorageError};
use aetheris_world::{
    Block, CACHE_ENTRY_BYTES, Chunk, ChunkPos, World, biomes::BiomeGenerator,
    climate::ClimateGenerator, landscape::LandscapeGenerator, nature::NatureGenerator,
    terrain::TerrainGenerator, underground::UndergroundGenerator,
};
use serde_json::json;
use std::{collections::BTreeSet, error::Error, time::Instant};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
fn generate(kind: &str, seed: i32, pos: ChunkPos) -> Result<Chunk> {
    Ok(match kind {
        "flat" => Chunk::flat(pos),
        "terrain" => TerrainGenerator::new(seed).generate(pos),
        "biomes" => BiomeGenerator::new(seed).generate(pos),
        "underground" => UndergroundGenerator::new(seed).generate(pos),
        "nature" => NatureGenerator::new(seed).generate(pos),
        "landscape" => LandscapeGenerator::new(seed).generate(pos),
        "climate" => ClimateGenerator::new(seed).generate(pos),
        _ => return Err("gerador desconhecido".into()),
    })
}
fn positions(count: usize) -> Vec<ChunkPos> {
    let mut positions = vec![
        ChunkPos {
            x: -62500,
            z: -62500,
        },
        ChunkPos { x: 62499, z: 62499 },
        ChunkPos {
            x: -62500,
            z: 62499,
        },
        ChunkPos {
            x: 62499,
            z: -62500,
        },
    ];
    let remaining = count - positions.len();
    let side = (remaining as f64).sqrt().ceil() as i32;
    for i in 0..remaining as i32 {
        positions.push(ChunkPos {
            x: i % side - side / 2,
            z: i / side - side / 2,
        });
    }
    positions
}
fn invariant(ok: bool, reason: &str) -> Result<()> {
    if !ok {
        return Err(reason.into());
    }
    Ok(())
}
fn percentile(samples: &mut [f64], percent: usize) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[(samples.len() * percent).div_ceil(100) - 1] * 1000.0
}
fn rss_peak() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|l| l.starts_with("VmHWM:"))?
        .split_whitespace()
        .nth(1)?
        .parse::<u64>()
        .ok()?
        .checked_mul(1024)
}
fn run(kind: &str, count: usize, entries: usize, seed: i32) -> Result<serde_json::Value> {
    let directory = tempfile::tempdir()?;
    let identity = format!("{kind}-v1");
    let mut store = ChunkStore::open_with_generator(directory.path(), seed, &identity)?;
    let mut world = World::new(entries * CACHE_ENTRY_BYTES)?;
    let positions = positions(count);
    invariant(
        positions.iter().copied().collect::<BTreeSet<_>>().len() == count,
        "perfil repetiu posições",
    )?;
    let mut manifest = Vec::with_capacity(count);
    let mut generation = Vec::with_capacity(count);
    let mut writes = Vec::with_capacity(count);
    let mut max_loaded = 0;
    let start = Instant::now();
    for (i, &pos) in positions.iter().enumerate() {
        let began = Instant::now();
        let chunk = generate(kind, seed, pos)?;
        generation.push(began.elapsed().as_secs_f64());
        let raw_crc = crc32fast::hash(chunk.columns());
        let began = Instant::now();
        store.save(&chunk)?;
        writes.push(began.elapsed().as_secs_f64());
        world.insert(chunk, &[])?;
        if i % 97 == 0 {
            let [x, z] = pos.block_origin()?;
            let revision = world.set_block(x + 15, 125, z + 15, Block { id: 41, data: 0 })?;
            let (_, snapshot) = world.snapshot(pos)?;
            store.commit(&DurableBatch {
                chunks: vec![snapshot],
                ..Default::default()
            })?;
            world.mark_saved(pos, revision);
        }
        let expected_crc = crc32fast::hash(world.chunk(pos)?.columns());
        manifest.push((pos, raw_crc, expected_crc));
        max_loaded = max_loaded.max(world.loaded());
        invariant(
            world.loaded() <= entries && world.dirty().is_empty(),
            "cache ou confirmação inválidos",
        )?;
    }
    // Nenhum chunk da primeira parte é regenerado ou reescrito pela expansão.
    for &(pos, _, expected) in manifest.iter().rev() {
        let loaded = store
            .load(pos)?
            .ok_or("chunk desapareceu durante expansão")?;
        invariant(
            crc32fast::hash(loaded.columns()) == expected,
            "expansão alterou chunk existente",
        )?;
        world.insert(loaded, &[])?;
    }
    drop(store);
    let metadata = std::fs::read(directory.path().join("world.toml"))?;
    invariant(
        matches!(
            ChunkStore::open_with_generator(directory.path(), seed.wrapping_add(1), &identity),
            Err(StorageError::Metadata)
        ),
        "seed incompatível foi aceita",
    )?;
    invariant(
        matches!(
            ChunkStore::open_with_generator(directory.path(), seed, "outro-v1"),
            Err(StorageError::Metadata)
        ),
        "gerador incompatível foi aceito",
    )?;
    invariant(
        std::fs::read(directory.path().join("world.toml"))? == metadata,
        "metadados foram sobrescritos",
    )?;
    store = ChunkStore::open_existing(directory.path())?;
    let mut aggregate = crc32fast::Hasher::new();
    for &(pos, raw, saved) in &manifest {
        let loaded = store.load(pos)?.ok_or("chunk desapareceu após reinício")?;
        invariant(
            crc32fast::hash(loaded.columns()) == saved,
            "reinício alterou dados persistidos",
        )?;
        aggregate.update(&pos.x.to_be_bytes());
        aggregate.update(&pos.z.to_be_bytes());
        aggregate.update(&saved.to_be_bytes());
        // Amostra esparsa fora do disco: reinicializar o gerador não depende de exploração anterior.
        if pos.x.unsigned_abs() > 62000 {
            invariant(
                crc32fast::hash(generate(kind, seed, pos)?.columns()) == raw,
                "regeneração por seed divergiu",
            )?;
        }
    }
    let missing = ChunkPos { x: 50000, z: 50000 };
    invariant(
        store.load(missing)?.is_none(),
        "consulta ausente gerou terreno",
    )?;
    // Corromper somente um arquivo temporário prova a distinção entre falta e erro.
    let pos = positions[0];
    let file = directory
        .path()
        .join(format!("chunk_{}_{}.aech", pos.x, pos.z));
    let bytes = std::fs::read(&file)?;
    let mut damaged = bytes.clone();
    damaged[25] ^= 1;
    std::fs::write(&file, &damaged)?;
    invariant(
        matches!(store.load(pos), Err(StorageError::Corrupt)),
        "corrupção virou ausência",
    )?;
    invariant(
        std::fs::read(&file)? == damaged,
        "arquivo corrompido foi regenerado",
    )?;
    std::fs::write(&file, bytes)?;
    store.check_integrity().map_err(std::io::Error::other)?;
    let disk_bytes = std::fs::read_dir(directory.path())?
        .try_fold(0u64, |total, e| -> std::io::Result<_> {
            Ok(total + e?.metadata()?.len())
        })?;
    Ok(json!({
        "result":"PASS", "generator":identity, "seed":seed, "chunks":count,
        "cache_entries":entries, "maximum_resident_chunks":max_loaded,
        "payload_bytes_generated":count * aetheris_world::COLUMNS_BYTES,
        "disk_bytes":disk_bytes, "elapsed_seconds":start.elapsed().as_secs_f64(),
        "generation_p50_ms":percentile(&mut generation,50),
        "generation_p95_ms":percentile(&mut generation,95),
        "generation_p99_ms":percentile(&mut generation,99),
        "save_p95_ms":percentile(&mut writes,95), "process_peak_rss_bytes":rss_peak(),
        "manifest_crc32":aggregate.finalize(), "mutation_stride":97,
        "restart_existing_chunks":"PASS", "reverse_order_eviction":"PASS",
        "seed_generator_immutable":"PASS", "corruption_preserved":"PASS",
        "coordinate_extent_blocks":[-1_000_000,999_999],
        "measurement":"offline, processo isolado; sem rede/TPS/compatibilidade vanilla",
    }))
}
fn main() -> Result<()> {
    let mut kind = "flat".to_owned();
    let mut count = 256;
    let mut entries = 8;
    let mut seed = 12345;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let value = args.next().ok_or("opção sem valor")?;
        match arg.as_str() {
            "--generator" => kind = value,
            "--chunks" => count = value.parse()?,
            "--cache-entries" => entries = value.parse()?,
            "--seed" => seed = value.parse()?,
            _ => return Err("opção desconhecida".into()),
        }
    }
    invariant(
        (16..=16384).contains(&count) && (4..=128).contains(&entries) && count > entries,
        "cotas inválidas: chunks 16..16384, cache 4..128 menor que chunks",
    )?;
    println!("{}", run(&kind, count, entries, seed)?);
    Ok(())
}
