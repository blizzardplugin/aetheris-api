//! Sandbox sem WASI: combustível, memória, chamadas host limitadas e ciclo supervisionado.
use aetheris_plugin_api::{Capabilities, Manifest};
use std::{collections::BTreeMap, io::Read, path::Path};
use wasmtime::{
    Caller, Config, Engine, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
};

/// Erro de execução ou contrato do plugin, com contexto sem dados privados.
#[derive(Debug, thiserror::Error)]
pub enum PluginError {
    /// Leitura de arquivo.
    #[error("arquivo do plugin: {0}")]
    Io(#[from] std::io::Error),
    /// Manifesto TOML.
    #[error("manifesto TOML: {0}")]
    Toml(#[from] toml::de::Error),
    /// Contrato/capacidade/cota não suportada.
    #[error("contrato do plugin: {0}")]
    Contract(String),
    /// Falha de compilação, instanciação ou trap.
    #[error("WASM: {0}")]
    Runtime(String),
}
fn runtime(e: impl std::fmt::Display) -> PluginError {
    PluginError::Runtime(e.to_string().chars().take(2048).collect())
}

/// Saída operacional limitada e drenada pelo host.
#[derive(Debug)]
pub struct PluginOutput {
    /// Plugin emissor.
    pub plugin: String,
    /// Mensagem UTF-8 validada (máximo 1024 bytes).
    pub message: String,
}
struct HostState {
    limits: StoreLimits,
    permissions: Capabilities,
    messages: Vec<String>,
    commands: Vec<String>,
    tick: bool,
    registration_open: bool,
}
fn text(caller: &mut Caller<'_, HostState>, ptr: i32, len: i32) -> Option<String> {
    if ptr < 0 || !(1..=1024).contains(&len) {
        return None;
    }
    let memory = caller.get_export("memory")?.into_memory()?;
    let start = ptr as usize;
    let end = start.checked_add(len as usize)?;
    std::str::from_utf8(memory.data(&*caller).get(start..end)?)
        .ok()
        .map(str::to_owned)
}

/// Instância isolada. Uma falha de callback desativa a instância inteira.
pub struct Plugin {
    /// Manifesto validado.
    pub manifest: Manifest,
    store: Store<HostState>,
    instance: Instance,
    enabled: bool,
}
impl Plugin {
    /// Compila módulo limitado e executa load/enable. Não aceita artefatos serializados externos.
    pub fn load(engine: &Engine, manifest: Manifest, bytes: &[u8]) -> Result<Self, PluginError> {
        manifest
            .validate()
            .map_err(|e| PluginError::Contract(e.to_string()))?;
        if bytes.len() > 2 * 1024 * 1024 {
            return Err(PluginError::Contract("módulo excede 2 MiB".into()));
        }
        let module = Module::new(engine, bytes).map_err(runtime)?;
        let mut linker = Linker::new(engine);
        linker
            .func_wrap(
                "aetheris",
                "log",
                |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                    if c.data().messages.len() >= 64 {
                        return -1;
                    }
                    match text(&mut c, ptr, len) {
                        Some(s) => {
                            c.data_mut().messages.push(s);
                            0
                        }
                        None => -1,
                    }
                },
            )
            .map_err(runtime)?;
        if manifest.permissions.commands {
            linker
                .func_wrap(
                    "aetheris",
                    "register_command",
                    |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                        if !c.data().permissions.commands
                            || !c.data().registration_open
                            || c.data().commands.len() >= 16
                        {
                            return -1;
                        }
                        let Some(s) = text(&mut c, ptr, len) else {
                            return -1;
                        };
                        if s.len() > 32
                            || !s.bytes().all(|x| x.is_ascii_lowercase() || x == b'_')
                            || ["stop", "status"].contains(&s.as_str())
                            || c.data().commands.contains(&s)
                        {
                            return -1;
                        }
                        let id = c.data().commands.len() as i32;
                        c.data_mut().commands.push(s);
                        id
                    },
                )
                .map_err(runtime)?;
        }
        if manifest.permissions.events {
            linker
                .func_wrap(
                    "aetheris",
                    "subscribe_tick",
                    |mut c: Caller<'_, HostState>| -> i32 {
                        if !c.data().permissions.events || !c.data().registration_open {
                            return -1;
                        }
                        c.data_mut().tick = true;
                        0
                    },
                )
                .map_err(runtime)?;
        }
        let limits = StoreLimitsBuilder::new()
            .memory_size(manifest.limits.memory_mb as usize * 1024 * 1024)
            .instances(1)
            .memories(1)
            .tables(1)
            .table_elements(4096)
            .trap_on_grow_failure(true)
            .build();
        let mut store = Store::new(
            engine,
            HostState {
                limits,
                permissions: manifest.permissions.clone(),
                messages: Vec::new(),
                commands: Vec::new(),
                tick: false,
                registration_open: true,
            },
        );
        store.limiter(|s| &mut s.limits);
        store
            .set_fuel(manifest.limits.execution_fuel)
            .map_err(runtime)?;
        let instance = linker.instantiate(&mut store, &module).map_err(runtime)?;
        for name in [
            "on_load",
            "on_enable",
            "on_disable",
            "on_unload",
            "on_error",
        ] {
            instance
                .get_typed_func::<(), ()>(&mut store, name)
                .map_err(runtime)?;
        }
        let mut plugin = Self {
            manifest,
            store,
            instance,
            enabled: false,
        };
        plugin.hook("on_load")?;
        plugin.hook("on_enable")?;
        if plugin.store.data().tick {
            plugin
                .instance
                .get_typed_func::<i64, ()>(&mut plugin.store, "on_tick")
                .map_err(runtime)?;
        }
        if !plugin.store.data().commands.is_empty() {
            plugin
                .instance
                .get_typed_func::<i32, ()>(&mut plugin.store, "on_command")
                .map_err(runtime)?;
        }
        plugin.enabled = true;
        plugin.store.data_mut().registration_open = false;
        Ok(plugin)
    }
    fn hook(&mut self, name: &str) -> Result<(), PluginError> {
        self.store
            .set_fuel(self.manifest.limits.execution_fuel)
            .map_err(runtime)?;
        self.instance
            .get_typed_func::<(), ()>(&mut self.store, name)
            .map_err(runtime)?
            .call(&mut self.store, ())
            .map_err(runtime)
    }
    fn fail(&mut self) {
        self.enabled = false;
        let _ = self.hook("on_error");
        // Destruction of the store releases all memory even if cleanup itself traps.
        self.store.data_mut().commands.clear();
        self.store.data_mut().tick = false;
    }
    /// Snapshot somente de estado operacional, sem ponteiros para memória do host.
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    /// Executa callback de tick com combustível independente.
    pub fn tick(&mut self, tick: u64) -> Result<(), PluginError> {
        if !self.enabled || !self.store.data().tick {
            return Ok(());
        }
        self.store
            .set_fuel(self.manifest.limits.execution_fuel)
            .map_err(runtime)?;
        let result = self
            .instance
            .get_typed_func::<i64, ()>(&mut self.store, "on_tick")
            .map_err(runtime)?
            .call(&mut self.store, tick as i64)
            .map_err(runtime);
        if result.is_err() {
            self.fail();
        }
        result
    }
    /// Executa comando sem argumentos nesta versão do ABI.
    pub fn command(&mut self, name: &str) -> Result<bool, PluginError> {
        if !self.enabled {
            return Ok(false);
        }
        let Some(id) = self.store.data().commands.iter().position(|s| s == name) else {
            return Ok(false);
        };
        self.store
            .set_fuel(self.manifest.limits.execution_fuel)
            .map_err(runtime)?;
        let result = self
            .instance
            .get_typed_func::<i32, ()>(&mut self.store, "on_command")
            .map_err(runtime)?
            .call(&mut self.store, id as i32)
            .map_err(runtime);
        if result.is_err() {
            self.fail();
        }
        result.map(|()| true)
    }
    /// Libera registros e executa ambos hooks, mesmo após falha no primeiro.
    pub fn shutdown(&mut self) -> Result<(), PluginError> {
        let disable = if self.enabled {
            self.hook("on_disable")
        } else {
            Ok(())
        };
        self.enabled = false;
        self.store.data_mut().commands.clear();
        self.store.data_mut().tick = false;
        let unload = self.hook("on_unload");
        disable.and(unload)
    }
    /// Drena mensagens para impedir retenção ilimitada.
    pub fn drain_output(&mut self) -> Vec<PluginOutput> {
        std::mem::take(&mut self.store.data_mut().messages)
            .into_iter()
            .map(|message| PluginOutput {
                plugin: self.manifest.name.clone(),
                message,
            })
            .collect()
    }
}

/// Supervisor com engine compartilhado e stores independentes.
pub struct PluginManager {
    engine: Engine,
    plugins: BTreeMap<String, Plugin>,
}
impl PluginManager {
    /// Compilação sem threads Wasm, sem WASI e com stack limitada.
    pub fn new() -> Result<Self, PluginError> {
        let mut config = Config::new();
        config.consume_fuel(true).max_wasm_stack(256 * 1024);
        Ok(Self {
            engine: Engine::new(&config).map_err(runtime)?,
            plugins: BTreeMap::new(),
        })
    }
    /// Lê módulo/manifesto e carrega; erros são propagados ao operador.
    pub fn load_files(&mut self, manifest: &Path, module: &Path) -> Result<(), PluginError> {
        fn bounded(path: &Path, maximum: usize) -> Result<Vec<u8>, PluginError> {
            let mut bytes = Vec::new();
            std::fs::File::open(path)?
                .take(maximum as u64 + 1)
                .read_to_end(&mut bytes)?;
            if bytes.len() > maximum {
                return Err(PluginError::Contract("arquivo excede cota".into()));
            }
            Ok(bytes)
        }
        let bytes = bounded(manifest, 16384)?;
        let text = std::str::from_utf8(&bytes)
            .map_err(|_| PluginError::Contract("manifesto não é UTF-8".into()))?;
        let manifest: Manifest = toml::from_str(text)?;
        self.install(manifest, &bounded(module, 2 * 1024 * 1024)?)
    }
    /// Recarrega transacionalmente: candidato deve inicializar antes da troca.
    /// Não preserva estado arbitrário; falha do candidato mantém instância anterior.
    pub fn install(&mut self, manifest: Manifest, bytes: &[u8]) -> Result<(), PluginError> {
        if !self.plugins.contains_key(&manifest.name) && self.plugins.len() >= 16 {
            return Err(PluginError::Contract("máximo 16 plugins".into()));
        }
        let mut candidate = Plugin::load(&self.engine, manifest, bytes)?;
        let conflict = self
            .plugins
            .iter()
            .filter(|(name, _)| *name != &candidate.manifest.name)
            .any(|(_, p)| {
                p.store
                    .data()
                    .commands
                    .iter()
                    .any(|c| candidate.store.data().commands.contains(c))
            });
        if conflict {
            let _ = candidate.shutdown();
            return Err(PluginError::Contract(
                "comando já registrado por outro plugin".into(),
            ));
        }
        let cleanup_error = self
            .plugins
            .remove(&candidate.manifest.name)
            .and_then(|mut old| old.shutdown().err());
        self.plugins
            .insert(candidate.manifest.name.clone(), candidate);
        if let Some(error) = cleanup_error {
            Err(PluginError::Contract(format!(
                "nova instância instalada; falha no shutdown anterior: {error}"
            )))
        } else {
            Ok(())
        }
    }
    /// Executa ticks em ordem lexical de nome e informa falhas contidas.
    pub fn tick(&mut self, tick: u64) -> Vec<(String, PluginError)> {
        self.plugins
            .iter_mut()
            .filter_map(|(name, p)| p.tick(tick).err().map(|e| (name.clone(), e)))
            .collect()
    }
    /// Roteia comando globalmente único.
    pub fn command(&mut self, name: &str) -> Result<bool, PluginError> {
        for p in self.plugins.values_mut() {
            if p.command(name)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// Quantidade de plugins habilitados.
    pub fn active_count(&self) -> usize {
        self.plugins.values().filter(|p| p.enabled()).count()
    }
    /// Drena saída de todos os módulos.
    pub fn drain_output(&mut self) -> Vec<PluginOutput> {
        self.plugins
            .values_mut()
            .flat_map(Plugin::drain_output)
            .collect()
    }
    /// Desliga todos os plugins; stores são destruídos mesmo com traps.
    pub fn shutdown(&mut self) -> Vec<PluginError> {
        let errors = self
            .plugins
            .values_mut()
            .filter_map(|p| p.shutdown().err())
            .collect();
        self.plugins.clear();
        errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> Manifest {
        toml::from_str(include_str!("../../../plugins/hello-world/plugin.toml")).unwrap()
    }
    const HELLO: &[u8] = include_bytes!("../../../plugins/hello-world/plugin.wat");
    #[test]
    fn start_function_is_metered_and_traps_are_contained() {
        let mut manager = PluginManager::new().unwrap();
        let wasm = "(module (func $run (loop br 0)) (start $run))";
        assert!(manager.install(manifest(), wasm.as_bytes()).is_err());
        assert_eq!(manager.active_count(), 0);
    }
    #[test]
    fn runtime_registration_is_closed_and_output_is_bounded() {
        let mut manager = PluginManager::new().unwrap();
        let wasm=String::from_utf8(HELLO.to_vec()).unwrap().replace("(export \"on_tick\") (param i64)","(export \"on_tick\") (param i64) i32.const 128 i32.const 3 call $command i32.const -1 i32.ne if unreachable end");
        manager.install(manifest(), wasm.as_bytes()).unwrap();
        assert!(manager.tick(1).is_empty());
        for _ in 0..100 {
            assert!(manager.command("ola").unwrap());
        }
        assert_eq!(manager.drain_output().len(), 64);
    }
    #[test]
    fn cleanup_trap_is_reported_without_losing_healthy_replacement() {
        let mut manager = PluginManager::new().unwrap();
        let wasm = String::from_utf8(HELLO.to_vec()).unwrap().replace(
            "(export \"on_disable\")",
            "(export \"on_disable\") unreachable",
        );
        manager.install(manifest(), wasm.as_bytes()).unwrap();
        assert!(manager.install(manifest(), HELLO).is_err());
        assert_eq!(manager.active_count(), 1);
        assert!(manager.command("ola").unwrap());
    }
    #[test]
    fn real_plugin_registers_event_command_and_lifecycle() {
        let mut m = PluginManager::new().unwrap();
        m.install(manifest(), HELLO).unwrap();
        assert_eq!(m.active_count(), 1);
        assert!(m.command("ola").unwrap());
        m.tick(1);
        assert!(m.drain_output().iter().any(|o| o.message.contains("Olá")));
        assert!(m.shutdown().is_empty());
        assert_eq!(m.active_count(), 0);
    }
    #[test]
    fn fuel_trap_disables_plugin_without_killing_host() {
        let mut m = PluginManager::new().unwrap();
        let wasm = String::from_utf8(HELLO.to_vec()).unwrap().replace(
            "(export \"on_tick\") (param i64)",
            "(export \"on_tick\") (param i64) (loop br 0)",
        );
        m.install(manifest(), wasm.as_bytes()).unwrap();
        assert_eq!(m.tick(1).len(), 1);
        assert_eq!(m.active_count(), 0);
        m.install(manifest(), HELLO).unwrap();
        assert!(m.command("ola").unwrap());
    }
    #[test]
    fn capability_and_memory_limits_fail_closed() {
        let mut m = PluginManager::new().unwrap();
        let mut meta = manifest();
        meta.permissions.commands = false;
        assert!(m.install(meta, HELLO).is_err());
        let large = String::from_utf8(HELLO.to_vec()).unwrap().replace(
            "(memory (export \"memory\") 1)",
            "(memory (export \"memory\") 1025)",
        );
        assert!(m.install(manifest(), large.as_bytes()).is_err());
        assert_eq!(m.active_count(), 0);
    }
    #[test]
    fn failed_reload_retains_old_instance() {
        let mut m = PluginManager::new().unwrap();
        m.install(manifest(), HELLO).unwrap();
        assert!(m.install(manifest(), b"invalid wasm").is_err());
        assert!(m.command("ola").unwrap());
    }
    #[test]
    fn growth_and_invalid_host_pointer_are_contained() {
        let mut m = PluginManager::new().unwrap();
        let wasm = String::from_utf8(HELLO.to_vec()).unwrap().replace(
            "(export \"on_tick\") (param i64)",
            "(export \"on_tick\") (param i64) i32.const 1025 memory.grow drop",
        );
        m.install(manifest(), wasm.as_bytes()).unwrap();
        assert_eq!(m.tick(1).len(), 1);
        let ptr = String::from_utf8(HELLO.to_vec()).unwrap().replace(
            "i32.const 0 i32.const 37 call $log drop",
            "i32.const -1 i32.const 37 call $log i32.const -1 i32.ne if unreachable end",
        );
        m.install(manifest(), ptr.as_bytes()).unwrap();
    }
}
