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
        let mut graph = self.admin.infos.clone();
        let mut files = BTreeMap::new();
        let mut unique: BTreeSet<String> =
            graph.iter().map(|p| p.name.to_ascii_lowercase()).collect();
        for (list, runtime, origin) in [
            (&self.config.plugins, "wasm", Origin::Wasm),
            (&self.config.lua_plugins, "lua", Origin::Lua),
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
                files.insert(m.name.clone(), (runtime, p.clone()));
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
            .filter_map(|n| {
                files
                    .get(n)
                    .filter(|(runtime, _)| *runtime == "lua")
                    .map(|(_, p)| (p.manifest.clone(), p.module.clone()))
            })
            .collect::<Vec<_>>();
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
            let lua = aetheris_plugin_lua::LuaManager::load_with_data(
                &worker,
                &lua_files,
                |manifest| {
                    while cursor < order.len() && order[cursor] != manifest.name {
                        if let Some(("wasm", p)) = files.get(&order[cursor])
                            && let Err(e) = wasm.load_files(&p.manifest, &p.module)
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
            self.lua = Some(lua);
        }
        for name in order.iter().skip(cursor) {
            if let Some(("wasm", p)) = files.get(name) {
                wasm.load_files(&p.manifest, &p.module)
                    .map_err(|e| GameError::Service(e.to_string()))?;
            }
        }
        self.install_plugins(wasm)
    }
}
