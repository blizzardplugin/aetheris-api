//! Terreno histórico imutável; a escrita pertence exclusivamente ao overlay .aech.
use aetheris_core::config::{WorldConfig, WorldGenerator, WorldSourceFormat};
use aetheris_world::{Chunk, ChunkPos};
use std::path::{Path, PathBuf};
pub(crate) enum Source {
    Flat,
    Imported,
    Terrain(aetheris_world::terrain::TerrainGenerator),
    Biomes(aetheris_world::biomes::BiomeGenerator),
    Underground(aetheris_world::underground::UndergroundGenerator),
    Nature(aetheris_world::nature::NatureGenerator),
    Landscape(aetheris_world::landscape::LandscapeGenerator),
    Climate(aetheris_world::climate::ClimateGenerator),
    Anvil(PathBuf),
    Leveldb(aetheris_leveldb::Database),
}
fn destination(path: &Path) -> Result<PathBuf, String> {
    let absolute = if path.is_absolute() {
        path.to_owned()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(path)
    };
    // Canonicalizar antes de remover '..': um symlink muda o ancestral real no SO.
    let mut parent = absolute.as_path();
    let mut missing = Vec::new();
    while !parent.exists() {
        missing.push(
            parent
                .file_name()
                .ok_or("diretório de overlay inválido")?
                .to_owned(),
        );
        parent = parent.parent().ok_or("diretório de overlay inválido")?;
    }
    let mut value = std::fs::canonicalize(parent).map_err(|e| e.to_string())?;
    for part in missing.into_iter().rev() {
        value.push(part);
    }
    Ok(value)
}
impl Source {
    pub fn open(config: &WorldConfig) -> Result<(Self, String), String> {
        let Some(source) = &config.source else {
            return Ok(match config.generator {
                WorldGenerator::Imported => (Self::Imported, "imported-v1".into()),
                WorldGenerator::Flat => (Self::Flat, "flat-v1".into()),
                WorldGenerator::Terrain => (
                    Self::Terrain(aetheris_world::terrain::TerrainGenerator::new(config.seed)),
                    "terrain-v1".into(),
                ),
                WorldGenerator::Biomes => (
                    Self::Biomes(aetheris_world::biomes::BiomeGenerator::new(config.seed)),
                    "biomes-v1".into(),
                ),
                WorldGenerator::Underground => (
                    Self::Underground(aetheris_world::underground::UndergroundGenerator::new(
                        config.seed,
                    )),
                    "underground-v1".into(),
                ),
                WorldGenerator::Landscape => (
                    Self::Landscape(aetheris_world::landscape::LandscapeGenerator::new(
                        config.seed,
                    )),
                    "landscape-v1".into(),
                ),
                WorldGenerator::Climate => (
                    Self::Climate(aetheris_world::climate::ClimateGenerator::new(config.seed)),
                    "climate-v1".into(),
                ),
                WorldGenerator::Nature => (
                    Self::Nature(aetheris_world::nature::NatureGenerator::new(config.seed)),
                    "nature-v1".into(),
                ),
            });
        };
        let root =
            std::fs::canonicalize(&source.path).map_err(|e| format!("fonte de mundo: {e}"))?;
        if !root.is_dir() {
            return Err("fonte precisa ser diretório de snapshot parado".into());
        }
        let overlay = destination(&config.path)?;
        if root.starts_with(&overlay) || overlay.starts_with(&root) {
            return Err("fonte e overlay não podem coincidir nem conter um ao outro".into());
        }
        let identity = format!("historical-{:?}-v1:{}", source.format, root.display());
        let reader = match source.format {
            WorldSourceFormat::Anvil => Self::Anvil(root),
            WorldSourceFormat::Leveldb => {
                Self::Leveldb(aetheris_leveldb::Database::open(&root).map_err(|e| e.to_string())?)
            }
        };
        Ok((reader, identity))
    }
    pub fn load(&self, pos: ChunkPos) -> Result<Chunk, String> {
        pos.block_origin().map_err(|e| e.to_string())?;
        match self {
            Self::Imported => {
                Err("chunk fora dos limites do mundo migrado; nenhum terreno foi gerado".into())
            }
            Self::Flat => Ok(Chunk::flat(pos)),
            Self::Terrain(generator) => Ok(generator.generate(pos)),
            Self::Biomes(generator) => Ok(generator.generate(pos)),
            Self::Underground(generator) => Ok(generator.generate(pos)),
            Self::Nature(generator) => Ok(generator.generate(pos)),
            Self::Landscape(generator) => Ok(generator.generate(pos)),
            Self::Climate(generator) => Ok(generator.generate(pos)),
            Self::Anvil(root) => {
                let rx = pos.x.div_euclid(32);
                let rz = pos.z.div_euclid(32);
                let mut region =
                    aetheris_anvil::Region::open(root.join(format!("r.{rx}.{rz}.mca")), rx, rz)
                        .map_err(|e| e.to_string())?;
                let imported = region
                    .read_chunk(pos)
                    .map_err(|e| e.to_string())?
                    .ok_or("chunk ausente na fonte Anvil")?;
                if imported.metadata.terrain_populated == Some(false)
                    || imported.metadata.terrain_generated == Some(false)
                {
                    return Err("chunk Anvil não populada/gerada".into());
                }
                Ok(imported.chunk)
            }
            Self::Leveldb(db) => db
                .read_chunk(pos)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "chunk ausente na fonte LevelDB".into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_core::config::WorldSourceConfig;
    #[test]
    fn generator_identities_never_mix_existing_worlds_or_change_metadata() {
        for (generator, identity) in [
            (WorldGenerator::Flat, "flat-v1"),
            (WorldGenerator::Terrain, "terrain-v1"),
            (WorldGenerator::Biomes, "biomes-v1"),
            (WorldGenerator::Underground, "underground-v1"),
            (WorldGenerator::Nature, "nature-v1"),
            (WorldGenerator::Landscape, "landscape-v1"),
            (WorldGenerator::Climate, "climate-v1"),
        ] {
            let temp = tempfile::tempdir().unwrap();
            drop(
                aetheris_storage::ChunkStore::open_with_generator(temp.path(), 12345, identity)
                    .unwrap(),
            );
            let before = std::fs::read(temp.path().join("world.toml")).unwrap();
            for selected in [
                WorldGenerator::Flat,
                WorldGenerator::Terrain,
                WorldGenerator::Biomes,
                WorldGenerator::Underground,
                WorldGenerator::Nature,
                WorldGenerator::Landscape,
                WorldGenerator::Climate,
            ] {
                let config = WorldConfig {
                    generator: selected,
                    seed: 12345,
                    ..WorldConfig::default()
                };
                let (_, selected_identity) = Source::open(&config).unwrap();
                let opened = aetheris_storage::ChunkStore::open_with_generator(
                    temp.path(),
                    12345,
                    &selected_identity,
                );
                assert_eq!(opened.is_ok(), selected == generator);
                assert_eq!(
                    std::fs::read(temp.path().join("world.toml")).unwrap(),
                    before
                );
            }
        }
    }
    #[test]
    fn changing_generator_never_reuses_or_rewrites_an_existing_flat_world() {
        let temp = tempfile::tempdir().unwrap();
        drop(aetheris_storage::ChunkStore::open(temp.path(), 0).unwrap());
        let before = std::fs::read(temp.path().join("world.toml")).unwrap();
        let config = WorldConfig {
            path: temp.path().into(),
            generator: WorldGenerator::Terrain,
            ..WorldConfig::default()
        };
        let (_, identity) = Source::open(&config).unwrap();
        assert!(matches!(
            aetheris_storage::ChunkStore::open_with_generator(temp.path(), 0, &identity),
            Err(aetheris_storage::StorageError::Metadata)
        ));
        assert_eq!(
            std::fs::read(temp.path().join("world.toml")).unwrap(),
            before
        );
    }
    #[test]
    fn source_overlay_overlap_rejected_before_writes() {
        let temp = tempfile::tempdir().unwrap();
        let config = WorldConfig {
            path: temp.path().join("nested/overlay"),
            source: Some(WorldSourceConfig {
                path: temp.path().into(),
                format: WorldSourceFormat::Anvil,
            }),
            ..WorldConfig::default()
        };
        assert!(Source::open(&config).is_err());
        assert!(!config.path.exists());
    }
    #[test]
    fn missing_anvil_is_error_never_flat() {
        let temp = tempfile::tempdir().unwrap();
        assert!(
            Source::Anvil(temp.path().into())
                .load(ChunkPos { x: 0, z: 0 })
                .is_err()
        );
    }
}

#[cfg(all(test, unix))]
mod path_tests {
    use super::*;
    use aetheris_core::config::WorldSourceConfig;
    #[test]
    fn symlink_parent_dir_cannot_hide_source_overlay_overlap() {
        let temp = tempfile::tempdir().unwrap();
        let source = temp.path().join("source");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(source.join("inside")).unwrap();
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(source.join("inside"), outside.join("pointer")).unwrap();
        let config = WorldConfig {
            path: outside.join("pointer/../overlay"),
            source: Some(WorldSourceConfig {
                path: source.clone(),
                format: WorldSourceFormat::Anvil,
            }),
            ..WorldConfig::default()
        };
        assert!(Source::open(&config).is_err());
        assert!(!source.join("overlay").exists());
    }
}
