//! Administração integrada ao proprietário autoritativo e ao registro público de comandos.
use super::*;
use aetheris_plugin_api::commands::*;
use aetheris_plugin_api::permissions::PermissionSubject;
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::PathBuf,
    sync::mpsc,
};

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct AccessState {
    operators: BTreeSet<String>,
    bans: BTreeSet<String>,
    ips: BTreeSet<std::net::IpAddr>,
    whitelist: BTreeSet<String>,
    whitelist_enabled: bool,
    grants: BTreeMap<String, BTreeSet<String>>,
}
struct Persistence {
    tx: mpsc::SyncSender<(AccessState, String)>,
    rx: mpsc::Receiver<Result<(), String>>,
}
impl Persistence {
    fn start(root: PathBuf) -> Result<(Self, AccessState), String> {
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let path = root.join("access.json");
        let mut text = String::new();
        let state = match std::fs::File::open(&path) {
            Ok(f) => {
                f.take(1_048_577)
                    .read_to_string(&mut text)
                    .map_err(|e| e.to_string())?;
                if text.len() > 1_048_576 {
                    return Err("access.json excede cota".into());
                }
                serde_json::from_str(&text).map_err(|e| format!("access.json inválido: {e}"))?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => AccessState::default(),
            Err(e) => return Err(e.to_string()),
        };
        let (tx, requests) = mpsc::sync_channel::<(AccessState, String)>(16);
        let (results, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (state, audit) in requests {
                let result = (|| {
                    let bytes = serde_json::to_vec_pretty(&state).map_err(|e| e.to_string())?;
                    let temp = root.join("access.json.tmp");
                    let mut f = std::fs::File::create(&temp).map_err(|e| e.to_string())?;
                    f.write_all(&bytes)
                        .and_then(|_| f.sync_all())
                        .map_err(|e| e.to_string())?;
                    drop(f);
                    std::fs::rename(temp, &path).map_err(|e| e.to_string())?;
                    let audit_path = root.join("audit.jsonl");
                    if std::fs::metadata(&audit_path).is_ok_and(|m| m.len() > 1_048_576) {
                        let _ = std::fs::rename(&audit_path, root.join("audit.previous.jsonl"));
                    }
                    let mut log = std::fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(audit_path)
                        .map_err(|e| e.to_string())?;
                    writeln!(log, "{audit}")
                        .and_then(|_| log.sync_all())
                        .map_err(|e| e.to_string())?;
                    Ok(())
                })();
                if results.send(result).is_err() {
                    break;
                }
            }
        });
        Ok((Self { tx, rx }, state))
    }
}
type ConfigJob = Option<(
    Option<ConnectionId>,
    std::thread::JoinHandle<Result<(String, Option<AccessState>), String>>,
)>;
pub(super) struct Administration {
    pub registry: CommandRegistry,
    state: AccessState,
    access_path: PathBuf,
    _access_lock: std::fs::File,
    command_profile: BTreeMap<String, (u64, u64)>,
    persistence: Persistence,
    pub addresses: BTreeMap<ConnectionId, std::net::IpAddr>,
    pub saving_enabled: bool,
    pub(super) save_all_pending: BTreeSet<String>,
    pub(super) unload_pending: BTreeSet<String>,
    pub(super) save_all_submitted: BTreeSet<String>,
    pub(super) backup_flush_submitted: bool,
    pub(super) backup_flush_done: bool,
    pub stop_requested: bool,
    pub last_world_result: String,
    pub persistence_error: Option<String>,
    pending_persistence: usize,
    config_job: ConfigJob,
    audit: VecDeque<String>,
    pub(super) infos: Vec<PluginInfo>,
    pub backup_pending: Option<(Option<ConnectionId>, String)>,
    pub backup_replies: BTreeMap<u64, Option<ConnectionId>>,
    pub next_job: u64,
    pub(super) difficulty: BTreeMap<String, i32>,
    spawnpoints: BTreeMap<String, Position>,
}
const MODULES: [(&str, &str); 7] = [
    ("worldtp", "AetherisWorldTP"),
    ("world-manager", "AetherisWorldManager"),
    ("profiler", "AetherisProfiler"),
    ("doctor", "AetherisDoctor"),
    ("backup", "AetherisBackup"),
    ("plugin-tools", "AetherisPluginTools"),
    ("security-tools", "AetherisSecurityTools"),
];
fn module_commands(key: &str) -> &'static [(&'static str, &'static [&'static str])] {
    match key {
        "worldtp" => &[("worldtp", &["wtp"]), ("worldspawn", &[])],
        "world-manager" => &[
            ("worlds", &[]),
            ("worldinfo", &[]),
            ("worldload", &[]),
            ("worldunload", &[]),
        ],
        "profiler" => &[
            ("tps", &[]),
            ("mspt", &[]),
            ("performance", &[]),
            ("pluginimpact", &[]),
            ("tickprofile", &[]),
        ],
        "doctor" => &[
            ("doctor", &[]),
            ("health", &[]),
            ("configcheck", &[]),
            ("diagnostics", &[]),
        ],
        "backup" => &[("backup", &[])],
        "plugin-tools" => &[
            ("plugininfo", &[]),
            ("plugincheck", &[]),
            ("plugindependencies", &[]),
            ("pluginpermissions", &[]),
            ("pluginstatus", &[]),
        ],
        "security-tools" => &[
            ("permissioncheck", &[]),
            ("oplist", &[]),
            ("securitystatus", &[]),
            ("audit", &[]),
        ],
        _ => &[],
    }
}
fn usage(name: &str) -> &str {
    match name {
        "reload" => "reload [plugins]",
        "op" => "op <jogador>",
        "deop" => "deop <jogador>",
        "gamemode" => "gamemode <0|1|survival|creative> [jogador]",
        "give" => "give <jogador> <ID[:data]> [quantidade] [data]",
        "clear" => "clear [jogador] [ID] [data] [quantidade]",
        "tp" => "tp [jogador] <x y z|destino>",
        "kick" => "kick <jogador> [motivo]",
        "ban" => "ban <jogador> [motivo]",
        "ban-ip" => "ban-ip <IP>",
        "pardon" => "pardon <jogador>",
        "pardon-ip" => "pardon-ip <IP>",
        "banlist" => "banlist [players|ips]",
        "whitelist" => "whitelist <on|off|add|remove|list> [jogador]",
        "tell" => "tell <jogador> <mensagem>",
        "say" => "say <mensagem>",
        "me" => "me <ação>",
        "kill" => "kill [jogador]",
        "help" => "help [página|comando]",
        "time" => "time <set|add|start|stop|query> [valor]",
        "weather" => "weather <clear|rain|storm|thunder|query> [segundos] [mundo]",
        "book" => "book new|read [N]|page N texto|add texto|append texto|delete N|sign título|copy",
        "map" => "map create|info|copy|zoom",
        "itemproperty" => {
            "itemproperty lore texto|color RRGGBB/clear|unbreakable true/false|can-destroy blocos|can-place-on blocos"
        }
        "difficulty" => "difficulty <0..3>",
        "spawnpoint" => "spawnpoint [jogador] [x y z]",
        "setworldspawn" => "setworldspawn [x y z]",
        "worldtp" => "worldtp <mundo> [jogador]",
        "worldspawn" => "worldspawn [mundo]",
        "worldload" => "worldload <mundo>",
        "worldunload" => "worldunload <mundo>",
        "worldinfo" => "worldinfo [mundo]",
        "backup" => "backup <create|list|verify ID>",
        "permissioncheck" => "permissioncheck <jogador> <comando>",
        _ => name,
    }
}
impl Administration {
    pub fn new(config: &Config) -> Result<Self, String> {
        let root = config.world.path.with_extension("administration");
        std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let access_lock = std::fs::OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(root.join("access.lock"))
            .map_err(|e| e.to_string())?;
        access_lock
            .try_lock()
            .map_err(|_| "controle de acesso em uso por outra instância")?;
        let access_path = root.join("access.json");
        let (persistence, state) = Persistence::start(root)?;
        let mut registry = CommandRegistry::default();
        let core: [(&str, &[&str]); 38] = [
            ("book", &[]),
            ("map", &[]),
            ("iteminfo", &[]),
            ("itemproperty", &[]),
            ("op", &[]),
            ("deop", &[]),
            ("gamemode", &["gm"]),
            ("give", &[]),
            ("clear", &[]),
            ("tp", &["teleport"]),
            ("kick", &[]),
            ("ban", &[]),
            ("pardon", &[]),
            ("ban-ip", &[]),
            ("pardon-ip", &[]),
            ("banlist", &[]),
            ("whitelist", &[]),
            ("list", &[]),
            ("say", &[]),
            ("tell", &["w", "msg"]),
            ("me", &[]),
            ("kill", &[]),
            ("help", &["?"]),
            ("time", &[]),
            ("weather", &[]),
            ("difficulty", &[]),
            ("spawnpoint", &[]),
            ("setworldspawn", &[]),
            ("seed", &[]),
            ("save-all", &[]),
            ("save-on", &[]),
            ("save-off", &[]),
            ("stop", &[]),
            ("reload", &[]),
            ("plugins", &["pl"]),
            ("version", &["ver", "about"]),
            ("status", &[]),
            ("aetheris", &[]),
        ];
        for (name, aliases) in core {
            registry.register(CommandSpec {
                name: name.into(),
                aliases: aliases.iter().map(|s| s.to_string()).collect(),
                permission: format!("aetheris.command.{name}"),
                default: if [
                    "help", "list", "tell", "me", "version", "status", "book", "map", "iteminfo",
                ]
                .contains(&name)
                {
                    PermissionDefault::Everyone
                } else if ["op", "deop", "reload"].contains(&name) {
                    PermissionDefault::Console
                } else {
                    PermissionDefault::Operator
                },
                owner: "AetherisCore".into(),
                origin: Origin::Core,
                usage: usage(name).into(),
            })?;
        }
        let b = &config.management.built_in_plugins;
        let enabled = [
            b.worldtp,
            b.world_manager,
            b.profiler,
            b.doctor,
            b.backup,
            b.plugin_tools,
            b.security_tools,
        ];
        let mut infos = Vec::new();
        for ((key, name), enabled) in MODULES.into_iter().zip(enabled) {
            let mut info = PluginInfo {
                name: name.into(),
                version: env!("CARGO_PKG_VERSION").into(),
                origin: Origin::BuiltIn,
                enabled,
                commands: Vec::new(),
                permissions: Vec::new(),
                dependencies: Vec::new(),
            };
            for (command, aliases) in module_commands(key) {
                info.commands.push((*command).into());
                info.permissions.push(format!("aetheris.command.{command}"));
                if enabled {
                    registry.register(CommandSpec {
                        name: (*command).into(),
                        aliases: aliases.iter().map(|s| s.to_string()).collect(),
                        permission: format!("aetheris.command.{command}"),
                        default: PermissionDefault::Operator,
                        owner: name.into(),
                        origin: Origin::BuiltIn,
                        usage: usage(command).into(),
                    })?;
                }
            }
            infos.push(info);
        }
        dependency_order(&infos)?;
        Ok(Self {
            registry,
            state,
            access_path,
            _access_lock: access_lock,
            command_profile: BTreeMap::new(),
            persistence,
            addresses: BTreeMap::new(),
            saving_enabled: true,
            save_all_pending: BTreeSet::new(),
            unload_pending: BTreeSet::new(),
            save_all_submitted: BTreeSet::new(),
            backup_flush_submitted: false,
            backup_flush_done: false,
            stop_requested: false,
            last_world_result: String::new(),
            persistence_error: None,
            pending_persistence: 0,
            config_job: None,
            audit: VecDeque::new(),
            infos,
            backup_pending: None,
            backup_replies: BTreeMap::new(),
            next_job: 1,
            difficulty: BTreeMap::new(),
            spawnpoints: BTreeMap::new(),
        })
    }
    pub(super) fn spawnpoint_for(&self, key: &str) -> Option<Position> {
        self.spawnpoints.get(key).copied()
    }
    pub(super) fn flush(&mut self) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(10);
        while self.pending_persistence > 0 && Instant::now() < deadline {
            self.poll();
            std::thread::sleep(Duration::from_millis(2));
        }
        if self.pending_persistence > 0 {
            return Err("persistência administrativa pendente no shutdown".into());
        }
        self.persistence_error.clone().map_or(Ok(()), Err)
    }
    pub fn allowed(&self, name: &str, ip: Option<&std::net::IpAddr>) -> bool {
        let n = name.to_ascii_lowercase();
        !self.state.bans.contains(&n)
            && !ip.is_some_and(|ip| self.state.ips.contains(ip))
            && (!self.state.whitelist_enabled
                || self.state.whitelist.contains(&n)
                || self.state.operators.contains(&n))
    }
    fn poll(&mut self) {
        while let Ok(r) = self.persistence.rx.try_recv() {
            self.pending_persistence = self.pending_persistence.saturating_sub(1);
            if let Err(e) = r {
                self.persistence_error = Some(e);
            }
        }
    }
    fn commit(&mut self, state: AccessState, sender: &str, command: &str) -> Result<(), String> {
        if state.operators.len() > 256
            || state.bans.len() > 4096
            || state.ips.len() > 4096
            || state.whitelist.len() > 4096
            || state.grants.len() > 4096
            || serde_json::to_vec(&state).map_err(|e| e.to_string())?.len() > 1_048_576
        {
            return Err("controle de acesso excede cota".into());
        }
        if self.pending_persistence >= 16 {
            return Err("fila de persistência cheia".into());
        }
        let audit=serde_json::json!({"sender":sender,"command":command,"time":std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0,|d|d.as_secs())}).to_string();
        self.persistence
            .tx
            .try_send((state.clone(), audit.clone()))
            .map_err(|_| "persistência indisponível")?;
        self.pending_persistence += 1;
        self.state = state;
        self.audit.push_back(audit);
        if self.audit.len() > 128 {
            self.audit.pop_front();
        }
        Ok(())
    }
}
impl Game {
    pub(super) fn world_difficulty(&self) -> u8 {
        self.admin
            .difficulty
            .get(&self.active_realm)
            .copied()
            .unwrap_or(2) as u8
    }
    pub(super) fn initial_world_state(&self, pos: Position) -> Vec<Vec<u8>> {
        let mut packets = game::initial_state(pos);
        packets[0] = game::world_time(self.dynamics.time, self.config.gameplay.daylight_cycle);
        if let Some(difficulty) = self.admin.difficulty.get(&self.active_realm) {
            packets[3] = vec![0x35];
            packets[3].extend(difficulty.to_be_bytes());
        }
        packets
    }

    /// Consulta o pedido de shutdown emitido por comando autorizado.
    pub fn stop_requested(&self) -> bool {
        self.admin.stop_requested
    }
    /// Registro público compartilhado, incluindo aliases de runtimes externos.
    pub fn command_registry(&self) -> &CommandRegistry {
        &self.admin.registry
    }
    fn sender_name(&self, sender: Option<ConnectionId>) -> Result<String, String> {
        match sender {
            None => Ok("CONSOLE".into()),
            Some(id) => self
                .players
                .get(&id)
                .and_then(|p| p.identity.as_ref())
                .map(|p| p.name.clone())
                .ok_or("sender indisponível".into()),
        }
    }
    pub(super) fn has_permission(&self, sender: Option<ConnectionId>, spec: &CommandSpec) -> bool {
        let Some(id) = sender else {
            return spec.authorize(PermissionSubject::Console);
        };
        let Some(identity) = self.players.get(&id).and_then(|p| p.identity.as_ref()) else {
            return false;
        };
        let name = identity.name.to_ascii_lowercase();
        let empty = BTreeSet::new();
        spec.authorize(PermissionSubject::Player {
            trusted: identity.authority == aetheris_auth::IdentityAuthority::Trusted,
            operator: self.admin.state.operators.contains(&name),
            grants: self.admin.state.grants.get(&name).unwrap_or(&empty),
        })
    }
    fn target(
        &mut self,
        name: Option<&String>,
        sender: Option<ConnectionId>,
    ) -> Result<ConnectionId, String> {
        let id = match name {
            Some(name) => self.lookup_player(name).ok_or("jogador não encontrado")?,
            None => sender.ok_or("informe um jogador")?,
        };
        self.activate_player(id);
        if !self.players.contains_key(&id) {
            return Err("jogador indisponível".into());
        }
        Ok(id)
    }
    pub(super) fn teleport(&mut self, id: ConnectionId, pos: Position) -> Result<String, String> {
        if !pos.valid() || !self.collision_free(pos) {
            return Err("destino não residente ou sem espaço seguro".into());
        }
        self.leave_vehicle(id, true);
        self.dismount(id);
        self.close_container(id, true);
        let p = self.players.get_mut(&id).ok_or("jogador indisponível")?;
        p.fall_peak = pos.y;
        p.jump_base = pos.y;
        p.mining = None;
        p.eating = None;
        p.using_item = None;
        p.impulse = [0.0; 3];
        p.position = pos;
        p.refresh_view();
        let m = Movement {
            entity: 0,
            position: Position {
                y: pos.y + EYE_HEIGHT,
                ..pos
            },
            pitch: 0.0,
            yaw: 0.0,
            body_yaw: 0.0,
            mode: 2,
            on_ground: false,
        };
        if !self.send(id, game::movement(m)) {
            return Err("fila de rede cheia".into());
        }
        Ok("Teleporte realizado".into())
    }
    /// Metadados de módulos integrados e runtimes externos, incluindo desabilitados.
    pub fn plugins_info(&self) -> Vec<PluginInfo> {
        self.plugin_infos()
    }
    /// Contagem de plugins, sem transformar comandos nativos em plugins.
    pub fn active_plugins(&self) -> usize {
        self.admin.infos.iter().filter(|p| p.enabled).count()
            + self.plugins.as_ref().map_or(0, |p| p.active_count())
            + self.lua_active_count()
    }
    fn begin_config_check(
        &mut self,
        sender: Option<ConnectionId>,
        reload: bool,
    ) -> Result<String, String> {
        if self.admin.config_job.is_some() || self.admin.pending_persistence > 0 {
            return Err("aguarde operações administrativas pendentes".into());
        }
        let path = self
            .config
            .management
            .server_config
            .clone()
            .ok_or("caminho da configuração indisponível")?;
        let access = self.admin.access_path.clone();
        self.admin.config_job = Some((
            sender,
            std::thread::spawn(move || {
                let config = Config::load(&path).map_err(|e| e.to_string())?;
                for p in config.plugins.iter().chain(config.lua_plugins.iter()) {
                    let mut text = String::new();
                    std::fs::File::open(&p.manifest)
                        .map_err(|e| e.to_string())?
                        .take(16385)
                        .read_to_string(&mut text)
                        .map_err(|e| e.to_string())?;
                    if text.len() > 16384 {
                        return Err("manifesto excede cota".into());
                    }
                    let m: aetheris_plugin_api::Manifest =
                        toml::from_str(&text).map_err(|e| e.to_string())?;
                    m.validate_for(&m.runtime).map_err(|e| e.to_string())?;
                    if !p.module.is_file() {
                        return Err("módulo externo ausente".into());
                    }
                }
                let state = if reload {
                    let mut text = String::new();
                    match std::fs::File::open(access) {
                        Ok(f) => {
                            f.take(1048577)
                                .read_to_string(&mut text)
                                .map_err(|e| e.to_string())?;
                            if text.len() > 1048576 {
                                return Err("access.json excede cota".into());
                            }
                            Some(
                                serde_json::from_str::<AccessState>(&text)
                                    .map_err(|e| e.to_string())?,
                            )
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                            Some(AccessState::default())
                        }
                        Err(e) => return Err(e.to_string()),
                    }
                } else {
                    None
                };
                Ok((if reload{"Controle de acesso recarregado. Configurações verificadas; alterações de engine/módulos exigem reinício ordenado"}else{"Arquivos de configuração e manifestos externos validados"}.into(),state))
            }),
        ));
        Ok("Validação enfileirada em worker".into())
    }
    fn plugin_infos(&self) -> Vec<PluginInfo> {
        let mut infos = self.admin.infos.clone();
        if let Some(p) = &self.plugins {
            infos.extend(p.plugin_infos());
        }
        if let Some(l) = &self.lua {
            infos.extend(l.plugin_infos());
        }
        infos
    }
    /// Executa núcleo/módulos pelo mesmo registro; None indica console do host.
    pub fn execute_command(
        &mut self,
        sender: Option<ConnectionId>,
        inv: Invocation,
    ) -> Result<Vec<String>, String> {
        if self.portal_job.is_some() {
            return Err("aguarde a confirmação da viagem dimensional".into());
        }
        let owner = self
            .admin
            .registry
            .resolve(&inv.name)
            .filter(|s| s.origin == Origin::BuiltIn)
            .map(|s| s.owner.clone());
        let start = Instant::now();
        let result = self.execute_command_inner(sender, inv);
        if let Some(owner) = owner {
            let entry = self.admin.command_profile.entry(owner).or_default();
            entry.0 += 1;
            entry.1 = entry.1.saturating_add(start.elapsed().as_nanos() as u64);
        }
        result
    }
    fn execute_command_inner(
        &mut self,
        sender: Option<ConnectionId>,
        inv: Invocation,
    ) -> Result<Vec<String>, String> {
        if let Some(id) = sender {
            self.activate_player(id);
        } else {
            self.activate_realm("default");
        }
        self.admin.poll();
        if self.admin.config_job.is_some()
            && matches!(
                inv.name.as_str(),
                "op" | "deop" | "ban" | "pardon" | "ban-ip" | "pardon-ip" | "whitelist"
            )
        {
            return Err("aguarde validação/reload em andamento".into());
        }
        let spec = self
            .admin
            .registry
            .resolve(&inv.name)
            .cloned()
            .ok_or("Comando desconhecido")?;
        if !self.has_permission(sender, &spec) {
            return Err("Sem permissão".into());
        }
        let name = self.sender_name(sender)?;
        let args = inv.args;
        let arg = |i: usize| {
            args.get(i)
                .map(String::as_str)
                .ok_or("argumentos insuficientes".to_string())
        };
        let max_args = match spec.name.as_str() {
            "op" | "deop" | "pardon" | "pardon-ip" | "banlist" | "help" | "difficulty" | "kill"
            | "reload" | "worldinfo" | "worldload" | "worldunload" | "worldspawn"
            | "plugininfo" | "plugincheck" | "plugindependencies" | "pluginpermissions"
            | "pluginstatus" => Some(1),
            "gamemode" | "time" | "whitelist" | "worldtp" | "permissioncheck" | "backup" => Some(2),
            "give" | "clear" | "spawnpoint" => Some(4),
            "setworldspawn" | "weather" => Some(3),
            "list" | "seed" | "save-all" | "save-on" | "save-off" | "stop" | "plugins"
            | "version" | "status" | "tps" | "mspt" | "performance" | "pluginimpact"
            | "tickprofile" | "doctor" | "health" | "configcheck" | "diagnostics" | "oplist"
            | "securitystatus" | "audit" => Some(0),
            _ => None,
        };
        if max_args.is_some_and(|max| args.len() > max) {
            return Err(format!("Uso: /{}", spec.usage));
        }
        let result: Result<String, String> = match spec.name.as_str() {
            "book" => self.book_command(sender.ok_or("use no jogo")?, &args),
            "map" => self.map_command(sender.ok_or("use no jogo")?, &args),
            "iteminfo" => self.item_info(sender.ok_or("use no jogo")?),
            "itemproperty" => self.item_property(sender.ok_or("use no jogo")?, &args),

            "op" | "deop" | "ban" | "pardon" | "ban-ip" | "pardon-ip" | "whitelist" => {
                let mut state = self.admin.state.clone();
                let n = args
                    .first()
                    .map(|s| s.to_ascii_lowercase())
                    .unwrap_or_default();
                match spec.name.as_str(){
         "op"|"deop"=>{if n.is_empty()||n.len()>32{return Err("informe um nome válido".into());}
if spec.name=="op"{state.operators.insert(n);}else{state.operators.remove(&n);}},
         "ban"=>{if n.is_empty(){return Err("ban <jogador> [motivo]".into());}state.bans.insert(n.clone());if let Ok(id)=self.target(args.first(),sender){self.kick_reason(id,"Banido pelo administrador");}},
         "pardon"=>{state.bans.remove(&arg(0)?.to_ascii_lowercase());},
         "ban-ip"|"pardon-ip"=>{let ip=arg(0)?.parse::<std::net::IpAddr>().or_else(|_|self.lookup_player(arg(0).unwrap_or("")).and_then(|id|self.admin.addresses.get(&id).copied()).ok_or(())).map_err(|_|"IP ou jogador online inválido")?;if spec.name=="ban-ip"{state.ips.insert(ip);let ids=self.admin.addresses.iter().filter(|(_,a)|**a==ip).map(|(id,_)|*id).collect::<Vec<_>>();for id in ids{self.activate_player(id);self.kick_reason(id,"IP banido");}}else{state.ips.remove(&ip);}},
         "whitelist"=>match n.as_str(){"on"=>state.whitelist_enabled=true,"off"=>state.whitelist_enabled=false,"add"=>{state.whitelist.insert(arg(1)?.to_ascii_lowercase());},"remove"=>{state.whitelist.remove(&arg(1)?.to_ascii_lowercase());},"list"=>return Ok(vec![format!("Whitelist: {:?}",state.whitelist)]),"reload"=>return Err("Use reload pelo console para validar configuração; whitelist é persistida automaticamente".into()),_=>return Err("whitelist <on|off|add|remove|list> [jogador]".into())},_=>unreachable!()}
                self.admin.commit(state, &name, &spec.name)?;
                Ok("Alteração aplicada; persistência enfileirada".into())
            }
            "banlist" => Ok(if args.first().is_some_and(|s| s == "ips") {
                format!("IPs: {:?}", self.admin.state.ips)
            } else {
                format!("Banidos: {:?}", self.admin.state.bans)
            }),
            "help" => {
                if let Some(name) = args.first().filter(|n| n.parse::<usize>().is_err()) {
                    let command = self
                        .admin
                        .registry
                        .resolve(name)
                        .ok_or("comando desconhecido")?;
                    if !self.has_permission(sender, command) {
                        return Err("Sem permissão".into());
                    }
                    return Ok(vec![format!("/{} — {}", command.usage, command.permission)]);
                }
                let page = args
                    .first()
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(1)
                    .max(1);
                let names = self
                    .admin
                    .registry
                    .commands()
                    .filter(|s| self.has_permission(sender, s))
                    .map(|s| s.name.clone())
                    .collect::<Vec<_>>();
                Ok(format!(
                    "Comandos ({page}): {}",
                    names
                        .into_iter()
                        .skip((page - 1).saturating_mul(12))
                        .take(12)
                        .collect::<Vec<_>>()
                        .join(", ")
                ))
            }
            "version" | "aetheris" => Ok(format!(
                "AETHERIS ENTERPRISE {} — API {} — MCPE 0.15.10 protocolo 84",
                env!("CARGO_PKG_VERSION"),
                aetheris_plugin_api::API_VERSION
            )),
            "list" => {
                let names = self.all_player_names();
                Ok(format!("Jogadores ({}): {}", names.len(), names.join(", ")))
            }
            "status" => Ok(format!(
                "players={} chunks={} ready_for_login={} worlds={}",
                self.online(),
                self.world.loaded(),
                self.metrics.ready_for_login(),
                self.realm_names().len()
            )),
            "plugins" => {
                return Ok(self
                    .plugin_infos()
                    .into_iter()
                    .filter(|p| p.enabled)
                    .map(|p| format!("{} {} [{:?}]", p.name, p.version, p.origin))
                    .collect());
            }
            "say" | "me" => {
                if args.is_empty() {
                    return Err("informe a mensagem".into());
                }
                let message = format!(
                    "{} {}",
                    if spec.name == "me" {
                        format!("* {name}")
                    } else {
                        format!("[{name}]")
                    },
                    args.join(" ")
                );
                let packet = game::text(&message).map_err(|e| e.to_string())?;
                let prior = self.active_realm.clone();
                for world in self.realm_names() {
                    self.activate_realm(&world);
                    self.broadcast(packet.clone());
                }
                self.activate_realm(&prior);
                if self.console_chat {
                    tracing::info!(
                        target: "aetheris_chat",
                        chat_player = %name,
                        chat_world = "*",
                        chat_message = %message,
                        "server_chat"
                    );
                }
                Ok(message)
            }
            "tell" => {
                let id = self.target(args.first(), sender)?;
                let message = args
                    .get(1..)
                    .filter(|a| !a.is_empty())
                    .ok_or("tell <jogador> <mensagem>")?
                    .join(" ");
                self.reply(id, &format!("[{name} -> você] {message}"));
                Ok("Mensagem enviada".into())
            }
            "kick" => {
                let id = self.target(args.first(), sender)?;
                self.kick_reason(id, &args.get(1..).unwrap_or(&[]).join(" "));
                Ok("Jogador desconectado".into())
            }
            "tp" => {
                let (id, start) = if args.len() == 4 || args.len() == 2 {
                    (self.target(args.first(), sender)?, 1)
                } else {
                    (self.target(None, sender)?, 0)
                };
                let pos = if args.len() - start == 1 {
                    let other = self.target(args.get(start), sender)?;
                    self.players[&other].position
                } else if args.len() - start == 3 {
                    let base = self.players[&id].position;
                    let coords = [base.x, base.y, base.z];
                    let mut v = [0.0; 3];
                    for i in 0..3 {
                        let a = &args[start + i];
                        v[i] = if let Some(a) = a.strip_prefix('~') {
                            coords[i]
                                + if a.is_empty() {
                                    0.0
                                } else {
                                    a.parse::<f32>().map_err(|_| "coordenada inválida")?
                                }
                        } else {
                            a.parse().map_err(|_| "coordenada inválida")?
                        };
                    }
                    Position {
                        x: v[0],
                        y: v[1],
                        z: v[2],
                    }
                } else {
                    return Err("tp [jogador] <x y z|destino>".into());
                };
                if !self.players.contains_key(&id) {
                    let destination = self.active_realm.clone();
                    self.transfer(id, &destination)?;
                }
                self.teleport(id, pos)
            }
            "give" => {
                let id = self.target(args.first(), sender)?;
                let item = arg(1)?.split(':').collect::<Vec<_>>();
                let item_id = item[0]
                    .parse::<u16>()
                    .map_err(|_| "use ID numérico histórico")?;
                let mut data = item
                    .get(1)
                    .unwrap_or(&"0")
                    .parse::<u16>()
                    .map_err(|_| "metadata inválida")?;
                if let Some(value) = args.get(3) {
                    data = value.parse().map_err(|_| "metadata inválida")?;
                }
                if args.len() > 4 {
                    return Err("give <jogador> <ID[:data]> [quantidade] [data]".into());
                }
                let count = args
                    .get(2)
                    .map_or(Ok(1), |s| s.parse::<u8>())
                    .map_err(|_| "quantidade inválida")?;
                let stack = ItemStack {
                    properties: Default::default(),
                    repair_cost: 0,
                    name: [0; 32],
                    enchantments: [0; 25],
                    id: item_id,
                    data,
                    count,
                };
                if count == 0 || count > 64 || !catalog::allowed(stack) {
                    return Err("item fora do catálogo MCPE 0.15.10".into());
                }
                let p = &self.players[&id];
                let mut inventory = p.inventory;
                let armor = p.armor;
                let max = catalog::max_stack(item_id);
                let capacity: usize = p
                    .inventory
                    .iter()
                    .map(|s| {
                        if s.id == 0 {
                            usize::from(max)
                        } else if s.id == item_id && s.data == data {
                            usize::from(max.saturating_sub(s.count))
                        } else {
                            0
                        }
                    })
                    .sum();
                if capacity < usize::from(count) {
                    return Err("inventário cheio".into());
                }
                let mut remaining = count;
                for slot in &mut inventory {
                    if remaining == 0 {
                        break;
                    }
                    if slot.id == 0
                        || slot.id == item_id && slot.data == data && slot.enchantments == [0; 25]
                    {
                        let present = if slot.id == 0 { 0 } else { slot.count };
                        let add = remaining.min(max - present);
                        *slot = ItemStack {
                            properties: Default::default(),
                            repair_cost: 0,
                            name: [0; 32],
                            enchantments: [0; 25],
                            id: item_id,
                            data,
                            count: present + add,
                        };
                        remaining -= add;
                    }
                }
                self.commit_administrative_inventory(id, inventory, armor)?;
                Ok("Item entregue".into())
            }
            "clear" => {
                if args.len() > 4 {
                    return Err("clear [jogador] [ID] [data] [quantidade]".into());
                }
                let id = self.target(args.first(), sender)?;
                let filter = args
                    .get(1)
                    .map(|s| s.parse::<u16>())
                    .transpose()
                    .map_err(|_| "ID inválido")?;
                let data = args
                    .get(2)
                    .map(|s| s.parse::<u16>())
                    .transpose()
                    .map_err(|_| "metadata inválida")?;
                let max = args
                    .get(3)
                    .map(|s| s.parse::<u32>())
                    .transpose()
                    .map_err(|_| "quantidade inválida")?
                    .unwrap_or(u32::MAX);
                let p = &self.players[&id];
                let mut inventory = p.inventory;
                let mut armor = p.armor;
                let mut removed = 0u32;
                for slot in inventory.iter_mut().chain(armor.iter_mut()) {
                    if filter.is_none_or(|id| slot.id == id) && data.is_none_or(|d| slot.data == d)
                    {
                        let amount = u32::from(slot.count).min(max.saturating_sub(removed));
                        removed += amount;
                        slot.count -= amount as u8;
                        if slot.count == 0 {
                            *slot = ItemStack::default();
                        }
                    }
                }
                self.commit_administrative_inventory(id, inventory, armor)?;
                Ok(format!("Inventário limpo: {removed} itens"))
            }
            "gamemode" => {
                let mode:i32=match arg(0)?{"0"|"s"|"survival"=>0,"1"|"c"|"creative"=>1,_=>return Err("modos suportados: survival(0), creative(1); survival não possui mecânicas completas".into())};
                let id = self.target(args.get(1), sender)?;
                let p = self.players.get_mut(&id).unwrap();
                p.survival = mode == 0;
                p.mining = None;
                p.eating = None;
                p.using_item = None;
                p.checkpoint = None;
                let mut packet = vec![0x37];
                packet.extend(mode.to_be_bytes());
                self.send_checked(id, packet);
                self.sync_effect_properties(id);
                self.checkpoint_inventory(id);
                Ok(format!("Gamemode = {mode}"))
            }
            "kill" => {
                let id = self.target(args.first(), sender)?;
                let mut event = EntityDamageEvent {
                    entity: id.0,
                    amount: 255,
                    cause: DamageCause::Command,
                    cancelled: false,
                };
                let report = self.events.damage.dispatch(&mut event);
                event.cancelled =
                    self.plugin_damage(&event, event.cancelled || !report.failures.is_empty());
                event.cancelled |= !report.failures.is_empty();
                self.report(report);
                event.cancelled |= self.legacy_invulnerable(event.entity);
                if event.cancelled {
                    return Err("Dano cancelado por plugin".into());
                }
                self.commit_damage(id, f32::from(event.amount));
                Ok("Dano administrativo aplicado".into())
            }
            "weather" => self.weather_command(&args),
            "time" => {
                match arg(0)? {
                    "set" => {
                        self.dynamics.time = match arg(1)? {
                            "day" => 0,
                            "night" => 14000,
                            s => s
                                .parse::<i32>()
                                .map_err(|_| "tempo inválido")?
                                .rem_euclid(24000) as u32,
                        }
                    }
                    "add" => {
                        self.dynamics.time = (i64::from(self.dynamics.time)
                            + i64::from(arg(1)?.parse::<i32>().map_err(|_| "tempo inválido")?))
                        .rem_euclid(24000) as u32
                    }
                    "start" => self.config.gameplay.daylight_cycle = true,
                    "stop" => self.config.gameplay.daylight_cycle = false,
                    "query" => return Ok(vec![self.dynamics.time.to_string()]),
                    _ => return Err("time <set|add|start|stop|query> [valor]".into()),
                }
                self.dynamics.dirty = true;
                self.broadcast(game::world_time(
                    self.dynamics.time,
                    self.config.gameplay.daylight_cycle,
                ));
                Ok("Tempo atualizado".into())
            }
            "difficulty" => {
                let value: i32 = match arg(0)? {
                    "0" | "peaceful" | "p" => 0,
                    "1" | "easy" | "e" => 1,
                    "2" | "normal" | "n" => 2,
                    "3" | "hard" | "h" => 3,
                    _ => return Err("difficulty <0..3>".into()),
                };
                self.admin
                    .difficulty
                    .insert(self.active_realm.clone(), value);
                let mut packet = vec![0x35];
                packet.extend(value.to_be_bytes());
                self.broadcast(packet);
                Ok("Dificuldade atualizada".into())
            }
            "seed" => Ok(self.config.world.seed.to_string()),
            "spawnpoint" | "setworldspawn" => {
                let (id, start) = if spec.name == "spawnpoint" {
                    if args.is_empty() {
                        (Some(self.target(None, sender)?), 0)
                    } else {
                        (Some(self.target(args.first(), sender)?), 1)
                    }
                } else {
                    (sender, 0)
                };
                let pos = if args.len() == start + 3 {
                    Position {
                        x: arg(start)?.parse().map_err(|_| "x inválido")?,
                        y: arg(start + 1)?.parse().map_err(|_| "y inválido")?,
                        z: arg(start + 2)?.parse().map_err(|_| "z inválido")?,
                    }
                } else if args.len() == start {
                    self.players
                        .get(&id.ok_or("console exige coordenadas")?)
                        .ok_or("jogador indisponível")?
                        .position
                } else {
                    return Err("spawnpoint [jogador] [x y z] / setworldspawn [x y z]".into());
                };
                if !pos.valid() || !self.collision_free(pos) {
                    return Err("spawn inseguro ou não residente".into());
                }
                if spec.name == "spawnpoint" {
                    let n = self.players[&id.unwrap()]
                        .identity
                        .as_ref()
                        .unwrap()
                        .name
                        .to_ascii_lowercase();
                    self.admin
                        .spawnpoints
                        .insert(format!("{}:{n}", self.active_realm), pos);
                } else {
                    self.config.world.spawn = [pos.x, pos.y, pos.z];
                }
                Ok("Spawn atualizado nesta execução".into())
            }
            "save-off" => {
                self.admin.saving_enabled = false;
                Ok(
                    "Autosave avulso pausado; transações conjuntas, save-all, backup e shutdown continuam protegidos"
                        .into(),
                )
            }
            "save-on" => {
                self.admin.saving_enabled = true;
                Ok("Autosave ativo".into())
            }
            "save-all" => {
                if !self.admin.save_all_pending.is_empty() {
                    return Err("aguarde salvamento integral pendente".into());
                }
                self.checkpoint_all_inventories();
                self.admin.save_all_pending.extend(self.realm_names());
                self.inventory_requests();
                Ok(
                    "Salvamento integral solicitado; conclusão será registrada após persistência"
                        .into(),
                )
            }
            "stop" => {
                self.admin.stop_requested = true;
                Ok("Encerramento ordenado solicitado".into())
            }
            "reload" if args.first().is_some_and(|a| a == "plugins") => {
                if sender.is_some() || args.len() != 1 {
                    return Err("reload plugins exige console local".into());
                }
                self.reload_configured_plugins()
                    .map_err(|e| e.to_string())?;
                Ok("Plugins WASM/Lua e registro de comandos recarregados".into())
            }
            "reload" if args.is_empty() => self.begin_config_check(sender, true),
            "reload" => Err("Uso: reload [plugins]".into()),
            "worlds" => Ok(format!(
                "Carregados: {:?}; disponíveis: {:?}",
                self.realm_names(),
                self.config.management.worlds.keys().collect::<Vec<_>>()
            )),
            "worldinfo" => {
                let n = args
                    .first()
                    .cloned()
                    .unwrap_or_else(|| self.active_realm.clone());
                if !self.activate_realm(&n) {
                    return Err(format!(
                        "Mundo não carregado. {}",
                        self.admin.last_world_result
                    ));
                }
                Ok(format!(
                    "{n}: seed={} chunks={} players={} dirty={} saving={} {}",
                    self.config.world.seed,
                    self.world.loaded(),
                    self.online(),
                    self.world.dirty().len(),
                    self.saving.len(),
                    self.admin.last_world_result
                ))
            }
            "worldload" => self.load_realm(arg(0)?),
            "worldunload" => self.unload_realm(arg(0)?),
            "worldtp" => {
                let id = if let Some(name) = args.get(1) {
                    self.lookup_player(name).ok_or("jogador não encontrado")?
                } else {
                    self.target(None, sender)?
                };
                self.transfer(id, arg(0)?)
            }
            "worldspawn" => {
                let id = self.target(None, sender)?;
                if let Some(n) = args.first() {
                    self.transfer(id, n)
                } else {
                    let [x, y, z] = self.config.world.spawn;
                    self.teleport(id, Position { x, y, z })
                }
            }
            "tps" => Ok(format!("TPS observado: {:.3}", self.metrics.tps.get())),
            "mspt" | "performance" | "tickprofile" => {
                let h = &self.metrics.tick_duration;
                let count = h.get_sample_count();
                Ok(format!(
                    "ticks={count} mean_ms={:.4} tps={:.3} overruns={} skipped={}",
                    if count > 0 {
                        h.get_sample_sum() * 1000.0 / count as f64
                    } else {
                        0.0
                    },
                    self.metrics.tps.get(),
                    self.metrics.tick_overruns.get(),
                    self.metrics.tick_skipped.get()
                ))
            }
            "pluginimpact" => {
                let mut lines = self
                    .admin
                    .command_profile
                    .iter()
                    .map(|(n, (calls, ns))| {
                        format!(
                            "{n}: native_command_calls={calls} total_ms={:.3}",
                            *ns as f64 / 1_000_000.0
                        )
                    })
                    .collect::<Vec<_>>();
                if let Some(p) = &self.plugins {
                    lines.push(p.profile());
                }
                return Ok(lines);
            }
            "doctor" | "health" | "diagnostics" => {
                if spec.name == "doctor"
                    && self.admin.backup_replies.is_empty()
                    && self.admin.backup_pending.is_none()
                {
                    let job = self.admin.next_job;
                    if self
                        .workers
                        .world
                        .try_send(WorldRequest::Maintenance {
                            job,
                            action: "check-integrity".into(),
                        })
                        .is_ok()
                    {
                        self.admin.next_job += 1;
                        self.admin.backup_replies.insert(job, sender);
                    }
                }
                Ok(format!(
                    "workers={} ready={} dirty={} saves={} storage_errors={} plugin_errors={} persistence_pending={} persistence_error={:?} isolated_world_errors={}",
                    self.workers.healthy(),
                    self.metrics.ready_for_login(),
                    self.world.dirty().len(),
                    self.saving.len(),
                    self.metrics.storage_errors.get(),
                    self.metrics.plugin_errors.get(),
                    self.admin.pending_persistence,
                    self.admin.persistence_error,
                    self.realm_errors.len()
                ))
            }
            "configcheck" => self.begin_config_check(sender, false),
            "backup" => {
                if self.admin.backup_pending.is_some() || !self.admin.backup_replies.is_empty() {
                    return Err("backup ocupado".into());
                }
                match arg(0)? {
                    "create" => {
                        self.checkpoint_all_inventories();
                        self.inventory_requests();
                        self.admin.backup_pending = Some((sender, self.active_realm.clone()));
                        Ok("Backup solicitado; aguardando barreira de persistência".into())
                    }
                    "list" | "verify" => {
                        let job = self.admin.next_job;
                        self.admin.next_job += 1;
                        self.workers
                            .world
                            .try_send(WorldRequest::Maintenance {
                                job,
                                action: args.join(" "),
                            })
                            .map_err(|_| "worker ocupado")?;
                        self.admin.backup_replies.insert(job, sender);
                        Ok("Consulta de backup enfileirada".into())
                    }
                    _ => Err("backup <create|list|verify ID>".into()),
                }
            }
            "plugininfo" | "plugincheck" | "plugindependencies" | "pluginpermissions"
            | "pluginstatus" => {
                let infos = self.plugin_infos();
                let p = infos
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case(arg(0).unwrap_or("")))
                    .ok_or("informe o nome do plugin (use /plugins)")?;
                Ok(format!(
                    "{} {} {:?} enabled={} commands={:?} permissions={:?} dependencies={:?}",
                    p.name,
                    p.version,
                    p.origin,
                    p.enabled,
                    p.commands,
                    p.permissions,
                    p.dependencies
                ))
            }
            "oplist" => Ok(format!("Operadores: {:?}", self.admin.state.operators)),
            "securitystatus" => Ok(format!(
                "auth={:?} whitelist={} bans={} banned_ips={} admin_loopback={} operators_console_only=true",
                self.config.authentication.mode,
                self.admin.state.whitelist_enabled,
                self.admin.state.bans.len(),
                self.admin.state.ips.len(),
                self.config.admin.bind.ip().is_loopback()
            )),
            "permissioncheck" => {
                let id = self.target(args.first(), sender)?;
                let check = self
                    .admin
                    .registry
                    .resolve(arg(1)?.trim_start_matches('/'))
                    .ok_or("comando desconhecido")?;
                Ok(format!(
                    "{} = {}",
                    check.permission,
                    self.has_permission(Some(id), check)
                ))
            }
            "audit" => return Ok(self.admin.audit.iter().rev().take(10).cloned().collect()),
            _ if matches!(spec.origin, Origin::Wasm) => {
                self.prepare_legacy_plugins();
                let snapshot = sender
                    .and_then(|id| PlayerHandle::new(id.0))
                    .and_then(|h| self.plugin_snapshot(h));
                let plugins = self.plugins.as_mut().ok_or("runtime indisponível")?;
                for output in plugins.drain_output() {
                    tracing::info!(plugin=%output.plugin,message=%output.message,"plugin_output");
                }
                if !plugins
                    .command_with_snapshot(
                        &spec.name,
                        sender.and_then(|id| PlayerHandle::new(id.0)),
                        &args,
                        snapshot.as_ref(),
                    )
                    .map_err(|e| e.to_string())?
                {
                    return Err("plugin desabilitado".into());
                }
                let mut messages: Vec<_> = plugins
                    .drain_output()
                    .into_iter()
                    .map(|o| o.message)
                    .collect();
                let requests = plugins.drain_server_commands();
                self.commit_legacy_plugins();
                messages.extend(self.flush_plugin_mutations());
                for (actor, inv) in requests {
                    if self
                        .admin
                        .registry
                        .resolve(&inv.name)
                        .is_none_or(|s| matches!(s.origin, Origin::Wasm | Origin::Lua))
                    {
                        messages.push("Delegação permite somente comandos nativos".into());
                        continue;
                    }
                    messages.extend(
                        self.execute_command(Some(ConnectionId(actor.get())), inv)
                            .unwrap_or_else(|e| vec![e]),
                    );
                }
                return Ok(messages);
            }
            _ if matches!(spec.origin, Origin::Lua) => {
                self.prepare_legacy_plugins();
                let handle = sender.and_then(|id| PlayerHandle::new(id.0));
                let snapshot = handle.and_then(|h| self.plugin_snapshot(h));
                let response = self
                    .lua
                    .as_ref()
                    .ok_or("runtime Lua indisponível")?
                    .command_with_snapshot(
                        &spec.name,
                        handle.map_or(0, |p| p.get()),
                        &args,
                        snapshot.as_ref(),
                    )
                    .map_err(|e| e.to_string())?
                    .ok_or("plugin Lua indisponível")?;
                self.commit_legacy_plugins();
                let mut messages = response.messages;
                messages.extend(self.flush_plugin_mutations());
                if let Some(sender) = sender {
                    for line in response.server_commands {
                        let inv = Invocation::parse(&line)?;
                        if self
                            .admin
                            .registry
                            .resolve(&inv.name)
                            .is_none_or(|s| matches!(s.origin, Origin::Wasm | Origin::Lua))
                        {
                            messages.push("Delegação permite somente comandos nativos".into());
                            continue;
                        }
                        messages.extend(
                            self.execute_command(Some(sender), inv)
                                .unwrap_or_else(|e| vec![e]),
                        );
                    }
                }
                return Ok(messages);
            }
            _ => Err("executor indisponível".into()),
        };
        result.map(|s| vec![s])
    }
    fn kick_reason(&mut self, id: ConnectionId, reason: &str) {
        self.cleanup(id);
        let bounded: String = if reason.is_empty() {
            "Desconectado pelo administrador".into()
        } else {
            reason.chars().take(128).collect()
        };
        if let Ok(packet) = game::disconnect(&bounded) {
            let command = NetworkCommand::Disconnect {
                id,
                packet: Arc::from(packet),
            };
            self.output_bytes += command_bytes(&command);
            self.output.push_front(command);
        }
    }
    pub(super) fn administration_tick(&mut self) {
        self.admin.poll();
        if self
            .admin
            .config_job
            .as_ref()
            .is_some_and(|(_, job)| job.is_finished())
        {
            let (sender, job) = self.admin.config_job.take().unwrap();
            let message = match job.join() {
                Ok(Ok((message, state))) => {
                    if let Some(state) = state {
                        self.admin.state = state;
                    }
                    message
                }
                Ok(Err(e)) => format!("Configuração inválida: {e}"),
                Err(_) => "Worker de configuração falhou".into(),
            };
            if let Some(id) = sender {
                self.activate_player(id);
                self.reply(id, &message);
            } else {
                tracing::info!(%message,"administration_result");
            }
        }
        let prior = self.active_realm.clone();
        for realm in self.admin.save_all_pending.clone() {
            if self.activate_realm(&realm) {
                self.save_dirty();
            }
        }
        if let Some((_, realm)) = self.admin.backup_pending.clone() {
            self.activate_realm(&realm);
        }
        if self.admin.backup_pending.is_some() {
            self.save_dirty();
            if self.admin.backup_flush_done {
                let job = self.admin.next_job;
                if self
                    .workers
                    .world
                    .try_send(WorldRequest::Maintenance {
                        job,
                        action: "create".into(),
                    })
                    .is_ok()
                {
                    self.admin.next_job += 1;
                    self.admin.backup_flush_done = false;
                    self.admin.backup_flush_submitted = false;
                    let (sender, _) = self.admin.backup_pending.take().unwrap();
                    self.admin.backup_replies.insert(job, sender);
                }
            }
        }
        self.activate_realm(&prior);
    }
}
impl ServerCommands for Game {
    fn execute(
        &mut self,
        sender: Option<PlayerHandle>,
        invocation: Invocation,
    ) -> Result<Vec<String>, String> {
        self.execute_command(sender.map(|p| ConnectionId(p.get())), invocation)
    }
}

#[cfg(test)]
mod permissions_tests;
