//! Sandbox sem WASI: combustível, memória, chamadas host limitadas e ciclo supervisionado.
mod extensions;
use aetheris_plugin_api::{
    Capabilities, EngineSnapshot, GameplayEvent, GameplayEventKind, Manifest, PlayerHandle,
};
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
    /// Orçamento agregado esgotado; a instância saudável permanece habilitada.
    #[error("cota de execução: {0}")]
    Quota(String),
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
/// Resultado síncrono; cancelamento é monotônico mesmo se um callback falhar.
#[derive(Debug, Default)]
pub struct EventDispatch {
    /// Impede a decisão de gameplay após o retorno ao proprietário de simulação.
    pub cancelled: bool,
    /// Quantidade de callbacks efetivamente invocados.
    pub executed: usize,
    /// Erros limitados ao número de módulos ou a uma violação de cota global.
    pub errors: Vec<(String, PluginError)>,
}
/// Teto global de callbacks de gameplay em um tick de simulação.
pub const MAX_EVENT_CALLBACKS_PER_TICK: usize = 128;
struct EventContext {
    world: Option<aetheris_plugin_api::access::WorldSnapshot>,
    snapshot: Option<EngineSnapshot>,
    payload: Vec<u8>,
    cancelled: bool,
}
/// Immutable active-world data shared without filesystem access during callbacks.
pub type LegacyData = std::sync::Arc<BTreeMap<String, std::sync::Arc<[u8]>>>;
/// Successful guest writes; the simulation owner commits these in its ordinary journal.
#[derive(Clone, Debug)]
pub struct LegacyDataWrite {
    /// Full namespace/path, already checked against the manifest identity.
    pub path: String,
    /// Exact replacement bytes; an empty file is retained as an empty file.
    pub bytes: Vec<u8>,
}
struct HostState {
    mutations: Vec<aetheris_plugin_api::mutations::Mutation>,
    staged_mutations: Vec<aetheris_plugin_api::mutations::Mutation>,
    historical_nbt: LegacyData,
    io_calls: usize,
    io_read_bytes: usize,
    io_write_calls: usize,
    io_write_bytes: usize,
    legacy_data: LegacyData,
    namespace: String,
    staged_data: Vec<LegacyDataWrite>,
    committed_data: Vec<LegacyDataWrite>,
    limits: StoreLimits,
    permissions: Capabilities,
    messages: Vec<String>,
    commands: Vec<String>,
    tick: bool,
    subscriptions: BTreeMap<GameplayEventKind, i16>,
    event: Option<EventContext>,
    tasks: aetheris_plugin_api::guest_tasks::GuestTasks,
    world_context: Option<aetheris_plugin_api::access::WorldSnapshot>,
    command_snapshot: Option<EngineSnapshot>,
    command_context: Option<(Option<PlayerHandle>, Vec<String>)>,
    server_commands: Vec<(PlayerHandle, aetheris_plugin_api::commands::Invocation)>,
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

fn charge_data_io(c: &mut Caller<'_, HostState>, read: usize, write: Option<usize>) -> bool {
    let state = c.data_mut();
    if state.io_calls >= 1024 {
        return false;
    }
    state.io_calls += 1;
    if state.io_read_bytes + read > 4 * 1024 * 1024 {
        return false;
    }
    state.io_read_bytes += read;
    if let Some(bytes) = write {
        if state.io_write_calls >= 16 || state.io_write_bytes + bytes > 1024 * 1024 {
            return false;
        }
        state.io_write_calls += 1;
        state.io_write_bytes += bytes;
    }
    true
}
fn reset_data_io(state: &mut HostState) {
    state.staged_mutations.clear();
    state.io_calls = 0;
    state.io_read_bytes = 0;
    state.io_write_calls = 0;
    state.io_write_bytes = 0;
}
fn data_path(c: &mut Caller<'_, HostState>, ptr: i32, len: i32) -> Option<String> {
    let path = text(c, ptr, len)?;
    if path.len() > 255
        || path
            .bytes()
            .any(|b| b.is_ascii_control() || b == b'\\' || b == b':')
        || path
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return None;
    }
    let full = format!("{}/{}", c.data().namespace, path);
    (full.len() <= 256).then_some(full)
}
fn data_bytes<'a>(state: &'a HostState, path: &str) -> Option<&'a [u8]> {
    state
        .staged_data
        .iter()
        .rev()
        .chain(state.committed_data.iter().rev())
        .find(|f| f.path == path)
        .map(|f| f.bytes.as_slice())
        .or_else(|| state.legacy_data.get(path).map(|b| b.as_ref()))
}
fn write_snapshot(c: &mut Caller<'_, HostState>, ptr: i32, capacity: i32, bytes: &[u8]) -> i32 {
    if ptr < 0 || !(0..=4096).contains(&capacity) || bytes.len() > capacity as usize {
        return -1;
    }
    let Some(memory) = c.get_export("memory").and_then(|e| e.into_memory()) else {
        return -1;
    };
    let Some(end) = (ptr as usize).checked_add(bytes.len()) else {
        return -1;
    };
    let Some(destination) = memory.data_mut(&mut *c).get_mut(ptr as usize..end) else {
        return -1;
    };
    destination.copy_from_slice(bytes);
    bytes.len() as i32
}

/// Instância isolada. Uma falha de callback desativa a instância inteira.
pub struct Plugin {
    /// Manifesto validado.
    pub manifest: Manifest,
    store: Store<HostState>,
    instance: Instance,
    enabled: bool,
    callback_fuel_remaining: u64,
    current_tick: Option<u64>,
}
impl Plugin {
    /// Compila módulo limitado e executa load/enable. Não aceita artefatos serializados externos.
    pub fn load(engine: &Engine, manifest: Manifest, bytes: &[u8]) -> Result<Self, PluginError> {
        Self::load_with_legacy_data(
            engine,
            manifest,
            bytes,
            LegacyData::default(),
            LegacyData::default(),
        )
    }
    fn load_with_legacy_data(
        engine: &Engine,
        manifest: Manifest,
        bytes: &[u8],
        legacy_data: LegacyData,
        historical_nbt: LegacyData,
    ) -> Result<Self, PluginError> {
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
        if manifest.permissions.server_commands {
            linker
                .func_wrap(
                    "aetheris",
                    "dispatch_command",
                    |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                        if c.data().registration_open || c.data().server_commands.len() >= 4 {
                            return -1;
                        }
                        let Some((Some(sender), _)) = c.data().command_context.as_ref() else {
                            return -1;
                        };
                        let sender = *sender;
                        let Some(text) = text(&mut c, ptr, len) else {
                            return -1;
                        };
                        let Ok(inv) = aetheris_plugin_api::commands::Invocation::parse(&text)
                        else {
                            return -1;
                        };
                        c.data_mut().server_commands.push((sender, inv));
                        0
                    },
                )
                .map_err(runtime)?;
        }
        if manifest.permissions.commands {
            linker
                .func_wrap(
                    "aetheris",
                    "command_arg_count",
                    |c: Caller<'_, HostState>| -> i32 {
                        c.data()
                            .command_context
                            .as_ref()
                            .map_or(0, |(_, a)| a.len() as i32)
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "command_arg_read",
                    |mut c: Caller<'_, HostState>, index: i32, ptr: i32, len: i32| -> i32 {
                        let Some(value) = c
                            .data()
                            .command_context
                            .as_ref()
                            .and_then(|(_, a)| a.get(index as usize))
                            .cloned()
                        else {
                            return -1;
                        };
                        write_snapshot(&mut c, ptr, len, value.as_bytes())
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
            linker
                .func_wrap(
                    "aetheris",
                    "subscribe_event",
                    |mut c: Caller<'_, HostState>, id: i32, priority: i32| -> i32 {
                        let Some(kind) = GameplayEventKind::from_id(id) else {
                            return -1;
                        };
                        if !c.data().registration_open
                            || !(-1000..=1000).contains(&priority)
                            || c.data().subscriptions.contains_key(&kind)
                        {
                            return -1;
                        }
                        c.data_mut().subscriptions.insert(kind, priority as i16);
                        0
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap("aetheris", "event_len", |c: Caller<'_, HostState>| -> i32 {
                    c.data()
                        .event
                        .as_ref()
                        .map_or(-1, |e| e.payload.len() as i32)
                })
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "event_cancelled",
                    |c: Caller<'_, HostState>| -> i32 {
                        c.data()
                            .event
                            .as_ref()
                            .map_or(-1, |e| i32::from(e.cancelled))
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "event_read",
                    |mut c: Caller<'_, HostState>, ptr: i32, capacity: i32| -> i32 {
                        if ptr < 0 || !(0..=32768).contains(&capacity) {
                            return -1;
                        }
                        let Some(memory) = c.get_export("memory").and_then(|e| e.into_memory())
                        else {
                            return -1;
                        };
                        let (data, host) = memory.data_and_store_mut(&mut c);
                        let Some(event) = &host.event else {
                            return -1;
                        };
                        if (capacity as usize) < event.payload.len() {
                            return -1;
                        }
                        let Some(end) = (ptr as usize).checked_add(event.payload.len()) else {
                            return -1;
                        };
                        let Some(destination) = data.get_mut(ptr as usize..end) else {
                            return -1;
                        };
                        destination.copy_from_slice(&event.payload);
                        event.payload.len() as i32
                    },
                )
                .map_err(runtime)?;
        }
        if manifest.permissions.players_read {
            linker
                .func_wrap(
                    "aetheris",
                    "player_name",
                    |mut c: Caller<'_, HostState>, handle: i64, ptr: i32, capacity: i32| -> i32 {
                        let Some(snapshot) = extensions::snapshot(c.data()) else {
                            return -1;
                        };
                        if snapshot.player.handle.get() != handle as u64 {
                            return -1;
                        }
                        let name = snapshot.player.name.as_bytes().to_vec();
                        write_snapshot(&mut c, ptr, capacity, &name)
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "player_position",
                    |mut c: Caller<'_, HostState>, handle: i64, ptr: i32, capacity: i32| -> i32 {
                        let Some(snapshot) = extensions::snapshot(c.data()) else {
                            return -1;
                        };
                        if snapshot.player.handle.get() != handle as u64 {
                            return -1;
                        }
                        let bytes: Vec<_> = snapshot
                            .player
                            .position
                            .iter()
                            .flat_map(|v| v.to_le_bytes())
                            .collect();
                        write_snapshot(&mut c, ptr, capacity, &bytes)
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "player_world",
                    |c: Caller<'_, HostState>, handle: i64| -> i64 {
                        extensions::snapshot(c.data())
                            .filter(|s| s.player.handle.get() == handle as u64)
                            .map_or(0, |s| s.player.world.0.get() as i64)
                    },
                )
                .map_err(runtime)?;
        }
        if manifest.permissions.world_read {
            linker
                .func_wrap(
                    "aetheris",
                    "world_block",
                    |c: Caller<'_, HostState>, world: i64, x: i32, y: i32, z: i32| -> i32 {
                        let blocks = if let Some(s) = extensions::snapshot(c.data())
                            .filter(|s| s.player.world.0.get() == world as u64)
                        {
                            &s.blocks
                        } else if let Some(w) = c
                            .data()
                            .event
                            .as_ref()
                            .and_then(|e| e.world.as_ref())
                            .filter(|w| w.world == world as u64)
                        {
                            &w.blocks
                        } else {
                            return -1;
                        };
                        blocks
                            .iter()
                            .find(|b| b.position == [x, y, z])
                            .map_or(-1, |b| i32::from(b.id) | (i32::from(b.data) << 8))
                    },
                )
                .map_err(runtime)?;
        }
        if manifest.permissions.historical_nbt {
            linker
                .func_wrap(
                    "aetheris",
                    "historical_nbt_size",
                    |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                        if !charge_data_io(&mut c, 0, None) {
                            return -1;
                        }
                        let Some(key) = text(&mut c, ptr, len) else {
                            return -1;
                        };
                        c.data()
                            .historical_nbt
                            .get(&key)
                            .map_or(-1, |b| b.len() as i32)
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "historical_nbt_read",
                    |mut c: Caller<'_, HostState>,
                     ptr: i32,
                     len: i32,
                     offset: i32,
                     destination: i32,
                     capacity: i32|
                     -> i32 {
                        if offset < 0
                            || !(0..=4096).contains(&capacity)
                            || !charge_data_io(&mut c, capacity as usize, None)
                        {
                            return -1;
                        }
                        let Some(key) = text(&mut c, ptr, len) else {
                            return -1;
                        };
                        let Some(data) = c.data().historical_nbt.get(&key) else {
                            return -1;
                        };
                        let Some(bytes) = data.get(offset as usize..) else {
                            return -1;
                        };
                        let bytes = bytes[..bytes.len().min(capacity as usize)].to_vec();
                        write_snapshot(&mut c, destination, capacity, &bytes)
                    },
                )
                .map_err(runtime)?;
        }
        if manifest.permissions.legacy_data {
            linker
                .func_wrap(
                    "aetheris",
                    "legacy_data_size",
                    |mut c: Caller<'_, HostState>, ptr: i32, len: i32| -> i32 {
                        if !charge_data_io(&mut c, 0, None) {
                            return -1;
                        }
                        let Some(path) = data_path(&mut c, ptr, len) else {
                            return -1;
                        };
                        data_bytes(c.data(), &path).map_or(-1, |b| b.len() as i32)
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "legacy_data_read",
                    |mut c: Caller<'_, HostState>,
                     ptr: i32,
                     len: i32,
                     offset: i32,
                     destination: i32,
                     capacity: i32|
                     -> i32 {
                        if offset < 0
                            || !(0..=4096).contains(&capacity)
                            || !charge_data_io(&mut c, capacity as usize, None)
                        {
                            return -1;
                        }
                        let Some(path) = data_path(&mut c, ptr, len) else {
                            return -1;
                        };
                        let Some(bytes) = data_bytes(c.data(), &path) else {
                            return -1;
                        };
                        let Some(bytes) = bytes.get(offset as usize..) else {
                            return -1;
                        };
                        let bytes = bytes[..bytes.len().min(capacity as usize)].to_vec();
                        write_snapshot(&mut c, destination, capacity, &bytes)
                    },
                )
                .map_err(runtime)?;
            linker
                .func_wrap(
                    "aetheris",
                    "legacy_data_write",
                    |mut c: Caller<'_, HostState>,
                     ptr: i32,
                     len: i32,
                     data: i32,
                     size: i32|
                     -> i32 {
                        if data < 0
                            || !(0..=1024 * 1024).contains(&size)
                            || c.data().staged_data.len() >= 16
                            || !charge_data_io(&mut c, 0, Some(size as usize))
                        {
                            return -1;
                        }
                        let Some(path) = data_path(&mut c, ptr, len) else {
                            return -1;
                        };
                        let Some(memory) = c.get_export("memory").and_then(|e| e.into_memory())
                        else {
                            return -1;
                        };
                        let Some(end) = (data as usize).checked_add(size as usize) else {
                            return -1;
                        };
                        let Some(bytes) = memory.data(&c).get(data as usize..end) else {
                            return -1;
                        };
                        let bytes = bytes.to_vec();
                        let mut proposal = c.data().legacy_data.as_ref().clone();
                        for change in c.data().committed_data.iter().chain(&c.data().staged_data) {
                            proposal.insert(
                                change.path.clone(),
                                std::sync::Arc::from(change.bytes.as_slice()),
                            );
                        }
                        proposal.insert(path.clone(), std::sync::Arc::from(bytes.as_slice()));
                        if proposal.len() > 1024
                            || proposal.values().map(|b| b.len()).sum::<usize>() > 4 * 1024 * 1024
                            || c.data()
                                .staged_data
                                .iter()
                                .map(|f| f.bytes.len())
                                .sum::<usize>()
                                + bytes.len()
                                > 1024 * 1024
                        {
                            return -1;
                        }
                        c.data_mut()
                            .staged_data
                            .push(LegacyDataWrite { path, bytes });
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
        extensions::link(&mut linker, &manifest.permissions)?;
        let mut store = Store::new(
            engine,
            HostState {
                mutations: Vec::new(),
                staged_mutations: Vec::new(),
                historical_nbt,
                io_calls: 0,
                io_read_bytes: 0,
                io_write_calls: 0,
                io_write_bytes: 0,
                legacy_data,
                namespace: manifest.name.clone(),
                staged_data: Vec::new(),
                committed_data: Vec::new(),
                limits,
                permissions: manifest.permissions.clone(),
                messages: Vec::new(),
                commands: Vec::new(),
                tick: false,
                subscriptions: BTreeMap::new(),
                event: None,
                tasks: Default::default(),
                world_context: None,
                command_snapshot: None,
                command_context: None,
                server_commands: Vec::new(),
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
        let callback_fuel_remaining = manifest.limits.execution_fuel.saturating_mul(4);
        let mut plugin = Self {
            manifest,
            store,
            instance,
            enabled: false,
            callback_fuel_remaining,
            current_tick: None,
        };
        plugin.hook("on_load")?;
        plugin.hook("on_enable")?;
        if plugin.manifest.permissions.tasks {
            plugin
                .instance
                .get_typed_func::<i32, ()>(&mut plugin.store, "on_task")
                .map_err(runtime)?;
        }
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
        if !plugin.store.data().subscriptions.is_empty() {
            plugin
                .instance
                .get_typed_func::<(i32, i64), i32>(&mut plugin.store, "on_event")
                .map_err(runtime)?;
        }
        plugin
            .manifest
            .command_specs(
                aetheris_plugin_api::commands::Origin::Wasm,
                &plugin.store.data().commands,
            )
            .map_err(|e| PluginError::Contract(e.to_string()))?;
        plugin.enabled = true;
        plugin.store.data_mut().registration_open = false;
        Ok(plugin)
    }
    fn hook(&mut self, name: &str) -> Result<(), PluginError> {
        reset_data_io(self.store.data_mut());
        self.store
            .set_fuel(self.manifest.limits.execution_fuel)
            .map_err(runtime)?;
        let result = self
            .instance
            .get_typed_func::<(), ()>(&mut self.store, name)
            .map_err(runtime)
            .and_then(|hook| hook.call(&mut self.store, ()).map_err(runtime));
        if result.is_ok() {
            self.commit_data();
        } else {
            self.store.data_mut().staged_data.clear();
        }
        result
    }
    fn commit_data(&mut self) {
        let mutations = std::mem::take(&mut self.store.data_mut().staged_mutations);
        self.store.data_mut().mutations.extend(mutations);
        let writes = std::mem::take(&mut self.store.data_mut().staged_data);
        self.store.data_mut().committed_data.extend(writes);
    }
    fn fail(&mut self) {
        self.enabled = false;
        self.store.data_mut().staged_mutations.clear();
        self.store.data_mut().staged_data.clear();
        let prior = std::mem::take(&mut self.store.data_mut().committed_data);
        let prior_mutations = std::mem::take(&mut self.store.data_mut().mutations);
        self.store.data_mut().event = None;
        self.store.data_mut().world_context = None;
        self.store.data_mut().command_snapshot = None;
        self.store.data_mut().command_context = None;
        let _ = self.hook("on_error");
        self.store.data_mut().staged_mutations.clear();
        self.store.data_mut().mutations = prior_mutations;
        self.store.data_mut().staged_data.clear();
        self.store.data_mut().committed_data = prior;
        // Destruction of the store releases all memory even if cleanup itself traps.
        self.store.data_mut().commands.clear();
        self.store.data_mut().tick = false;
        self.store.data_mut().subscriptions.clear();
        self.store.data_mut().tasks = Default::default();
        self.store.data_mut().event = None;
    }
    /// Snapshot somente de estado operacional, sem ponteiros para memória do host.
    pub fn enabled(&self) -> bool {
        self.enabled
    }
    /// Renova cota agregada uma vez por tick; índice antigo nunca renova combustível.
    pub fn begin_tick(&mut self, tick: u64) {
        if self.current_tick.is_none_or(|current| tick > current) {
            self.current_tick = Some(tick);
            self.store.data_mut().tasks.advance(tick);
            self.callback_fuel_remaining = self.manifest.limits.execution_fuel.saturating_mul(4);
        }
    }
    fn prepare_callback(&mut self) -> Result<u64, PluginError> {
        let allowance = self.manifest.limits.execution_fuel;
        // Admission reserves a full call, so aggregate exhaustion never masquerades as a trap.
        if self.callback_fuel_remaining < allowance {
            return Err(PluginError::Quota(
                "orçamento agregado por tick não cobre outra chamada".into(),
            ));
        }
        reset_data_io(self.store.data_mut());
        self.store.set_fuel(allowance).map_err(runtime)?;
        Ok(allowance)
    }
    fn finish_callback<T>(
        &mut self,
        allowance: u64,
        result: Result<T, PluginError>,
    ) -> Result<T, PluginError> {
        let remaining = self.store.get_fuel().map_err(runtime)?;
        self.callback_fuel_remaining = self
            .callback_fuel_remaining
            .saturating_sub(allowance.saturating_sub(remaining));
        if result.is_err() {
            self.fail();
        } else {
            self.commit_data();
        }
        result
    }
    /// Executa callback de tick com teto por chamada e orçamento agregado compartilhado.
    pub fn tick(&mut self, tick: u64) -> Result<(), PluginError> {
        if !self.enabled {
            return Ok(());
        }
        self.begin_tick(tick);
        while self.store.data().tasks.has_due() {
            let allowance = self.prepare_callback()?;
            let id = self
                .store
                .data_mut()
                .tasks
                .pop_due()
                .expect("tarefa devida");
            let result = self
                .instance
                .get_typed_func::<i32, ()>(&mut self.store, "on_task")
                .map_err(runtime)
                .and_then(|f| f.call(&mut self.store, id as i32).map_err(runtime));
            self.finish_callback(allowance, result)?;
        }
        if !self.store.data().tick {
            return Ok(());
        }
        let allowance = self.prepare_callback()?;
        let result = self
            .instance
            .get_typed_func::<i64, ()>(&mut self.store, "on_tick")
            .map_err(runtime)?
            .call(&mut self.store, tick as i64)
            .map_err(runtime);
        self.finish_callback(allowance, result)
    }
    /// Executa callback compatível com ABI v1; contexto opcional é definido pelo host.
    pub fn command(&mut self, name: &str) -> Result<bool, PluginError> {
        if !self.enabled {
            return Ok(false);
        }
        let Some(id) = self.store.data().commands.iter().position(|s| s == name) else {
            return Ok(false);
        };
        let allowance = self.prepare_callback()?;
        let result = self
            .instance
            .get_typed_func::<i32, ()>(&mut self.store, "on_command")
            .map_err(runtime)?
            .call(&mut self.store, id as i32)
            .map_err(runtime);
        self.finish_callback(allowance, result).map(|()| true)
    }
    fn gameplay(
        &mut self,
        kind: GameplayEventKind,
        player: Option<PlayerHandle>,
        payload: &[u8],
        snapshot: Option<&EngineSnapshot>,
        cancelled: bool,
    ) -> Result<bool, PluginError> {
        let allowance = self.prepare_callback()?;
        self.store.data_mut().event = Some(EventContext {
            world: self.store.data().world_context.clone(),
            snapshot: snapshot.cloned(),
            payload: payload.to_vec(),
            cancelled,
        });
        let result = self
            .instance
            .get_typed_func::<(i32, i64), i32>(&mut self.store, "on_event")
            .map_err(runtime)
            .and_then(|callback| {
                callback
                    .call(
                        &mut self.store,
                        (kind as i32, player.map_or(0, |p| p.get()) as i64),
                    )
                    .map_err(runtime)
            })
            .and_then(|decision| match decision {
                0 => Ok(false),
                1 => Ok(true),
                _ => Err(PluginError::Contract(
                    "on_event retornou decisão diferente de 0 ou 1".into(),
                )),
            });
        self.store.data_mut().event = None;
        self.finish_callback(allowance, result)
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
        self.store.data_mut().subscriptions.clear();
        self.store.data_mut().tasks = Default::default();
        self.store.data_mut().event = None;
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

fn publish_data(data: &mut LegacyData, pending: &mut Vec<LegacyDataWrite>, plugin: &mut Plugin) {
    for write in std::mem::take(&mut plugin.store.data_mut().committed_data) {
        std::sync::Arc::make_mut(data).insert(
            write.path.clone(),
            std::sync::Arc::from(write.bytes.as_slice()),
        );
        if let Some(prior) = pending.iter_mut().find(|p| p.path == write.path) {
            *prior = write;
        } else {
            pending.push(write);
        }
    }
    plugin.store.data_mut().legacy_data = data.clone();
}

/// Supervisor com engine compartilhado e stores independentes.
pub struct PluginManager {
    engine: Engine,
    legacy_data: LegacyData,
    pending_data: Vec<LegacyDataWrite>,
    historical_nbt: LegacyData,
    profile: BTreeMap<String, (u64, u64)>,
    plugins: BTreeMap<String, Plugin>,
    current_tick: Option<u64>,
    event_callbacks_remaining: usize,
}
impl PluginManager {
    /// Compilação sem threads Wasm, sem WASI e com stack limitada.
    pub fn new() -> Result<Self, PluginError> {
        let mut config = Config::new();
        config.consume_fuel(true).max_wasm_stack(256 * 1024);
        Ok(Self {
            engine: Engine::new(&config).map_err(runtime)?,
            legacy_data: LegacyData::default(),
            pending_data: Vec::new(),
            historical_nbt: LegacyData::default(),
            profile: BTreeMap::new(),
            plugins: BTreeMap::new(),
            current_tick: None,
            event_callbacks_remaining: MAX_EVENT_CALLBACKS_PER_TICK,
        })
    }
    /// Binds the active world's immutable data before load or callback; namespaces stay isolated.
    pub fn set_legacy_data(&mut self, data: LegacyData) {
        self.legacy_data = data.clone();
        for plugin in self.plugins.values_mut() {
            plugin.store.data_mut().legacy_data = data.clone();
        }
    }
    /// Selects the active world's indexed NBT; guests need the separate read capability.
    pub fn set_historical_nbt(&mut self, data: LegacyData) {
        self.historical_nbt = data.clone();
        for plugin in self.plugins.values_mut() {
            plugin.store.data_mut().historical_nbt = data.clone();
        }
    }
    /// Drains only successful writes. Callback failures discard their own changes.
    pub fn drain_legacy_data(&mut self) -> Vec<LegacyDataWrite> {
        let mut writes = std::mem::take(&mut self.pending_data);
        for p in self.plugins.values_mut() {
            writes.extend(std::mem::take(&mut p.store.data_mut().committed_data));
        }
        writes
    }
    /// Cópia limitada das gravações ainda não entregues, para validar candidatos.
    pub fn pending_legacy_data(&self) -> Vec<LegacyDataWrite> {
        self.pending_data
            .iter()
            .cloned()
            .chain(
                self.plugins
                    .values()
                    .flat_map(|p| p.store.data().committed_data.iter().cloned()),
            )
            .collect()
    }
    /// Cleanup de uma instância pelo proprietário, em ordem topológica inversa.
    pub fn shutdown_plugin(&mut self, name: &str) -> Result<(), PluginError> {
        let Some(mut p) = self.plugins.remove(name) else {
            return Ok(());
        };
        let result = p.shutdown();
        publish_data(&mut self.legacy_data, &mut self.pending_data, &mut p);
        result
    }
    /// Drena pedidos confirmados de callbacks, com backlog limitado por instância.
    pub fn drain_mutations(&mut self) -> Vec<aetheris_plugin_api::mutations::Mutation> {
        self.plugins
            .values_mut()
            .flat_map(|p| std::mem::take(&mut p.store.data_mut().mutations))
            .collect()
    }
    /// Rebaseia tarefas de candidatos sem executá-las durante a preparação.
    pub fn rebase_tasks(&mut self, tick: u64) {
        for p in self.plugins.values_mut() {
            p.store.data_mut().tasks.rebase(tick);
        }
        self.begin_tick(tick);
    }
    /// Leituras necessárias aos módulos habilitados; evita construir slots sem consumidor.
    pub fn snapshot_needs(&self) -> (bool, bool) {
        (
            self.plugins.values().any(|p| {
                p.enabled
                    && (p.manifest.permissions.entities_read
                        || p.manifest.permissions.entities_write)
            }),
            self.plugins.values().any(|p| {
                p.enabled
                    && (p.manifest.permissions.inventory_read
                        || p.manifest.permissions.inventory_write)
            }),
        )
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
        let mut candidate = Plugin::load_with_legacy_data(
            &self.engine,
            manifest,
            bytes,
            self.legacy_data.clone(),
            self.historical_nbt.clone(),
        )?;
        if let Some(tick) = self.current_tick {
            candidate.store.data_mut().tasks.rebase(tick);
        }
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
        publish_data(
            &mut self.legacy_data,
            &mut self.pending_data,
            &mut candidate,
        );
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
    /// Tick/tarefas com janela autoritativa global do mundo principal.
    pub fn tick_with_world(
        &mut self,
        tick: u64,
        world: &aetheris_plugin_api::access::WorldSnapshot,
    ) -> Vec<(String, PluginError)> {
        if !world.valid() {
            return vec![(
                "host".into(),
                PluginError::Contract("janela inválida".into()),
            )];
        }
        for p in self.plugins.values_mut() {
            p.store.data_mut().world_context = Some(world.clone());
        }
        let result = self.tick(tick);
        for p in self.plugins.values_mut() {
            p.store.data_mut().world_context = None;
        }
        result
    }
    /// Executa ticks em ordem lexical de nome e informa falhas contidas.
    pub fn tick(&mut self, tick: u64) -> Vec<(String, PluginError)> {
        self.begin_tick(tick);
        let mut errors = Vec::new();
        for (name, p) in &mut self.plugins {
            if !p.enabled() {
                continue;
            }
            let start = std::time::Instant::now();
            p.store.data_mut().legacy_data = self.legacy_data.clone();
            let result = p.tick(tick);
            publish_data(&mut self.legacy_data, &mut self.pending_data, p);
            let entry = self.profile.entry(name.clone()).or_default();
            entry.0 += 1;
            entry.1 = entry.1.saturating_add(start.elapsed().as_nanos() as u64);
            if let Err(e) = result {
                errors.push((name.clone(), e));
            }
        }
        errors
    }
    /// Renova cotas antes de drenar inputs, no mesmo proprietário de simulação do dispatch.
    pub fn begin_tick(&mut self, tick: u64) {
        if self.current_tick.is_none_or(|current| tick > current) {
            self.current_tick = Some(tick);
            self.event_callbacks_remaining = MAX_EVENT_CALLBACKS_PER_TICK;
            for plugin in self.plugins.values_mut() {
                plugin.begin_tick(tick);
            }
        }
    }
    /// Despacha por prioridade crescente/nome lexical, sem async ou ponteiros do motor.
    /// Trap, retorno inválido ou cota cancelam a ação; somente traps desativam o módulo.
    pub fn dispatch_gameplay(
        &mut self,
        event: &GameplayEvent<'_>,
        already_cancelled: bool,
    ) -> EventDispatch {
        self.dispatch_with_snapshot(event, None, already_cancelled)
    }
    /// Leitura de Player/World requer capacidades e snapshot limitado do proprietário.
    pub fn dispatch_with_snapshot(
        &mut self,
        event: &GameplayEvent<'_>,
        snapshot: Option<&EngineSnapshot>,
        already_cancelled: bool,
    ) -> EventDispatch {
        self.dispatch_with_world(event, snapshot, None, already_cancelled)
    }
    /// Janela independente do jogador para decisões de mundo/entidade.
    pub fn dispatch_with_world(
        &mut self,
        event: &GameplayEvent<'_>,
        snapshot: Option<&EngineSnapshot>,
        world: Option<&aetheris_plugin_api::access::WorldSnapshot>,
        already_cancelled: bool,
    ) -> EventDispatch {
        if world.is_some_and(|w| {
            !w.valid()
                || event.world().is_some_and(|id| id.0.get() != w.world)
                || snapshot.is_some_and(|s| s.player.world.0.get() != w.world)
        }) {
            return EventDispatch {
                cancelled: true,
                errors: vec![(
                    "host".into(),
                    PluginError::Contract("mundo do snapshot inválido".into()),
                )],
                ..Default::default()
            };
        }
        for p in self.plugins.values_mut() {
            p.store.data_mut().world_context = world.cloned();
        }
        let result = self.dispatch_inner(event, snapshot, already_cancelled);
        for p in self.plugins.values_mut() {
            p.store.data_mut().world_context = None;
        }
        result
    }
    fn dispatch_inner(
        &mut self,
        event: &GameplayEvent<'_>,
        snapshot: Option<&EngineSnapshot>,
        already_cancelled: bool,
    ) -> EventDispatch {
        if snapshot.is_some_and(|s| {
            Some(s.player.handle) != event.player()
                || s.blocks.len() > 32
                || s.player.name.len() > 64
                || s.player.name.chars().any(char::is_control)
                || !s.player.position.iter().all(|v| v.is_finite())
        }) {
            return EventDispatch {
                cancelled: true,
                errors: vec![(
                    "host".into(),
                    PluginError::Contract("snapshot Player/World inválido".into()),
                )],
                ..EventDispatch::default()
            };
        }
        let mut report = EventDispatch {
            cancelled: already_cancelled,
            ..EventDispatch::default()
        };
        let payload = match event.payload() {
            Ok(payload) => payload,
            Err(error) => {
                report.cancelled = true;
                report
                    .errors
                    .push(("host".into(), PluginError::Contract(error.to_string())));
                return report;
            }
        };
        if snapshot.is_some_and(|s| !s.valid_for(event.player())) {
            report.cancelled = true;
            report.errors.push((
                "host".into(),
                PluginError::Contract("snapshot inválido".into()),
            ));
            return report;
        }
        let kind = event.kind();
        let mut listeners: Vec<_> = self
            .plugins
            .iter()
            .filter_map(|(name, plugin)| {
                if !plugin.enabled {
                    return None;
                }
                plugin
                    .store
                    .data()
                    .subscriptions
                    .get(&kind)
                    .map(|priority| (*priority, name.clone()))
            })
            .collect();
        listeners.sort();
        for (_, name) in listeners {
            if self.event_callbacks_remaining == 0 {
                report.cancelled = true;
                report.errors.push((
                    name,
                    PluginError::Quota("máximo 128 callbacks de gameplay por tick".into()),
                ));
                break;
            }
            self.event_callbacks_remaining -= 1;
            let start = std::time::Instant::now();
            let plugin = self
                .plugins
                .get_mut(&name)
                .expect("assinatura pertence a módulo presente");
            plugin.store.data_mut().legacy_data = self.legacy_data.clone();
            let result =
                plugin.gameplay(kind, event.player(), &payload, snapshot, report.cancelled);
            publish_data(&mut self.legacy_data, &mut self.pending_data, plugin);
            let entry = self.profile.entry(name.clone()).or_default();
            entry.0 += 1;
            entry.1 = entry.1.saturating_add(start.elapsed().as_nanos() as u64);
            if !matches!(&result, Err(PluginError::Quota(_))) {
                report.executed += 1;
            }
            match result {
                Ok(cancelled) => report.cancelled |= cancelled,
                Err(error) => {
                    report.cancelled = true;
                    report.errors.push((name, error));
                }
            }
        }
        report
    }
    /// Consulta o namespace ativo sem executar código de plugin.
    pub fn owns_command(&self, name: &str) -> bool {
        self.plugins.values().any(|p| {
            p.enabled
                && p.store
                    .data()
                    .commands
                    .iter()
                    .any(|command| command == name)
        })
    }
    /// Roteia comando globalmente único dentro do runtime.
    pub fn command(&mut self, name: &str) -> Result<bool, PluginError> {
        for (owner, p) in &mut self.plugins {
            if !p.store.data().commands.iter().any(|n| n == name) {
                continue;
            }
            let start = std::time::Instant::now();
            p.store.data_mut().legacy_data = self.legacy_data.clone();
            let result = p.command(name);
            publish_data(&mut self.legacy_data, &mut self.pending_data, p);
            let entry = self.profile.entry(owner.clone()).or_default();
            entry.0 += 1;
            entry.1 = entry.1.saturating_add(start.elapsed().as_nanos() as u64);
            if result? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// Comando com janela de leitura fornecida pelo executor autoritativo.
    pub fn command_with_snapshot(
        &mut self,
        name: &str,
        sender: Option<PlayerHandle>,
        args: &[String],
        snapshot: Option<&EngineSnapshot>,
    ) -> Result<bool, PluginError> {
        if snapshot.is_some_and(|s| !s.valid_for(sender)) {
            return Err(PluginError::Contract("snapshot de comando inválido".into()));
        }
        for p in self.plugins.values_mut() {
            p.store.data_mut().command_snapshot = snapshot.cloned();
        }
        let result = self.command_with_context(name, sender, args);
        for p in self.plugins.values_mut() {
            p.store.data_mut().command_snapshot = None;
        }
        result
    }
    /// Define argumentos e sender somente durante o callback; solicitações são drenadas depois.
    pub fn command_with_context(
        &mut self,
        name: &str,
        sender: Option<PlayerHandle>,
        args: &[String],
    ) -> Result<bool, PluginError> {
        for p in self.plugins.values_mut() {
            if p.store.data().commands.iter().any(|n| n == name) {
                p.store.data_mut().command_context = Some((sender, args.to_vec()));
            }
        }
        let result = self.command(name);
        for p in self.plugins.values_mut() {
            p.store.data_mut().command_context = None;
            if result.is_err() {
                p.store.data_mut().server_commands.clear();
            }
        }
        result
    }
    /// Fila limitada de pedidos; o host repete checagem de permissão no executor público.
    pub fn drain_server_commands(
        &mut self,
    ) -> Vec<(PlayerHandle, aetheris_plugin_api::commands::Invocation)> {
        self.plugins
            .values_mut()
            .flat_map(|p| std::mem::take(&mut p.store.data_mut().server_commands))
            .collect()
    }
    /// Contratos completos para instalar comandos no registro público do host.
    pub fn command_specs(
        &self,
    ) -> Result<Vec<aetheris_plugin_api::commands::CommandSpec>, PluginError> {
        let mut specs = Vec::new();
        for p in self.plugins.values() {
            specs.extend(
                p.manifest
                    .command_specs(
                        aetheris_plugin_api::commands::Origin::Wasm,
                        &p.store.data().commands,
                    )
                    .map_err(|e| PluginError::Contract(e.to_string()))?,
            );
        }
        Ok(specs)
    }
    /// Metadados reais de todas as instâncias, inclusive desabilitadas por trap.
    pub fn plugin_infos(&self) -> Vec<aetheris_plugin_api::commands::PluginInfo> {
        self.plugins
            .values()
            .map(|p| aetheris_plugin_api::commands::PluginInfo {
                name: p.manifest.name.clone(),
                version: p.manifest.version.clone(),
                origin: aetheris_plugin_api::commands::Origin::Wasm,
                enabled: p.enabled(),
                commands: p.store.data().commands.clone(),
                permissions: std::iter::once(format!("{:?}", p.manifest.permissions))
                    .chain(p.manifest.declared_command_permissions())
                    .collect(),
                dependencies: p.manifest.dependencies.clone(),
            })
            .collect()
    }
    /// Tempo monotônico medido em callbacks de comando, eventos e tick; não é estimativa.
    pub fn profile(&self) -> String {
        self.profile
            .iter()
            .map(|(name, (calls, ns))| {
                format!(
                    "{name}: calls={calls} total_ms={:.3}",
                    *ns as f64 / 1_000_000.0
                )
            })
            .collect::<Vec<_>>()
            .join("; ")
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
        let mut errors = Vec::new();
        for plugin in self.plugins.values_mut() {
            plugin.store.data_mut().legacy_data = self.legacy_data.clone();
            if let Err(error) = plugin.shutdown() {
                errors.push(error);
            }
            publish_data(&mut self.legacy_data, &mut self.pending_data, plugin);
        }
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
    fn event_module(kind: i32, priority: i32, body: &str) -> String {
        format!(
            r#"(module
            (import "aetheris" "subscribe_event" (func $subscribe (param i32 i32) (result i32)))
            (import "aetheris" "event_len" (func $len (result i32)))
            (import "aetheris" "event_read" (func $read (param i32 i32) (result i32)))
            (import "aetheris" "event_cancelled" (func $cancelled (result i32)))
            (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
            (memory (export "memory") 1)
            (data (i32.const 0) "listener")
            (func (export "on_load"))
            (func (export "on_enable")
                call $len i32.const -1 i32.ne if unreachable end
                i32.const {kind} i32.const {priority} call $subscribe i32.const 0 i32.ne if unreachable end)
            (func (export "on_event") (param i32 i64) (result i32) {body})
            (func (export "on_disable") call $len i32.const -1 i32.ne if unreachable end) (func (export "on_unload"))
            (func (export "on_error") call $len i32.const -1 i32.ne if unreachable end))"#
        )
    }
    fn chat() -> GameplayEvent<'static> {
        GameplayEvent::Chat {
            player: PlayerHandle::new(1).unwrap(),
            message: "Olá",
        }
    }
    #[test]
    fn real_gameplay_plugin_reads_payload_and_cancels_only_its_policy() {
        let mut manager = PluginManager::new().unwrap();
        let metadata =
            toml::from_str(include_str!("../../../plugins/example-events/plugin.toml")).unwrap();
        manager
            .install(
                metadata,
                include_bytes!("../../../plugins/example-events/plugin.wat"),
            )
            .unwrap();
        let player = PlayerHandle::new(7).unwrap();
        assert!(!manager.dispatch_gameplay(&chat(), false).cancelled);
        assert!(
            manager
                .dispatch_gameplay(
                    &GameplayEvent::Chat {
                        player,
                        message: "bloquear: teste"
                    },
                    false
                )
                .cancelled
        );
        assert!(
            manager
                .dispatch_gameplay(
                    &GameplayEvent::BlockBreak {
                        player,
                        position: [0, 3, 0]
                    },
                    false
                )
                .cancelled
        );
        assert!(
            manager
                .dispatch_gameplay(
                    &GameplayEvent::BlockPlace {
                        player,
                        position: [2, 4, 2],
                        block: 1
                    },
                    false
                )
                .cancelled
        );
        assert!(
            !manager
                .dispatch_gameplay(
                    &GameplayEvent::BlockPlace {
                        player,
                        position: [3, 4, 2],
                        block: 1
                    },
                    false
                )
                .cancelled
        );
        assert!(manager.dispatch_gameplay(&chat(), true).cancelled);
    }
    #[test]
    fn event_trap_fuel_and_invalid_decision_cancel_and_unsubscribe() {
        for body in ["unreachable", "(loop br 0) i32.const 0", "i32.const 2"] {
            let mut manager = PluginManager::new().unwrap();
            manager
                .install(manifest(), event_module(1, 0, body).as_bytes())
                .unwrap();
            let result = manager.dispatch_gameplay(&chat(), false);
            assert!(result.cancelled);
            assert_eq!(result.errors.len(), 1);
            assert_eq!(manager.active_count(), 0);
            assert_eq!(manager.dispatch_gameplay(&chat(), false).executed, 0);
            manager.install(manifest(), HELLO).unwrap();
            assert!(manager.command("ola").unwrap());
        }
    }
    #[test]
    fn dimension_travel_payload_is_shared_validated_and_cancelable_in_wasm() {
        let mut manager = PluginManager::new().unwrap();
        let module = event_module(
            21,
            0,
            "call $len i32.const 50 i32.ne if unreachable end
             i32.const 100 i32.const 256 call $read i32.const 50 i32.ne if unreachable end
             i32.const 124 i32.load8_u i32.const 0 i32.ne if unreachable end
             i32.const 125 i32.load8_u i32.const 1 i32.ne if unreachable end i32.const 1",
        );
        manager.install(manifest(), module.as_bytes()).unwrap();
        let world = aetheris_plugin_api::WorldHandle(std::num::NonZeroU64::new(1).unwrap());
        let target = aetheris_plugin_api::WorldHandle(std::num::NonZeroU64::new(2).unwrap());
        let event = |target| GameplayEvent::Native {
            world,
            event: aetheris_plugin_api::native::NativeEvent::DimensionTravel {
                player: PlayerHandle::new(10),
                entity: 0,
                target,
                dimensions: [0, 1],
                positions: [[8.0, 4.0, 8.0], [1.0, 4.0, 1.0]],
            },
        };
        assert!(event(world).payload().is_err());
        let report = manager.dispatch_gameplay(&event(target), false);
        assert!(report.errors.is_empty());
        assert!(report.cancelled);
        assert!(manager.shutdown().is_empty());
    }
    #[test]
    fn event_capability_pointer_registration_and_context_are_bounded() {
        let mut manager = PluginManager::new().unwrap();
        let wasm = event_module(1, 0, "i32.const -1 i32.const 256 call $read i32.const -1 i32.ne if unreachable end
            i32.const 100 i32.const 1 call $read i32.const -1 i32.ne if unreachable end
            i32.const 100 i32.const 256 call $read call $len i32.ne if unreachable end
            i32.const 2 i32.const 0 call $subscribe i32.const -1 i32.ne if unreachable end i32.const 0");
        let mut metadata = manifest();
        metadata.permissions.events = false;
        assert!(manager.install(metadata, wasm.as_bytes()).is_err());
        manager.install(manifest(), wasm.as_bytes()).unwrap();
        assert!(manager.dispatch_gameplay(&chat(), false).errors.is_empty());
        let invalid = event_module(22, 0, "i32.const 0");
        assert!(manager.install(manifest(), invalid.as_bytes()).is_err());
        let priority = event_module(1, 1001, "i32.const 0");
        assert!(manager.install(manifest(), priority.as_bytes()).is_err());
        assert!(manager.shutdown().is_empty());
    }
    #[test]
    fn movement_and_command_snapshots_use_the_declared_wire_layout() {
        let player = PlayerHandle::new(u64::MAX).unwrap();
        let mut manager = PluginManager::new().unwrap();
        let movement = event_module(
            4,
            0,
            "i32.const 64 i32.const 256 call $read i32.const 12 i32.ne if unreachable end
            i32.const 68 f32.load f32.const 4.0 f32.ne if unreachable end i32.const 1",
        );
        manager.install(manifest(), movement.as_bytes()).unwrap();
        let result = manager.dispatch_gameplay(
            &GameplayEvent::Move {
                player,
                position: [0.5, 4.0, -2.0],
            },
            false,
        );
        assert!(result.cancelled);
        assert!(result.errors.is_empty());
        let command = event_module(
            5,
            0,
            "i32.const 64 i32.const 256 call $read i32.const 3 i32.ne if unreachable end
            i32.const 64 i32.load8_u i32.const 111 i32.ne if unreachable end i32.const 1",
        );
        manager.install(manifest(), command.as_bytes()).unwrap();
        let result = manager.dispatch_gameplay(
            &GameplayEvent::Command {
                player,
                command: "ola",
            },
            false,
        );
        assert!(result.cancelled);
        assert!(result.errors.is_empty());
    }
    #[test]
    fn inventory_payload_is_read_only_bounded_and_cancellable_in_wasm() {
        use aetheris_plugin_api::{InventoryAction, InventoryArea, InventoryChange, ItemSnapshot};
        let change = InventoryChange {
            area: InventoryArea::Backpack,
            slot: 0,
            before: ItemSnapshot {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 1,
                count: 64,
                data: 0,
            },
            after: ItemSnapshot {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 23,
                data: 0,
            },
        };
        let mut manager = PluginManager::new().unwrap();
        let module = event_module(
            6,
            0,
            "i32.const 64 i32.const 256 call $read i32.const 14 i32.ne if unreachable end
            i32.const 64 i32.load8_u i32.const 1 i32.ne if unreachable end
            i32.const 73 i32.load16_u i32.const 264 i32.ne if unreachable end i32.const 1",
        );
        manager.install(manifest(), module.as_bytes()).unwrap();
        let player = PlayerHandle::new(1).unwrap();
        let event = GameplayEvent::InventoryTransaction {
            player,
            action: InventoryAction::Creative,
            changes: &[change],
        };
        let report = manager.dispatch_gameplay(&event, false);
        assert!(report.cancelled);
        assert_eq!(report.executed, 1);
        assert!(report.errors.is_empty());
        let report = manager.dispatch_gameplay(
            &GameplayEvent::InventoryTransaction {
                player,
                action: InventoryAction::Creative,
                changes: &[change, change],
            },
            false,
        );
        assert!(report.cancelled);
        assert_eq!(report.executed, 0);
        assert_eq!(report.errors.len(), 1);
    }
    #[test]
    fn priority_order_and_cancellation_are_deterministic_and_monotonic() {
        let mut manager = PluginManager::new().unwrap();
        let mut first = manifest();
        first.name = "Zulu".into();
        let mut second = manifest();
        second.name = "Alpha".into();
        let cancel = event_module(
            1,
            -1,
            "call $cancelled i32.const 0 i32.ne if unreachable end i32.const 0 i32.const 8 call $log drop i32.const 1",
        );
        let observe = event_module(
            1,
            1,
            "call $cancelled i32.const 1 i32.ne if unreachable end i32.const 0 i32.const 8 call $log drop i32.const 0",
        );
        manager.install(second, observe.as_bytes()).unwrap();
        manager.install(first, cancel.as_bytes()).unwrap();
        let report = manager.dispatch_gameplay(&chat(), false);
        assert!(report.cancelled);
        assert!(report.errors.is_empty());
        assert_eq!(report.executed, 2);
        assert_eq!(manager.active_count(), 2);
    }
    #[test]
    fn global_event_budget_renews_only_on_a_new_monotonic_tick() {
        let mut manager = PluginManager::new().unwrap();
        manager
            .install(manifest(), event_module(1, 0, "i32.const 0").as_bytes())
            .unwrap();
        manager.begin_tick(10);
        for _ in 0..MAX_EVENT_CALLBACKS_PER_TICK {
            assert!(!manager.dispatch_gameplay(&chat(), false).cancelled);
        }
        assert!(manager.dispatch_gameplay(&chat(), false).cancelled);
        assert_eq!(manager.active_count(), 1);
        manager.begin_tick(10);
        manager.begin_tick(9);
        assert!(manager.dispatch_gameplay(&chat(), false).cancelled);
        manager.begin_tick(11);
        assert!(!manager.dispatch_gameplay(&chat(), false).cancelled);
    }
    #[test]
    fn callback_fuel_is_shared_by_event_command_and_tick() {
        let mut manager = PluginManager::new().unwrap();
        let wasm = String::from_utf8(HELLO.to_vec()).unwrap()
            .replace("(memory (export \"memory\") 1)",
                "(import \"aetheris\" \"subscribe_event\" (func $event (param i32 i32) (result i32))) (memory (export \"memory\") 1)")
            .replace("(func (export \"on_enable\")", "(func (export \"on_enable\") i32.const 1 i32.const 0 call $event drop")
            .replace("(func (export \"on_disable\"))", "(func (export \"on_event\") (param i32 i64) (result i32) i32.const 0) (func (export \"on_disable\"))");
        manager.install(manifest(), wasm.as_bytes()).unwrap();
        manager.begin_tick(5);
        let initial = manager
            .plugins
            .values()
            .next()
            .unwrap()
            .callback_fuel_remaining;
        assert!(!manager.dispatch_gameplay(&chat(), false).cancelled);
        let after_event = manager
            .plugins
            .values()
            .next()
            .unwrap()
            .callback_fuel_remaining;
        assert!(manager.command("ola").unwrap());
        let after_command = manager
            .plugins
            .values()
            .next()
            .unwrap()
            .callback_fuel_remaining;
        assert!(manager.tick(5).is_empty());
        let after_tick = manager
            .plugins
            .values()
            .next()
            .unwrap()
            .callback_fuel_remaining;
        assert!(initial > after_event && after_event > after_command && after_command > after_tick);
        manager.begin_tick(5);
        assert_eq!(
            manager
                .plugins
                .values()
                .next()
                .unwrap()
                .callback_fuel_remaining,
            after_tick
        );
        manager.begin_tick(6);
        assert_eq!(
            manager
                .plugins
                .values()
                .next()
                .unwrap()
                .callback_fuel_remaining,
            initial
        );
    }
    #[test]
    fn aggregate_fuel_exhaustion_rejects_new_calls_without_disabling_a_healthy_plugin() {
        let mut manager = PluginManager::new().unwrap();
        manager.install(manifest(), HELLO).unwrap();
        // Start at the last full allowance, independently of initialization cost
        // and the platform-specific amount of fuel consumed by each callback.
        let plugin = manager.plugins.values_mut().next().unwrap();
        let allowance = plugin.manifest.limits.execution_fuel;
        plugin.callback_fuel_remaining = allowance;
        assert!(manager.command("ola").unwrap());
        let remaining = manager
            .plugins
            .values()
            .next()
            .unwrap()
            .callback_fuel_remaining;
        assert!(remaining < allowance);
        for _ in 0..2 {
            assert!(matches!(manager.command("ola"), Err(PluginError::Quota(_))));
            assert_eq!(
                manager
                    .plugins
                    .values()
                    .next()
                    .unwrap()
                    .callback_fuel_remaining,
                remaining
            );
        }
        assert_eq!(manager.active_count(), 1);
        manager.begin_tick(1);
        assert!(manager.command("ola").unwrap());
    }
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

#[cfg(test)]
mod snapshot_tests {
    use super::*;
    use aetheris_plugin_api::{BlockSnapshot, PlayerSnapshot, WorldHandle};
    #[test]
    fn player_world_handles_capacity_context_and_capabilities() {
        let mut manifest: Manifest =
            toml::from_str(include_str!("../../../plugins/sdk-example/plugin.toml")).unwrap();
        // Esta fixture testa getters; tarefas têm exports e regressões próprios.
        manifest.permissions.tasks = false;
        let module = r#"(module
          (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32)))
          (import "aetheris" "player_name" (func $name (param i64 i32 i32) (result i32)))
          (import "aetheris" "player_position" (func $pos (param i64 i32 i32) (result i32)))
          (import "aetheris" "player_world" (func $world (param i64) (result i64)))
          (import "aetheris" "world_block" (func $block (param i64 i32 i32 i32) (result i32)))
          (memory (export "memory") 1 4)
          (func (export "on_load") i64.const 1 i32.const 0 i32.const 64 call $name i32.const -1 i32.ne if unreachable end)
          (func (export "on_enable") i32.const 1 i32.const 0 call $sub drop)
          (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error"))
          (func (export "on_tick") (param i64)) (func (export "on_command") (param i32))
          (func (export "on_event") (param i32 i64) (result i32)
            local.get 1 i32.const 0 i32.const 64 call $name i32.const 7 i32.ne if unreachable end
            i64.const 2 i32.const 0 i32.const 64 call $name i32.const -1 i32.ne if unreachable end
            local.get 1 i32.const -1 i32.const 64 call $name i32.const -1 i32.ne if unreachable end
            local.get 1 i32.const 0 i32.const 12 call $pos i32.const 12 i32.ne if unreachable end
            local.get 1 call $world i64.const 1 i64.ne if unreachable end
            i64.const 1 i32.const 0 i32.const 3 i32.const 0 call $block i32.const 2 i32.ne if unreachable end
            i64.const 1 i32.const 99 i32.const 3 i32.const 0 call $block i32.const -1 i32.ne if unreachable end
            i32.const 0))"#;
        let mut manager = PluginManager::new().unwrap();
        manager
            .install(manifest.clone(), module.as_bytes())
            .unwrap();
        let handle = PlayerHandle::new(1).unwrap();
        let event = GameplayEvent::Chat {
            player: handle,
            message: "olá",
        };
        let snapshot = EngineSnapshot {
            access: Default::default(),
            player: PlayerSnapshot {
                handle,
                name: "TesteBR".into(),
                position: [0.5, 4.0, 0.5],
                world: WorldHandle(std::num::NonZeroU64::new(1).unwrap()),
            },
            blocks: vec![BlockSnapshot {
                position: [0, 3, 0],
                id: 2,
                data: 0,
            }],
        };
        let report = manager.dispatch_with_snapshot(&event, Some(&snapshot), false);
        assert!(!report.cancelled);
        assert!(report.errors.is_empty());
        assert_eq!(report.executed, 1);
        let mut invalid = snapshot.clone();
        invalid.player.handle = PlayerHandle::new(2).unwrap();
        assert!(
            manager
                .dispatch_with_snapshot(&event, Some(&invalid), false)
                .cancelled
        );
        manifest.permissions.players_read = false;
        let mut manager = PluginManager::new().unwrap();
        assert!(manager.install(manifest, module.as_bytes()).is_err());
    }
}

#[cfg(test)]
mod historical_data_tests {
    use super::*;
    fn manifest() -> Manifest {
        let mut m: Manifest =
            toml::from_str(include_str!("../../../plugins/hello-world/plugin.toml")).unwrap();
        m.name = "Compat".into();
        m.permissions.legacy_data = true;
        m.commands.clear();
        m
    }
    fn module(command: &str, enable: &str) -> String {
        format!(
            r#"(module
        (import "aetheris" "register_command" (func $register (param i32 i32) (result i32)))
        (import "aetheris" "legacy_data_size" (func $size (param i32 i32) (result i32)))
        (import "aetheris" "legacy_data_read" (func $read (param i32 i32 i32 i32 i32) (result i32)))
        (import "aetheris" "legacy_data_write" (func $write (param i32 i32 i32 i32) (result i32)))
        (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
        (memory (export "memory") 20)
        (data (i32.const 0) "historic") (data (i32.const 32) "state.bin")
        (data (i32.const 64) "../Other/secret") (data (i32.const 96) "new")
        (func (export "on_load"))
        (func (export "on_enable") i32.const 0 i32.const 8 call $register drop {enable})
        (func (export "on_command") (param i32) {command})
        (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))"#
        )
    }
    #[test]
    fn imported_bytes_are_available_during_enable_and_writes_stay_in_the_manifest_namespace() {
        let long_path = "a".repeat(200);
        let mut manager = PluginManager::new().unwrap();
        manager.set_legacy_data(std::sync::Arc::new(BTreeMap::from([
            (
                format!("Compat/{long_path}"),
                std::sync::Arc::from(b"old".as_slice()),
            ),
            (
                "Compat/state.bin".into(),
                std::sync::Arc::from(b"old".as_slice()),
            ),
            (
                "Other/secret".into(),
                std::sync::Arc::from(b"secret".as_slice()),
            ),
        ])));
        let enable = "i32.const 32 i32.const 9 i32.const 0 i32.const 256 i32.const 3 call $read i32.const 3 i32.ne if unreachable end i32.const 256 i32.const 3 call $log drop";
        let body = "i32.const 64 i32.const 15 call $size i32.const -1 i32.ne if unreachable end i32.const 32 i32.const 9 i32.const 96 i32.const 3 call $write i32.const 0 i32.ne if unreachable end i32.const 32 i32.const 9 i32.const 0 i32.const 256 i32.const 3 call $read i32.const 3 i32.ne if unreachable end i32.const 256 i32.const 3 call $log drop";
        let enable = format!(
            "i32.const 512 i32.const 200 call $size i32.const 3 i32.ne if unreachable end {enable}"
        );
        let code = module(body, &enable).replace(
            "(memory (export \"memory\") 20)",
            &format!("(memory (export \"memory\") 20) (data (i32.const 512) \"{long_path}\")"),
        );
        manager.install(manifest(), code.as_bytes()).unwrap();
        assert_eq!(manager.drain_output()[0].message, "old");
        manager.command("historic").unwrap();
        assert_eq!(manager.drain_output()[0].message, "new");
        let writes = manager.drain_legacy_data();
        assert_eq!(writes.len(), 1);
        assert_eq!(writes[0].path, "Compat/state.bin");
        assert_eq!(writes[0].bytes, b"new");
    }
    #[test]
    fn failed_callbacks_and_candidates_never_commit_writes_and_capability_is_required() {
        let write = "i32.const 32 i32.const 9 i32.const 96 i32.const 3 call $write drop";
        let mut manager = PluginManager::new().unwrap();
        let mut denied = manifest();
        denied.permissions.legacy_data = false;
        assert!(
            manager
                .install(denied, module(write, "").as_bytes())
                .is_err()
        );
        assert!(
            manager
                .install(
                    manifest(),
                    module("", &format!("{write} unreachable")).as_bytes()
                )
                .is_err()
        );
        assert!(manager.drain_legacy_data().is_empty());
        manager
            .install(
                manifest(),
                module(&format!("{write} unreachable"), "").as_bytes(),
            )
            .unwrap();
        assert!(manager.command("historic").is_err());
        assert!(manager.drain_legacy_data().is_empty());
        assert_eq!(manager.active_count(), 0);
    }
    #[test]
    fn a_failed_disable_hook_cannot_commit_through_a_successful_unload_hook() {
        let write =
            "i32.const 32 i32.const 9 i32.const 96 i32.const 3 call $write drop unreachable";
        let code = module("", "").replace(
            "(func (export \"on_disable\"))",
            &format!("(func (export \"on_disable\") {write})"),
        );
        let mut manager = PluginManager::new().unwrap();
        manager.install(manifest(), code.as_bytes()).unwrap();
        assert_eq!(manager.shutdown().len(), 1);
        assert!(manager.drain_legacy_data().is_empty());
    }
    #[test]
    fn repeated_reads_are_bounded_and_a_later_callback_gets_a_fresh_allowance() {
        let mut manager = PluginManager::new().unwrap();
        manager.set_legacy_data(std::sync::Arc::new(BTreeMap::from([(
            "Compat/state.bin".into(),
            std::sync::Arc::from(vec![b'z'; 1024 * 1024]),
        )])));
        let body = "(local $count i32) loop $again i32.const 32 i32.const 9 i32.const 0 i32.const 256 i32.const 4096 call $read i32.const 4096 i32.ne if unreachable end local.get $count i32.const 1 i32.add local.tee $count i32.const 1024 i32.lt_u br_if $again end i32.const 32 i32.const 9 i32.const 0 i32.const 256 i32.const 4096 call $read i32.const -1 i32.ne if unreachable end";
        manager
            .install(manifest(), module(body, "").as_bytes())
            .unwrap();
        assert!(manager.command("historic").unwrap());
        assert!(manager.command("historic").unwrap());
        assert_eq!(manager.active_count(), 1);
        assert!(manager.drain_legacy_data().is_empty());
    }
    #[test]
    fn rejected_writes_consume_the_callback_budget_and_the_next_callback_can_progress() {
        let mut manager = PluginManager::new().unwrap();
        let files = (0..3)
            .map(|i| {
                (
                    format!("Other/{i}.bin"),
                    std::sync::Arc::from(vec![0; 1024 * 1024]),
                )
            })
            .chain([(
                String::from("Compat/state.bin"),
                std::sync::Arc::from(vec![0; 1024 * 1024]),
            )])
            .collect();
        manager.set_legacy_data(std::sync::Arc::new(files));
        let body = "global.get $once i32.eqz if i32.const 1 global.set $once i32.const 64 i32.const 15 i32.const 0 i32.const 1048576 call $write i32.const -1 i32.ne if unreachable end i32.const 32 i32.const 9 i32.const 96 i32.const 3 call $write i32.const -1 i32.ne if unreachable end else i32.const 32 i32.const 9 i32.const 96 i32.const 3 call $write i32.const 0 i32.ne if unreachable end end";
        let code = module(body, "").replace(
            "(memory (export \"memory\") 20)",
            "(memory (export \"memory\") 20) (global $once (mut i32) (i32.const 0))",
        );
        manager.install(manifest(), code.as_bytes()).unwrap();
        assert!(manager.command("historic").unwrap());
        assert!(manager.drain_legacy_data().is_empty());
        assert!(manager.command("historic").unwrap());
        let changes = manager.drain_legacy_data();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].bytes, b"new");
    }
    #[test]
    fn writes_observe_aggregate_quota_across_plugins_and_callback_reads_after_write() {
        let mut manager = PluginManager::new().unwrap();
        let files = (0..4)
            .map(|i| {
                (
                    format!("Other/{i}.bin"),
                    std::sync::Arc::from(vec![0; 1024 * 1024]),
                )
            })
            .collect();
        manager.set_legacy_data(std::sync::Arc::new(files));
        let body = "i32.const 32 i32.const 9 i32.const 96 i32.const 3 call $write i32.const -1 i32.ne if unreachable end";
        manager
            .install(manifest(), module(body, "").as_bytes())
            .unwrap();
        assert!(manager.command("historic").unwrap());
        assert!(manager.drain_legacy_data().is_empty());
    }
}

#[cfg(test)]
mod historical_nbt_tests {
    use super::*;
    #[test]
    fn large_indexed_nbt_is_read_in_chunks_and_requires_its_own_capability() {
        let mut manager = PluginManager::new().unwrap();
        manager.set_historical_nbt(std::sync::Arc::new(BTreeMap::from([(
            "entity/123".into(),
            std::sync::Arc::from(vec![b'Q'; 24000]),
        )])));
        let wasm=br#"(module
          (import "aetheris" "historical_nbt_size" (func $size (param i32 i32) (result i32)))
          (import "aetheris" "historical_nbt_read" (func $read (param i32 i32 i32 i32 i32) (result i32)))
          (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
          (memory (export "memory") 1) (data (i32.const 0) "entity/123")
          (func (export "on_load")
            i32.const 0 i32.const 10 call $size i32.const 24000 i32.ne if unreachable end
            i32.const 0 i32.const 10 i32.const 23000 i32.const 256 i32.const 6 call $read i32.const 6 i32.ne if unreachable end
            i32.const 256 i32.const 6 call $log drop)
          (func (export "on_enable")) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))"#;
        let mut manifest: Manifest =
            toml::from_str(include_str!("../../../plugins/hello-world/plugin.toml")).unwrap();
        assert!(manager.install(manifest.clone(), wasm).is_err());
        manifest.permissions.historical_nbt = true;
        manager.install(manifest, wasm).unwrap();
        assert_eq!(manager.drain_output()[0].message, "QQQQQQ");
    }
}
