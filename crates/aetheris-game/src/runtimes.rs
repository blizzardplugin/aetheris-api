//! Inicialização topológica compartilhada entre módulos oficiais, WASM e Lua.
use super::*;
use aetheris_plugin_api::{
    Manifest,
    commands::{Origin, PluginInfo, dependency_order},
};
use std::io::Read;
impl Game {
    /// Valida o grafo completo antes de callbacks e inicializa runtimes na ordem resolvida.
    /// Deve ser chamada antes de sockets/jogadores; não oferece hot reload.
    pub fn load_configured_plugins(&mut self) -> Result<(), GameError> {
        if self.plugins.is_some() || !self.players.is_empty() {
            return Err(GameError::Service(
                "runtimes já inicializados ou jogadores ativos".into(),
            ));
        }
        let (wasm, lua) = self.prepare_plugin_runtimes(&self.config)?;
        let registry = self.runtime_registry(&wasm, lua.as_ref())?;
        self.admin.registry = registry;
        self.plugins = Some(wasm);
        self.lua = lua;
        self.commit_legacy_plugins();
        Ok(())
    }
    fn prepare_plugin_runtimes(
        &self,
        config: &Config,
    ) -> Result<(PluginManager, Option<aetheris_plugin_lua::LuaManager>), GameError> {
        let mut lua_runtime = None;
        let mut graph = self.admin.infos.clone();
        let mut files = BTreeMap::new();
        let mut unique: BTreeSet<String> =
            graph.iter().map(|p| p.name.to_ascii_lowercase()).collect();
        for (list, runtime, origin) in [
            (&config.plugins, "wasm", Origin::Wasm),
            (&config.lua_plugins, "lua", Origin::Lua),
        ] {
            for p in list {
                let mut text = String::new();
                std::fs::File::open(&p.manifest)
                    .map_err(|e| GameError::Service(e.to_string()))?
                    .take(16385)
                    .read_to_string(&mut text)
                    .map_err(|e| GameError::Service(e.to_string()))?;
                if text.len() > 16384 {
                    return Err(GameError::Service("manifesto excede cota".into()));
                }
                let m: Manifest =
                    toml::from_str(&text).map_err(|e| GameError::Service(e.to_string()))?;
                m.validate_for(runtime)
                    .map_err(|e| GameError::Service(e.to_string()))?;
                if !unique.insert(m.name.to_ascii_lowercase()) {
                    return Err(GameError::Service("identidade de plugin duplicada".into()));
                }
                let maximum = if runtime == "wasm" {
                    2 * 1024 * 1024
                } else {
                    32768
                };
                let mut bytes = Vec::new();
                std::fs::File::open(&p.module)
                    .map_err(|e| GameError::Service(e.to_string()))?
                    .take(maximum + 1)
                    .read_to_end(&mut bytes)
                    .map_err(|e| GameError::Service(e.to_string()))?;
                if bytes.len() as u64 > maximum {
                    return Err(GameError::Service("módulo excede cota".into()));
                }
                files.insert(m.name.clone(), (runtime, m.clone(), bytes));
                graph.push(PluginInfo {
                    name: m.name,
                    version: m.version,
                    origin: origin.clone(),
                    enabled: true,
                    commands: Vec::new(),
                    permissions: Vec::new(),
                    dependencies: m.dependencies,
                });
            }
        }
        let order = dependency_order(&graph).map_err(GameError::Service)?;
        let lua_files = order
            .iter()
            .filter_map(|n| files.get(n).filter(|(runtime, _, _)| *runtime == "lua"))
            .map(|(_, m, b)| {
                Ok((
                    m.clone(),
                    String::from_utf8(b.clone())
                        .map_err(|_| GameError::Service("fonte Lua inválida".into()))?,
                ))
            })
            .collect::<Result<Vec<_>, GameError>>()?;
        let mut wasm = PluginManager::new().map_err(|e| GameError::Service(e.to_string()))?;
        wasm.set_legacy_data(self.dynamics.plugin_data.clone());
        wasm.set_historical_nbt(self.dynamics.historical_nbt.clone());
        let mut cursor = 0usize;
        let mut dependency_error = None;
        if !lua_files.is_empty() {
            let worker = std::env::current_exe()
                .map_err(|e| GameError::Service(e.to_string()))?
                .with_file_name(format!(
                    "aetheris-lua-worker{}",
                    std::env::consts::EXE_SUFFIX
                ));
            let lua = aetheris_plugin_lua::LuaManager::load_sources(
                &worker,
                &lua_files,
                |manifest| {
                    while cursor < order.len() && order[cursor] != manifest.name {
                        if let Some(("wasm", m, bytes)) = files.get(&order[cursor])
                            && let Err(e) = wasm.install(m.clone(), bytes)
                        {
                            dependency_error = Some(e.to_string());
                            return Err(aetheris_plugin_lua::LuaError("dependência WASM falhou"));
                        }
                        cursor += 1;
                    }
                    cursor += 1;
                    Ok(())
                },
                aetheris_plugin_lua::data::DataContext {
                    world: self.active_world_handle().0.get(),
                    legacy: self.dynamics.plugin_data.clone(),
                    nbt: self.dynamics.historical_nbt.clone(),
                },
            )
            .map_err(|e| GameError::Service(dependency_error.unwrap_or_else(|| e.to_string())))?;
            lua_runtime = Some(lua);
        }
        for name in order.iter().skip(cursor) {
            if let Some(("wasm", m, bytes)) = files.get(name) {
                wasm.install(m.clone(), bytes)
                    .map_err(|e| GameError::Service(e.to_string()))?;
            }
        }
        Ok((wasm, lua_runtime))
    }
    /// Registro candidato conserva comandos nativos e valida aliases/políticas dos dois runtimes.
    pub(super) fn runtime_registry(
        &self,
        wasm: &PluginManager,
        lua: Option<&aetheris_plugin_lua::LuaManager>,
    ) -> Result<aetheris_plugin_api::commands::CommandRegistry, GameError> {
        if let Some(lua) = lua {
            for name in lua.command_names() {
                if wasm.owns_command(name) {
                    return Err(GameError::Service(format!(
                        "comando registrado por runtimes diferentes: {name}"
                    )));
                }
            }
        }
        let mut registry = aetheris_plugin_api::commands::CommandRegistry::default();
        for spec in self
            .admin
            .registry
            .commands()
            .filter(|s| !matches!(s.origin, Origin::Wasm | Origin::Lua))
        {
            registry
                .register(spec.clone())
                .map_err(GameError::Service)?;
        }
        let mut graph = self.admin.infos.clone();
        graph.extend(wasm.plugin_infos());
        if let Some(lua) = lua {
            graph.extend(lua.plugin_infos());
        }
        let mut identities = BTreeSet::new();
        if graph
            .iter()
            .any(|p| !identities.insert(p.name.to_ascii_lowercase()))
        {
            return Err(GameError::Service("identidade duplicada".into()));
        }
        dependency_order(&graph).map_err(GameError::Service)?;
        let mut specs = wasm
            .command_specs()
            .map_err(|e| GameError::Service(e.to_string()))?;
        if let Some(lua) = lua {
            specs.extend(
                lua.command_specs()
                    .map_err(|e| GameError::Service(e.to_string()))?,
            );
        }
        for spec in specs {
            registry.register(spec).map_err(GameError::Service)?;
        }
        Ok(registry)
    }
    /// Recarga pública do grafo WASM/Lua. Falha na preparação conserva instâncias e registro.
    /// Listas/manifestos vêm da configuração validada; engine/módulos nativos exigem reinício.
    pub fn reload_plugins(&mut self, config: &Config) -> Result<(), GameError> {
        if self.portal_job.is_some() || self.portal_failed {
            return Err(GameError::Service("viagem dimensional pendente".into()));
        }
        if config.plugins.len() > 16 || config.lua_plugins.len() > 8 {
            return Err(GameError::Service("cota de runtimes".into()));
        }
        if let Some(lua) = &self.lua {
            lua.fence().map_err(|e| GameError::Service(e.to_string()))?;
        }
        self.flush_plugin_mutations();
        let previous = self.active_realm.clone();
        for realm in self.realm_names() {
            self.activate_realm(&realm);
            self.commit_legacy_plugins();
        }
        self.activate_realm("default");
        let prepared = (|| {
            let (mut wasm, lua) = self.prepare_plugin_runtimes(config)?;
            let registry = self.runtime_registry(&wasm, lua.as_ref())?;
            let mut legacy = self.dynamics.legacy.clone();
            let mut writes = wasm.pending_legacy_data();
            if let Some(lua) = &lua {
                writes.extend(lua.pending_data().into_iter().map(|w| {
                    aetheris_plugin_wasm::LegacyDataWrite {
                        path: w.path,
                        bytes: w.bytes,
                    }
                }));
            }
            for write in writes {
                if let Some(file) = legacy.plugins.iter_mut().find(|f| f.path == write.path) {
                    file.bytes = write.bytes;
                } else {
                    legacy.plugins.push(aetheris_storage::LegacyPluginFile {
                        path: write.path,
                        bytes: write.bytes,
                    });
                }
            }
            if !legacy.valid() {
                return Err(GameError::Service(
                    "dados do candidato excedem cota do mundo".into(),
                ));
            }

            wasm.rebase_tasks(self.tick);
            if let Some(lua) = &lua {
                lua.rebase(self.tick)
                    .map_err(|e| GameError::Service(e.to_string()))?;
            }
            Ok::<_, GameError>((wasm, lua, registry))
        })();
        let (wasm, lua, registry) = match prepared {
            Ok(p) => p,
            Err(e) => {
                self.activate_realm(&previous);
                return Err(e);
            }
        };
        // Cleanup em ordem inversa do grafo; nenhuma instância antiga volta a receber callbacks.
        let infos = self.plugins_info();
        let order = dependency_order(&infos)
            .unwrap_or_else(|_| infos.into_iter().map(|p| p.name).collect());
        for name in order.into_iter().rev() {
            if let Some(old) = &self.lua
                && let Err(error) = old.shutdown_plugin(&name)
            {
                self.metrics.plugin_errors.inc();
                tracing::warn!(%error,"reload Lua cleanup failed");
            }
            if let Some(old) = &mut self.plugins
                && let Err(error) = old.shutdown_plugin(&name)
            {
                self.metrics.plugin_errors.inc();
                tracing::warn!(%error,"reload WASM cleanup failed");
            }
        }
        if let Some(old) = &mut self.lua {
            old.shutdown();
        }
        for realm in self.realm_names() {
            self.activate_realm(&realm);
            self.commit_legacy_plugins();
        }
        self.activate_realm("default");
        self.plugins = Some(wasm);
        self.lua = lua;
        self.admin.registry = registry;
        self.config.plugins = config.plugins.clone();
        self.config.lua_plugins = config.lua_plugins.clone();
        self.commit_legacy_plugins();
        self.activate_realm(&previous);
        Ok(())
    }
    /// Relê somente as listas de plugins de server_config e recarrega o grafo completo.
    pub fn reload_configured_plugins(&mut self) -> Result<(), GameError> {
        let path = self
            .config
            .management
            .server_config
            .as_ref()
            .ok_or_else(|| GameError::Service("server_config indisponível".into()))?;
        let config = Config::load(path).map_err(|e| GameError::Service(e.to_string()))?;
        self.reload_plugins(&config)
    }
}
