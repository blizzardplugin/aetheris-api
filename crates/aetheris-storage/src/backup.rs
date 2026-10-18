//! Snapshots feitos pelo único worker escritor, após barreira de persistência.
use super::*;
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    name: String,
    len: u64,
    crc32: u32,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Backup {
    version: u32,
    files: Vec<Entry>,
}
fn bytes(path: &Path, max: u64) -> Result<Vec<u8>, String> {
    let meta = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > max {
        return Err("arquivo não regular ou excede cota".into());
    }
    let mut b = Vec::new();
    File::open(path)
        .map_err(|e| e.to_string())?
        .take(max + 1)
        .read_to_end(&mut b)
        .map_err(|e| e.to_string())?;
    if b.len() as u64 > max {
        return Err("arquivo excede cota".into());
    }
    Ok(b)
}
fn valid_name(name: &str) -> bool {
    name.strip_prefix("players/")
        .is_some_and(|name| super::inventory::key_from_filename(name).is_some())
        || name
            .strip_prefix("traveler_")
            .and_then(|s| s.strip_suffix(".aetr"))
            .is_some_and(|s| super::inventory::key_from_filename(&format!("{s}.aein")).is_some())
        || name == "dimension.aerd"
        || name == "world.toml"
        || name == "simulation.aesm"
        || (name.starts_with("containers_")
            && name.ends_with(".aect")
            && name
                .bytes()
                .all(|c| c.is_ascii_digit() || b"containers_-.aect".contains(&c)))
        || (name.starts_with("chunk_")
            && name.ends_with(".aech")
            && name
                .bytes()
                .all(|c| c.is_ascii_digit() || b"chunk_-.ae".contains(&c)))
}
fn player_files(root: &Path) -> Result<Vec<(String, PathBuf)>, String> {
    let directory = root.join("players");
    let metadata = match std::fs::symlink_metadata(&directory) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return Err("diretório players inválido".into());
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "nome não UTF-8")?;
        if !name.ends_with(".aein") {
            continue;
        }
        if super::inventory::key_from_filename(&name).is_none()
            || !entry.file_type().map_err(|e| e.to_string())?.is_file()
        {
            return Err("registro de inventário inválido".into());
        }
        if files.len() >= 65536 {
            return Err("limite de inventários excedido".into());
        }
        files.push((format!("players/{name}"), entry.path()));
    }
    Ok(files)
}
impl ChunkStore {
    /// Valida metadados e todos os chunks comprometidos, sem criar/gerar terreno.
    /// Compartilha o worker escritor para obter uma visão consistente.
    pub fn check_integrity(&self) -> Result<String, String> {
        if Self::has_pending_transit(&self.root) {
            return Err("viagem entre mundos pendente: recuperar o catálogo completo antes de verificar/copiar um mundo isolado".into());
        }
        let data = bytes(&self.root.join("world.toml"), 4096)?;
        let metadata: Metadata =
            toml::from_str(std::str::from_utf8(&data).map_err(|e| e.to_string())?)
                .map_err(|e| e.to_string())?;
        if metadata != self.metadata {
            return Err("metadados do mundo mudaram ou estão corrompidos".into());
        }
        let mut chunks = 0u64;
        for entry in std::fs::read_dir(&self.root).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == "dimension.aerd" {
                let b = bytes(&entry.path(), 9)?;
                if b.len() != 9 || &b[..8] != b"AERD0001" || b[8] > 1 {
                    return Err("regras dimensionais corrompidas".into());
                }
            }
            if let Some(key) = name
                .strip_prefix("traveler_")
                .and_then(|s| s.strip_suffix(".aetr"))
                .and_then(|s| super::inventory::key_from_filename(&format!("{s}.aein")))
            {
                bytes(&entry.path(), 4096)?;
                self.traveler(key)
                    .map_err(|e| e.to_string())?
                    .ok_or("redirecionamento ausente")?;
            }
            if !name.starts_with("chunk_") || !name.ends_with(".aech") {
                continue;
            }
            if chunks >= 65536 {
                return Err("verificação excede 65536 chunks".into());
            }
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                return Err("chunk não é arquivo regular".into());
            }
            let parts = name
                .trim_end_matches(".aech")
                .split('_')
                .collect::<Vec<_>>();
            if parts.len() != 3 {
                return Err("nome de chunk inválido".into());
            }
            let pos = ChunkPos {
                x: parts[1].parse().map_err(|_| "x inválido")?,
                z: parts[2].parse().map_err(|_| "z inválido")?,
            };
            self.load(pos)
                .map_err(|e| e.to_string())?
                .ok_or("chunk ausente durante verificação")?;
            chunks += 1;
        }
        let simulation = self.load_simulation().map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(&self.root).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("containers_") && name.ends_with(".aect") {
                let parts = name
                    .trim_end_matches(".aect")
                    .split('_')
                    .collect::<Vec<_>>();
                if parts.len() != 3 {
                    return Err("nome de contêiner inválido".into());
                }
                let pos = ChunkPos {
                    x: parts[1].parse().map_err(|_| "x inválido")?,
                    z: parts[2].parse().map_err(|_| "z inválido")?,
                };
                let raw = bytes(&entry.path(), 1048576)?;
                let containers = super::containers::decode(pos, &raw).map_err(|e| e.to_string())?;
                if containers
                    .iter()
                    .flat_map(|c| &c.items)
                    .any(|i| !simulation.documents.contains(i.properties))
                {
                    return Err(format!("referência a documento ausente: {name}"));
                }
            }
        }
        let players = player_files(&self.root)?;
        for (name, _) in &players {
            let inventory = self
                .load_inventory(
                    super::inventory::key_from_filename(
                        name.strip_prefix("players/").expect("prefixo validado"),
                    )
                    .expect("nome validado"),
                )
                .map_err(|e| e.to_string())?
                .ok_or("inventário ausente durante verificação")?;
            if inventory
                .slots
                .iter()
                .chain(&inventory.armor)
                .any(|i| !simulation.documents.contains(i.properties))
            {
                return Err(format!("referência a documento ausente: {name}"));
            }
        }
        Ok(format!(
            "Integridade validada: metadados, {chunks} chunks do overlay e {} inventários",
            players.len()
        ))
    }
    /// Backups versionados com checksum de corrupção; não substituem armazenamento externo.
    /// Chamado exclusivamente no worker de persistência, nunca no tick.
    pub fn backup_command(&self, action: &str) -> Result<String, String> {
        let root = self.root.with_extension("backups");
        if let Ok(meta) = std::fs::symlink_metadata(&root)
            && (!meta.is_dir() || meta.file_type().is_symlink())
        {
            return Err("raiz de backups inválida".into());
        }
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let args: Vec<_> = action.split_whitespace().collect();
        match args.first().copied() {
            Some("create") => {
                if self.root.join("pending.aetx").exists() || Self::has_pending_transit(&self.root)
                {
                    return Err("journal pendente impede snapshot".into());
                }
                self.check_integrity()?;
                let id = format!(
                    "backup-{}-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map_err(|e| e.to_string())?
                        .as_nanos(),
                    TEMP_ID.fetch_add(1, Ordering::Relaxed)
                );
                let staging = root.join(format!(".{id}.pending"));
                std::fs::create_dir(&staging).map_err(|e| e.to_string())?;
                let result = (|| {
                    let mut manifest = Backup {
                        version: 4,
                        files: Vec::new(),
                    };
                    let mut total = 0u64;
                    let mut files = player_files(&self.root)?;
                    for file in std::fs::read_dir(&self.root).map_err(|e| e.to_string())? {
                        let file = file.map_err(|e| e.to_string())?;
                        let name = file
                            .file_name()
                            .into_string()
                            .map_err(|_| "nome não UTF-8")?;
                        if valid_name(&name) {
                            files.push((name, file.path()));
                        }
                        if files.len() > 65536 {
                            return Err("backup excede 65536 arquivos".into());
                        }
                    }
                    for (name, path) in files {
                        if manifest.files.len() >= 65536 {
                            return Err("backup excede 65536 arquivos".into());
                        }
                        let data = bytes(
                            &path,
                            if name == "simulation.aesm" {
                                32 * 1024 * 1024 + 16
                            } else if name.ends_with(".aect") {
                                1048576
                            } else {
                                (COLUMNS_BYTES + 24) as u64
                            },
                        )?;
                        total += data.len() as u64;
                        if total > 1024 * 1024 * 1024 {
                            return Err("backup excede 1 GiB por operação".into());
                        }
                        if name.starts_with("chunk_") {
                            let parts = name
                                .trim_end_matches(".aech")
                                .split('_')
                                .collect::<Vec<_>>();
                            if parts.len() != 3 {
                                return Err("nome de chunk inválido".into());
                            }
                            let pos = ChunkPos {
                                x: parts[1].parse().map_err(|_| "x inválido")?,
                                z: parts[2].parse().map_err(|_| "z inválido")?,
                            };
                            self.load(pos).map_err(|e| e.to_string())?;
                        }
                        if let Some(player) = name.strip_prefix("players/") {
                            self.load_inventory(
                                super::inventory::key_from_filename(player).expect("nome validado"),
                            )
                            .map_err(|e| e.to_string())?
                            .ok_or("inventário ausente durante backup")?;
                            std::fs::create_dir_all(staging.join("players"))
                                .map_err(|e| e.to_string())?;
                        }
                        let destination = staging.join(&name);
                        atomic_write(
                            destination.parent().expect("diretório de destino"),
                            &destination,
                            &data,
                        )
                        .map_err(|e| e.to_string())?;
                        manifest.files.push(Entry {
                            name,
                            len: data.len() as u64,
                            crc32: crc32fast::hash(&data),
                        });
                    }
                    manifest.files.sort_by(|a, b| a.name.cmp(&b.name));
                    let data = toml::to_string(&manifest).map_err(|e| e.to_string())?;
                    atomic_write(&staging, &staging.join("manifest.toml"), data.as_bytes())
                        .map_err(|e| e.to_string())?;
                    std::fs::rename(&staging, root.join(&id)).map_err(|e| e.to_string())?;
                    Ok(format!(
                        "Backup concluído: {id}; {} arquivos, {total} bytes",
                        manifest.files.len()
                    ))
                })();
                if result.is_err() {
                    let _ = std::fs::remove_dir_all(staging);
                }
                result
            }
            Some("list") => {
                let mut names = Vec::new();
                for e in std::fs::read_dir(&root)
                    .map_err(|e| e.to_string())?
                    .take(1025)
                {
                    let e = e.map_err(|e| e.to_string())?;
                    if e.file_type().map_err(|e| e.to_string())?.is_dir() {
                        let n = e.file_name().to_string_lossy().into_owned();
                        if n.starts_with("backup-") {
                            names.push(n);
                        }
                    }
                }
                names.sort();
                Ok(format!(
                    "Backups: {}",
                    names.into_iter().take(1024).collect::<Vec<_>>().join(", ")
                ))
            }
            Some("verify") => {
                let id = *args.get(1).ok_or("backup verify <ID>")?;
                if !id.starts_with("backup-")
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_digit() || b"backup-".contains(&b))
                {
                    return Err("ID de backup inválido".into());
                }
                let path = root.join(id);
                let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
                if !meta.is_dir() || meta.file_type().is_symlink() {
                    return Err("diretório inválido".into());
                }
                let data = bytes(&path.join("manifest.toml"), 16 * 1024 * 1024)?;
                let m: Backup =
                    toml::from_str(std::str::from_utf8(&data).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                if !matches!(m.version, 1..=4) || m.files.is_empty() || m.files.len() > 65536 {
                    return Err("manifesto inválido".into());
                }
                player_files(&path)?; // rejeita diretório players simbólico antes de ler entradas.
                let mut seen = std::collections::BTreeSet::new();
                for e in &m.files {
                    if !valid_name(&e.name) || !seen.insert(&e.name) {
                        return Err("entrada de backup inválida".into());
                    }
                    let data = bytes(
                        &path.join(&e.name),
                        if e.name == "simulation.aesm" {
                            32 * 1024 * 1024 + 16
                        } else if e.name.ends_with(".aect") {
                            1048576
                        } else {
                            (COLUMNS_BYTES + 24) as u64
                        },
                    )?;
                    if data.len() as u64 != e.len || crc32fast::hash(&data) != e.crc32 {
                        return Err(format!("checksum inválido: {}", e.name));
                    }
                }
                Ok(format!(
                    "Backup verificado: {id}, {} arquivos (CRC32)",
                    m.files.len()
                ))
            }
            _ => Err("backup <create|list|verify ID>".into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn consistent_backup_contains_containers_and_simulation_and_detects_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(&dir.path().join("world"), 0).unwrap();
        let pos = ChunkPos { x: 0, z: 0 };
        let mut chunk = Chunk::flat(pos);
        chunk
            .set_block(2, 4, 2, aetheris_world::Block { id: 54, data: 0 })
            .unwrap();
        store.save(&chunk).unwrap();
        let mut container = BlockContainer::empty([2, 4, 2], ContainerKind::Chest);
        container.items[0] = StoredItem {
            properties: Default::default(),
            repair_cost: 0,
            id: 264,
            count: 3,
            data: 0,
            name: [0; 32],
            enchantments: [0; 25],
        };
        store.save_containers(pos, &[container]).unwrap();
        let snapshot = SimulationSnapshot {
            weather: Some(StoredWeather {
                kind: 2,
                remaining_ticks: 12345,
            }),
            time: 14000,
            ..Default::default()
        };
        store.save_simulation(&snapshot).unwrap();
        let message = store.backup_command("create").unwrap();
        let id = message
            .split(": ")
            .nth(1)
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let root = store.root.with_extension("backups").join(id);
        assert_eq!(
            std::fs::read(root.join("simulation.aesm")).unwrap(),
            std::fs::read(store.root.join("simulation.aesm")).unwrap()
        );
        let c = root.join("containers_0_0.aect");
        assert!(c.exists());
        assert!(store.backup_command(&format!("verify {id}")).is_ok());
        std::fs::write(c, b"corrupt").unwrap();
        assert!(store.backup_command(&format!("verify {id}")).is_err());
    }
    #[test]
    fn snapshot_includes_inventory_and_detects_player_corruption() {
        let d = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
        let key = [0; 17];
        let snapshot = InventorySnapshot {
            vitals: None,
            slots: [StoredItem::default(); 36],
            armor: [StoredItem::default(); 4],
            hotbar: [None; 9],
            selected: 0,
        };
        store.save_inventory(key, &snapshot).unwrap();
        let result = store.backup_command("create").unwrap();
        let id = result
            .split(": ")
            .nth(1)
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        let root = store.root.with_extension("backups").join(id);
        let file = root
            .join("players")
            .join("0000000000000000000000000000000000.aein");
        assert!(file.is_file());
        assert!(store.backup_command(&format!("verify {id}")).is_ok());
        std::fs::write(&file, b"bad").unwrap();
        assert!(store.backup_command(&format!("verify {id}")).is_err());
        let source = store
            .root
            .join("players/0000000000000000000000000000000000.aein");
        std::fs::write(source, b"bad").unwrap();
        assert!(store.check_integrity().is_err());
        assert!(store.backup_command("create").is_err());
    }
    #[cfg(unix)]
    #[test]
    fn snapshot_rejects_symlinked_player_directory() {
        let d = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(&d.path().join("world"), 0).unwrap();
        let outside = d.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        std::os::unix::fs::symlink(outside, store.root.join("players")).unwrap();
        assert!(store.backup_command("create").is_err());
        assert!(store.check_integrity().is_err());
    }
    #[test]
    fn snapshot_survives_source_mutation_and_detects_corruption() {
        let d = tempfile::tempdir().unwrap();
        let s = ChunkStore::open(&d.path().join("world"), 0).unwrap();
        let c = Chunk::flat(ChunkPos { x: 0, z: 0 });
        s.save(&c).unwrap();
        let result = s.backup_command("create").unwrap();
        let id = result
            .split(": ")
            .nth(1)
            .unwrap()
            .split(';')
            .next()
            .unwrap();
        s.save(&c).unwrap();
        assert!(s.backup_command(&format!("verify {id}")).is_ok());
        let p = s.root.with_extension("backups").join(id).join("world.toml");
        std::fs::write(p, b"bad").unwrap();
        assert!(s.backup_command(&format!("verify {id}")).is_err());
        assert!(s.backup_command("verify ../../world").is_err());
        assert!(s.check_integrity().is_ok());
        std::fs::write(s.root.join("world.toml"), b"bad").unwrap();
        assert!(s.check_integrity().is_err());
    }
}

#[cfg(test)]
mod dense_container_tests {
    use super::*;
    #[test]
    fn integrity_and_backup_accept_the_full_named_container_codec_capacity() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 0).unwrap();
        let p = ChunkPos { x: 0, z: 0 };
        let mut chunk = Chunk::flat(p);
        let mut containers = Vec::new();
        for n in 0..32 {
            let x = n % 16;
            let z = n / 16;
            chunk
                .set_block(x, 4, z, aetheris_world::Block { id: 54, data: 2 })
                .unwrap();
            let mut c =
                BlockContainer::empty([i32::from(x), 4, i32::from(z)], ContainerKind::Chest);
            let mut name = [0; 32];
            name[..6].copy_from_slice(b"Brasil");
            c.items.fill(StoredItem {
                id: 264,
                count: 64,
                name,
                ..Default::default()
            });
            containers.push(c);
        }
        store
            .commit(&DurableBatch {
                chunks: vec![chunk],
                containers: vec![(p, containers)],
                ..Default::default()
            })
            .unwrap();
        assert!(
            std::fs::metadata(dir.path().join("containers_0_0.aect"))
                .unwrap()
                .len()
                > 32768
        );
        store.check_integrity().unwrap();
        store.backup_command("create").unwrap();
    }
}
