use super::{LicenseError, LicenseState, LicenseVerifier, MAX_ENVELOPE_BYTES};
use p384::elliptic_curve::rand_core::{OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use uuid::Uuid;

const MAX_CACHE_BYTES: usize = MAX_ENVELOPE_BYTES * 2 + 2048;
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Cache {
    schema_version: u32,
    instance_id: Uuid,
    last_observed_at: u64,
    envelope: Option<String>,
}

/// Cache privado com UUID, lock e watermark entre reinícios.
///
/// As operações são bloqueantes e podem executar fsync; use worker, CLI ou startup,
/// nunca o proprietário da simulação. A ameaça não inclui administrador local malicioso.
pub struct InstanceStore {
    root: PathBuf,
    cache: Cache,
    _lock: File,
    persistence_uncertain: bool,
}
impl InstanceStore {
    /// Abre diretório exclusivo e preserva corrupção em vez de regenerar a identidade.
    /// Sem UUID explícito, cria UUID v4 com entropia do SO apenas na primeira abertura.
    pub fn open(root: &Path, explicit_instance: Option<Uuid>) -> Result<Self, LicenseError> {
        if explicit_instance.is_some_and(|id| id.is_nil()) {
            return Err(LicenseError::Format);
        }
        if std::fs::symlink_metadata(root).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
            return Err(LicenseError::Corrupt);
        }
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(root)?;
        let root = std::fs::canonicalize(root)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700))?;
        }
        let lock_path = root.join("license.lock");
        reject_symlink(&lock_path)?;
        let mut options = OpenOptions::new();
        options.create(true).read(true).write(true).truncate(false);
        private_options(&mut options);
        let lock = options.open(lock_path)?;
        lock.try_lock().map_err(|error| match error {
            std::fs::TryLockError::WouldBlock => LicenseError::Locked,
            std::fs::TryLockError::Error(error) => LicenseError::Io(error),
        })?;
        let path = root.join("license-cache.json");
        reject_symlink(&path)?;
        let cache = match File::open(&path) {
            Ok(file) => {
                let mut bytes = Vec::new();
                file.take((MAX_CACHE_BYTES + 1) as u64)
                    .read_to_end(&mut bytes)?;
                if bytes.len() > MAX_CACHE_BYTES {
                    return Err(LicenseError::Corrupt);
                }
                let cache: Cache =
                    serde_json::from_slice(&bytes).map_err(|_| LicenseError::Corrupt)?;
                if cache.schema_version != 1
                    || cache.instance_id.is_nil()
                    || cache
                        .envelope
                        .as_ref()
                        .is_some_and(|text| text.len() > MAX_ENVELOPE_BYTES)
                {
                    return Err(LicenseError::Corrupt);
                }
                cache
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let instance_id = match explicit_instance {
                    Some(id) => id,
                    None => {
                        let mut bytes = [0; 16];
                        OsRng
                            .try_fill_bytes(&mut bytes)
                            .map_err(|_| LicenseError::Randomness)?;
                        uuid::Builder::from_random_bytes(bytes).into_uuid()
                    }
                };
                let cache = Cache {
                    schema_version: 1,
                    instance_id,
                    last_observed_at: 0,
                    envelope: None,
                };
                persist(&root, &cache)?;
                cache
            }
            Err(error) => return Err(error.into()),
        };
        if explicit_instance.is_some_and(|id| id != cache.instance_id) {
            return Err(LicenseError::Instance);
        }
        Ok(Self {
            root,
            cache,
            _lock: lock,
            persistence_uncertain: false,
        })
    }

    /// UUID que deve constar na solicitação ao futuro serviço de ativação.
    pub fn instance_id(&self) -> Uuid {
        self.cache.instance_id
    }

    fn effective_now(&self, verifier: &LicenseVerifier, now: u64) -> Result<u64, LicenseError> {
        if self.persistence_uncertain {
            return Err(LicenseError::PersistenceUncertain);
        }
        if now.saturating_add(verifier.config.clock_skew_seconds) < self.cache.last_observed_at {
            return Err(LicenseError::ClockRollback);
        }
        Ok(now.max(self.cache.last_observed_at))
    }

    /// Aplica somente resposta assinada válida para esta instância/emissor. Geração
    /// inferior é rejeitada; mesma geração exige payload literal idêntico ao cache.
    /// Revogação não é esquecida por indisponibilidade posterior do serviço.
    pub fn accept(
        &mut self,
        verifier: &LicenseVerifier,
        envelope: &[u8],
        now: u64,
    ) -> Result<LicenseState, LicenseError> {
        let now = self.effective_now(verifier, now)?;
        let incoming = verifier.verify(envelope, self.instance_id(), now)?;
        if let Some(previous) = &self.cache.envelope {
            let previous = verifier.verify(previous.as_bytes(), self.instance_id(), now)?;
            if incoming.claims().generation < previous.claims().generation
                || (incoming.claims().generation == previous.claims().generation
                    && incoming.payload != previous.payload)
            {
                return Err(LicenseError::Replay);
            }
        }
        let envelope = String::from_utf8(envelope.to_vec()).map_err(|_| LicenseError::Format)?;
        let candidate = Cache {
            envelope: Some(envelope),
            last_observed_at: now,
            ..self.cache.clone()
        };
        self.persist_candidate(&candidate)?;
        self.cache = candidate;
        Ok(verifier.state(&incoming, now))
    }

    /// Revalida assinatura a cada avaliação e persiste relógio crescente. Alteração
    /// maliciosa/restauração do diretório por administrador não é fronteira protegida.
    pub fn evaluate(
        &mut self,
        verifier: &LicenseVerifier,
        now: u64,
    ) -> Result<LicenseState, LicenseError> {
        let now = self.effective_now(verifier, now)?;
        let state = match &self.cache.envelope {
            Some(envelope) => verifier.state(
                &verifier.verify(envelope.as_bytes(), self.instance_id(), now)?,
                now,
            ),
            None => LicenseState::Missing,
        };
        if now > self.cache.last_observed_at {
            let candidate = Cache {
                last_observed_at: now,
                ..self.cache.clone()
            };
            self.persist_candidate(&candidate)?;
            self.cache = candidate;
        }
        Ok(state)
    }

    fn persist_candidate(&mut self, candidate: &Cache) -> Result<(), LicenseError> {
        if let Err(error) = persist(&self.root, candidate) {
            // Rename pode ter ocorrido antes de um fsync falhar. Uma instância incerta
            // nunca serve o cache antigo nem sobrescreve um watermark novo no disco.
            self.persistence_uncertain = true;
            return Err(error);
        }
        Ok(())
    }
}

fn private_options(options: &mut OpenOptions) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = options;
}
fn reject_symlink(path: &Path) -> Result<(), LicenseError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_file() => {
            Err(LicenseError::Corrupt)
        }
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}
fn persist(root: &Path, cache: &Cache) -> Result<(), LicenseError> {
    let bytes = serde_json::to_vec(cache).map_err(|_| LicenseError::Corrupt)?;
    if bytes.len() > MAX_CACHE_BYTES {
        return Err(LicenseError::Corrupt);
    }
    let path = root.join("license-cache.json");
    reject_symlink(&path)?;
    let mut temporary = PathBuf::new();
    let mut created = false;
    let result = (|| {
        let mut file = None;
        for _ in 0..16 {
            let sequence = TEMP_ID.fetch_add(1, Ordering::Relaxed);
            temporary = root.join(format!(".license-{}-{sequence}.tmp", std::process::id()));
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            private_options(&mut options);
            match options.open(&temporary) {
                Ok(opened) => {
                    created = true;
                    file = Some(opened);
                    break;
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(LicenseError::Io(error)),
            }
        }
        let mut file = file.ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "temporários de licença ocupados",
            )
        })?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temporary, &path)?;
        #[cfg(unix)]
        File::open(root)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() && created {
        let _ = std::fs::remove_file(temporary);
    }
    result
}
