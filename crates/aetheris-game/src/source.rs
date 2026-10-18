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
    Nether(Box<aetheris_world::nether::NetherGenerator>),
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
        if config.generator == WorldGenerator::Nether
            && (config.dimension != aetheris_core::config::Dimension::Nether
                || config.source.is_some())
        {
            return Err("generator=nether exige dimension=nether e nenhuma fonte histórica".into());
        }
        let Some(source) = &config.source else {
            return Ok(match config.generator {
                WorldGenerator::Imported => (Self::Imported, "imported-v1".into()),
                WorldGenerator::Nether => (
                    Self::Nether(Box::new(aetheris_world::nether::NetherGenerator::new(
                        config.seed,
                    ))),
                    "nether-v1".into(),
                ),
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
            Self::Nether(generator) => Ok(generator.generate(pos)),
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
    /// First materialization is one redo transaction: terrain and initial loot.
    /// Existing terrain/container tombstones always win over the generation recipe.
    pub fn materialize(
        &self,
        store: &aetheris_storage::ChunkStore,
        pos: ChunkPos,
    ) -> Result<Chunk, String> {
        if let Some(c) = store.load(pos).map_err(|e| e.to_string())? {
            return Ok(c);
        }
        let chunk = self.load(pos)?;
        if let Self::Nether(g) = self {
            if store.has_container_record(pos).map_err(|e| e.to_string())? {
                return Err("chunk ausente com contêineres existentes; geração recusada para preservar custódia".into());
            }
            let mut containers = Vec::new();
            for c in g.features(pos).chests {
                let (x, z) = ChunkPos::local(c.position[0], c.position[2]);
                if chunk
                    .block(x, c.position[1] as u8, z)
                    .map_err(|e| e.to_string())?
                    .id
                    != 54
                {
                    continue;
                }
                let mut chest = aetheris_storage::BlockContainer::empty(
                    c.position,
                    aetheris_storage::ContainerKind::Chest,
                );
                for item in c.loot {
                    chest.items[usize::from(item.slot)] = aetheris_storage::StoredItem {
                        id: item.id,
                        count: item.count,
                        ..Default::default()
                    };
                }
                containers.push(chest);
            }
            store
                .commit(&aetheris_storage::DurableBatch {
                    chunks: vec![chunk.clone()],
                    containers: vec![(pos, containers)],
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
        } else {
            store.save(&chunk).map_err(|e| e.to_string())?;
        }
        Ok(chunk)
    }
    /// Position recipes are only used for intact generated spawners. Runtime owns clocks.
    pub fn spawners(&self, chunk: &Chunk) -> Vec<[i32; 3]> {
        let Self::Nether(g) = self else {
            return Vec::new();
        };
        g.features(chunk.position())
            .spawners
            .into_iter()
            .filter(|p| {
                let (x, z) = ChunkPos::local(p[0], p[2]);
                p[0].unsigned_abs() <= 30_000_000
                    && p[2].unsigned_abs() <= 30_000_000
                    && chunk.block(x, p[1] as u8, z).is_ok_and(|b| b.id == 52)
            })
            .collect()
    }
    pub fn spawn_height(&self, chunk: &Chunk, x: u8, z: u8) -> Result<f32, String> {
        if matches!(self, Self::Nether(_)) {
            for y in (33..=122).rev() {
                let floor = chunk.block(x, y, z).map_err(|e| e.to_string())?;
                if matches!(floor.id, 7 | 87 | 88 | 112 | 153)
                    && (1..=2).all(|dy| chunk.block(x, y + dy, z).is_ok_and(|b| b.id == 0))
                {
                    return Ok(f32::from(y) + 1.);
                }
            }
            Err("Nether sem piso seguro nesta coluna de spawn; escolha outra coordenada".into())
        } else {
            Ok(f32::from(chunk.highest_block(x, z).map_err(|e| e.to_string())?) + 1.)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_core::config::WorldSourceConfig;
    fn chest_chunk(g: &aetheris_world::nether::NetherGenerator) -> ChunkPos {
        for rx in -3..=3 {
            for rz in -3..=3 {
                let Some(f) = aetheris_world::nether::fortress::Fortress::at_region(12345, rx, rz)
                else {
                    continue;
                };
                for p in f.pieces.iter().filter(|p| {
                    matches!(
                        p.kind,
                        aetheris_world::nether::fortress::PieceKind::Left
                            | aetheris_world::nether::fortress::PieceKind::Right
                    )
                }) {
                    let center = ChunkPos::from_block(p.origin[0] as i32, p.origin[2] as i32);
                    for dx in -1..=1 {
                        for dz in -1..=1 {
                            let pos = ChunkPos {
                                x: center.x + dx,
                                z: center.z + dz,
                            };
                            if !g.features(pos).chests.is_empty() {
                                return pos;
                            }
                        }
                    }
                }
            }
        }
        panic!("seed fixture has no chest");
    }
    #[test]
    fn nether_loot_is_atomic_with_terrain_and_never_regenerated_after_restart_or_emptying() {
        let temp = tempfile::tempdir().unwrap();
        let generator = aetheris_world::nether::NetherGenerator::new(12345);
        let pos = chest_chunk(&generator);
        let source = Source::Nether(Box::new(generator));
        let store =
            aetheris_storage::ChunkStore::open_with_generator(temp.path(), 12345, "nether-v1")
                .unwrap();
        let chunk = source.materialize(&store, pos).unwrap();
        let chests = store.load_containers(pos).unwrap();
        assert!(!chests.is_empty());
        assert!(chests.iter().flat_map(|c| &c.items).any(|i| i.id != 0));
        assert!(
            chests
                .iter()
                .flat_map(|c| &c.items)
                .all(|i| crate::catalog::allowed(crate::inventory::item(*i)))
        );
        let mut empty = chests.clone();
        for c in &mut empty {
            c.items.fill(Default::default());
        }
        let mut altered = chunk.clone();
        altered
            .set_block(0, 70, 0, aetheris_world::Block { id: 4, data: 0 })
            .unwrap();
        store
            .commit(&aetheris_storage::DurableBatch {
                chunks: vec![altered.clone()],
                containers: vec![(pos, empty.clone())],
                ..Default::default()
            })
            .unwrap();
        drop(store);
        let store =
            aetheris_storage::ChunkStore::open_with_generator(temp.path(), 12345, "nether-v1")
                .unwrap();
        assert_eq!(
            source.materialize(&store, pos).unwrap().columns(),
            altered.columns()
        );
        assert_eq!(store.load_containers(pos).unwrap(), empty);
        // An absent .aech beside surviving loot must never silently recreate loot.
        std::fs::remove_file(temp.path().join(format!("chunk_{}_{}.aech", pos.x, pos.z))).unwrap();
        assert!(source.materialize(&store, pos).is_err());
        assert_eq!(store.load_containers(pos).unwrap(), empty);
        store
            .commit(&aetheris_storage::DurableBatch {
                containers: vec![(pos, Vec::new())],
                ..Default::default()
            })
            .unwrap();
        assert!(store.load_containers(pos).unwrap().is_empty());
        assert!(
            source.materialize(&store, pos).is_err(),
            "empty container tombstone must not resurrect deleted loot"
        );
    }
    #[test]
    fn nether_requires_its_dimension_and_finds_a_cavity_instead_of_the_roof() {
        let mut config = WorldConfig {
            generator: WorldGenerator::Nether,
            seed: 12345,
            ..Default::default()
        };
        assert!(Source::open(&config).is_err());
        config.dimension = aetheris_core::config::Dimension::Nether;
        let (source, id) = Source::open(&config).unwrap();
        assert_eq!(id, "nether-v1");
        let c = source.load(ChunkPos { x: 0, z: 0 }).unwrap();
        let y = source.spawn_height(&c, 0, 0).unwrap();
        assert!((34.0..124.).contains(&y));
        assert_eq!(c.block(0, y as u8, 0).unwrap().id, 0);
        assert_eq!(c.block(0, y as u8 + 1, 0).unwrap().id, 0);
        assert_eq!(c.highest_block(0, 0).unwrap(), 127);
    }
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
            (WorldGenerator::Nether, "nether-v1"),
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
                WorldGenerator::Nether,
            ] {
                let config = WorldConfig {
                    dimension: if selected == WorldGenerator::Nether {
                        aetheris_core::config::Dimension::Nether
                    } else {
                        Default::default()
                    },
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
