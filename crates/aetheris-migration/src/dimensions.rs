//! Dimensions become isolated native realms, using the existing WorldManager/WorldTP.
use crate::{Error, Format, Result, nbt::*};
use aetheris_storage::ChunkStore;
use aetheris_world::ChunkPos;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub(crate) struct Dimension {
    pub id: String,
    pub name: String,
    pub root: PathBuf,
    pub database: i32,
}

pub(crate) fn tag_dimension(tag: &Tag<'_>, key: &str, default: &str) -> Result<String> {
    let Some(value) = field(tag, key)? else {
        return Ok(default.to_owned());
    };
    let raw = match value {
        Tag::String(s) => match *s {
            "minecraft:overworld" => "0".to_owned(),
            "minecraft:the_nether" => "-1".to_owned(),
            "minecraft:the_end" => "1".to_owned(),
            other => other.to_owned(),
        },
        _ => checked::<i32>(integer(value)?, "dimension")?.to_string(),
    };
    if raw.len() > 128
        || raw.is_empty()
        || !raw
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_:/-".contains(&b))
    {
        return Err(Error::Data("invalid dimension identifier".into()));
    }
    Ok(if let Ok(n) = raw.parse::<i32>() {
        n.to_string()
    } else {
        raw
    })
}

pub(crate) fn profile_dimension(tag: &Tag<'_>) -> Result<String> {
    let a = field(tag, "DimensionId")?;
    let b = field(tag, "Dimension")?;
    if a.is_some()
        && b.is_some()
        && tag_dimension(tag, "DimensionId", "0")? != tag_dimension(tag, "Dimension", "0")?
    {
        return Err(Error::Data("conflicting player dimension fields".into()));
    }
    tag_dimension(
        tag,
        if a.is_some() {
            "DimensionId"
        } else {
            "Dimension"
        },
        "0",
    )
}

pub(crate) fn discover(root: &Path, format: Format) -> Result<Vec<Dimension>> {
    let mut dimensions = BTreeMap::new();
    if format == Format::Leveldb {
        let db = aetheris_leveldb::Database::open(root.join("db"))?;
        for (id, _) in db.migration_chunks()? {
            if id != 0 {
                dimensions.entry(id.to_string()).or_insert(Dimension {
                    id: id.to_string(),
                    name: match id {
                        1 => "nether".into(),
                        2 => "the-end".into(),
                        _ => format!("dimension-{}", id.to_string().replace('-', "neg-")),
                    },
                    root: root.into(),
                    database: id,
                });
            }
        }
    } else if format == Format::Anvil {
        for entry in std::fs::read_dir(root)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name
                .to_str()
                .ok_or_else(|| Error::Data("dimension path UTF-8".into()))?;
            if let Some(number) = name.strip_prefix("DIM") {
                let id = number
                    .parse::<i32>()
                    .map_err(|_| Error::Unsupported("dimension folder requires DIM<i32>".into()))?;
                if id == 0 || !entry.file_type()?.is_dir() || !entry.path().join("region").is_dir()
                {
                    return Err(Error::Unsupported(
                        "dimension requires a unique ID and region/".into(),
                    ));
                }
                dimensions.insert(
                    id.to_string(),
                    Dimension {
                        id: id.to_string(),
                        name: match id {
                            -1 => "nether".into(),
                            1 => "the-end".into(),
                            _ => format!("dimension-{}", id.to_string().replace('-', "neg-")),
                        },
                        root: entry.path(),
                        database: 0,
                    },
                );
            }
        }
        let nested = root.join("dimensions");
        if nested.exists() {
            let files = crate::inventory(&nested, &crate::Limits::default())?;
            let mut found = BTreeSet::new();
            for file in &files {
                if let Some((folder, _)) = file.path.rsplit_once("/region/") {
                    found.insert(folder.to_owned());
                }
            }
            if found.is_empty() {
                return Err(Error::Unsupported(
                    "dimensions/ has no convertible regions".into(),
                ));
            }
            for folder in found {
                let (namespace, path) = folder
                    .split_once('/')
                    .ok_or_else(|| Error::Data("dimension path requires namespace/name".into()))?;
                let original = format!("{namespace}:{path}");
                let tag = Tag::Compound(vec![("id", Tag::String(&original))]);
                let id = tag_dimension(&tag, "id", "0")?;
                if id == "0" || dimensions.contains_key(&id) {
                    return Err(Error::Data("duplicate dimension ID".into()));
                }
                let name = match id.as_str() {
                    "-1" => "nether".into(),
                    "1" => "the-end".into(),
                    _ => format!("dimension-{:08x}", crc32fast::hash(id.as_bytes())),
                };
                dimensions.insert(
                    id.clone(),
                    Dimension {
                        id,
                        name,
                        root: nested.join(folder),
                        database: 0,
                    },
                );
            }
        }
    }
    if dimensions.len() > 8 {
        return Err(Error::Data(
            "existing WorldManager permits at most eight additional realms".into(),
        ));
    }
    let mut names = BTreeSet::new();
    if dimensions.values().any(|d| !names.insert(d.name.clone())) {
        return Err(Error::Data("dimension world-name collision".into()));
    }
    Ok(dimensions.into_values().collect())
}

pub(crate) fn validate_profiles(
    root: &Path,
    format: Format,
    dimensions: &[Dimension],
) -> Result<()> {
    let known: BTreeSet<_> = std::iter::once("0".to_owned())
        .chain(dimensions.iter().map(|d| d.id.clone()))
        .collect();
    let check = |tag: &Tag<'_>| -> Result<()> {
        if !known.contains(&profile_dimension(tag)?) {
            return Err(Error::Data(
                "player references dimension without convertible terrain".into(),
            ));
        }
        Ok(())
    };
    let players = root.join("players");
    if players.exists() {
        for file in std::fs::read_dir(players)? {
            let file = file?;
            let bytes = crate::bounded(&file.path(), 1024 * 1024)?;
            let raw = crate::decompress(&bytes, bytes.starts_with(&[31, 139]))?;
            check(&aetheris_anvil::nbt::parse(&raw)?)?;
        }
    }
    if format == Format::Leveldb {
        let db = aetheris_leveldb::Database::open(root.join("db"))?;
        for key in db.global_keys()? {
            if key.starts_with(b"map_") {
                continue;
            }
            let raw = db
                .get(&key)?
                .ok_or_else(|| Error::Data("player record disappeared".into()))?;
            let roots = aetheris_anvil::nbt::parse_many(&raw, true)?;
            if roots.len() != 1 {
                return Err(Error::Data("player needs one NBT root".into()));
            }
            check(&roots[0])?;
        }
    }
    Ok(())
}

/// Choose actual standable terrain, including a cave under the Nether roof.
pub(crate) fn spawn(store: &ChunkStore, positions: &[ChunkPos]) -> Result<[f32; 3]> {
    let mut candidates = positions.to_vec();
    let available: BTreeSet<_> = positions.iter().map(|p| (p.x, p.z)).collect();
    candidates.sort_by_key(|p| {
        let count = (-2..=2)
            .flat_map(|dx| (-2..=2).map(move |dz| (p.x + dx, p.z + dz)))
            .filter(|q| available.contains(q))
            .count();
        (
            std::cmp::Reverse(count),
            i64::from(p.x).abs() + i64::from(p.z).abs(),
            p.x,
            p.z,
        )
    });
    for pos in &candidates {
        let chunk = store
            .load(*pos)?
            .ok_or_else(|| Error::Data("dimension chunk missing".into()))?;
        for x in 0..16 {
            for z in 0..16 {
                for y in (1..=125).rev() {
                    let floor = chunk
                        .block(x, y - 1, z)
                        .map_err(|e| Error::Data(e.to_string()))?;
                    if chunk
                        .block(x, y, z)
                        .map_err(|e| Error::Data(e.to_string()))?
                        .id
                        == 0
                        && chunk
                            .block(x, y + 1, z)
                            .map_err(|e| Error::Data(e.to_string()))?
                            .id
                            == 0
                        && aetheris_world::blocks::collides(floor, [0., 0.95, 0.], [1., 1., 1.])
                    {
                        return Ok([
                            (pos.x * 16 + i32::from(x)) as f32 + 0.5,
                            f32::from(y),
                            (pos.z * 16 + i32::from(z)) as f32 + 0.5,
                        ]);
                    }
                }
            }
        }
    }
    Err(Error::Data(
        "dimension contains no safe two-block-high spawn".into(),
    ))
}

pub(crate) fn configuration(
    path: &Path,
    seed: i32,
    spawn: [f32; 3],
    nether: bool,
) -> Result<Vec<u8>> {
    let mut config: toml::Value = toml::from_str(include_str!("../../../config/server.toml"))
        .map_err(|e| Error::Data(e.to_string()))?;
    config["plugins"] = toml::Value::Array(vec![]);
    config["world"] = toml::Value::Table(toml::map::Map::from_iter([
        (
            "path".into(),
            toml::Value::String(path.display().to_string()),
        ),
        ("seed".into(), toml::Value::Integer(i64::from(seed))),
        ("generator".into(), toml::Value::String("imported".into())),
        ("spawn_on_surface".into(), toml::Value::Boolean(false)),
        (
            "spawn".into(),
            toml::Value::Array(spawn.map(|v| toml::Value::Float(f64::from(v))).to_vec()),
        ),
    ]));
    if nether {
        let world = config["world"].as_table_mut().expect("world table");
        world.insert("dimension".into(), toml::Value::String("nether".into()));
        world.insert(
            "portal_target".into(),
            toml::Value::String("default".into()),
        );
    }
    toml::to_string_pretty(&config)
        .map(String::into_bytes)
        .map_err(|e| Error::Data(e.to_string()))
}

/// Independent realm libraries must not reuse a client's texture-cache UUID.
pub(crate) fn namespace_maps(
    state: &mut aetheris_storage::SimulationSnapshot,
    dimension: &str,
    used: &mut BTreeSet<u64>,
    run_nonce: u64,
) -> Result<()> {
    let mut remap = BTreeMap::new();
    for map in &mut state.documents.maps {
        let old = map.id;
        let mut chosen = None;
        for nonce in 0..64 {
            let text = format!("aetheris:{run_nonce}:dimension:{dimension}:map:{old}:{nonce}");
            let hash = aetheris_items::nbt_key(text.as_bytes());
            let id =
                u64::from_le_bytes(hash[..8].try_into().expect("eight bytes")) & (i64::MAX as u64);
            if id != 0 && used.insert(id) {
                chosen = Some(id);
                break;
            }
        }
        let id =
            chosen.ok_or_else(|| Error::Data("map texture UUID namespace exhausted".into()))?;
        map.id = id;
        remap.insert(old, id);
    }
    for id in state.legacy.map_ids.values_mut() {
        *id = *remap
            .get(id)
            .ok_or_else(|| Error::Data("unresolved map namespace".into()))?;
    }
    for record in &mut state.legacy.nbt_records {
        if let Some(old) = record
            .key
            .strip_prefix("map/")
            .and_then(|s| s.parse::<u64>().ok())
            && let Some(id) = remap.get(&old)
        {
            record.key = format!("map/{id}");
        }
    }
    Ok(())
}
