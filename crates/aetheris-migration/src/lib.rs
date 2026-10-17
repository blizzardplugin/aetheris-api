//! Migração offline transacional: origem imutável, arquivo histórico e destino exclusivo.
//! Não autentica identidades nem infere equivalência de comportamentos entre motores.
mod convert;
mod historical;
mod nbt;
#[cfg(test)]
mod tests;
use aetheris_anvil::{
    Region,
    nbt::{Tag, parse, parse_many},
};
use aetheris_storage::{ChunkStore, DurableBatch, InventoryKey, SimulationSnapshot, StoredWeather};
use aetheris_world::{Chunk, ChunkPos};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};
/// Falha operacional ou incompatibilidade impede aprovação/publicação do mundo convertido.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Falha de arquivo.
    #[error("migração: {0}")]
    Io(#[from] std::io::Error),
    /// Formato/estado sem equivalente seguro.
    #[error("migração recusada: {0}")]
    Unsupported(String),
    /// Dados inválidos ou fora das cotas.
    #[error("dados de migração inválidos: {0}")]
    Data(String),
    /// Leitor Anvil/NBT.
    #[error(transparent)]
    Anvil(#[from] aetheris_anvil::AnvilError),
    /// Leitor LevelDB.
    #[error(transparent)]
    Leveldb(#[from] aetheris_leveldb::LevelDbError),
    /// Persistência própria.
    #[error(transparent)]
    Storage(#[from] aetheris_storage::StorageError),
}
/// Resultado de migração.
pub type Result<T> = std::result::Result<T, Error>;
/// Formato explícito, nunca detectado pela extensão do diretório.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Save nativo, inclusive versões antigas de AESM e journal pendente.
    Aetheris,
    /// PocketMine 2.x MCA, colunas de 128 blocos e NBT big-endian.
    Anvil,
    /// PocketMine 2.x LevelDB versão 2 e NBT little-endian concatenado.
    Leveldb,
}
/// Cotas da operação offline, distintas das cotas de simulação residente.
#[derive(Clone, Debug)]
pub struct Limits {
    /// Bytes totais do snapshot arquivado.
    pub source_bytes: u64,
    /// Arquivos regulares totais.
    pub files: usize,
    /// Chunks vivos convertidos.
    pub chunks: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            source_bytes: 8 * 1024 * 1024 * 1024,
            files: 131072,
            chunks: 65536,
        }
    }
}
/// Operação somente offline; snapshots históricos precisam vir de servidor/cliente parado.
pub struct Options {
    /// Diretório inteiro do mundo, incluindo level.dat, region/ ou db/.
    pub source: PathBuf,
    /// Diretório novo para world/, archive/, relatório e configuração.
    pub destination: PathBuf,
    /// Formato declarado.
    pub format: Format,
    /// Executa conversão/verificação em temporário sem publicar destination.
    pub check_only: bool,
    /// Associação explícita de dono histórico para domínio+UUID do Aetheris.
    pub identities: BTreeMap<String, InventoryKey>,
    /// Optional stopped PocketMine players directory, usually outside the world root.
    pub players: Option<PathBuf>,
    /// Optional stopped plugin-data directory; contents are retained for converted plugins.
    pub plugin_data: Option<PathBuf>,
    /// Cotas verificadas antes e durante a operação.
    pub limits: Limits,
}
/// Inventário de arquivos; CRC32 detecta corrupção, não autentica o snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArchivedFile {
    /// Caminho relativo portable.
    pub path: String,
    /// Comprimento exato.
    pub bytes: u64,
    /// CRC32 do conteúdo preservado.
    pub crc32: u32,
}
/// Evidência serializável da conversão efetivamente validada.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Versão do contrato do relatório.
    pub version: u8,
    /// Formato informado.
    pub format: Format,
    /// Destino publicado; false em --check.
    pub published: bool,
    /// Mundo estrangeiro convertido não consulta a fonte original em runtime.
    pub self_contained: bool,
    /// Origem canonicalizada.
    pub source: PathBuf,
    /// Diretório do mundo executável, sob destination/world.
    pub world: PathBuf,
    /// Seed compatível com o motor.
    pub seed: i32,
    /// Identidade de geração preservada ou imported-v1.
    pub generator: String,
    /// Spawn importado; None em upgrade nativo, que usa a configuração existente.
    pub spawn: Option<[f32; 3]>,
    /// Chunks migrados.
    pub chunks: usize,
    /// Entidades ativas migradas.
    pub entities: usize,
    /// Block containers migrados.
    pub containers: usize,
    /// Placas com texto reativado na transmissão do chunk.
    pub signs: usize,
    /// Temporizadores de fluido/fogo migrados.
    pub ticks: usize,
    /// Explicitly associated PHP player inventories applied to the new save.
    pub players: usize,
    /// Slapper NPCs active in the new runtime.
    pub npcs: usize,
    /// Native spawners applied to the new runtime.
    pub spawners: usize,
    /// Historical plugin-data files available from the runtime host API.
    pub plugin_files: usize,
    /// Additional tile fields available to clients and the native runtime.
    pub historical_tiles: usize,
    /// Large additional item-NBT compounds in the active document library.
    pub item_nbt_documents: usize,
    /// Indexed additional historical compounds; preserved fields do not implement PHP behavior.
    pub retained_nbt_records: usize,
    /// Arquivos preservados byte a byte.
    pub archive: Vec<ArchivedFile>,
    /// Semânticas deliberadamente distintas que exigem avaliação do operador.
    pub policies: Vec<String>,
}
fn fail(message: impl Into<String>) -> Error {
    Error::Data(message.into())
}
fn json(value: &impl Serialize) -> Result<Vec<u8>> {
    serde_json::to_vec_pretty(value).map_err(|e| fail(e.to_string()))
}
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut f = OpenOptions::new().create_new(true).write(true).open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}
fn sync_directories(root: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        for entry in fs::read_dir(root)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                sync_directories(&entry.path())?;
            }
        }
        File::open(root)?.sync_all()?;
    }
    #[cfg(not(unix))]
    let _ = root;
    Ok(())
}
fn bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
    let m = fs::symlink_metadata(path)?;
    if !m.is_file() || m.len() > limit as u64 {
        return Err(fail(format!("tipo/tamanho: {}", path.display())));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit || bytes.len() as u64 != m.len() {
        return Err(fail("arquivo alterado durante leitura"));
    }
    Ok(bytes)
}
fn inventory(root: &Path, limits: &Limits) -> Result<Vec<ArchivedFile>> {
    fn walk(
        root: &Path,
        dir: &Path,
        out: &mut Vec<ArchivedFile>,
        total: &mut u64,
        limits: &Limits,
        depth: usize,
    ) -> Result<()> {
        if depth > 16 {
            return Err(fail("profundidade de diretórios"));
        }
        let mut entries = fs::read_dir(dir)?
            .take(limits.files + 1)
            .collect::<std::io::Result<Vec<_>>>()?;
        entries.sort_by_key(|e| e.file_name());
        if entries.len() > limits.files {
            return Err(fail("cota de arquivos/diretórios"));
        }
        for e in entries {
            let ft = e.file_type()?;
            if ft.is_dir() {
                walk(root, &e.path(), out, total, limits, depth + 1)?;
                continue;
            }
            if !ft.is_file() {
                return Err(fail("links/dispositivos não são aceitos no snapshot"));
            }
            if out.len() >= limits.files {
                return Err(fail("cota de arquivos"));
            }
            let size = e.metadata()?.len();
            *total = total
                .checked_add(size)
                .ok_or_else(|| fail("overflow de bytes"))?;
            if *total > limits.source_bytes {
                return Err(fail("cota de bytes da origem"));
            }
            let path = e.path();
            let relative = path
                .strip_prefix(root)
                .map_err(|_| fail("caminho relativo"))?;
            let name = relative
                .to_str()
                .ok_or_else(|| fail("caminho deve ser UTF-8"))?
                .replace('\\', "/");
            if name.contains(':') || name.chars().any(char::is_control) {
                return Err(fail("nome de arquivo não portátil"));
            }
            let mut h = crc32fast::Hasher::new();
            let mut f = File::open(&path)?;
            let mut buf = [0; 65536];
            let mut read = 0u64;
            loop {
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                read += n as u64;
                if read > size {
                    return Err(fail("origem mudou durante leitura"));
                }
                h.update(&buf[..n]);
            }
            if read != size {
                return Err(fail("origem truncada durante leitura"));
            }
            out.push(ArchivedFile {
                path: name,
                bytes: size,
                crc32: h.finalize(),
            });
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(root, root, &mut files, &mut 0, limits, 0)?;
    Ok(files)
}
fn copy_files(source: &Path, destination: &Path, files: &[ArchivedFile]) -> Result<()> {
    fs::create_dir(destination)?;
    for entry in files {
        let target = destination.join(&entry.path);
        fs::create_dir_all(
            target
                .parent()
                .ok_or_else(|| fail("diretório de arquivo"))?,
        )?;
        let mut input = File::open(source.join(&entry.path))?;
        let mut output = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&target)?;
        let mut hasher = crc32fast::Hasher::new();
        let mut bytes = 0u64;
        let mut buf = [0; 65536];
        loop {
            let n = input.read(&mut buf)?;
            if n == 0 {
                break;
            }
            bytes += n as u64;
            if bytes > entry.bytes {
                return Err(fail("origem mudou na cópia"));
            }
            hasher.update(&buf[..n]);
            output.write_all(&buf[..n])?;
        }
        if bytes != entry.bytes || hasher.finalize() != entry.crc32 {
            return Err(fail("origem mudou/checksum de cópia"));
        }
        output.sync_all()?;
    }
    Ok(())
}
fn decompress(input: &[u8], gzip: bool) -> Result<Vec<u8>> {
    let r: Box<dyn Read + '_> = if gzip {
        Box::new(flate2::read::GzDecoder::new(input))
    } else {
        Box::new(flate2::read::ZlibDecoder::new(input))
    };
    let mut bytes = Vec::new();
    r.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > 1024 * 1024 {
        return Err(fail("metadados expandidos excedem 1 MiB"));
    }
    Ok(bytes)
}
#[derive(Deserialize)]
struct NativeMetadata {
    seed: i32,
    generator: String,
}
fn world_metadata(
    root: &Path,
    format: Format,
    state: &mut SimulationSnapshot,
) -> Result<(i32, [f32; 3])> {
    use nbt::*;
    let raw = bounded(&root.join("level.dat"), 1024 * 1024)?;
    let (data, little) = match format {
        Format::Anvil => (decompress(&raw, true)?, false),
        Format::Leveldb => {
            if raw.len() < 8
                || u32::from_le_bytes(raw[..4].try_into().expect("4")) != 3
                || u32::from_le_bytes(raw[4..8].try_into().expect("4")) as usize != raw.len() - 8
            {
                return Err(fail(
                    "cabeçalho level.dat histórico deve ser versão 3 e tamanho exato",
                ));
            }
            (raw[8..].to_vec(), true)
        }
        Format::Aetheris => unreachable!(),
    };
    let roots = parse_many(&data, little)?;
    if roots.len() != 1 {
        return Err(fail("level.dat deve ter uma raiz"));
    }
    let data = if little {
        &roots[0]
    } else {
        required(&roots[0], "Data")?
    };
    let canonical = nbt::encode_from(data, little)?;
    let normalized = parse_many(&canonical, true)?;
    historical::retain_unknown(
        &normalized[0],
        &[
            "RandomSeed",
            "SpawnX",
            "SpawnY",
            "SpawnZ",
            "Time",
            "raining",
            "rainTime",
            "thundering",
            "thunderTime",
        ],
        state,
        String::from("world/level"),
    )?;
    let seed = checked(value(data, "RandomSeed", i64::MAX)?, "seed i32")?;
    let spawn = [
        value(data, "SpawnX", i64::MAX)? as f32 + 0.5,
        value(data, "SpawnY", i64::MAX)? as f32,
        value(data, "SpawnZ", i64::MAX)? as f32 + 0.5,
    ];
    if spawn
        .iter()
        .any(|v| !v.is_finite() || v.abs() > 30_000_000.)
        || !(1.0..=125.0).contains(&spawn[1])
    {
        return Err(fail("spawn histórico fora dos limites"));
    }
    state.time = value(data, "Time", 6000)?.rem_euclid(24000) as u32;
    let rain = value(data, "raining", 0)? != 0;
    let thunder = value(data, "thundering", 0)? != 0;
    let duration = value(data, if thunder { "thunderTime" } else { "rainTime" }, 6000)?;
    if !(1..=1_728_000).contains(&duration) {
        return Err(Error::Unsupported(
            "prazo climático fora do contrato".into(),
        ));
    }
    state.weather = Some(StoredWeather {
        kind: u8::from(rain) | (u8::from(thunder) * 2),
        remaining_ticks: duration as u32,
    });
    Ok((seed, spawn))
}
fn commit_chunk(
    store: &ChunkStore,
    chunk: Chunk,
    records: [&[Tag<'_>]; 3],
    state: &mut SimulationSnapshot,
    opts: &Options,
    report: &mut Report,
) -> Result<()> {
    if report.chunks >= opts.limits.chunks {
        return Err(fail("cota de chunks"));
    }
    let pos = chunk.position();
    if pos.x.unsigned_abs() > 1_874_999 || pos.z.unsigned_abs() > 1_874_999 {
        return Err(fail("chunk fora dos limites"));
    }
    let [entities, tiles, ticks] = records;
    convert::entities(entities, pos, state, &opts.identities)?;
    let containers = convert::containers(tiles, &chunk, state, &opts.identities)?;
    report.containers += containers.len();
    convert::ticks(ticks, &chunk, state)?;
    if !state.valid() {
        return Err(fail("estado convertido inválido/limites globais excedidos"));
    }
    store.commit(&DurableBatch {
        chunks: vec![chunk],
        containers: vec![(pos, containers)],
        ..Default::default()
    })?;
    // A leitura subsequente comprova os codecs persistentes reais.
    store
        .load(pos)?
        .ok_or_else(|| fail("chunk não persistido"))?;
    store.load_containers(pos)?;
    report.chunks += 1;
    Ok(())
}
fn foreign(
    root: &Path,
    store: &ChunkStore,
    opts: &Options,
    state: &mut SimulationSnapshot,
    report: &mut Report,
) -> Result<()> {
    match opts.format {
        Format::Anvil => {
            let mut regions =
                fs::read_dir(root.join("region"))?.collect::<std::io::Result<Vec<_>>>()?;
            regions.sort_by_key(|e| e.file_name());
            for file in regions {
                let name = file.file_name();
                let name = name.to_str().ok_or_else(|| fail("nome de região"))?;
                if !name.ends_with(".mca") {
                    continue;
                }
                let parts: Vec<_> = name.split('.').collect();
                if parts.len() != 4 || parts[0] != "r" {
                    return Err(fail("nome de região inválido"));
                }
                let rx = parts[1].parse().map_err(|_| fail("region.x"))?;
                let rz = parts[2].parse().map_err(|_| fail("region.z"))?;
                let mut region = Region::open(file.path(), rx, rz)?;
                for pos in region.chunk_positions() {
                    let (imported, raw) = region
                        .read_chunk_with_history(pos)?
                        .ok_or_else(|| fail("chunk desapareceu"))?;
                    if imported.metadata.terrain_populated == Some(false)
                        || imported.metadata.terrain_generated == Some(false)
                    {
                        return Err(Error::Unsupported("chunk não gerado/populado".into()));
                    }
                    let original = parse(&raw)?;
                    let canonical = nbt::encode_from(&original, false)?;
                    let trees = parse_many(&canonical, true)?;
                    let level = nbt::required(&trees[0], "Level")?;
                    commit_chunk(
                        store,
                        imported.chunk,
                        [
                            nbt::optional_list(level, "Entities")?,
                            nbt::optional_list(level, "TileEntities")?,
                            nbt::optional_list(level, "TileTicks")?,
                        ],
                        state,
                        opts,
                        report,
                    )?;
                }
            }
        }
        Format::Leveldb => {
            let db = aetheris_leveldb::Database::open(root.join("db"))?;
            for pos in db.chunk_positions()? {
                let (chunk, [entity, tiles, ticks, extra]) = db
                    .read_chunk_with_history(pos)?
                    .ok_or_else(|| fail("chunk desapareceu"))?;
                if !extra.is_empty() && extra != [0; 4] {
                    return Err(Error::Unsupported("ExtraData LevelDB não vazio".into()));
                }
                commit_chunk(
                    store,
                    chunk,
                    [
                        &parse_many(&entity, true)?,
                        &parse_many(&tiles, true)?,
                        &parse_many(&ticks, true)?,
                    ],
                    state,
                    opts,
                    report,
                )?;
            }
        }
        Format::Aetheris => unreachable!(),
    }
    if report.chunks == 0 {
        return Err(fail("nenhum chunk histórico encontrado"));
    }
    Ok(())
}
/// Converte, reabre e valida antes de publicar. Nunca modifica arquivos da origem.
/// Recusa destino existente, sobreposição, links e origem nativa em uso.
/// Após interrupção na publicação, MIGRATION_INCOMPLETE impede abertura do save.
pub fn migrate(opts: &Options) -> Result<Report> {
    if opts.limits.files == 0
        || opts.limits.files > 131072
        || opts.limits.chunks == 0
        || opts.limits.chunks > 65536
        || opts.limits.source_bytes == 0
        || opts.limits.source_bytes > 64 * 1024 * 1024 * 1024
    {
        return Err(fail("cotas inválidas"));
    }
    let folded: std::collections::BTreeSet<_> = opts
        .identities
        .keys()
        .map(|n| n.to_ascii_lowercase())
        .collect();
    if folded.len() != opts.identities.len()
        || opts.identities.len() > 8192
        || opts
            .identities
            .iter()
            .any(|(n, k)| n.is_empty() || n.len() > 128 || k[0] > 1)
    {
        return Err(fail("mapa de identidades inválido"));
    }
    let source = fs::canonicalize(&opts.source)?;
    if !source.is_dir() {
        return Err(fail("origem precisa ser diretório"));
    }
    let name = opts
        .destination
        .file_name()
        .filter(|n| !n.is_empty())
        .ok_or_else(|| fail("destino inválido"))?;
    let parent = opts
        .destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let parent = fs::canonicalize(parent)?;
    let destination = parent.join(name);
    if fs::symlink_metadata(&destination).is_ok()
        || destination.starts_with(&source)
        || source.starts_with(&destination)
    {
        return Err(fail("destino existente ou sobreposto à origem"));
    }
    let _source_lock = if opts.format == Format::Aetheris {
        let path = source.join("world.lock");
        if path.exists() {
            if !fs::symlink_metadata(&path)?.is_file() {
                return Err(fail("lock da origem inválido"));
            }
            let f = File::open(path)?;
            f.try_lock()
                .map_err(|_| Error::Storage(aetheris_storage::StorageError::Locked))?;
            Some(f)
        } else {
            return Err(fail(
                "save nativo sem world.lock; forneça snapshot íntegro parado",
            ));
        }
    } else {
        None
    };
    let files = inventory(&source, &opts.limits)?;
    if opts.format != Format::Aetheris
        && files.iter().any(|f| {
            f.path.starts_with("playerdata/")
                || f.path.starts_with("DIM1/")
                || f.path.starts_with("DIM-1/")
                || f.path.starts_with("dimensions/")
                || f.path.ends_with(".mcr")
        })
    {
        return Err(Error::Unsupported("jogadores, dimensões adicionais ou regiões mcr exigem conversão própria; origem preservada".into()));
    }

    let temp = tempfile::Builder::new()
        .prefix(".aetheris-migrate-")
        .tempdir_in(&parent)?;
    let archive = temp.path().join("archive");
    copy_files(&source, &archive, &files)?;
    if inventory(&source, &opts.limits)? != files {
        return Err(fail(
            "origem mudou durante snapshot; pare o servidor/cliente",
        ));
    }
    let mut associated_files = Vec::new();
    for (supplied, name) in [(&opts.players, "players"), (&opts.plugin_data, "plugins")] {
        if let Some(path) = supplied {
            if opts.format == Format::Aetheris {
                return Err(fail(
                    "native upgrade cannot replace historical associated sources",
                ));
            }
            let canonical = fs::canonicalize(path)?;
            if canonical.starts_with(&destination)
                || destination.starts_with(&canonical)
                || archive.join(name).exists()
            {
                return Err(fail("overlapping or duplicate associated source"));
            }
            let contents = inventory(&canonical, &opts.limits)?;
            copy_files(&canonical, &archive.join(name), &contents)?;
            if inventory(&canonical, &opts.limits)? != contents {
                return Err(fail("associated source changed during snapshot"));
            }
            for mut file in contents {
                file.path = format!("{name}/{}", file.path);
                associated_files.push(file);
            }
        }
    }
    let world = temp.path().join("world");
    let mut state = SimulationSnapshot::default();
    let (seed, generator, spawn) = if opts.format == Format::Aetheris {
        copy_files(&archive, &world, &files)?;
        let metadata: NativeMetadata = toml::from_str(
            std::str::from_utf8(&bounded(&world.join("world.toml"), 4096)?)
                .map_err(|_| fail("UTF-8 world.toml"))?,
        )
        .map_err(|e| fail(e.to_string()))?;
        (metadata.seed, metadata.generator, None)
    } else {
        let (seed, spawn) = world_metadata(&archive, opts.format, &mut state)?;
        (seed, "imported-v1".into(), Some(spawn))
    };
    let store = ChunkStore::open_with_generator(&world, seed, &generator)?;
    let mut report = Report {
        version: 1,
        format: opts.format,
        published: false,
        self_contained: !generator.starts_with("historical-"),
        source,
        world: destination.join("world"),
        seed,
        generator,
        spawn,
        chunks: 0,
        entities: 0,
        containers: 0,
        signs: 0,
        ticks: 0,
        players: 0, npcs: 0, spawners: 0, plugin_files: 0, historical_tiles: 0, item_nbt_documents: 0, retained_nbt_records: 0,
        archive: {let mut all=files;all.extend(associated_files);all.sort_by(|a,b|a.path.cmp(&b.path));if all.len()>opts.limits.files||all.iter().map(|f|f.bytes).sum::<u64>()>opts.limits.source_bytes{return Err(fail("combined snapshot exceeds limits"));}all},
        policies: vec![
            "Arquivo histórico integral preservado; CRC32 detecta corrupção, não autentica os dados.".into(),
            "Migração offline requer origem parada; não há merge com mundo existente.".into(),
        ],
    };
    if opts.format != Format::Aetheris {
        historical::maps(&archive, &mut state)?;
        if opts.format == Format::Leveldb {
            historical::database_maps(
                &aetheris_leveldb::Database::open(archive.join("db"))?,
                &mut state,
            )?;
        }
        foreign(&archive, &store, opts, &mut state, &mut report)?;
        report.players = historical::profiles(&archive, &store, &mut state, &opts.identities)?;
        report.plugin_files = historical::plugin_data(&archive, &mut state)?;
        report.npcs = state.legacy.npcs.len();
        report.spawners = state.legacy.spawners.len();
        report.policies.push("Mundo migrado finito: chunks ausentes falham explicitamente; geração histórica não é reproduzida.".into());
        report.policies.push("Rotação, Air/OnGround/FallDistance, nomes e invulnerabilidade convertidos no estado histórico; colisão/IA seguem o motor Aetheris.".into());
        report.policies.push("Inventários por nome requerem associação explícita de domínio/UUID; arquivos de plugin ficam disponíveis ao host convertido, sem executar PHP. NPCs Slapper e spawners usam o runtime Aetheris.".into());
        store.commit(&DurableBatch {
            simulation: Some(state),
            ..Default::default()
        })?;
        let spawn = report.spawn.expect("foreign spawn");
        let pos = ChunkPos::from_block(spawn[0].floor() as i32, spawn[2].floor() as i32);
        if store.load(pos)?.is_none() {
            return Err(fail("spawn fora do terreno importado"));
        }
    }
    store.upgrade_simulation()?;
    store.check_integrity().map_err(fail)?;
    let snapshot = store.load_simulation()?;
    report.npcs = snapshot.legacy.npcs.len();
    report.spawners = snapshot.legacy.spawners.len();
    report.plugin_files = snapshot.legacy.plugins.len();
    report.historical_tiles = snapshot.legacy.tiles.len();
    report.item_nbt_documents = snapshot.documents.item_nbt.len();
    report.retained_nbt_records = snapshot.legacy.nbt_records.len();
    report.signs = snapshot.signs.len();
    report.entities = snapshot.entities.len();
    report.ticks = snapshot.fluid_ticks.len() + snapshot.scheduled_ticks.len();
    if opts.format == Format::Aetheris {
        for entry in fs::read_dir(&world)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with("chunk_") && name.ends_with(".aech") {
                report.chunks += 1;
            }
            if name.starts_with("containers_") && name.ends_with(".aect") {
                let parts: Vec<_> = name.trim_end_matches(".aect").split('_').collect();
                if parts.len() != 3 {
                    return Err(fail("nome de contêiner recuperado inválido"));
                }
                report.containers += store
                    .load_containers(ChunkPos {
                        x: parts[1].parse().map_err(|_| fail("x"))?,
                        z: parts[2].parse().map_err(|_| fail("z"))?,
                    })?
                    .len();
            }
        }
    }
    drop(store);
    // Reabertura real identifica journals pendentes e incompatibilidades de metadados.
    ChunkStore::open_existing(&world)?
        .check_integrity()
        .map_err(fail)?;
    if opts.check_only {
        return Ok(report);
    }
    sync_directories(&world)?;
    sync_directories(&archive)?;
    // create_dir é a reserva portátil sem sobrescrita. Nunca limpar diretórios de terceiros.
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&destination)?;
    write_new(
        &destination.join("MIGRATION_INCOMPLETE"),
        b"publication in progress\n",
    )?;
    write_new(
        &world.join("MIGRATION_INCOMPLETE"),
        b"publication in progress\n",
    )?;
    fs::rename(&world, destination.join("world"))?;
    fs::rename(&archive, destination.join("archive"))?;
    if report.format != Format::Aetheris {
        let spawn = report.spawn.expect("foreign spawn");
        let config = format!(
            "# Mesclar na configuração; path é relativo ao diretório de execução.\n[world]\npath = {:?}\nseed = {}\ngenerator = \"imported\"\nspawn_on_surface = false\nspawn = {:?}\n",
            report.world.display().to_string(),
            seed,
            spawn
        );
        write_new(&destination.join("world-config.toml"), config.as_bytes())?;
    }
    report.published = true;
    write_new(&destination.join("migration-report.json"), &json(&report)?)?;
    sync_directories(&destination)?;
    #[cfg(unix)]
    {
        File::open(temp.path())?.sync_all()?;
        File::open(&parent)?.sync_all()?;
    }
    fs::remove_file(destination.join("world/MIGRATION_INCOMPLETE"))?;
    #[cfg(unix)]
    File::open(destination.join("world"))?.sync_all()?;
    fs::remove_file(destination.join("MIGRATION_INCOMPLETE"))?;
    #[cfg(unix)]
    {
        File::open(&destination)?.sync_all()?;
        File::open(&parent)?.sync_all()?;
    }
    Ok(report)
}
