//! Proprietário autoritativo de jogadores, mundo, inputs e decisões síncronas de gameplay.
mod administration;
mod agriculture;
mod catalog;
mod catalog_data;
mod cauldrons;
mod containers;
mod crafting;
mod documents;
mod effects;
mod enchantments;
mod entities;
mod historical_ticks;
mod input;
mod inventory;
mod legacy;
mod legacy_links;
mod plugin_access;
mod plugin_mutations;
mod portals;
mod random;
mod realms;
mod redstone;
mod runtimes;
mod signs;
mod source;
mod survival;
#[cfg(test)]
mod tests;
pub use documents::BookEdit;
mod transactions;
mod vehicles;
mod water;
mod weather;
mod workers;
use aetheris_auth::{Authenticator, Identity};
use aetheris_core::{config::Config, locale::Catalog};
use aetheris_events::*;
use aetheris_network::bridge::{ConnectionId, GameSide, NetworkCommand, NetworkEvent};
use aetheris_observability::Metrics;
use aetheris_plugin_api::{
    BlockSnapshot, EngineSnapshot, GameplayEvent, PlayerHandle, PlayerSnapshot, WorldHandle,
};
use aetheris_plugin_wasm::PluginManager;
use aetheris_protocol::{
    decode_batch,
    game::{self, ClientPacket, ItemStack, Movement, Position},
};
use aetheris_storage::ChunkStore;
use aetheris_world::{Block, ChunkPos, World, view_chunks};
use input::TokenBucket;
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};
use workers::{AuthRequest, Workers, WorldRequest, WorldResult};
/// Eye height da representação humana histórica, convertido na fronteira de rede.
pub const EYE_HEIGHT: f32 = 1.62;
const OUTPUT_BYTES: usize = 4 * 1024 * 1024;
const OUTPUT_MESSAGES: usize = 1024;
const STARTER_IDS: [u8; 9] = [1, 3, 4, 5, 7, 12, 20, 45, 2];
const COLLISION_EPSILON: f32 = 0.001;
const CORRECTION_INTERVAL: Duration = Duration::from_millis(100);
const POSITION_ACK_TOLERANCE: f32 = 0.05;
/// Falha operacional fatal (erros de cliente são contidos em sua conexão).
#[derive(Debug, thiserror::Error)]
pub enum GameError {
    /// Falha na política de identidade antes de abrir socket.
    #[error(transparent)]
    Auth(#[from] aetheris_auth::AuthError),
    /// Estado do diretório de mundo inválido.
    #[error(transparent)]
    Storage(#[from] aetheris_storage::StorageError),
    /// Limite/modelo do mundo.
    #[error(transparent)]
    World(#[from] aetheris_world::WorldError),
    /// Worker ou serviço indisponível.
    #[error("serviço de gameplay: {0}")]
    Service(String),
}
/// Buses nativos tipados; não há referência mutável a memória do engine no ABI WASM.
pub struct GameEvents {
    /// Portal/respawn dimensional antes de transferir inventários ou entidades.
    pub dimension_travel: EventManager<DimensionTravelEvent>,
    /// Texto de placa antes da gravação e transmissão.
    pub sign_change: EventManager<SignChangeEvent>,
    /// Clima antes de alterar estado, chuva física ou efeitos de rede.
    pub weather: EventManager<WeatherChangeEvent>,
    /// Lotes de plantio, solo, crescimento e fertilização.
    pub agriculture: EventManager<BlockUpdateEvent>,
    /// Login/spawn emitido uma vez por jogador.
    pub join: EventManager<PlayerJoinEvent>,
    /// Quit após cleanup de jogador que entrou.
    pub quit: EventManager<PlayerQuitEvent>,
    /// Chat síncrono cancelável.
    pub chat: EventManager<PlayerChatEvent>,
    /// Movimento síncrono cancelável.
    pub movement: EventManager<PlayerMoveEvent>,
    /// Quebra síncrona cancelável.
    pub block_break: EventManager<BlockBreakEvent>,
    /// Colocação síncrona cancelável.
    pub block_place: EventManager<BlockPlaceEvent>,
    /// Comandos antes de roteamento para plugin.
    pub command: EventManager<PlayerCommandEvent>,
    /// Lote de inventário antes de qualquer alteração de slots.
    pub inventory: EventManager<InventoryTransactionEvent>,
    /// Automação de recipientes sem jogador, antes do commit inteiro.
    pub world_inventory: EventManager<WorldInventoryEvent>,
    /// Transferências de veículos, inclusive automação sem jogador.
    pub vehicle_inventory: EventManager<VehicleInventoryEvent>,
    /// Explosão inteira, antes de dano ou mutação.
    pub explosion: EventManager<ExplosionEvent>,
    /// Dano ambiental antes de confirmar saúde.
    pub damage: EventManager<EntityDamageEvent>,
    /// Morte confirmada do jogador.
    pub death: EventManager<PlayerDeathEvent>,
    /// Alimentação/ordenha antes do commit conjunto.
    pub entity_interact: EventManager<EntityInteractEvent>,
    /// Reprodução antes de alterar ambos os pais e criar o filhote.
    pub entity_breed: EventManager<EntityBreedEvent>,
    /// Coleta de alimento por criaturas, antes de transferir custódia.
    pub entity_item_pickup: EventManager<EntityItemPickupEvent>,
}
impl Default for GameEvents {
    fn default() -> Self {
        Self {
            dimension_travel: EventManager::new(1024, 64),
            sign_change: EventManager::new(256, 32),
            weather: EventManager::new(256, 32),
            agriculture: EventManager::new(1024, 64),
            join: EventManager::new(1024, 64),
            quit: EventManager::new(1024, 64),
            chat: EventManager::new(1024, 64),
            movement: EventManager::new(1024, 64),
            block_break: EventManager::new(1024, 64),
            block_place: EventManager::new(1024, 64),
            command: EventManager::new(1024, 64),
            inventory: EventManager::new(1024, 64),
            world_inventory: EventManager::new(1024, 64),
            vehicle_inventory: EventManager::new(1024, 64),
            explosion: EventManager::new(1024, 64),
            damage: EventManager::new(1024, 64),
            death: EventManager::new(1024, 64),
            entity_interact: EventManager::new(1024, 64),
            entity_breed: EventManager::new(1024, 64),
            entity_item_pickup: EventManager::new(1024, 64),
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    AwaitingLogin,
    Authenticating,
    LoadingInventory,
    Streaming,
    Spawned,
}
struct Player {
    phase: Phase,
    identity: Option<Identity>,
    inventory_requested: bool,
    world_started: bool,
    dimension_switch: bool,
    join_announced: bool,
    checkpoint: Option<aetheris_storage::InventorySnapshot>,
    since: u64,
    position: Position,
    rotation: [f32; 3],
    radius: u8,
    pending: VecDeque<ChunkPos>,
    piston_stream: Option<(ChunkPos, usize)>,
    sent: BTreeSet<ChunkPos>,
    light_refresh: BTreeSet<ChunkPos>,
    inventory: [ItemStack; 36],
    armor: [ItemStack; 4],
    hotbar: [Option<u8>; 9],
    selected: usize,
    workbench: Option<[i32; 3]>,
    sign_editor: Option<([i32; 3], u64)>,
    container: Option<containers::OpenContainer>,
    station: Option<aetheris_storage::StationInventory>,
    next_window: u8,
    transfer: Option<containers::PendingTransfer>,
    survival: bool,
    vitals: aetheris_storage::Vitals,
    mining: Option<survival::Mining>,
    eating: Option<(ItemStack, Instant)>,
    fall_peak: f32,
    jump_base: f32,
    last_ground: bool,
    last_hurt: u64,
    last_attack: Option<Instant>,
    seen_entities: BTreeSet<u64>,
    effects: Vec<aetheris_storage::StoredEffect>,
    absorption: u8,
    absorption_debt: u16,
    riding: Option<u64>,
    vehicle_seat: u8,
    vehicle_input: [f32; 2],
    vehicle_input_tick: u64,
    fire_ticks: u16,
    portal_ticks: u16,
    portal_cooldown: u16,
    experience: u32,
    enchanting_seed: u64,
    using_item: Option<(ItemStack, Instant)>,
    impulse: [f32; 3],
    fluid_motion: [f32; 3],
    air: u16,
    flags: u8,
    input_tick: u64,
    input_count: u8,
    last_chat: u64,
    horizontal: TokenBucket,
    vertical: TokenBucket,
    actions: TokenBucket,
    last_correction: Option<Instant>,
}
impl Player {
    fn new(
        tick: u64,
        radius: u8,
        now: Instant,
        config: &aetheris_core::config::GameplayConfig,
    ) -> Box<Self> {
        let mut inventory = [ItemStack::default(); 36];
        for (slot, id) in STARTER_IDS.into_iter().enumerate() {
            if config.game_mode == aetheris_core::config::GameMode::Survival {
                break;
            }
            inventory[slot] = ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: id as u16,
                count: 64,
                data: 0,
            };
        }
        Box::new(Self {
            phase: Phase::AwaitingLogin,
            identity: None,
            inventory_requested: false,
            world_started: false,
            dimension_switch: false,
            join_announced: false,
            checkpoint: None,
            since: tick,
            position: Position {
                x: 0.5,
                y: 4.0,
                z: 0.5,
            },
            rotation: [0.0; 3],
            radius,
            pending: VecDeque::new(),
            piston_stream: None,
            sent: BTreeSet::new(),
            light_refresh: BTreeSet::new(),
            inventory,
            armor: [ItemStack::default(); 4],
            hotbar: std::array::from_fn(|index| Some(index as u8)),
            selected: 0,
            workbench: None,
            sign_editor: None,
            container: None,
            station: None,
            next_window: 2,
            transfer: None,
            survival: config.game_mode == aetheris_core::config::GameMode::Survival,
            vitals: aetheris_storage::Vitals::default(),
            mining: None,
            eating: None,
            fall_peak: 4.0,
            jump_base: 4.0,
            last_ground: true,
            last_hurt: 0,
            last_attack: None,
            seen_entities: BTreeSet::new(),
            effects: Vec::new(),
            absorption: 0,
            absorption_debt: 0,
            riding: None,
            vehicle_seat: 0,
            vehicle_input: [0.0; 2],
            vehicle_input_tick: 0,
            fire_ticks: 0,
            portal_ticks: 0,
            portal_cooldown: 0,
            experience: 0,
            enchanting_seed: 0,
            using_item: None,
            impulse: [0.0; 3],
            fluid_motion: [0.0; 3],
            air: 300,
            flags: 0,
            input_tick: tick,
            input_count: 0,
            last_chat: 0,
            horizontal: TokenBucket::new(
                config.horizontal_speed,
                config.horizontal_speed * f64::from(config.movement_burst_ms) / 1000.0,
                now,
            ),
            vertical: TokenBucket::new(
                config.vertical_speed,
                config.vertical_speed * f64::from(config.movement_burst_ms) / 1000.0,
                now,
            ),
            actions: TokenBucket::new(
                config.block_actions_per_second,
                f64::from(config.block_action_burst),
                now,
            ),
            last_correction: None,
        })
    }
    fn center(&self) -> ChunkPos {
        ChunkPos::from_block(
            self.position.x.floor() as i32,
            self.position.z.floor() as i32,
        )
    }
    fn held_item(&self) -> ItemStack {
        self.hotbar[self.selected]
            .map_or(ItemStack::default(), |slot| self.inventory[slot as usize])
    }
    fn refresh_view(&mut self) {
        let wanted = view_chunks(self.center(), self.radius).expect("raio de jogador validado");
        self.sent.retain(|p| wanted.contains(p));
        self.light_refresh.retain(|p| wanted.contains(p));
        self.pending = wanted
            .into_iter()
            .filter(|p| !self.sent.contains(p) || self.pending.contains(p))
            .collect();
    }
}
/// Comando validado de jogador; o app encaminha para callbacks WASM existentes.
pub struct PlayerCommand {
    /// Sender geracional para responder somente à conexão correta.
    pub sender: ConnectionId,
    /// Nome sem slash, com no máximo 32 caracteres.
    pub name: String,
    /// Argumentos UTF-8 limitados, separados do nome no evento ABI v1.
    pub args: Vec<String>,
}
/// Estado exclusivo de simulação. Métodos tick nunca fazem leitura/escrita de disco ou ES384.
pub struct Game {
    admin: administration::Administration,
    realms: BTreeMap<String, realms::Realm>,
    active_realm: String,
    realm_errors: BTreeMap<String, String>,
    realm_jobs: Vec<(
        String,
        std::thread::JoinHandle<Result<realms::Realm, String>>,
    )>,
    side: GameSide,
    players: BTreeMap<ConnectionId, Box<Player>>,
    world: World,
    workers: Workers,
    inventory_io: inventory::InventoryIo,
    dynamics: entities::Dynamics,
    persisting: bool,
    containers: BTreeMap<ChunkPos, Vec<aetheris_storage::BlockContainer>>,
    furnace_clock: BTreeMap<[i32; 3], u64>,
    furnace_positions: BTreeSet<[i32; 3]>,
    furnace_cursor: Option<[i32; 3]>,
    machine_cursor: Option<[i32; 3]>,
    portal_job: Option<portals::TransitJob>,
    portal_failed: bool,
    portal_respawns: BTreeSet<ConnectionId>,
    portal_attempts: BTreeMap<ConnectionId, portals::Attempt>,
    entity_portal_attempts: BTreeMap<(String, u64), portals::Attempt>,
    portal_route_hops: BTreeMap<ConnectionId, u8>,
    portal_routes: BTreeMap<ConnectionId, (aetheris_storage::Traveler, u8)>,
    recipes: Vec<game::CraftingRecipe>,
    water: aetheris_world::water::WaterSimulation,
    loading: BTreeSet<ChunkPos>,
    preparing: BTreeSet<ChunkPos>,
    saving: BTreeMap<ChunkPos, u64>,
    blocked: BTreeSet<ChunkPos>,
    wire: BTreeMap<ChunkPos, (u64, Arc<[u8]>)>,
    output: VecDeque<NetworkCommand>,
    output_bytes: usize,
    pending_kicks: BTreeSet<ConnectionId>,
    decoded_bytes: usize,
    commands: VecDeque<PlayerCommand>,
    console_chat: bool,
    plugins: Option<PluginManager>,
    lua: Option<aetheris_plugin_lua::LuaManager>,
    metrics: Metrics,
    locale: Catalog,
    config: Config,
    tick: u64,
    now: Instant,
    /// Eventos efetivamente associados a decisões implementadas.
    pub events: GameEvents,
}
fn command_id(command: &NetworkCommand) -> ConnectionId {
    match command {
        NetworkCommand::Send { id, .. } | NetworkCommand::Disconnect { id, .. } => *id,
    }
}
fn command_bytes(command: &NetworkCommand) -> usize {
    match command {
        NetworkCommand::Send { packet, .. } | NetworkCommand::Disconnect { packet, .. } => {
            packet.len()
        }
    }
}
// Uma visão completa e o spawn fixado precisam caber antes de abrir arquivos/workers.
fn configured_world_cache(config: &aetheris_core::config::WorldConfig) -> Result<World, GameError> {
    if !(1..=256).contains(&config.cache_mb) || !(1..=4).contains(&config.view_distance) {
        return Err(GameError::Service(
            "cache ou distância de visão inválidos".into(),
        ));
    }
    let world = World::new(config.cache_mb * 1024 * 1024)?;
    let side = usize::from(config.view_distance) * 2 + 1;
    let required = side * side + 1;
    if world.capacity() < required {
        let minimum_mb = (required * aetheris_world::CACHE_ENTRY_BYTES).div_ceil(1024 * 1024);
        return Err(GameError::Service(format!(
            "cache de mundo insuficiente para visão {}: mínimo {minimum_mb} MiB para {required} chunks, incluindo spawn",
            config.view_distance
        )));
    }
    Ok(world)
}
impl Game {
    /// Abre store exclusivo e workers. I/O inicial ocorre antes do início da simulação.
    pub fn new(mut config: Config, side: GameSide, metrics: Metrics) -> Result<Self, GameError> {
        let mut world = configured_world_cache(&config.world)?;
        Self::recover_portal_catalog(&config)?;
        world.set_nether(config.world.dimension == aetheris_core::config::Dimension::Nether);
        let _ = random::next();
        let auth = Authenticator::new(&config.authentication)?;
        let lua = None;
        let (source, generator) =
            source::Source::open(&config.world).map_err(GameError::Service)?;
        let store =
            ChunkStore::open_with_generator(&config.world.path, config.world.seed, &generator)?;
        store.bind_dimension(config.world.dimension.network_id())?;
        let mut spawn = config.world.spawn;
        let spawn_pos = ChunkPos::from_block(spawn[0].floor() as i32, spawn[2].floor() as i32);
        let chunk = match store.load(spawn_pos)? {
            Some(chunk) => chunk,
            None => source.load(spawn_pos).map_err(GameError::Service)?,
        };
        if config.world.spawn_on_surface {
            let (x, z) = ChunkPos::local(spawn[0].floor() as i32, spawn[2].floor() as i32);
            spawn[1] = source
                .spawn_height(&chunk, x, z)
                .map_err(GameError::Service)?;
            if spawn[1] > 125.0 {
                return Err(GameError::Service(
                    "superfície sem espaço para spawn".into(),
                ));
            }
            config.world.spawn = spawn;
        }
        for x in [
            (spawn[0] - 0.3 + COLLISION_EPSILON).floor() as i32,
            (spawn[0] + 0.3 - COLLISION_EPSILON).floor() as i32,
        ] {
            for z in [
                (spawn[2] - 0.3 + COLLISION_EPSILON).floor() as i32,
                (spawn[2] + 0.3 - COLLISION_EPSILON).floor() as i32,
            ] {
                let pos = ChunkPos::from_block(x, z);
                let adjacent;
                let terrain = if pos == spawn_pos {
                    &chunk
                } else {
                    adjacent = match store.load(pos)? {
                        Some(c) => c,
                        None => source.load(pos).map_err(GameError::Service)?,
                    };
                    &adjacent
                };
                for y in (spawn[1] + COLLISION_EPSILON).floor() as u8
                    ..=(spawn[1] + 1.8 - COLLISION_EPSILON).floor() as u8
                {
                    let block = terrain.collision_block(
                        x.rem_euclid(16) as u8,
                        y,
                        z.rem_euclid(16) as u8,
                    )?;
                    if aetheris_world::blocks::collides(
                        block,
                        [
                            spawn[0] - 0.3 + COLLISION_EPSILON - x as f32,
                            spawn[1] + COLLISION_EPSILON - f32::from(y),
                            spawn[2] - 0.3 + COLLISION_EPSILON - z as f32,
                        ],
                        [
                            spawn[0] + 0.3 - COLLISION_EPSILON - x as f32,
                            spawn[1] + 1.8 - COLLISION_EPSILON - f32::from(y),
                            spawn[2] + 0.3 - COLLISION_EPSILON - z as f32,
                        ],
                    ) {
                        return Err(GameError::Service(
                            "spawn configurado colide com terreno".into(),
                        ));
                    }
                }
            }
        }
        let mut simulation = store.load_simulation()?;
        if config.world.dimension == aetheris_core::config::Dimension::Nether {
            simulation.weather = Some(aetheris_storage::StoredWeather {
                kind: 0,
                remaining_ticks: 12000,
            });
        }
        let fresh_weather = simulation.weather.is_none();
        let fluid_timers: Vec<_> = simulation
            .fluid_ticks
            .iter()
            .map(|f| {
                (
                    f.kind,
                    (f.position[0], f.position[1] as u8, f.position[2]),
                    f.ticks,
                )
            })
            .collect();
        let mut water = aetheris_world::water::WaterSimulation::default();
        water.set_nether(config.world.dimension == aetheris_core::config::Dimension::Nether);
        water.restore(&fluid_timers, 0);
        water.restore_random_state(simulation.fluid_random);
        let pending_updates = simulation.block_updates.clone();
        let dynamics = entities::Dynamics::load(simulation).map_err(GameError::Service)?;
        let workers = Workers::start(
            auth,
            store,
            source,
            config.world.dimension == aetheris_core::config::Dimension::Nether,
        );
        world
            .restore_block_updates(&pending_updates)
            .map_err(|e| GameError::Service(e.to_string()))?;
        let locale = Catalog::new(&config.language);
        let admin = administration::Administration::new(&config).map_err(GameError::Service)?;
        let mut game = Self {
            admin,
            realms: BTreeMap::new(),
            active_realm: "default".into(),
            realm_errors: BTreeMap::new(),
            realm_jobs: Vec::new(),
            side,
            players: BTreeMap::new(),
            world,
            workers,
            inventory_io: inventory::InventoryIo::default(),
            dynamics,
            persisting: false,
            containers: BTreeMap::new(),
            furnace_clock: BTreeMap::new(),
            furnace_positions: BTreeSet::new(),
            furnace_cursor: None,
            machine_cursor: None,
            portal_job: None,
            portal_failed: false,
            portal_respawns: BTreeSet::new(),
            portal_attempts: BTreeMap::new(),
            entity_portal_attempts: BTreeMap::new(),
            portal_route_hops: BTreeMap::new(),
            portal_routes: BTreeMap::new(),
            recipes: crafting::recipes(),
            water,
            loading: BTreeSet::new(),
            preparing: BTreeSet::new(),
            saving: BTreeMap::new(),
            blocked: BTreeSet::new(),
            wire: BTreeMap::new(),
            output: VecDeque::new(),
            output_bytes: 0,
            pending_kicks: BTreeSet::new(),
            decoded_bytes: 0,
            commands: VecDeque::new(),
            console_chat: false,
            plugins: None,
            lua,
            metrics,
            locale,
            config,
            tick: 0,
            now: Instant::now(),
            events: GameEvents::default(),
        };
        if fresh_weather {
            game.dynamics.weather.remaining_ticks = game.weather_duration();
            game.dynamics.dirty = true;
        }
        game.sync_weather_rain();
        game.request_load(game.spawn_chunk());
        Ok(game)
    }
    /// Registra somente chat público aceito, para um console de teste opt-in.
    /// Comandos, mensagens privadas e eventos cancelados não entram nesse registro.
    pub fn set_console_chat(&mut self, enabled: bool) {
        self.console_chat = enabled;
    }
    fn spawn_chunk(&self) -> ChunkPos {
        ChunkPos::from_block(
            self.config.world.spawn[0].floor() as i32,
            self.config.world.spawn[2].floor() as i32,
        )
    }
    /// Instala o runtime uma vez, antes de aceitar jogadores; não é hot reload.
    pub fn install_plugins(&mut self, plugins: PluginManager) -> Result<(), GameError> {
        if self.plugins.is_some() || !self.players.is_empty() {
            return Err(GameError::Service(
                "runtime já instalado ou jogadores ativos".into(),
            ));
        }
        if let Some(lua) = &self.lua {
            for name in lua.command_names() {
                if plugins.owns_command(name) {
                    return Err(GameError::Service(format!(
                        "comando registrado por runtimes diferentes: {name}"
                    )));
                }
            }
        }
        let mut registry = self.admin.registry.clone();
        let infos = plugins
            .plugin_infos()
            .into_iter()
            .chain(self.lua.as_ref().into_iter().flat_map(|l| l.plugin_infos()));
        let infos = infos.collect::<Vec<_>>();
        let mut graph = self.admin.infos.clone();
        graph.extend(infos.clone());
        aetheris_plugin_api::commands::dependency_order(&graph).map_err(GameError::Service)?;
        let mut identities = BTreeSet::new();
        for info in infos {
            if !identities.insert(info.name.to_ascii_lowercase())
                || self
                    .admin
                    .infos
                    .iter()
                    .any(|p| p.name.eq_ignore_ascii_case(&info.name))
            {
                return Err(GameError::Service("identidade de plugin duplicada".into()));
            }
        }
        let mut specs = plugins
            .command_specs()
            .map_err(|e| GameError::Service(e.to_string()))?;
        if let Some(lua) = &self.lua {
            specs.extend(
                lua.command_specs()
                    .map_err(|e| GameError::Service(e.to_string()))?,
            );
        }
        for spec in specs {
            registry.register(spec).map_err(GameError::Service)?;
        }
        self.admin.registry = registry;
        self.plugins = Some(plugins);
        self.commit_legacy_plugins();
        Ok(())
    }
    /// Runtime do mesmo proprietário de simulação; código WASM recebe somente snapshots.
    pub fn plugin_manager(&mut self) -> Option<&mut PluginManager> {
        self.plugins.as_mut()
    }
    /// Runs global plugin tasks against the primary world's data and journals their successful writes.
    pub fn tick_plugins(&mut self, tick: u64) -> Vec<(String, aetheris_plugin_wasm::PluginError)> {
        if self.portal_job.is_some() {
            return Vec::new();
        }
        self.flush_plugin_mutations();
        self.activate_realm("default");
        self.commit_legacy_plugins();
        let world = self.plugin_background_snapshot();
        let errors = self
            .plugins
            .as_mut()
            .map(|p| p.tick_with_world(tick, &world))
            .unwrap_or_default();
        self.commit_legacy_plugins();
        errors
    }
    /// Processos Lua ativos, para observabilidade sem IPC bloqueante.
    pub fn lua_active_count(&self) -> usize {
        self.lua.as_ref().map_or(0, |lua| lua.active_count())
    }
    /// Enfileira comando Lua fora do tick; retorno true consome o comando registrado.
    pub fn lua_command(&mut self, id: ConnectionId, name: &str) -> bool {
        let Some(lua) = &self.lua else {
            return false;
        };
        match lua.command(name, id.0) {
            Ok(found) => found,
            Err(error) => {
                self.metrics.plugin_errors.inc();
                tracing::error!(%error,runtime="lua","{}",self.locale.get("plugin_error"));
                let message = self.locale.get("plugin_error").to_owned();
                self.reply(id, &message);
                true
            }
        }
    }
    fn lua_results(&mut self, tick: u64) {
        let world = self.plugin_background_snapshot();
        let Some(lua) = &self.lua else {
            return;
        };
        if let Err(error) = lua.tick_with_world(tick, world) {
            self.metrics.plugin_errors.inc();
            tracing::warn!(%error,runtime="lua","{}",self.locale.get("plugin_error"));
        }
        let dropped = lua.take_dropped_outputs();
        if dropped > 0 {
            self.metrics.plugin_errors.inc_by(dropped);
            tracing::warn!(
                runtime = "lua",
                dropped,
                "{}",
                self.locale.get("plugin_error")
            );
        }
        let output = lua.drain();
        for result in output {
            if result.sender != 0 {
                self.activate_player(ConnectionId(result.sender));
            }
            if result.failed {
                self.metrics.plugin_errors.inc();
                tracing::error!(plugin=%result.plugin,runtime="lua","{}",self.locale.get("plugin_error"));
            }
            for message in result.messages {
                if result.sender != 0
                    && self
                        .players
                        .get(&ConnectionId(result.sender))
                        .is_some_and(|p| p.phase == Phase::Spawned)
                {
                    self.reply(ConnectionId(result.sender), &message);
                }
                tracing::info!(plugin=%result.plugin,%message,"lua_output");
            }
        }
    }
    fn wasm_cancelled(&mut self, event: &GameplayEvent<'_>, cancelled: bool) -> bool {
        if self.plugins.is_none() && self.lua.is_none() {
            return cancelled;
        }
        let snapshot = event.player().and_then(|handle| {
            self.players.get(&ConnectionId(handle.get())).and_then(|p| {
                p.identity.as_ref().map(|identity| PlayerSnapshot {
                    handle,
                    name: identity.name.clone(),
                    position: [p.position.x, p.position.y, p.position.z],
                    world: self.active_world_handle(),
                })
            })
        });
        let blocks = snapshot.as_ref().map_or_else(Vec::new, |player| {
            let extra = match event {
                GameplayEvent::BlockBreak { position, .. }
                | GameplayEvent::BlockPlace { position, .. } => Some(*position),
                GameplayEvent::Native {
                    event: aetheris_plugin_api::native::NativeEvent::Sign { position, .. },
                    ..
                } => Some(*position),
                _ => None,
            };
            self.plugin_blocks(player.position, extra)
        });
        self.prepare_legacy_plugins();
        let snapshot = snapshot.map(|player| {
            let access = self.plugin_access(player.handle);
            EngineSnapshot {
                player,
                blocks,
                access,
            }
        });
        let world = self.plugin_world_snapshot(event, snapshot.as_ref());
        let mut report = self
            .plugins
            .as_mut()
            .map(|plugins| {
                plugins.dispatch_with_world(event, snapshot.as_ref(), Some(&world), cancelled)
            })
            .unwrap_or(aetheris_plugin_wasm::EventDispatch {
                cancelled,
                ..Default::default()
            });
        if let Some(lua) = &self.lua {
            match lua.dispatch_with_world(event, snapshot.as_ref(), Some(&world), report.cancelled)
            {
                Ok(decision) => report.cancelled |= decision,
                Err(error) => {
                    report.cancelled = true;
                    self.metrics.plugin_errors.inc();
                    tracing::error!(%error, "Falha na decisão Lua");
                }
            }
        }
        for (plugin, error) in report.errors {
            self.metrics.plugin_errors.inc();
            tracing::error!(%plugin, %error, "{}", self.locale.get("plugin_error"));
        }
        self.commit_legacy_plugins();
        report.cancelled
    }
    /// Jogadores com identidade aceita; transporte sozinho não aumenta este valor.
    pub fn online(&self) -> usize {
        self.players
            .values()
            .filter(|p| p.identity.is_some())
            .count()
    }
    /// Quantidade de chunks efetivamente residentes.
    pub fn loaded_chunks(&self) -> usize {
        self.world.loaded()
    }
    /// Posição autoritativa de jogador aceito, sem conceder mutação por referência.
    pub fn player_position(&self, id: ConnectionId) -> Option<Position> {
        self.players
            .get(&id)
            .filter(|p| p.identity.is_some())
            .map(|p| p.position)
    }
    /// Leitura de bloco residente para ferramentas e tests de integração.
    pub fn block(&mut self, x: i32, y: u8, z: i32) -> Result<Block, GameError> {
        Ok(self.world.block(x, y, z)?)
    }
    fn report(&self, report: DispatchReport) {
        for (owner, error) in report.failures {
            self.metrics.plugin_errors.inc();
            tracing::error!(owner=owner.0,%error,"event_error");
        }
    }
    fn resolve_packet(&self, packet: Arc<[u8]>) -> Option<Arc<[u8]>> {
        if !matches!(
            packet.first(),
            Some(0x0a | 0x0d | 0x1b | 0x1c | 0x2c | 0x2e | 0x32)
        ) {
            return Some(packet);
        }
        game::resolve_item_documents(&packet, |key| {
            self.dynamics
                .documents
                .item_nbt
                .iter()
                .find(|d| d.key == *key)
                .map(|d| d.bytes.as_slice())
        })
        .map(Arc::from)
        .map_err(|error| tracing::error!(%error, "invalid item NBT document"))
        .ok()
    }
    fn queue(&mut self, id: ConnectionId, packet: Arc<[u8]>) -> bool {
        let Some(packet) = self.resolve_packet(packet) else {
            return false;
        };
        self.queue_resolved(id, packet)
    }
    fn queue_resolved(&mut self, id: ConnectionId, packet: Arc<[u8]>) -> bool {
        if self.output.len() >= OUTPUT_MESSAGES || self.output_bytes + packet.len() > OUTPUT_BYTES {
            return false;
        }
        self.output_bytes += packet.len();
        self.output.push_back(NetworkCommand::Send { id, packet });
        true
    }
    fn send_checked(&mut self, id: ConnectionId, packet: Vec<u8>) -> bool {
        let accepted = self.send(id, packet);
        if !accepted && self.players.contains_key(&id) {
            self.pending_kicks.insert(id);
        }
        accepted
    }
    fn send(&mut self, id: ConnectionId, packet: Vec<u8>) -> bool {
        self.queue(id, Arc::from(packet))
    }
    fn send_many(&mut self, id: ConnectionId, packets: Vec<Vec<u8>>) -> bool {
        let Some(packets) = packets
            .into_iter()
            .map(|p| self.resolve_packet(Arc::from(p)))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let count = packets.len();
        let size: usize = packets.iter().map(|p| p.len()).sum();
        if self.output.len() + count > OUTPUT_MESSAGES || self.output_bytes + size > OUTPUT_BYTES {
            return false;
        }
        for packet in packets {
            self.queue_resolved(id, packet);
        }
        true
    }
    fn flush_output(&mut self) -> Result<(), GameError> {
        while let Some(command) = self.output.pop_front() {
            let bytes = command_bytes(&command);
            match self.side.commands.try_send(command) {
                Ok(()) => self.output_bytes -= bytes,
                Err(tokio::sync::mpsc::error::TrySendError::Full(command)) => {
                    self.output.push_front(command);
                    break;
                }
                Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                    return Err(GameError::Service("transporte encerrado".into()));
                }
            }
        }
        Ok(())
    }
    fn cleanup(&mut self, id: ConnectionId) {
        self.portal_respawns.remove(&id);
        self.portal_attempts.remove(&id);
        self.portal_routes.remove(&id);
        self.portal_route_hops.remove(&id);
        if self
            .players
            .get(&id)
            .is_some_and(|p| p.phase == Phase::Spawned)
        {
            let _ = self.wasm_cancelled(
                &GameplayEvent::Native {
                    world: self.active_world_handle(),
                    event: aetheris_plugin_api::native::NativeEvent::Quit {
                        player: PlayerHandle::new(id.0).expect("conexão"),
                    },
                },
                false,
            );
        }
        self.leave_vehicle(id, true);
        self.dismount(id);
        self.close_container(id, false);
        self.checkpoint_inventory(id);
        self.checkpoint_extras();
        self.commands.retain(|c| c.sender != id);
        self.output.retain(|c| command_id(c) != id);
        self.output_bytes = self.output.iter().map(command_bytes).sum();
        if let Some(player) = self.players.remove(&id)
            && player.phase == Phase::Spawned
        {
            let report = self
                .events
                .quit
                .dispatch(&mut PlayerQuitEvent { player: id.0 });
            self.report(report);
            if let Some(identity) = player.identity {
                self.broadcast(game::remove_entity(id.0));
                self.broadcast(game::remove_player(identity.uuid.as_bytes()));
            }
        }
    }
    fn kick(&mut self, id: ConnectionId, key: &str) {
        self.cleanup(id);
        let packet = Arc::from(game::disconnect(self.locale.get(key)).expect("catálogo limitado"));
        let command = NetworkCommand::Disconnect { id, packet };
        self.output_bytes += command_bytes(&command);
        self.output.push_front(command);
    }
    fn broadcast(&mut self, packet: Vec<u8>) {
        let recipients: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned)
            .map(|(id, _)| *id)
            .collect();
        let packet = Arc::<[u8]>::from(packet);
        for id in recipients {
            if !self.queue(id, packet.clone()) {
                self.pending_kicks.insert(id);
            }
        }
    }
    /// Responde ao sender de um comando, se ainda conectado.
    pub fn reply(&mut self, id: ConnectionId, message: &str) {
        let prior = self.active_realm.clone();
        self.activate_player(id);
        if self
            .players
            .get(&id)
            .is_some_and(|p| p.phase == Phase::Spawned)
        {
            let mut rest = message;
            for _ in 0..16 {
                if rest.is_empty() {
                    break;
                }
                let mut end = rest.len().min(240);
                while !rest.is_char_boundary(end) {
                    end -= 1;
                }
                let (line, tail) = rest.split_at(end);
                rest = tail;
                if let Ok(packet) = game::text(line)
                    && !self.send(id, packet)
                {
                    self.kick(id, "overloaded");
                    break;
                }
            }
        }
        self.activate_realm(&prior);
    }
    /// Drena comandos aceitos para o runtime de plugins, em ordem de recebimento.
    pub fn drain_commands(&mut self) -> Vec<PlayerCommand> {
        self.commands.drain(..).collect()
    }
    // Erros de regiões já visitadas não devem crescer com o tamanho explorado.
    // Entradas residentes permanecem bloqueadas: nunca repetimos gravação incerta.
    fn record_failed_chunk(&mut self, pos: ChunkPos) {
        const MAX_NONRESIDENT_FAILURES: usize = 256;
        self.blocked.insert(pos);
        while self.blocked.len() > self.world.capacity() + MAX_NONRESIDENT_FAILURES {
            let evict = self
                .blocked
                .iter()
                .find(|p| !self.world.contains(**p))
                .copied();
            let Some(evict) = evict else { break };
            self.blocked.remove(&evict);
        }
    }
    fn request_load(&mut self, pos: ChunkPos) {
        if !self.world.contains(pos)
            && !self.loading.contains(&pos)
            && !self.blocked.contains(&pos)
            && self.workers.world.try_send(WorldRequest::Load(pos)).is_ok()
        {
            self.loading.insert(pos);
        }
    }
    fn request_wire(&mut self, pos: ChunkPos) {
        if self.preparing.contains(&pos) || self.blocked.contains(&pos) {
            return;
        }
        if let Ok((revision, chunk)) = self.world.snapshot(pos)
            && self
                .workers
                .world
                .try_send(WorldRequest::Prepare { chunk, revision })
                .is_ok()
        {
            self.preparing.insert(pos);
        }
    }
    fn save_dirty(&mut self) {
        self.save_dirty_mode(false);
    }
    fn save_dirty_mode(&mut self, transit: bool) {
        if self.persisting {
            return;
        }
        // Captura todos os participantes na mesma fronteira; nunca grava só metade de uma transferência.
        for id in self.players.keys().copied().collect::<Vec<_>>() {
            self.checkpoint_inventory(id);
        }
        self.checkpoint_extras();
        let force_save = self.admin.save_all_pending.contains(&self.active_realm)
            && !self.admin.save_all_submitted.contains(&self.active_realm);
        let force_backup = self
            .admin
            .backup_pending
            .as_ref()
            .is_some_and(|(_, name)| name == &self.active_realm)
            && !self.admin.backup_flush_submitted
            && !self.admin.backup_flush_done;
        let forced = transit
            || force_save
            || force_backup
            || self.admin.unload_pending.contains(&self.active_realm);
        // Autosave avulso pode pausar; nunca separar efeitos/itens do terreno da mesma fronteira.
        if !self.admin.saving_enabled
            && !forced
            && !self.inventory_pending()
            && !self.world.dirty().is_empty()
        {
            return;
        }
        let tile_count = self.dynamics.legacy.tiles.len();
        self.dynamics.legacy.tiles.retain(|t| {
            self.world
                .resident_block(t.position)
                .is_none_or(|b| b.id == t.block)
        });
        self.dynamics.dirty |= tile_count != self.dynamics.legacy.tiles.len();
        let count = self.dynamics.signs.len();
        self.dynamics.signs.retain(|s| {
            self.world
                .resident_block(s.position)
                .is_none_or(|b| b.id == s.block)
        });
        self.dynamics.dirty |= self.dynamics.signs.len() != count;
        let updates = self.world.pending_block_updates();
        if updates != self.dynamics.block_updates {
            self.dynamics.block_updates = updates;
            self.dynamics.dirty = true;
        }
        let fluid_ticks: Vec<_> = self
            .water
            .snapshot(self.tick)
            .into_iter()
            .map(
                |(kind, (x, y, z), ticks)| aetheris_storage::StoredFluidTick {
                    kind,
                    position: [x, i32::from(y), z],
                    ticks,
                },
            )
            .collect();
        if self.water.random_state() != self.dynamics.fluid_random {
            self.dynamics.fluid_random = self.water.random_state();
            self.dynamics.dirty = true;
        }
        if fluid_ticks != self.dynamics.fluid_ticks {
            self.dynamics.fluid_ticks = fluid_ticks;
            self.dynamics.dirty = true;
        }
        let mut batch = aetheris_storage::DurableBatch::default();
        if self.dynamics.dirty
            && (forced
                || self.tick.is_multiple_of(20)
                || !self.inventory_io.pending.is_empty()
                || !self.world.dirty().is_empty()
                || self.players.is_empty())
        {
            batch.simulation = Some(self.dynamics.snapshot());
            self.dynamics.dirty = false;
        }
        let mut chunks = Vec::new();
        for pos in self.world.dirty() {
            if self.blocked.contains(&pos) {
                continue;
            }
            if let Ok((revision, chunk)) = self.world.snapshot(pos) {
                chunks.push((pos, revision));
                batch.chunks.push(chunk);
                batch
                    .containers
                    .push((pos, self.containers.get(&pos).cloned().unwrap_or_default()));
            }
        }
        let inventories: Vec<_> = self
            .inventory_io
            .pending
            .iter()
            .map(|(key, (rev, state))| {
                batch.inventories.push((*key, state.clone()));
                (*key, *rev)
            })
            .collect();
        if batch.is_empty() {
            if force_save {
                self.admin.save_all_pending.remove(&self.active_realm);
            }
            if force_backup {
                self.admin.backup_flush_done = true;
            }
            return;
        }
        let batch_had_simulation = batch.simulation.is_some();
        if self
            .workers
            .world
            .try_send(WorldRequest::Commit {
                batch: Box::new(batch),
                chunks: chunks.clone(),
                inventories: inventories.clone(),
            })
            .is_ok()
        {
            self.persisting = true;
            if force_save {
                self.admin
                    .save_all_submitted
                    .insert(self.active_realm.clone());
            }
            if force_backup {
                self.admin.backup_flush_submitted = true;
            }
            self.saving.extend(chunks);
            self.inventory_io.saving.extend(inventories);
        } else if batch_had_simulation {
            self.dynamics.dirty = true;
        }
    }
    fn results(&mut self) -> Result<(), GameError> {
        while let Ok(result) = self.workers.identities.try_recv() {
            if !self
                .players
                .get(&result.id)
                .is_some_and(|p| p.phase == Phase::Authenticating)
            {
                continue;
            }
            match result.identity {
                Ok(identity) => {
                    if !self
                        .admin
                        .allowed(&identity.name, self.admin.addresses.get(&result.id))
                    {
                        self.kick(result.id, "permission_denied");
                        continue;
                    }
                    if self.total_online() >= self.config.network.max_players as usize
                        || self.other_identity_exists(&identity)
                        || self
                            .players
                            .values()
                            .filter_map(|p| p.identity.as_ref())
                            .any(|p| {
                                p.uuid == identity.uuid
                                    || p.name.eq_ignore_ascii_case(&identity.name)
                            })
                    {
                        self.kick(result.id, "duplicate_or_full");
                        continue;
                    }
                    let p = self
                        .players
                        .get_mut(&result.id)
                        .expect("jogador selecionado");
                    p.identity = Some(identity);
                    p.phase = Phase::LoadingInventory;
                    p.since = self.tick;
                }
                Err(error) => {
                    self.metrics.auth_errors.inc();
                    tracing::warn!(connection=result.id.0,%error,"{}",self.locale.get("auth_failed"));
                    self.kick(result.id, "auth_failed");
                }
            }
        }
        while let Ok(result) = self.workers.chunks.try_recv() {
            match result {
                WorldResult::EntityPortalFound { id, token, result } => {
                    self.entity_portal_search_result(id, token, result);
                }
                WorldResult::PortalFound { id, token, result } => {
                    self.portal_search_result(id, token, result);
                }
                WorldResult::Traveler { id, key, route } => {
                    self.queue_portal_route(id, key, route);
                }
                WorldResult::Maintenance { job, result } => {
                    if let Some(sender) = self.admin.backup_replies.remove(&job) {
                        let message = result.unwrap_or_else(|e| format!("Manutenção falhou: {e}"));
                        if let Some(id) = sender {
                            self.reply(id, &message);
                        } else {
                            tracing::info!(message=%message,"administration_result");
                        }
                    }
                }
                WorldResult::InventoryLoaded { id, key, result } => {
                    self.inventory_loaded(id, key, result)
                }
                WorldResult::Committed {
                    chunks,
                    inventories,
                    result,
                } => {
                    self.persisting = false;
                    if let Err(error) = result {
                        self.metrics.storage_errors.inc();
                        return Err(GameError::Service(format!(
                            "falha no commit transacional: {error}"
                        )));
                    }
                    for (pos, revision) in chunks {
                        self.saving.remove(&pos);
                        self.world.mark_saved(pos, revision);
                    }
                    for (key, revision) in inventories {
                        self.inventory_saved(key, revision, Ok(()))?;
                    }
                    if self.admin.save_all_submitted.remove(&self.active_realm) {
                        self.admin.save_all_pending.remove(&self.active_realm);
                        tracing::info!(world=%self.active_realm,"save_all_complete");
                    }
                    if self.admin.backup_flush_submitted
                        && self
                            .admin
                            .backup_pending
                            .as_ref()
                            .is_some_and(|(_, name)| name == &self.active_realm)
                    {
                        self.admin.backup_flush_submitted = false;
                        self.admin.backup_flush_done = true;
                    }
                }
                WorldResult::Loaded {
                    chunk,
                    packet,
                    has_fluids,
                    containers,
                    spawners,
                } => {
                    if containers
                        .iter()
                        .flat_map(|c| &c.items)
                        .any(|i| !self.dynamics.documents.contains(i.properties))
                    {
                        return Err(GameError::Service(
                            "contêiner com referência a documento ausente".into(),
                        ));
                    }
                    let pos = chunk.position();
                    self.loading.remove(&pos);
                    if let Err(error) = self.register_generated_spawners(&spawners) {
                        self.record_failed_chunk(pos);
                        tracing::error!(x=pos.x,z=pos.z,%error,"generated spawner quota");
                        if pos == self.spawn_chunk() {
                            return Err(error);
                        }
                        for id in self
                            .players
                            .iter()
                            .filter(|(_, p)| p.pending.contains(&pos) || p.sent.contains(&pos))
                            .map(|(id, _)| *id)
                            .collect::<Vec<_>>()
                        {
                            self.kick(id, "world_busy");
                        }
                        continue;
                    }
                    if !self.world.contains(pos) {
                        let pinned: Vec<_> = self
                            .players
                            .values()
                            .filter(|p| p.identity.is_some())
                            .map(|p| p.center())
                            .chain([self.spawn_chunk()])
                            .collect();
                        if self.world.insert(chunk, &pinned).is_err() {
                            for id in self
                                .players
                                .iter()
                                .filter(|(_, p)| p.pending.contains(&pos))
                                .map(|(id, _)| *id)
                                .collect::<Vec<_>>()
                            {
                                self.kick(id, "world_busy");
                            }
                            continue;
                        }
                    }
                    if self.world.revision(pos)? == 0 {
                        self.wire.insert(pos, (0, packet));
                    }
                    self.wire.retain(|pos, _| self.world.contains(*pos));
                    if !self.containers.contains_key(&pos) {
                        if !containers::validate_chunk(&mut self.world, pos, &containers)
                            || containers
                                .iter()
                                .flat_map(|c| &c.items)
                                .any(|i| !self.dynamics.documents.contains(i.properties))
                        {
                            return Err(GameError::Service(
                                "contêiner incompatível com terreno/catálogo; arquivos preservados"
                                    .into(),
                            ));
                        }
                        self.furnace_positions.extend(
                            containers
                                .iter()
                                .filter(|c| c.kind == aetheris_storage::ContainerKind::Furnace)
                                .map(|c| c.position),
                        );
                        let positions: Vec<_> = containers.iter().map(|c| c.position).collect();
                        self.containers.insert(pos, containers);
                        for position in positions {
                            self.refresh_container_topology(position);
                        }
                    }
                    self.containers.retain(|p, _| self.world.contains(*p));
                    self.furnace_positions
                        .retain(|p| self.world.contains(ChunkPos::from_block(p[0], p[2])));
                    self.water.loaded(pos, has_fluids);
                }
                WorldResult::Prepared {
                    pos,
                    revision,
                    packet,
                } => {
                    self.preparing.remove(&pos);
                    if self.world.revision(pos).ok() == Some(revision) {
                        self.wire.insert(pos, (revision, packet));
                    }
                }
                WorldResult::Error { pos, message } => {
                    self.loading.remove(&pos);
                    self.preparing.remove(&pos);
                    self.saving.remove(&pos);
                    self.record_failed_chunk(pos);
                    self.metrics.storage_errors.inc();
                    tracing::error!(x=pos.x,z=pos.z,%message,"{}",self.locale.get("storage_failed"));
                    if pos == self.spawn_chunk() {
                        return Err(GameError::Service(message));
                    }
                    for id in self
                        .players
                        .iter()
                        .filter(|(_, p)| p.pending.contains(&pos) || p.sent.contains(&pos))
                        .map(|(id, _)| *id)
                        .collect::<Vec<_>>()
                    {
                        self.kick(id, "storage_failed");
                    }
                }
            }
        }
        Ok(())
    }
    fn packets(&mut self, id: ConnectionId, bytes: Vec<u8>) {
        if !self.players.contains_key(&id) {
            return;
        }
        if bytes.first() != Some(&0xfe) || bytes.len() < 2 {
            self.metrics.packets_rejected.inc();
            self.kick(id, "invalid_packet");
            return;
        }
        let packets = if bytes[1] == 6 {
            match decode_batch(&bytes[1..]) {
                Ok(p) => p,
                Err(_) => {
                    // Malformed compressed input also spends the per-tick decode budget.
                    self.decoded_bytes = self
                        .decoded_bytes
                        .saturating_add(aetheris_protocol::MAX_DECOMPRESSED);
                    self.metrics.packets_rejected.inc();
                    self.kick(id, "invalid_packet");
                    return;
                }
            }
        } else {
            vec![bytes[1..].to_vec()]
        };
        // Decompression remains bounded at 1 MiB; login ES384/terrain compression are workers.
        self.decoded_bytes = self
            .decoded_bytes
            .saturating_add(packets.iter().map(Vec::len).sum::<usize>());
        for bytes in packets {
            let Some(p) = self.players.get_mut(&id) else {
                break;
            };
            if p.input_tick != self.tick {
                p.input_tick = self.tick;
                p.input_count = 0;
            }
            p.input_count = p.input_count.saturating_add(1);
            if p.input_count > 32 {
                self.kick(id, "overloaded");
                break;
            }
            match game::decode(&bytes) {
                Ok(packet) => self.input(id, packet),
                Err(_) => {
                    self.metrics.packets_rejected.inc();
                    self.kick(id, "invalid_packet");
                    break;
                }
            }
        }
    }
    fn input(&mut self, id: ConnectionId, packet: ClientPacket) {
        self.rs_begin_frame();
        self.input_action(id, packet);
        self.tick_neighbor_updates();
    }
    fn input_action(&mut self, id: ConnectionId, packet: ClientPacket) {
        if self.pending_kicks.contains(&id) {
            return;
        }
        let Some(p) = self.players.get(&id) else {
            return;
        };
        let phase = p.phase;
        if phase == Phase::Spawned
            && p.vitals.health == 0
            && !matches!(
                &packet,
                ClientPacket::Disconnect
                    | ClientPacket::Respawn(_)
                    | ClientPacket::PlayerAction(game::PlayerAction {
                        action: game::PlayerActionKind::SpawnSameDimension,
                        ..
                    })
            )
        {
            return;
        }
        match packet {
            ClientPacket::SignEdit { position, lines } if phase == Phase::Spawned => {
                self.edit_sign(id, position, lines)
            }
            ClientPacket::Disconnect => self.kick(id, "disconnected"),
            ClientPacket::Login(bytes) if phase == Phase::AwaitingLogin => {
                if bytes.len() > 256 * 1024
                    || self
                        .workers
                        .auth
                        .try_send(AuthRequest { id, bytes })
                        .is_err()
                {
                    self.kick(id, "overloaded");
                } else {
                    let p = self.players.get_mut(&id).expect("jogador existe");
                    p.phase = Phase::Authenticating;
                    p.since = self.tick;
                }
            }
            ClientPacket::ChunkRadius(radius) if phase != Phase::AwaitingLogin => {
                if !(1..=64).contains(&radius) {
                    self.kick(id, "invalid_packet");
                    return;
                }
                let radius = (radius as u8).min(self.config.world.view_distance);
                let p = self.players.get_mut(&id).expect("jogador existe");
                p.radius = radius;
                if p.identity.is_some() {
                    p.refresh_view();
                }
                if !self.send(id, game::chunk_radius(radius as i32)) {
                    self.kick(id, "overloaded");
                }
            }
            ClientPacket::Move(movement) if phase == Phase::Spawned => {
                self.move_player(id, movement)
            }
            ClientPacket::RiderJump if phase == Phase::Spawned => self.riding_jump(id),
            ClientPacket::VehicleMove {
                entity,
                position,
                yaw,
            } if phase == Phase::Spawned => {
                self.riding_vehicle_input(id, entity, position, yaw);
            }
            ClientPacket::Chat(text) if phase == Phase::Spawned => self.chat(id, text),
            ClientPacket::Interact { action: 1, target } if phase == Phase::Spawned => {
                if !self.interact_legacy_npc(id, target) && !self.interact_vehicle(id, target) {
                    self.interact_animal(id, target);
                }
            }
            ClientPacket::Interact { action: 3, .. } if phase == Phase::Spawned => {
                self.leave_vehicle(id, false);
                self.dismount(id);
            }
            ClientPacket::Interact { action: 2, target } if phase == Phase::Spawned => {
                if self.interact_legacy_npc(id, target) || self.attack_vehicle(id, target) {
                } else if target >= (1 << 63) {
                    self.attack_mob(id, target);
                } else {
                    self.attack_player(id, ConnectionId(target));
                }
            }
            ClientPacket::DropItem(item) if phase == Phase::Spawned => {
                self.drop_held_item(id, item)
            }
            ClientPacket::EntityEvent {
                entity: 0,
                event: 9,
            } if phase == Phase::Spawned => self.finish_eating(id),
            ClientPacket::Respawn(_) if phase == Phase::Spawned => self.respawn_player(id),
            ClientPacket::Craft(request) if phase == Phase::Spawned => self.craft(id, request),
            ClientPacket::ContainerClose(window)
                if matches!(phase, Phase::Streaming | Phase::Spawned) =>
            {
                let current = self.players[&id].container.as_ref().map(|open| open.window);
                if current == Some(window) || (current.is_none() && window == 0) {
                    self.players.get_mut(&id).expect("jogador existe").workbench = None;
                    self.close_container(id, false);
                    self.resync_inventory(id);
                }
                if !self.send(id, vec![0x2b, window]) {
                    self.kick(id, "overloaded");
                }
            }
            ClientPacket::Break { entity, x, y, z } if phase == Phase::Spawned => {
                if entity != 0 {
                    self.kick(id, "invalid_packet");
                } else {
                    self.break_block(id, x, y, z);
                }
            }
            ClientPacket::FrameDrop { position, item } if phase == Phase::Spawned => {
                self.drop_frame_item(id, position, item);
            }
            ClientPacket::MapInfo(map) if matches!(phase, Phase::Streaming | Phase::Spawned) => {
                self.request_map(id, map);
            }
            ClientPacket::UseItem(use_item) if phase == Phase::Spawned => {
                self.place_block(id, use_item)
            }
            ClientPacket::Equipment { entity, .. } if phase == Phase::Spawned && entity != 0 => {
                if !self.equine_equipment_advisory(id, entity) {
                    self.kick(id, "invalid_packet");
                }
            }
            ClientPacket::Equipment {
                entity,
                item,
                slot,
                selected,
            } if phase == Phase::Spawned => {
                if entity != 0 || selected > 8 || (slot != 255 && !(9..=44).contains(&slot)) {
                    self.kick(id, "invalid_packet");
                    return;
                }
                let mapped = if slot == 255 { None } else { Some(slot - 9) };
                let p = self.players.get_mut(&id).expect("jogador existe");
                let expected =
                    mapped.map_or(ItemStack::default(), |index| p.inventory[index as usize]);
                if item != expected {
                    self.metrics.packets_rejected.inc();
                    self.resync_inventory(id);
                    return;
                }
                let selected = selected as usize;
                if selected != p.selected || mapped != p.hotbar[p.selected] {
                    p.eating = None;
                    p.mining = None;
                    p.using_item = None;
                }
                if let Some(other) = p
                    .hotbar
                    .iter()
                    .position(|entry| mapped.is_some() && *entry == mapped)
                {
                    p.hotbar[other] = p.hotbar[selected];
                }
                p.hotbar[selected] = mapped;
                p.selected = selected;
                self.broadcast_others(id, game::equipment(id.0, expected, mapped, selected as u8));
            }
            ClientPacket::ContainerSlot(slot)
                if matches!(phase, Phase::Streaming | Phase::Spawned) =>
            {
                self.container_slot(id, slot, phase == Phase::Spawned);
            }
            ClientPacket::ArmorEquipment { entity, slots }
                if matches!(phase, Phase::Streaming | Phase::Spawned) =>
            {
                if entity != 0 {
                    if !self.equine_equipment_advisory(id, entity) {
                        self.kick(id, "invalid_packet");
                    }
                } else if slots != self.players[&id].armor {
                    self.metrics.packets_rejected.inc();
                    if !self.send(id, game::armor_equipment(0, &self.players[&id].armor)) {
                        self.kick(id, "overloaded");
                    }
                }
            }
            ClientPacket::PlayerAction(action)
                if matches!(phase, Phase::Streaming | Phase::Spawned) =>
            {
                if action.entity != 0 {
                    self.kick(id, "invalid_packet");
                    return;
                }
                use game::PlayerActionKind::*;
                match action.action {
                    StartSprint if phase == Phase::Spawned => {
                        self.flag(id, game::ENTITY_FLAG_SPRINTING, true)
                    }
                    StopSprint if phase == Phase::Spawned => {
                        self.flag(id, game::ENTITY_FLAG_SPRINTING, false)
                    }
                    StartSneak if phase == Phase::Spawned => {
                        self.leave_vehicle(id, false);
                        self.dismount(id);
                        self.flag(id, game::ENTITY_FLAG_SNEAKING, true)
                    }
                    StopSneak if phase == Phase::Spawned => {
                        self.flag(id, game::ENTITY_FLAG_SNEAKING, false)
                    }
                    SpawnSameDimension
                        if phase == Phase::Spawned && self.players[&id].vitals.health == 0 =>
                    {
                        self.respawn_player(id)
                    }
                    SpawnSameDimension | SpawnNether | Jump => {
                        if action.action == Jump {
                            self.riding_jump(id);
                        }
                        // Avisos não concedem respawn, posição ou velocidade; o owner controla o spawn.
                        tracing::trace!(action = action.action.code(), "player_action_advisory");
                    }
                    StartBreak if phase == Phase::Spawned => {
                        if !(0..128).contains(&action.y)
                            || !(0..=5).contains(&action.face)
                            || !self.action_in_range(id, action.x, action.y as u8, action.z)
                        {
                            self.metrics.packets_rejected.inc();
                        }
                        self.start_mining(id, [action.x, action.y, action.z]);
                    }
                    AbortBreak if phase == Phase::Spawned => {
                        self.players.get_mut(&id).expect("jogador existe").mining = None;
                    }
                    ReleaseItem if phase == Phase::Spawned => self.release_projectile(id),
                    StopBreak | StopSleeping if phase == Phase::Spawned => {
                        tracing::trace!(action = action.action.code(), "player_action_advisory");
                    }
                    _ => {
                        self.metrics.packets_rejected.inc();
                        self.kick(id, "unsupported_packet");
                    }
                }
            }
            ClientPacket::PlayerInput(input) if phase == Phase::Spawned => {
                if input.reserved_flags != 0 {
                    self.metrics.packets_rejected.inc();
                    self.kick(id, "unsupported_packet");
                } else {
                    self.vehicle_input(id, input);
                    // Fora de veículos o pacote continua apenas auxiliar.
                    self.riding_input(id, input);
                    // Fora de montaria, PlayerInput não concede deslocamento.
                    tracing::trace!(
                        jumping = input.jumping,
                        sneaking = input.sneaking,
                        "player_input_advisory"
                    );
                }
            }
            ClientPacket::Animate(animation) if phase == Phase::Spawned => {
                if animation.entity != 0
                    || !matches!(
                        animation.action,
                        game::Animation::ARM_SWING | game::Animation::WAKE_UP
                    )
                {
                    self.metrics.packets_rejected.inc();
                    self.kick(id, "unsupported_packet");
                } else {
                    self.broadcast_others(
                        id,
                        game::animation(game::Animation {
                            entity: id.0,
                            ..animation
                        }),
                    );
                }
            }
            ClientPacket::Unsupported(packet_id) => {
                tracing::warn!(
                    connection = id.0,
                    packet_id,
                    "{}",
                    self.locale.get("unsupported_packet")
                );
                self.metrics.packets_rejected.inc();
                self.kick(id, "unsupported_packet");
            }
            _ => self.kick(id, "invalid_state"),
        }
    }
    fn resync_inventory(&mut self, id: ConnectionId) {
        let p = self.players.get(&id).expect("jogador existe");
        let packets = vec![
            game::inventory_with_hotbar(&p.inventory, &p.hotbar),
            game::equipment(0, p.held_item(), p.hotbar[p.selected], p.selected as u8),
        ];
        if !self.send_many(id, packets) {
            self.kick(id, "overloaded");
        }
    }
    fn container_slot(&mut self, id: ConnectionId, slot: game::ContainerSlot, spawned: bool) {
        if spawned && self.conservative_slot(id, slot) {
            return;
        }
        if spawned && !self.authorize_slot(id, slot) {
            self.metrics.packets_rejected.inc();
            let armor = self.players[&id].armor;
            self.resync_inventory(id);
            if slot.window == 0x78
                && self.players.contains_key(&id)
                && !self.send(id, game::armor_equipment(0, &armor))
            {
                self.kick(id, "overloaded");
            }
            return;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        let authoritative = match slot.window {
            0x7a => {
                // O cliente espelha links (índice de rede +9, hint da hotbar).
                // Esta janela não cria itens nem altera o mapeamento autoritativo.
                let mapped = match slot.slot {
                    9..=44 => Some(Some((slot.slot - 9) as u8)),
                    u16::MAX => Some(None),
                    _ => None,
                };
                let matches = mapped.is_some_and(|mapped| {
                    p.hotbar.get(slot.hotbar_hint as usize) == Some(&mapped)
                        && mapped.map_or(ItemStack::default(), |index| p.inventory[index as usize])
                            == slot.item
                });
                if !matches {
                    self.metrics.packets_rejected.inc();
                    self.resync_inventory(id);
                }
                return;
            }
            0 if slot.slot < 36 => {
                let allowed = catalog::allowed(slot.item);
                if spawned
                    && allowed
                    && (!p.survival || p.inventory[slot.slot as usize] == slot.item)
                {
                    p.inventory[slot.slot as usize] = slot.item;
                    if p.hotbar[p.selected] == Some(slot.slot as u8) {
                        let packet = game::equipment(
                            id.0,
                            p.held_item(),
                            p.hotbar[p.selected],
                            p.selected as u8,
                        );
                        self.broadcast_others(id, packet);
                    }
                    return;
                }
                p.inventory[slot.slot as usize]
            }
            0x78 if slot.slot < 4 => {
                let allowed = slot.item == ItemStack::default()
                    || (catalog::allowed(slot.item)
                        && catalog::armor_slot(slot.item.id) == Some(slot.slot as usize));
                if spawned && allowed && (!p.survival || p.armor[slot.slot as usize] == slot.item) {
                    p.armor[slot.slot as usize] = slot.item;
                    let armor = p.armor;
                    self.broadcast_others(id, game::armor_equipment(id.0, &armor));
                    if !self.send(id, game::armor_equipment(0, &armor)) {
                        self.kick(id, "overloaded");
                    }
                    return;
                }
                p.armor[slot.slot as usize]
            }
            _ => {
                self.metrics.packets_rejected.inc();
                self.kick(id, "invalid_packet");
                return;
            }
        };
        self.metrics.packets_rejected.inc();
        if !self.send(
            id,
            game::container_slot(game::ContainerSlot {
                item: authoritative,
                ..slot
            }),
        ) {
            self.kick(id, "overloaded");
        }
    }
    fn stream(&mut self) {
        let ids: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| matches!(p.phase, Phase::Streaming | Phase::Spawned))
            .map(|(id, _)| *id)
            .collect();
        for id in ids {
            if self.stream_pistons(id) {
                continue;
            }
            for _ in 0..self.config.world.chunks_per_tick {
                let Some(pos) = self
                    .players
                    .get(&id)
                    .and_then(|p| p.pending.front())
                    .copied()
                else {
                    break;
                };
                if self.blocked.contains(&pos) {
                    self.kick(id, "storage_failed");
                    break;
                }
                if !self.world.contains(pos) {
                    self.request_load(pos);
                    break;
                }
                let revision = self.world.revision(pos).expect("residente");
                let Some(packet) = self
                    .wire
                    .get(&pos)
                    .filter(|(r, _)| *r == revision)
                    .map(|(_, p)| p.clone())
                else {
                    self.request_wire(pos);
                    break;
                };
                if !self.queue(id, packet) {
                    break;
                }
                let p = self.players.get_mut(&id).expect("jogador existe");
                p.pending.pop_front();
                p.sent.insert(pos);
                self.stream_containers(id, pos);
                self.players.get_mut(&id).unwrap().piston_stream = Some((pos, 0));
                if self.stream_pistons(id) {
                    break;
                }
            }
            if self.players.get(&id).is_some_and(|p| {
                p.phase == Phase::Streaming && p.pending.is_empty() && p.piston_stream.is_none()
            }) {
                self.spawn(id);
            }
        }
    }
    fn spawn(&mut self, id: ConnectionId) {
        let p = self.players.get(&id).expect("jogador existe");
        let identity = p.identity.clone().expect("spawn requer identidade");
        let position = p.position;
        let existing: Vec<_> = self
            .players
            .iter()
            .filter(|(other, p)| **other != id && p.phase == Phase::Spawned)
            .map(|(other, p)| {
                (
                    *other,
                    p.identity.clone().expect("spawn requer identidade"),
                    p.position,
                    p.flags,
                    p.armor,
                )
            })
            .collect();
        let list = Arc::<[u8]>::from(
            game::player_list(
                identity.uuid.as_bytes(),
                id.0,
                &identity.name,
                &identity.skin_id,
                &identity.skin,
            )
            .expect("identidade limitada"),
        );
        let add = Arc::<[u8]>::from(
            game::add_player(identity.uuid.as_bytes(), id.0, &identity.name, position)
                .expect("identidade limitada"),
        );
        let mut packets = vec![
            (id, Arc::<[u8]>::from(game::entity_flags(0, 0))),
            (id, Arc::<[u8]>::from(game::play_status(3))),
            (id, list.clone()),
        ];
        if p.survival && p.vitals.health == 0 {
            packets.push((id, Arc::from(game::respawn(position))));
        }
        for (other, who, where_, flags, armor) in existing {
            packets.push((other, list.clone()));
            packets.push((other, add.clone()));
            packets.push((
                id,
                Arc::from(
                    game::player_list(
                        who.uuid.as_bytes(),
                        other.0,
                        &who.name,
                        &who.skin_id,
                        &who.skin,
                    )
                    .expect("identidade limitada"),
                ),
            ));
            packets.push((
                id,
                Arc::from(
                    game::add_player(who.uuid.as_bytes(), other.0, &who.name, where_)
                        .expect("identidade limitada"),
                ),
            ));
            packets.push((id, Arc::from(game::entity_flags(other.0, flags))));
            packets.push((id, Arc::from(game::armor_equipment(other.0, &armor))));
        }
        let Some(packets) = packets
            .into_iter()
            .map(|(id, p)| self.resolve_packet(p).map(|p| (id, p)))
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let bytes: usize = packets.iter().map(|(_, packet)| packet.len()).sum();
        if self.output.len() + packets.len() > OUTPUT_MESSAGES
            || self.output_bytes + bytes > OUTPUT_BYTES
        {
            return;
        }
        for (recipient, packet) in packets {
            self.queue_resolved(recipient, packet);
        }
        self.players.get_mut(&id).expect("jogador existe").phase = Phase::Spawned;
        self.sync_weather(id);
        self.sync_effect_properties(id);
        self.sync_experience(id);
        self.send_checked(
            id,
            game::world_time(self.dynamics.time, self.config.gameplay.daylight_cycle),
        );
        if std::mem::replace(
            &mut self
                .players
                .get_mut(&id)
                .expect("spawned player")
                .join_announced,
            true,
        ) {
            return;
        }
        if let Some(p) = self.players.get(&id).and_then(|p| p.identity.as_ref()) {
            let name = p.name.clone();
            let _ = self.wasm_cancelled(
                &GameplayEvent::Native {
                    world: self.active_world_handle(),
                    event: aetheris_plugin_api::native::NativeEvent::Join {
                        player: PlayerHandle::new(id.0).expect("conexão"),
                        name: &name,
                    },
                },
                false,
            );
        }
        let report = self.events.join.dispatch(&mut PlayerJoinEvent {
            player: id.0,
            name: identity.name,
        });
        self.report(report);
    }
    fn correction(&mut self, id: ConnectionId) {
        let Some(p) = self.players.get_mut(&id) else {
            return;
        };
        if p.last_correction
            .is_some_and(|last| self.now.saturating_duration_since(last) < CORRECTION_INTERVAL)
        {
            return;
        }
        p.last_correction = Some(self.now);
        if let Some(p) = self.players.get(&id) {
            let mut position = p.position;
            position.y += EYE_HEIGHT;
            let m = Movement {
                entity: 0,
                position,
                yaw: p.rotation[0],
                body_yaw: p.rotation[1],
                pitch: p.rotation[2],
                mode: 1,
                on_ground: false,
            };
            if !self.send(id, game::movement(m)) {
                self.kick(id, "overloaded");
            } else {
                self.metrics.movement_corrections.inc();
            }
        }
    }
    fn flag(&mut self, id: ConnectionId, mask: u8, value: bool) {
        let p = self.players.get_mut(&id).expect("jogador existe");
        let flags = if value {
            p.flags | mask
        } else {
            p.flags & !mask
        };
        if flags == p.flags {
            return;
        }
        p.flags = flags;
        let flags = flags
            | if p.effects.iter().any(|e| e.id == 14) {
                1 << 5
            } else {
                0
            }
            | u8::from(p.fire_ticks > 0);
        self.broadcast_others(id, game::entity_flags(id.0, flags));
        if !self.send(id, game::entity_flags(0, flags)) {
            self.kick(id, "overloaded");
        }
    }
    fn broadcast_others(&mut self, id: ConnectionId, packet: Vec<u8>) {
        let observers: Vec<_> = self
            .players
            .iter()
            .filter(|(other, p)| **other != id && p.phase == Phase::Spawned)
            .map(|(other, _)| *other)
            .collect();
        for other in observers {
            if !self.send(other, packet.clone()) {
                self.kick(other, "overloaded");
            }
        }
    }
    fn collision_free(&mut self, position: Position) -> bool {
        if !position.valid() || !(1.0..=125.0).contains(&position.y) {
            return false;
        }
        for x in [
            (position.x - 0.3 + COLLISION_EPSILON).floor() as i32,
            (position.x + 0.3 - COLLISION_EPSILON).floor() as i32,
        ] {
            for z in [
                (position.z - 0.3 + COLLISION_EPSILON).floor() as i32,
                (position.z + 0.3 - COLLISION_EPSILON).floor() as i32,
            ] {
                for y in ((position.y + COLLISION_EPSILON).floor() as u8).saturating_sub(1)
                    ..=(position.y + 1.8 - COLLISION_EPSILON).floor() as u8
                {
                    if self.world.collides_at(
                        [x, i32::from(y), z],
                        [
                            position.x - 0.3 + COLLISION_EPSILON,
                            position.y + COLLISION_EPSILON,
                            position.z - 0.3 + COLLISION_EPSILON,
                        ],
                        [
                            position.x + 0.3 - COLLISION_EPSILON,
                            position.y + 1.8 - COLLISION_EPSILON,
                            position.z + 0.3 - COLLISION_EPSILON,
                        ],
                    ) != Some(false)
                    {
                        return false;
                    }
                }
            }
        }
        true
    }
    fn clear_segment(&mut self, from: Position, to: Position) -> bool {
        if !to.valid() {
            return false;
        }
        let delta = [
            (to.x - from.x).abs(),
            (to.y - from.y).abs(),
            (to.z - from.z).abs(),
        ];
        let steps = (delta.into_iter().fold(0.0_f32, f32::max) / 0.25)
            .ceil()
            .max(1.0) as usize;
        if steps > 512 {
            return false;
        }
        (1..=steps).all(|step| {
            let fraction = step as f32 / steps as f32;
            self.collision_free(Position {
                x: from.x + (to.x - from.x) * fraction,
                y: from.y + (to.y - from.y) * fraction,
                z: from.z + (to.z - from.z) * fraction,
            })
        })
    }
    fn clear_path(&mut self, from: Position, to: Position) -> bool {
        if self.clear_segment(from, to) {
            return true;
        }
        if from.y == to.y {
            return false;
        }
        // O cliente resolve subida/queda por eixos; a diagonal pode atravessar
        // o canto do degrau mesmo quando a trajetória resolvida é inteiramente livre.
        let via = if to.y > from.y {
            Position { y: to.y, ..from }
        } else {
            Position { y: from.y, ..to }
        };
        self.clear_segment(from, via) && self.clear_segment(via, to)
    }
    fn movement_cost(from: Position, to: Position) -> (f64, f64) {
        let dx = f64::from(to.x) - f64::from(from.x);
        let dz = f64::from(to.z) - f64::from(from.z);
        (
            (dx * dx + dz * dz).sqrt(),
            (f64::from(to.y) - f64::from(from.y)).abs(),
        )
    }
    fn enchanted_movement_cost(
        &self,
        id: ConnectionId,
        from: Position,
        to: Position,
    ) -> (f64, f64) {
        let (horizontal, vertical) = Self::movement_cost(from, to);
        let p = &self.players[&id];
        let water = p.survival
            && self
                .world
                .resident_block([
                    from.x.floor() as i32,
                    from.y.floor() as i32,
                    from.z.floor() as i32,
                ])
                .is_some_and(aetheris_world::water::is_water);
        let factor = if water {
            let level = f64::from(p.armor[3].enchantments[7].min(3));
            let ground = self
                .world
                .resident_block([
                    from.x.floor() as i32,
                    (from.y - 0.05).floor() as i32,
                    from.z.floor() as i32,
                ])
                .is_some_and(|b| b.id != 0 && !aetheris_world::water::is_water(b));
            0.2 + (0.546 - 0.2) * level / 3.0 * if ground { 1.0 } else { 0.5 }
        } else {
            1.0
        };
        (horizontal / factor, vertical)
    }
    fn fluid_movement_cost(&self, id: ConnectionId, from: Position, to: Position) -> (f64, f64) {
        let (horizontal, vertical) = Self::movement_cost(from, to);
        if !self.players[&id].survival {
            return (horizontal, vertical);
        }
        let a = self
            .world
            .medium_contact([from.x, from.y, from.z], 0.6, 1.8);
        let b = self.world.medium_contact([to.x, to.y, to.z], 0.6, 1.8);
        let enchanted = self.enchanted_movement_cost(id, from, to).0;
        let level = f64::from(self.players[&id].armor[3].enchantments[7].min(3));
        let boost = if level > 0. && horizontal > 0.0 && enchanted > 0.0 {
            (horizontal / enchanted / 0.2).clamp(1.0, 1.0 + 1.73 * level / 3.0)
        } else {
            1.0
        };
        let (h, v) = if a.web || b.web {
            (1.5, 1.5)
        } else if a.climbable || b.climbable {
            (3.0, 3.2)
        } else if a.lava || b.lava {
            (2.0, 2.4)
        } else if a.water || b.water {
            (5.6 * boost, 4.0)
        } else {
            return (horizontal, vertical);
        };
        (
            horizontal * (self.config.gameplay.horizontal_speed / h).max(1.0),
            vertical * (self.config.gameplay.vertical_speed / v).max(1.0),
        )
    }
    fn move_player(&mut self, id: ConnectionId, m: Movement) {
        if self.riding_movement(id, m) {
            return;
        }
        if self.players[&id].riding.is_some() {
            if m.entity != 0 || !matches!(m.mode, 0..=2) {
                self.correction(id);
                return;
            }
            self.vehicle_look(id, m.yaw, m.pitch);
            return;
        }
        let mut to = m.position;
        to.y -= EYE_HEIGHT;
        let p = self.players.get_mut(&id).expect("jogador existe");
        let from = p.position;
        if m.entity == 0
            && matches!(m.mode, 1 | 2)
            && from.distance_squared(to) <= POSITION_ACK_TOLERANCE.powi(2)
        {
            // Confirmação da correção não solicita outro teleporte nem muda a posição.
            return;
        }
        p.horizontal.refill(self.now);
        p.vertical.refill(self.now);
        let (horizontal, vertical) = self.fluid_movement_cost(id, from, to);
        let p = &self.players[&id];
        if m.entity != 0
            || m.mode != 0
            || !p.horizontal.permits(horizontal)
            || !p.vertical.permits(vertical)
            || !self.survival_movement_allowed(id, to)
            || !self.clear_path(from, to)
        {
            self.correction(id);
            return;
        }
        let mut event = PlayerMoveEvent {
            player: id.0,
            from,
            to,
            cancelled: false,
        };
        let report = self.events.movement.dispatch(&mut event);
        self.report(report);
        event.cancelled = self.wasm_cancelled(
            &GameplayEvent::Move {
                player: PlayerHandle::new(id.0).expect("ConnectionId não zero"),
                position: [event.to.x, event.to.y, event.to.z],
            },
            event.cancelled,
        );
        let (horizontal, vertical) = self.fluid_movement_cost(id, from, event.to);
        let p = self.players.get(&id).expect("jogador existe");
        if event.cancelled
            || !p.horizontal.permits(horizontal)
            || !p.vertical.permits(vertical)
            || !self.survival_movement_allowed(id, event.to)
            || !self.clear_path(from, event.to)
        {
            self.correction(id);
            return;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        let old = p.center();
        p.position = event.to;
        p.rotation = [m.yaw, m.body_yaw, m.pitch];
        p.horizontal.spend(horizontal);
        p.vertical.spend(vertical);
        if p.center() != old {
            p.refresh_view();
        }
        self.survival_moved(id, from, event.to);
        let observers: Vec<_> = self
            .players
            .iter()
            .filter(|(other, p)| **other != id && p.phase == Phase::Spawned)
            .map(|(id, _)| *id)
            .collect();
        let mut position = self.players[&id].position;
        position.y += EYE_HEIGHT;
        let update = game::movement(Movement {
            entity: id.0,
            position,
            ..m
        });
        for other in observers {
            if !self.send(other, update.clone()) {
                self.kick(other, "overloaded");
            }
        }
    }
    fn chat(&mut self, id: ConnectionId, text: String) {
        let p = self.players.get_mut(&id).expect("jogador existe");
        if p.last_chat != 0 && self.tick.saturating_sub(p.last_chat) < 10 {
            return;
        }
        p.last_chat = self.tick;
        if let Some(line) = text.strip_prefix('/') {
            let Ok(invocation) = aetheris_plugin_api::commands::Invocation::parse(line) else {
                self.reply(id, "Comando inválido");
                return;
            };
            let command = invocation.name;
            let mut event = PlayerCommandEvent {
                player: id.0,
                command: command.clone(),
                cancelled: false,
            };
            let report = self.events.command.dispatch(&mut event);
            self.report(report);
            event.cancelled = self.wasm_cancelled(
                &GameplayEvent::Command {
                    player: PlayerHandle::new(id.0).expect("ConnectionId não zero"),
                    command: &event.command,
                },
                event.cancelled,
            );
            if !event.cancelled && self.commands.len() < 32 {
                self.commands.push_back(PlayerCommand {
                    sender: id,
                    name: event.command,
                    args: invocation.args,
                });
            }
            return;
        }
        let name = p
            .identity
            .as_ref()
            .expect("spawn requer identidade")
            .name
            .clone();
        let mut event = PlayerChatEvent {
            player: id.0,
            message: text,
            cancelled: false,
        };
        let report = self.events.chat.dispatch(&mut event);
        self.report(report);
        event.cancelled = self.wasm_cancelled(
            &GameplayEvent::Chat {
                player: PlayerHandle::new(id.0).expect("ConnectionId não zero"),
                message: &event.message,
            },
            event.cancelled,
        );
        if !event.cancelled
            && !event.message.is_empty()
            && event.message.len() <= 256
            && !event.message.chars().any(char::is_control)
        {
            if self.console_chat {
                tracing::info!(
                    target: "aetheris_chat",
                    chat_player = %name,
                    chat_world = %self.active_realm,
                    chat_message = %event.message,
                    "player_chat"
                );
            }
            self.broadcast(
                game::text(&format!("<{name}> {}", event.message)).expect("chat limitado"),
            );
        }
    }
    fn action_allowed(&mut self, id: ConnectionId, x: i32, y: u8, z: i32) -> bool {
        if self.piston_motion_busy([x, i32::from(y), z]) || !self.action_in_range(id, x, y, z) {
            return false;
        }
        let p = self.players.get_mut(&id).expect("jogador existe");
        p.actions.refill(self.now);
        p.actions.spend(1.0)
    }
    fn action_in_range(&self, id: ConnectionId, x: i32, y: u8, z: i32) -> bool {
        let p = self.players.get(&id).expect("jogador existe");
        let center = Position {
            x: x as f32 + 0.5,
            y: y as f32 + 0.5,
            z: z as f32 + 0.5,
        };
        y < 128
            && p.position.distance_squared(center) <= 36.0
            && p.sent.contains(&ChunkPos::from_block(x, z))
    }
    fn restore_block(&mut self, id: ConnectionId, x: i32, y: u8, z: i32) {
        if let Ok(block) = self.world.block(x, y, z) {
            let block = self.piston_visual_block([x, i32::from(y), z], block);
            if !self.send(id, game::update_block(x, y, z, block.id, block.data)) {
                self.pending_kicks.insert(id);
            } else {
                self.metrics.block_corrections.inc();
            }
        }
    }
    fn publish_block(&mut self, x: i32, y: u8, z: i32, block: Block, broken: Option<Block>) {
        if broken.is_some_and(|b| matches!(b.id, 63 | 68)) {
            for p in self.players.values_mut() {
                if p.sign_editor
                    .is_some_and(|(at, _)| at == [x, i32::from(y), z])
                {
                    p.sign_editor = None;
                }
            }
        }
        let tiles = self.dynamics.legacy.tiles.len();
        self.dynamics
            .legacy
            .tiles
            .retain(|t| t.position != [x, i32::from(y), z] || t.block == block.id);
        self.dynamics.dirty |= tiles != self.dynamics.legacy.tiles.len();
        let count = self.dynamics.signs.len();
        self.dynamics
            .signs
            .retain(|s| s.position != [x, i32::from(y), z] || s.block == block.id);
        self.dynamics.dirty |= self.dynamics.signs.len() != count;
        self.schedule_fluid_change(x, y, z, block, broken);
        self.publish_block_packets(x, y, z, block, broken);
    }
    fn schedule_fluid_change(
        &mut self,
        x: i32,
        y: u8,
        z: i32,
        block: Block,
        broken: Option<Block>,
    ) {
        let nearby_water = block.id == 51
            || aetheris_world::water::is_fluid(block)
            || broken.is_some_and(aetheris_world::water::is_fluid)
            || [
                (0, 0, 0),
                (-1, 0, 0),
                (1, 0, 0),
                (0, 0, -1),
                (0, 0, 1),
                (0, -1, 0),
                (0, 1, 0),
            ]
            .into_iter()
            .any(|(dx, dy, dz)| {
                let (Some(x), Some(z)) = (x.checked_add(dx), z.checked_add(dz)) else {
                    return false;
                };
                let y = i32::from(y) + dy;
                (0..128).contains(&y)
                    && self
                        .world
                        .block(x, y as u8, z)
                        .is_ok_and(aetheris_world::water::is_fluid)
            });
        if nearby_water {
            self.water.changed((x, y, z), self.tick);
        }
    }
    fn publish_block_packets(
        &mut self,
        x: i32,
        y: u8,
        z: i32,
        block: Block,
        broken: Option<Block>,
    ) {
        let pos = ChunkPos::from_block(x, z);
        let update: Arc<[u8]> = Arc::from(game::update_block(x, y, z, block.id, block.data));
        // Dois pacotes pequenos e limitados compartilham uma confirmação RakNet.
        // Compressão de chunks permanece no worker; aqui o payload é menor que 64 bytes.
        let effect: Arc<[u8]> = broken.map_or_else(
            || update.clone(),
            |old| {
                Arc::from(
                    aetheris_protocol::encode_batch(&[
                        &update,
                        &game::block_break_effect(x, y, z, old.id, old.data),
                    ])
                    .expect("dois pacotes pequenos válidos"),
                )
            },
        );
        let recipients: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| {
                matches!(p.phase, Phase::Streaming | Phase::Spawned) && p.sent.contains(&pos)
            })
            .map(|(id, p)| (*id, p.phase == Phase::Spawned))
            .collect();
        for (id, spawned) in recipients {
            if !self.queue(
                id,
                if spawned {
                    effect.clone()
                } else {
                    update.clone()
                },
            ) {
                self.pending_kicks.insert(id);
            }
        }
    }
    fn break_block(&mut self, id: ConnectionId, x: i32, y: u8, z: i32) {
        if y == 0 || !self.action_allowed(id, x, y, z) {
            self.restore_block(id, x, y, z);
            return;
        }
        let Ok(block) = self.world.block(x, y, z) else {
            return;
        };
        if block.id == 0 || block.id == 7 {
            return;
        }
        let mut event = BlockBreakEvent {
            player: id.0,
            position: [x, y as i32, z],
            cancelled: false,
        };
        let report = self.events.block_break.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled = self.wasm_cancelled(
            &GameplayEvent::BlockBreak {
                player: PlayerHandle::new(id.0).expect("ConnectionId não zero"),
                position: [x, y as i32, z],
            },
            event.cancelled,
        );
        if event.cancelled {
            self.restore_block(id, x, y, z);
            return;
        }
        let Some(next) = self.prepare_break(id, [x, i32::from(y), z], block) else {
            self.restore_block(id, x, y, z);
            return;
        };
        if self.finish_redstone_break(id, [x, i32::from(y), z], block, next) {
            return;
        }
        let inventory_changed = self.players[&id].inventory != next;
        let drops = self.break_drops(id, [x, i32::from(y), z], block);
        let replacement = if block.id == 79
            && self.players[&id].survival
            && self.players[&id].held_item().enchantments[16] == 0
        {
            Block { id: 8, data: 0 }
        } else {
            Block::default()
        };
        if self.world.set_block(x, y, z, replacement).is_ok() {
            self.players.get_mut(&id).expect("jogador existe").inventory = next;
            self.players.get_mut(&id).expect("jogador existe").mining = None;
            self.remove_container([x, i32::from(y), z]);
            for drop in drops {
                let _ = self.spawn_item(
                    drop,
                    Position {
                        x: x as f32 + 0.5,
                        y: y as f32 + 0.25,
                        z: z as f32 + 0.5,
                    },
                );
            }
            if inventory_changed {
                self.checkpoint_inventory(id);
                self.resync_inventory(id);
            }
            self.wire.remove(&ChunkPos::from_block(x, z));
            self.publish_block(x, y, z, replacement, Some(block));
        }
    }
    fn place_block(&mut self, id: ConnectionId, use_item: game::BlockUse) {
        if use_item.face != 255 && !(0..128).contains(&use_item.y) {
            return;
        }
        let p = self.players.get(&id).expect("jogador existe");
        let expected = p.held_item();
        let placement_yaw = p.rotation[0];
        if use_item.item.identity() != expected.identity() || use_item.slot != p.selected as i32 {
            self.kick(id, "invalid_packet");
            return;
        }
        if self.use_portal_item(id, use_item) {
            return;
        }
        if self.use_item_frame(id, use_item) {
            return;
        }
        if self.use_cauldron(id, use_item) {
            return;
        }
        let p = &self.players[&id];
        let sneaking = p.flags & game::ENTITY_FLAG_SNEAKING != 0;
        if expected.id == 383
            && use_item.face <= 5
            && self.use_spawn_egg(
                id,
                Position {
                    x: use_item.x as f32 + 0.5,
                    y: use_item.y as f32 + 1.0,
                    z: use_item.z as f32 + 0.5,
                },
            )
        {
            return;
        }
        if use_item.face == 255 && self.use_fishing_rod(id) {
            return;
        }
        if use_item.face == 255 && self.start_projectile(id) {
            return;
        }
        if use_item.face == 255 && self.start_eating(id) {
            return;
        }
        if use_item.face <= 5
            && !sneaking
            && self.open_container(id, [use_item.x, use_item.y, use_item.z])
        {
            return;
        }
        if use_item.face <= 5
            && !sneaking
            && self.use_redstone(id, [use_item.x, use_item.y, use_item.z])
        {
            return;
        }
        if use_item.face <= 5
            && !sneaking
            && self
                .world
                .block(use_item.x, use_item.y as u8, use_item.z)
                .is_ok_and(|b| b.id == 58)
            && self.action_allowed(id, use_item.x, use_item.y as u8, use_item.z)
        {
            self.players.get_mut(&id).expect("jogador existe").workbench =
                Some([use_item.x, use_item.y, use_item.z]);
            return;
        }
        if self.use_document(id, expected) {
            return;
        }
        if self.use_snow(id, use_item) {
            return;
        }
        if self.use_agriculture(id, use_item) {
            return;
        }
        if self.place_vehicle(id, use_item, expected) {
            return;
        }
        if expected.id == 325 && matches!(expected.data, 0 | 8 | 10) && use_item.face <= 5 {
            self.water_bucket(id, use_item, expected);
            return;
        }
        let Some(mut placed) = catalog::block(expected).filter(|b| {
            matches!(b.id, 63 | 68 | 118)
                || aetheris_world::blocks::simple_placement(b.id)
                || aetheris_world::redstone::tracked(b.id)
                || aetheris_storage::ContainerKind::from_block(b.id).is_some()
        }) else {
            let p = self.players.get_mut(&id).expect("jogador existe");
            p.actions.refill(self.now);
            if p.actions.spend(1.0) {
                if !self.send(
                    id,
                    game::text(self.locale.get("item_use_pending")).expect("mensagem limitada"),
                ) {
                    self.kick(id, "overloaded");
                    return;
                }
                self.resync_inventory(id);
                if (0..128).contains(&use_item.y) && use_item.face <= 5 {
                    self.restore_block(id, use_item.x, use_item.y as u8, use_item.z);
                    let (dx, dy, dz) = match use_item.face {
                        0 => (0, -1, 0),
                        1 => (0, 1, 0),
                        2 => (0, 0, -1),
                        3 => (0, 0, 1),
                        4 => (-1, 0, 0),
                        _ => (1, 0, 0),
                    };
                    if let (Some(x), Some(z)) =
                        (use_item.x.checked_add(dx), use_item.z.checked_add(dz))
                    {
                        let y = use_item.y + dy;
                        if (0..128).contains(&y) {
                            self.restore_block(id, x, y as u8, z);
                        }
                    }
                }
            }
            return;
        };
        if use_item.face == 255 {
            return;
        }
        if matches!(placed.id, 23 | 54 | 146 | 61 | 125 | 154) {
            let direction = ((placement_yaw.rem_euclid(360.0) / 90.0 + 0.5).floor() as usize) % 4;
            placed.data = [2, 5, 3, 4][direction];
        }
        if placed.id == 63 {
            if use_item.face == 0 || self.dynamics.signs.len() >= 4096 {
                return;
            }
            if use_item.face >= 2 {
                placed.id = 68;
                placed.data = use_item.face;
            } else {
                placed.data = (((placement_yaw + 180.).rem_euclid(360.) / 22.5).round() as u8) & 15;
            }
        }
        if placed.id == 69 {
            placed.data = match use_item.face {
                0 => 0,
                1 => 5,
                2 => 4,
                3 => 3,
                4 => 2,
                5 => 1,
                _ => 0,
            };
        }
        if placed.id == 145 {
            placed.data = (expected.data as u8 & 12)
                | ((placement_yaw.rem_euclid(360.0) / 90.0).round() as u8 & 3);
        }
        if placed.id == 154 {
            placed.data = match use_item.face {
                2 => 3,
                3 => 2,
                4 => 5,
                5 => 4,
                _ => 0,
            };
        }
        if matches!(placed.id, 23 | 125) {
            let pitch = self.players[&id].rotation[2];
            if pitch > 60.0 {
                placed.data = 1;
            } else if pitch < -60.0 {
                placed.data = 0;
            }
        }
        if matches!(placed.id, 17 | 162) {
            placed.data |= match use_item.face {
                2 | 3 => 8,
                4 | 5 => 4,
                _ => 0,
            };
        }
        if placed.id == 170 || (placed.id == 155 && placed.data == 2) {
            placed.data = match use_item.face {
                2 | 3 => {
                    if placed.id == 170 {
                        8
                    } else {
                        4
                    }
                }
                4 | 5 => {
                    if placed.id == 170 {
                        4
                    } else {
                        3
                    }
                }
                _ => {
                    if placed.id == 170 {
                        0
                    } else {
                        2
                    }
                }
            };
        }
        if matches!(placed.id, 18 | 161) {
            placed.data |= 4;
        }
        if matches!(placed.id, 44 | 158 | 182)
            && (use_item.face == 0 || (use_item.face >= 2 && use_item.hit[1] > 0.5))
        {
            placed.data |= 8;
        }
        if matches!(
            placed.id,
            53 | 67 | 108 | 109 | 114 | 128 | 134..=136 | 156 | 163 | 164 | 180
        ) {
            let direction = ((placement_yaw.rem_euclid(360.0) / 90.0 + 0.5).floor() as usize) % 4;
            placed.data = [2, 1, 3, 0][direction]
                | if use_item.face == 0 || (use_item.face >= 2 && use_item.hit[1] > 0.5) {
                    4
                } else {
                    0
                };
        }
        let Some(oriented) = self.redstone_placement(
            placed,
            use_item.face,
            placement_yaw,
            self.players[&id].rotation[2],
        ) else {
            return;
        };
        placed = oriented;
        if placed.id == 19 && placed.data == 1 && self.world.is_nether() {
            placed.data = 0;
        }
        let merged_slab = self
            .world
            .resident_block([use_item.x, use_item.y, use_item.z])
            .is_some_and(|b| {
                matches!(placed.id, 44 | 158 | 182)
                    && b.id == placed.id
                    && b.data & 7 == placed.data & 7
                    && ((use_item.face == 1 && b.data & 8 == 0)
                        || (use_item.face == 0 && b.data & 8 != 0))
            });
        if merged_slab {
            placed.id = match placed.id {
                44 => 43,
                158 => 157,
                _ => 181,
            };
            placed.data &= 7;
        }
        let replacing_plant = self
            .world
            .block(use_item.x, use_item.y as u8, use_item.z)
            .is_ok_and(|b| b.id != 0 && aetheris_world::blocks::replaceable(b.id));
        let (dx, dy, dz) = if replacing_plant || merged_slab {
            (0, 0, 0)
        } else {
            match use_item.face {
                0 => (0, -1, 0),
                1 => (0, 1, 0),
                2 => (0, 0, -1),
                3 => (0, 0, 1),
                4 => (-1, 0, 0),
                5 => (1, 0, 0),
                _ => return,
            }
        };
        if placed.id == 199 {
            placed.data = match use_item.face {
                2 => 1,
                3 => 0,
                4 => 2,
                5 => 3,
                _ => return,
            };
        }
        let Some(x) = use_item.x.checked_add(dx) else {
            return;
        };
        let Some(z) = use_item.z.checked_add(dz) else {
            return;
        };
        let y = use_item.y + dy;
        if !(1..128).contains(&y) {
            return;
        }
        if placed.id == 118 && !self.cauldron_capacity([x, y, z]) {
            return;
        }
        if !self.action_allowed(id, use_item.x, use_item.y as u8, use_item.z) {
            self.restore_block(id, x, y as u8, z);
            return;
        }
        if !merged_slab
            && !self
                .world
                .block(x, y as u8, z)
                .is_ok_and(|b| aetheris_world::blocks::replaceable(b.id))
        {
            self.restore_block(id, x, y as u8, z);
            return;
        }
        if matches!(placed.id, 50 | 63 | 68) && !self.rs_placement_supported([x, y, z], placed) {
            self.restore_block(id, x, y as u8, z);
            return;
        }
        let neighbors = [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]].map(|d| {
            aetheris_world::agriculture::offset([x, y, z], d)
                .and_then(|q| self.world.resident_block(q))
        });
        if self.players.values().any(|p| {
            p.phase == Phase::Spawned
                && aetheris_world::blocks::connected_shapes(placed, neighbors, |lo, hi| {
                    let min = [
                        p.position.x - 0.3 + COLLISION_EPSILON - x as f32,
                        p.position.y + COLLISION_EPSILON - y as f32,
                        p.position.z - 0.3 + COLLISION_EPSILON - z as f32,
                    ];
                    let max = [
                        p.position.x + 0.3 - COLLISION_EPSILON - x as f32,
                        p.position.y + 1.8 - COLLISION_EPSILON - y as f32,
                        p.position.z + 0.3 - COLLISION_EPSILON - z as f32,
                    ];
                    (0..3).all(|i| min[i] < hi[i] && max[i] > lo[i])
                })
        }) {
            self.restore_block(id, x, y as u8, z);
            return;
        }
        if aetheris_storage::ContainerKind::from_block(placed.id).is_some()
            && (!self.container_capacity([x, y, z])
                || (matches!(placed.id, 54 | 146)
                    && !self.chest_placement_valid([x, y, z], placed.id)))
        {
            self.restore_block(id, x, y as u8, z);
            return;
        }
        let mut event = BlockPlaceEvent {
            player: id.0,
            position: [x, y, z],
            block: placed.id,
            cancelled: false,
        };
        let report = self.events.block_place.dispatch(&mut event);
        event.cancelled |= !report.failures.is_empty();
        self.report(report);
        event.cancelled = self.wasm_cancelled(
            &GameplayEvent::BlockPlace {
                player: PlayerHandle::new(id.0).expect("ConnectionId não zero"),
                position: [x, y, z],
                block: placed.id,
            },
            event.cancelled,
        );
        if event.cancelled {
            self.restore_block(id, x, y as u8, z);
            return;
        }
        let Some(next) = self.prepare_place(id) else {
            self.restore_block(id, x, y as u8, z);
            self.resync_inventory(id);
            return;
        };
        if self.finish_redstone_placement(id, [x, y, z], placed, next) {
            return;
        }
        if self.world.set_block(x, y as u8, z, placed).is_ok() {
            self.players.get_mut(&id).expect("jogador existe").inventory = next;
            if self.players[&id].survival {
                self.checkpoint_inventory(id);
                self.resync_inventory(id);
            }
            self.wire.remove(&ChunkPos::from_block(x, z));
            self.publish_block(x, y as u8, z, placed, None);
            if placed.id == 118 {
                self.add_cauldron([x, y, z]);
            }
            if matches!(placed.id, 63 | 68) {
                self.dynamics.signs.push(aetheris_storage::StoredSign {
                    position: [x, y, z],
                    block: placed.id,
                    lines: Default::default(),
                });
                self.dynamics.dirty = true;
                self.players.get_mut(&id).unwrap().sign_editor =
                    Some(([x, y, z], self.tick.saturating_add(1200)));
                self.publish_container_tile([x, y, z]);
            }
            if aetheris_storage::ContainerKind::from_block(placed.id).is_some() {
                self.add_container(
                    [x, y, z],
                    aetheris_storage::ContainerKind::from_block(placed.id).expect("tipo validado"),
                );
            }
        }
    }
    fn step_lighting(&mut self) {
        self.world
            .step_lighting(aetheris_world::lighting::WORK_PER_TICK);
        if self.tick.is_multiple_of(20) {
            for pos in self.world.take_light_updates() {
                self.wire.remove(&pos);
                for p in self.players.values_mut() {
                    if p.sent.contains(&pos) {
                        p.light_refresh.insert(pos);
                    }
                }
            }
        }
        // Lighting refreshes must not keep the initial login stream nonempty.
        // Retain them separately until spawn, then use the bounded chunk sender.
        for p in self
            .players
            .values_mut()
            .filter(|p| p.phase == Phase::Spawned)
        {
            for pos in std::mem::take(&mut p.light_refresh) {
                if p.sent.contains(&pos) && !p.pending.contains(&pos) {
                    p.pending.push_back(pos);
                }
            }
        }
    }
    fn step_water(&mut self) {
        self.tick_historical_blocks();
        self.water.set_difficulty(self.world_difficulty());
        let historical_holds: BTreeSet<_> = self
            .dynamics
            .scheduled_ticks
            .iter()
            .map(|t| t.position)
            .collect();
        for ((x, y, z), old, block) in self.water.proposals(&mut self.world, self.tick) {
            if historical_holds.contains(&[x, i32::from(y), z]) {
                continue;
            }
            if self.world.resident_block([x, i32::from(y), z]) != Some(old) {
                continue;
            }
            let crop = matches!(
                old.id,
                59 | 78 | 83 | 104 | 105 | 115 | 127 | 141 | 142 | 244 | 31 | 32 | 37..=40
            );
            let burning = old.id == 51
                || block.id == 51
                || (block.id == 0 && aetheris_world::fire::flammability(old.id).1 > 0);
            let applied = if burning && old.id == 46 {
                self.rs_prime_tnt_with_cause(
                    [x, i32::from(y), z],
                    aetheris_plugin_api::block_updates::BlockUpdateCause::Fire,
                )
            } else if !burning && self.redstone_washable(old.id) {
                self.wash_redstone([x, i32::from(y), z], old, block)
            } else if !burning && crop {
                self.wash_plant([x, i32::from(y), z], old, block)
            } else {
                let cause = if burning {
                    aetheris_plugin_api::block_updates::BlockUpdateCause::Fire
                } else if matches!(old.id, 10 | 11 | 51)
                    || matches!(block.id, 10 | 11 | 51)
                    || matches!(block.id, 1 | 4 | 49)
                {
                    aetheris_plugin_api::block_updates::BlockUpdateCause::Lava
                } else {
                    aetheris_plugin_api::block_updates::BlockUpdateCause::Wash
                };
                self.farm_commit(
                    None,
                    cause,
                    vec![aetheris_plugin_api::block_updates::BlockChange {
                        position: [x, i32::from(y), z],
                        before: [old.id, old.data],
                        after: [block.id, block.data],
                    }],
                    None,
                    vec![],
                )
            };
            if applied {
                self.metrics.water_updates.inc();
                self.water.changed((x, y, z), self.tick);
            } else {
                self.water.changed((x, y, z), self.tick);
            }
        }
        if self.water.take_overflow() && self.tick.is_multiple_of(20) {
            tracing::warn!("{}", self.locale.get("water_deferred"));
        }
    }
    /// Passo limitado: inputs, resultados dos workers, chunks e submissão de persistência.
    pub fn tick(&mut self, tick: u64) -> Result<(), GameError> {
        self.poll_portal_transit()?;
        if self.portal_job.is_some() {
            return self.flush_output();
        }
        self.poll_realm_jobs();
        self.activate_realm("default");
        self.commit_legacy_plugins();
        self.tick = tick;
        self.now = Instant::now();
        if let Some(lua) = &self.lua {
            lua.begin_tick(tick);
        }
        self.lua_results(tick);
        self.activate_realm("default");
        if let Some(plugins) = self.plugins.as_mut() {
            plugins.begin_tick(tick);
        }
        self.decoded_bytes = 0;
        if !self.workers.healthy() {
            return Err(GameError::Service("worker encerrou inesperadamente".into()));
        }
        self.flush_output()?;
        self.results()?;
        for _ in 0..128 {
            if self.decoded_bytes >= 2 * 1024 * 1024 {
                break;
            }
            match self.side.events.try_recv() {
                Ok(NetworkEvent::Address { id, address }) => {
                    self.admin.addresses.insert(id, address);
                }
                Ok(NetworkEvent::Connected(id)) => {
                    self.activate_realm("default");
                    if self.players.len() >= self.config.network.max_sessions
                        || !self.inventory_capacity_available()
                    {
                        self.kick(id, "overloaded");
                    } else {
                        let mut player = Player::new(
                            tick,
                            self.config.world.view_distance,
                            self.now,
                            &self.config.gameplay,
                        );
                        let [x, y, z] = self.config.world.spawn;
                        player.position = Position { x, y, z };
                        player.fall_peak = y;
                        player.jump_base = y;
                        self.players.insert(id, player);
                    }
                }
                Ok(NetworkEvent::Disconnected(id)) => {
                    self.activate_player(id);
                    self.cleanup(id);
                    self.admin.addresses.remove(&id);
                }
                Ok(NetworkEvent::Packet { id, bytes }) => {
                    self.activate_player(id);
                    self.packets(id, bytes);
                }
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                    return Err(GameError::Service("canal de rede encerrado".into()));
                }
            }
        }
        self.activate_realm("default");
        self.finish_other_realms()?;
        self.expire_loading_players();
        self.stream();
        self.tick_weather();
        self.step_water();
        self.step_lighting();
        self.tick_containers();
        self.tick_agriculture();
        self.tick_survival();
        self.tick_effects();
        self.tick_entities();
        self.tick_legacy();
        self.tick_documents();
        self.tick_fluid_currents();
        self.tick_impulses();
        self.tick_neighbor_updates();
        self.tick_portals();
        self.tick_portal_routes();
        if self.portal_job.is_some() {
            return self.flush_output();
        }
        self.disconnect_overloaded_players();
        if tick.is_multiple_of(100) {
            for id in self.players.keys().copied().collect::<Vec<_>>() {
                self.checkpoint_inventory(id);
            }
        }
        self.inventory_requests();
        self.save_dirty();
        self.flush_output()?;
        self.administration_tick();
        self.update_world_metrics();
        self.metrics
            .set_ready(self.world.contains(self.spawn_chunk()));
        Ok(())
    }
    /// Finaliza jogadores e drena gravações dentro de prazo, sem afirmar durabilidade se falhar.
    pub fn shutdown(&mut self) -> Result<(), GameError> {
        if self.portal_failed {
            let _ = self.workers.shutdown();
            for realm in self.realms.values_mut() {
                let _ = realm.shutdown_workers();
            }
            return Err(GameError::Service(
                "viagem interrompida: checkpoints suspensos; recuperar AETR no próximo startup"
                    .into(),
            ));
        }
        while self.portal_job.is_some() {
            self.poll_portal_transit()?;
            if self.portal_job.is_some() {
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        self.activate_realm("default");
        self.commit_legacy_plugins();
        if let Some(lua) = &mut self.lua {
            lua.shutdown();
        }
        self.commit_legacy_plugins();
        if let Some(plugins) = &mut self.plugins {
            for error in plugins.shutdown() {
                self.metrics.plugin_errors.inc();
                tracing::error!(%error,"plugin shutdown failed");
            }
        }
        self.commit_legacy_plugins();
        for (_, job) in self.realm_jobs.drain(..) {
            if let Ok(Ok(mut realm)) = job.join() {
                let _ = realm.shutdown_workers();
            }
        }
        let mut failures = Vec::new();
        if let Err(e) = self.admin.flush() {
            failures.push(e);
        }
        let mut names = self.realm_names();
        names.sort_by_key(|name| name == "default");
        for name in names {
            self.activate_realm(&name);
            self.commit_legacy_plugins();
            if let Err(e) = self.shutdown_realm() {
                failures.push(e.to_string());
            }
        }
        if failures.is_empty() {
            Ok(())
        } else {
            Err(GameError::Service(failures.join("; ")))
        }
    }
    fn shutdown_realm(&mut self) -> Result<(), GameError> {
        self.admin.saving_enabled = true;
        self.metrics.set_ready(false);
        let ids = self.players.keys().copied().collect::<Vec<_>>();
        for id in ids {
            self.kick(id, "server_shutdown");
        }
        let _ = self.flush_output();
        let deadline = Instant::now() + Duration::from_secs(10);
        while (!self.world.dirty().is_empty()
            || !self.saving.is_empty()
            || self.inventory_pending()
            || self.dynamics.dirty
            || self.persisting)
            && Instant::now() < deadline
        {
            self.results()?;
            if self.active_realm == "default" {
                self.inventory_requests();
            }
            self.save_dirty();
            if !self.blocked.is_empty()
                && self.world.dirty().iter().any(|p| self.blocked.contains(p))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let incomplete = !self.world.dirty().is_empty()
            || !self.saving.is_empty()
            || self.inventory_pending()
            || self.dynamics.dirty
            || self.persisting;
        if let Some(lua) = &mut self.lua {
            lua.shutdown();
        }
        self.workers.shutdown().map_err(GameError::Service)?;
        self.metrics.players_online.set(0);
        self.metrics.loaded_chunks.set(0);
        if incomplete {
            Err(GameError::Service(
                "gravações pendentes não concluídas no shutdown".into(),
            ))
        } else {
            Ok(())
        }
    }
}
