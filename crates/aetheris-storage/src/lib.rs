//! Persistência própria com replace atômico, fsync e checksum. Não é Anvil nem LevelDB.
mod backup;
mod transit;
use aetheris_world::{COLUMNS_BYTES, Chunk, ChunkPos};
pub use transit::Traveler;
mod containers;
mod ecology;
mod equine;
mod history;
mod legacy;
pub use legacy::{
    LegacyEntityState, LegacyNbtRecord, LegacyNpc, LegacyPluginFile, LegacySpawner, LegacyState,
    LegacyTile,
};
mod inventory;
pub use history::{ScheduledBlockTick, StoredSign};
mod journal;
mod mob;
pub use ecology::{DoorBreakState, MobDoorClose, VillagerState, enderman_block};
pub use equine::EquineEquipment;
mod simulation;
pub use containers::{BlockContainer, ContainerKind, MAX_CONTAINERS};
pub use inventory::{InventoryKey, InventorySnapshot, StoredItem, Vitals};
pub use journal::DurableBatch;
pub use mob::{CompanionState, FleeceState, MobAttackState, MobState};
use serde::{Deserialize, Serialize};
pub use simulation::{
    AnimalState, MAX_CIRCUITS, MAX_ENTITIES, PlayerExtras, SimulationSnapshot, StationInventory,
    StoredCircuit, StoredEffect, StoredEntity, StoredWeather,
};
pub use simulation::{StoredFluidTick, StoredMovingBlock, StoredPistonMotion, VehicleState};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static TEMP_ID: AtomicU64 = AtomicU64::new(0);
const MAGIC: &[u8; 8] = b"AECH0001";
/// Erros distinguem arquivos ausentes, I/O e corrupção. Ausência pode gerar terreno; corrupção não.
#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    /// Uma instância já detém o diretório de mundo.
    #[error("diretório de mundo já utilizado por outra instância")]
    Locked,
    /// I/O de arquivo/diretório.
    #[error("persistência: {0}")]
    Io(#[from] std::io::Error),
    /// Header/checksum/tamanho/chunk incompatível.
    #[error("arquivo de chunk corrompido ou incompatível")]
    Corrupt,
    /// Configuração de mundo existente incompatível com a solicitada.
    #[error("metadados de mundo incompatíveis; arquivo existente preservado")]
    Metadata,
    /// Snapshot de inventário inválido, incompatível ou com checksum incorreto.
    #[error("inventário persistente inválido; arquivo existente preservado")]
    Inventory,
    /// Block entity fora do contrato ou corrompida.
    #[error("contêiner persistente inválido; arquivo preservado")]
    Container,
    /// Journal incompleto/corrompido; não aplicar parcialmente nem regenerar dados.
    #[error("journal transacional inválido; recuperação manual necessária")]
    Journal,
    /// Entidades ou necessidades adicionais inválidas; arquivo preservado.
    #[error("estado dinâmico inválido; arquivo preservado")]
    Simulation,
}
#[derive(Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Metadata {
    format_version: u32,
    seed: i32,
    generator: String,
}
fn atomic_write(root: &Path, path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    let sequence = TEMP_ID.fetch_add(1, Ordering::Relaxed);
    let temporary = root.join(format!(".aetheris-{}-{sequence}.tmp", std::process::id()));
    let mut created = false;
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        created = true;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, path)?;
        #[cfg(unix)]
        File::open(root)?.sync_all()?;
        Ok::<(), StorageError>(())
    })();
    if result.is_err() && created {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
/// Um store tem um único worker escritor; diretório deve ser exclusivo por instância.
pub struct ChunkStore {
    metadata: Metadata,
    root: PathBuf,
    _lock: File,
}
impl ChunkStore {
    /// Abre um save nativo existente e recupera seu journal; requer uso exclusivo.
    /// Para migração, chamar somente sobre a cópia, nunca sobre a origem.
    pub fn open_existing(root: &Path) -> Result<Self, StorageError> {
        let mut bytes = Vec::new();
        File::open(root.join("world.toml"))?
            .take(4097)
            .read_to_end(&mut bytes)?;
        if bytes.len() > 4096 {
            return Err(StorageError::Metadata);
        }
        let metadata: Metadata =
            toml::from_str(std::str::from_utf8(&bytes).map_err(|_| StorageError::Metadata)?)
                .map_err(|_| StorageError::Metadata)?;
        Self::open_with_generator(root, metadata.seed, &metadata.generator)
    }
    /// Reescreve um snapshot validado em AESM0010, preservando o conteúdo.
    /// Journals são recuperados por open_existing antes desta operação offline.
    pub fn upgrade_simulation(&self) -> Result<(), StorageError> {
        let state = self.load_simulation()?;
        let mut bytes = state.encode()?;
        if !matches!(
            &bytes[..8],
            b"AESM0011" | b"AESM0012" | b"AESM0013" | b"AESM0014" | b"AESM0015"
        ) {
            bytes[..8].copy_from_slice(b"AESM0010");
        }
        let n = bytes.len() - 4;
        let crc = crc32fast::hash(&bytes[..n]);
        bytes[n..].copy_from_slice(&crc.to_be_bytes());
        SimulationSnapshot::decode(&bytes)?;
        atomic_write(&self.root, &self.root.join("simulation.aesm"), &bytes)
    }
    /// Cria/carrega mundo plano v1. Não sobrescreve seed/generator de mundo existente.
    pub fn open(root: &Path, seed: i32) -> Result<Self, StorageError> {
        Self::open_with_generator(root, seed, "flat-v1")
    }
    /// Associa overlay a uma origem exata; trocar fonte não reutiliza terreno antigo.
    pub fn open_with_generator(
        root: &Path,
        seed: i32,
        generator: &str,
    ) -> Result<Self, StorageError> {
        if generator.is_empty() || generator.len() > 2048 || generator.chars().any(char::is_control)
        {
            return Err(StorageError::Metadata);
        }
        if root.join("MIGRATION_INCOMPLETE").exists() {
            return Err(StorageError::Metadata);
        }
        std::fs::create_dir_all(root)?;
        let root = std::fs::canonicalize(root)?;
        let lock = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(root.join("world.lock"))?;
        lock.try_lock().map_err(|_| StorageError::Locked)?;
        let metadata = Metadata {
            format_version: 1,
            seed,
            generator: generator.into(),
        };
        let path = root.join("world.toml");
        match File::open(&path) {
            Ok(file) => {
                let mut bytes = String::new();
                file.take(4097).read_to_string(&mut bytes)?;
                if bytes.len() > 4096
                    || toml::from_str::<Metadata>(&bytes).map_err(|_| StorageError::Metadata)?
                        != metadata
                {
                    return Err(StorageError::Metadata);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                atomic_write(
                    &root,
                    &path,
                    toml::to_string(&metadata)
                        .map_err(|_| StorageError::Metadata)?
                        .as_bytes(),
                )?;
            }
            Err(e) => return Err(e.into()),
        }
        let store = Self {
            root,
            _lock: lock,
            metadata,
        };
        store.recover()?;
        Ok(store)
    }
    fn path(&self, pos: ChunkPos) -> PathBuf {
        self.root.join(format!("chunk_{}_{}.aech", pos.x, pos.z))
    }
    /// Lê arquivo limitado, valida coordenadas e checksum antes de interpretar o payload.
    pub fn load(&self, pos: ChunkPos) -> Result<Option<Chunk>, StorageError> {
        let file = match File::open(self.path(pos)) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take((COLUMNS_BYTES + 25) as u64)
            .read_to_end(&mut bytes)?;
        if bytes.len() != COLUMNS_BYTES + 24 || &bytes[..8] != MAGIC {
            return Err(StorageError::Corrupt);
        }
        let field = |start| {
            u32::from_le_bytes(bytes[start..start + 4].try_into().expect("header validado"))
        };
        if field(8) as i32 != pos.x
            || field(12) as i32 != pos.z
            || field(16) as usize != COLUMNS_BYTES
            || field(20) != crc32fast::hash(&bytes[24..])
        {
            return Err(StorageError::Corrupt);
        }
        Ok(Some(
            Chunk::from_columns(pos, bytes[24..].to_vec()).map_err(|_| StorageError::Corrupt)?,
        ))
    }
    /// Snapshot é gravado integralmente no temporário, sincronizado e substituído.
    pub fn save(&self, chunk: &Chunk) -> Result<(), StorageError> {
        let pos = chunk.position();
        let mut bytes = Vec::with_capacity(COLUMNS_BYTES + 24);
        bytes.extend(MAGIC);
        bytes.extend(pos.x.to_le_bytes());
        bytes.extend(pos.z.to_le_bytes());
        bytes.extend((COLUMNS_BYTES as u32).to_le_bytes());
        bytes.extend(crc32fast::hash(chunk.columns()).to_le_bytes());
        bytes.extend(chunk.columns());
        atomic_write(&self.root, &self.path(pos), &bytes)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use aetheris_world::Block;
    #[test]
    fn persistence_roundtrip_and_repeated_atomic_replace() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 42).unwrap();
        let pos = ChunkPos { x: -2, z: 3 };
        assert!(store.load(pos).unwrap().is_none());
        let mut chunk = Chunk::flat(pos);
        store.save(&chunk).unwrap();
        chunk.set_block(1, 5, 3, Block { id: 4, data: 7 }).unwrap();
        store.save(&chunk).unwrap();
        drop(store);
        let store = ChunkStore::open(dir.path(), 42).unwrap();
        assert_eq!(
            store.load(pos).unwrap().unwrap().block(1, 5, 3).unwrap(),
            Block { id: 4, data: 7 }
        );
        drop(store);
        assert!(ChunkStore::open(dir.path(), 43).is_err());
    }
    #[test]
    fn incomplete_temp_does_not_replace_committed_data() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let pos = ChunkPos { x: 0, z: 0 };
        store.save(&Chunk::flat(pos)).unwrap();
        std::fs::write(dir.path().join(".aetheris-interrupted.tmp"), b"incomplete").unwrap();
        assert!(store.load(pos).unwrap().is_some());
    }
    #[test]
    fn truncated_and_checksum_corrupt_files_are_never_regenerated() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let pos = ChunkPos { x: 0, z: 0 };
        store.save(&Chunk::flat(pos)).unwrap();
        let path = store.path(pos);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[100] ^= 1;
        std::fs::write(&path, &bytes).unwrap();
        assert!(matches!(store.load(pos), Err(StorageError::Corrupt)));
        std::fs::write(path, b"bad").unwrap();
        assert!(matches!(store.load(pos), Err(StorageError::Corrupt)));
    }
    #[test]
    fn directory_lock_has_one_owner_and_releases_on_drop() {
        let dir = tempfile::tempdir().unwrap();
        let first = ChunkStore::open(dir.path(), 0).unwrap();
        assert!(matches!(
            ChunkStore::open(dir.path(), 0),
            Err(StorageError::Locked)
        ));
        drop(first);
        ChunkStore::open(dir.path(), 0).unwrap();
    }
}

mod documents;
pub use documents::{BookDocument, Documents, MAX_BOOKS, MAX_MAPS, MapDocument, NbtDocument};
#[cfg(test)]
mod health_tests;
