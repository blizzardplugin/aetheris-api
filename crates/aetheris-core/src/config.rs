//! O limite é validado antes de alocar recursos ou abrir sockets.
use crate::EngineError;
use serde::Deserialize;
use std::{
    io::Read,
    net::SocketAddr,
    path::{Path, PathBuf},
};

/// Configuração completa do servidor.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// Extensões administrativas de aetheris.yml, resolvidas no startup.
    #[serde(skip)]
    pub management: crate::management::ManagementConfig,
    /// Nome de discovery, sem delimitadores RakNet.
    pub name: String,
    /// Idioma do catálogo.
    pub language: String,
    /// Banner ASCII para terminais sem UTF-8.
    pub ascii_banner: bool,
    /// Threads do executor de I/O.
    pub worker_threads: usize,
    /// Opções de transporte.
    pub network: NetworkConfig,
    /// HTTP administrativo.
    pub admin: AdminConfig,
    /// Plugins carregados no startup.
    pub plugins: Vec<PluginConfig>,
    /// Lua opcional em processo isolado; não tem eventos canceláveis nesta versão.
    #[serde(default)]
    pub lua_plugins: Vec<PluginConfig>,
    /// Verificação de identidades de login.
    #[serde(default)]
    pub authentication: AuthenticationConfig,
    /// Mundo inicial, cache e distribuição de chunks.
    #[serde(default)]
    pub world: WorldConfig,
    /// Limites de input por tempo monotônico, independentes do agrupamento em ticks.
    #[serde(default)]
    pub gameplay: GameplayConfig,
}
/// Modo global de gameplay; alterar configuração não concede comandos de operador.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GameMode {
    /// Mantém o comportamento e os mundos existentes.
    #[default]
    Creative,
    /// Recursos conservados, mineração e necessidades básicas.
    Survival,
}
/// Orçamentos de movimento criativo e ações; não substituem física/anti-cheat completos.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GameplayConfig {
    /// Ciclo climático por mundo, independente do relógio solar.
    pub weather: WeatherConfig,
    /// Modo global, criativo por padrão para preservar instalações existentes.
    pub game_mode: GameMode,
    /// PvP survival opt-in; criativo permanece imune e sem ataques de jogador.
    pub pvp: bool,
    /// População passiva limitada em chunks carregados de jogadores survival.
    pub mob_spawning: bool,
    /// Avança e preserva o ciclo de dia/noite quando há jogadores.
    pub daylight_cycle: bool,
    /// Sorteios agrícolas por 4096 células/tick, 3 por padrão; zero pausa crescimento natural.
    #[serde(default = "default_agriculture_speed")]
    pub agriculture_random_tick_speed: u16,
    /// Permite pisoteio por mobs adultos durante quedas; jogadores seguem sua própria regra.
    pub agriculture_mob_trampling: bool,
    /// Preserva inventário ao morrer; falso derruba as pilhas atomicamente.
    pub keep_inventory: bool,
    /// Velocidade horizontal máxima sustentada em blocos/s, incluindo voo criativo.
    pub horizontal_speed: f64,
    /// Velocidade vertical máxima sustentada, incluindo queda.
    pub vertical_speed: f64,
    /// Tempo de crédito retido para jitter e pacotes agrupados.
    pub movement_burst_ms: u16,
    /// Mutações de blocos sustentadas por segundo.
    pub block_actions_per_second: f64,
    /// Mutações aceitas num burst; avisos StartBreak não consomem duas vezes.
    pub block_action_burst: u8,
}
/// Limites climáticos; durações em segundos de simulação a 20 TPS.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WeatherConfig {
    /// Pausa somente as mudanças automáticas, sem impedir comandos/API.
    pub cycle: bool,
    /// Menor duração de um período limpo ou chuvoso.
    pub min_duration_seconds: u32,
    /// Maior duração, até um dia real de simulação.
    pub max_duration_seconds: u32,
    /// Probabilidade de tempestade ao encerrar um período limpo (0..100).
    pub storm_chance_percent: u8,
    /// Intervalo entre raios visuais; zero desativa. Sem dano/incêndio.
    pub lightning_interval_seconds: u32,
    /// Chance de trabalho aleatório superficial por visita, 0..16 (zero pausa mutações aleatórias).
    pub surface_random_tick_speed: u8,
    /// Número máximo de camadas naturais por célula, 1..8 (1 preserva deposição fina clássica).
    pub snow_max_layers: u8,
}
impl Default for WeatherConfig {
    fn default() -> Self {
        Self {
            cycle: true,
            min_duration_seconds: 300,
            max_duration_seconds: 900,
            storm_chance_percent: 20,
            lightning_interval_seconds: 30,
            surface_random_tick_speed: 1,
            snow_max_layers: 1,
        }
    }
}
impl WeatherConfig {
    /// Verificação antes de abrir workers/sockets; sem normalização silenciosa.
    pub fn valid(&self) -> bool {
        self.min_duration_seconds >= 1
            && self.min_duration_seconds <= self.max_duration_seconds
            && self.max_duration_seconds <= 86400
            && self.storm_chance_percent <= 100
            && self.lightning_interval_seconds <= 86400
            && self.surface_random_tick_speed <= 16
            && (1..=8).contains(&self.snow_max_layers)
    }
}
fn default_agriculture_speed() -> u16 {
    3
}
impl Default for GameplayConfig {
    fn default() -> Self {
        Self {
            weather: WeatherConfig::default(),
            game_mode: GameMode::Creative,
            pvp: false,
            mob_spawning: true,
            daylight_cycle: true,
            agriculture_random_tick_speed: default_agriculture_speed(),
            agriculture_mob_trampling: true,
            keep_inventory: false,
            horizontal_speed: 24.0,
            vertical_speed: 80.0,
            movement_burst_ms: 250,
            block_actions_per_second: 20.0,
            block_action_burst: 8,
        }
    }
}
/// Autoridade exigida para uma identidade. SelfSigned não autentica conta Mojang.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthenticationMode {
    /// Cadeia assinada por chave confiável configurada.
    #[default]
    Trusted,
    /// Prova de posse de chave local; nomes/UUID são autodeclarados.
    SelfSigned,
    /// Cliente local legado: um certificado autoassinado pode estar expirado.
    /// Assinaturas, vínculo da skin e demais limites continuam obrigatórios.
    /// Não autentica conta nem impede replay de credenciais capturadas.
    LegacyLocal,
}
/// Política local sem chamadas HTTP nem chaves privadas.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthenticationConfig {
    /// Tipo de identidade aceito.
    pub mode: AuthenticationMode,
    /// Chaves SPKI DER base64 de autoridades; nunca inferidas de claims.
    pub trusted_keys: Vec<String>,
    /// Tolerância limitada para diferença de relógio em segundos.
    pub clock_skew_seconds: u64,
}
impl Default for AuthenticationConfig {
    fn default() -> Self {
        Self {
        mode:AuthenticationMode::Trusted,
        trusted_keys:vec!["MHYwEAYHKoZIzj0CAQYFK4EEACIDYgAE8ELkixyLcwlZryUQcu1TvPOmI2B7vX83ndnWRUaXm74wFfa5f/lwQNTfrLVHa2PmenpGI6JhIMUJaWZrjmMj90NoKNFSNBuKdm8rYiXsfaz3K36x/1U26HpG0ZxK/V1V".into()],
        clock_skew_seconds:30,
    }
    }
}
/// Limites de mundo independentes do número de clientes.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WorldConfig {
    /// Regras da dimensão histórica; não altera o algoritmo do terreno existente.
    pub dimension: Dimension,
    /// Mundo pareado para portais Nether, nome do catálogo ou default.
    pub portal_target: Option<String>,
    /// Diretório de persistência própria (não Anvil/LevelDB).
    pub path: PathBuf,
    /// Memória máxima dos chunks residentes.
    pub cache_mb: usize,
    /// Raio máximo do cliente em chunks.
    pub view_distance: u8,
    /// Limite de chunks entregues por jogador/tick.
    pub chunks_per_tick: usize,
    /// Seed vinculada ao algoritmo versionado nos metadados do mundo.
    pub seed: i32,
    /// Gerador próprio para chunks novos; padrão preserva mundos planos existentes.
    pub generator: WorldGenerator,
    /// Calcula spawn acima da superfície do chunk carregado, somente sem fonte histórica.
    pub spawn_on_surface: bool,
    /// Fonte histórica imutável; alterações persistem somente no overlay .aech.
    pub source: Option<WorldSourceConfig>,
    /// Posição inicial dos pés, validada antes de abrir sockets.
    pub spawn: [f32; 3],
}
/// Dimensões disponíveis no cliente MCPE 0.15.10 (protocolo 84).
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Dimension {
    /// Mundo com céu, clima e ciclo solar.
    #[default]
    Overworld,
    /// Sem chuva/céu; água evapora e lava flui mais rapidamente.
    Nether,
}
impl Dimension {
    /// Identificador de rede histórico, diferente dos IDs Java -1/0.
    pub fn network_id(self) -> u8 {
        u8::from(self == Self::Nether)
    }
}
/// Geradores próprios, independentes dos formatos históricos de armazenamento.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorldGenerator {
    /// Mundo migrado finito: nenhum chunk ausente é gerado implicitamente.
    Imported,
    /// Plano histórico inicial.
    #[default]
    Flat,
    /// Colinas por seed, sem equivalência com geração vanilla.
    Terrain,
    /// Biomas e superfícies próprios, sem vegetação ou equivalência vanilla.
    Biomes,
    /// Biomas com cavernas fechadas e veios próprios, sem vegetação ou líquidos.
    Underground,
    /// Subsolo, árvores, plantas e ravinas próprias abertas/subterrâneas.
    Nature,
    /// Natureza com lagos revestidos e ruínas próprias, sem loot ou equivalência vanilla.
    Landscape,
    /// Landscape com biomas frios versionados; geradores anteriores permanecem inalterados.
    Climate,
    /// Nether clássico versionado; não certifica igualdade de seed com MCPE vanilla.
    Nether,
}
/// Formato de origem; não há detecção pelo nome do diretório.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WorldSourceFormat {
    /// Regiões MCA históricas de 128 blocos.
    Anvil,
    /// Banco LevelDB histórico com keys/terrain legado.
    Leveldb,
}
/// Fonte de terreno separada do diretório autoritativo de escrita.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldSourceConfig {
    /// Formato explícito.
    pub format: WorldSourceFormat,
    /// Diretório region/ ou db/ de snapshot consistente e parado.
    pub path: PathBuf,
}
impl Default for WorldConfig {
    fn default() -> Self {
        Self {
            dimension: Dimension::Overworld,
            portal_target: None,
            path: "../data/world".into(),
            cache_mb: 16,
            view_distance: 2,
            chunks_per_tick: 2,
            seed: 0,
            generator: WorldGenerator::Flat,
            spawn_on_surface: false,
            source: None,
            spawn: [0.5, 4.0, 0.5],
        }
    }
}
/// Transporte IPv4 histórico com cotas por origem e globais.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkConfig {
    /// Endpoint UDP.
    pub bind: SocketAddr,
    /// GUID público do servidor (não é credencial).
    pub server_id: u64,
    /// Limite anunciado de jogadores futuros.
    pub max_players: u16,
    /// Limite de negociações simultâneas.
    pub max_sessions: usize,
    /// MTU mínima aceita (bytes de datagrama nesta implementação).
    pub min_mtu: u16,
    /// MTU máxima aceita.
    pub max_mtu: u16,
    /// Prazo de negociação e inatividade.
    pub session_timeout_seconds: u64,
    /// Datagrams por segundo por IP.
    pub packets_per_second: u32,
    /// Cota de IPs no rate limiter.
    pub max_rate_entries: usize,
}
/// Administração sem segredo armazenado no arquivo.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminConfig {
    /// Loopback por padrão. Bind público requer token na variável indicada.
    pub bind: SocketAddr,
    /// Nome da variável com token Bearer real, opcional em loopback.
    pub token_env: String,
}
/// Caminhos relativos ao diretório da configuração.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginConfig {
    /// Manifesto TOML.
    pub manifest: PathBuf,
    /// Módulo Wasm ou WAT independente.
    pub module: PathBuf,
}
impl Config {
    /// Overrides não secretos para painéis, sem reescrever o TOML do operador.
    pub fn runtime_overrides(
        &mut self,
        udp: Option<&str>,
        admin: Option<&str>,
        world: Option<&std::ffi::OsStr>,
    ) -> Result<(), EngineError> {
        let mut candidate = self.clone();
        if let Some(value) = udp {
            candidate.network.bind = value
                .parse()
                .map_err(|_| EngineError::Invalid("AETHERIS_UDP_BIND"))?;
        }
        if let Some(value) = admin {
            candidate.admin.bind = value
                .parse()
                .map_err(|_| EngineError::Invalid("AETHERIS_ADMIN_BIND"))?;
        }
        if let Some(value) = world {
            let path = PathBuf::from(value);
            if !path.is_absolute() {
                return Err(EngineError::Invalid(
                    "AETHERIS_WORLD_PATH deve ser absoluto",
                ));
            }
            candidate.world.path = path;
        }
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }
    /// Lê TOML, valida e resolve caminhos relativos ao arquivo.
    pub fn load(path: &Path) -> Result<Self, EngineError> {
        let mut text = String::new();
        std::fs::File::open(path)?
            .take(65537)
            .read_to_string(&mut text)?;
        if text.len() > 65536 {
            return Err(EngineError::Invalid("arquivo excede 64 KiB"));
        }
        let mut config: Self = toml::from_str(&text)?;
        config.validate()?;
        let base = path.parent().unwrap_or(Path::new("."));
        for p in config
            .plugins
            .iter_mut()
            .chain(config.lua_plugins.iter_mut())
        {
            p.manifest = base.join(&p.manifest);
            p.module = base.join(&p.module);
        }
        config.world.path = base.join(&config.world.path);
        if let Some(source) = &mut config.world.source {
            source.path = base.join(&source.path);
        }
        config.management = crate::management::ManagementConfig::load(&base.join("aetheris.yml"))
            .map_err(|_| EngineError::Invalid("aetheris.yml"))?;
        config.management.server_config = Some(path.to_path_buf());
        Ok(config)
    }
    /// Rejeita valores que comprometem cotas e semântica de rede.
    pub fn validate(&self) -> Result<(), EngineError> {
        if self.world.portal_target.as_ref().is_some_and(|s| {
            s.is_empty()
                || s.len() > 32
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
        }) {
            return Err(EngineError::Invalid(
                "portal_target precisa ser nome válido do catálogo",
            ));
        }
        if self.name.is_empty()
            || self.name.len() > 80
            || self.name.chars().any(|c| c == ';' || c.is_control())
        {
            return Err(EngineError::Invalid("name"));
        }
        if !["pt-BR", "en-US"].contains(&self.language.as_str()) {
            return Err(EngineError::Invalid("language"));
        }
        if !(1..=32).contains(&self.worker_threads) {
            return Err(EngineError::Invalid("worker_threads"));
        }
        let n = &self.network;
        if !self.gameplay.weather.valid() {
            return Err(EngineError::Invalid("gameplay.weather"));
        }
        if !n.bind.is_ipv4()
            || n.server_id == 0
            || n.max_players == 0
            || n.max_players > 256
            || n.max_players as usize > n.max_sessions
            || !(1..=4096).contains(&n.max_sessions)
            || n.min_mtu < 400
            || n.max_mtu > 1492
            || n.min_mtu > n.max_mtu
            || self.gameplay.agriculture_random_tick_speed > 4096
            || !(1..=120).contains(&n.session_timeout_seconds)
            || !(1..=10000).contains(&n.packets_per_second)
            || !(1..=65536).contains(&n.max_rate_entries)
        {
            return Err(EngineError::Invalid("network"));
        }
        if self.admin.token_env.is_empty()
            || self.admin.token_env.len() > 64
            || !self
                .admin
                .token_env
                .bytes()
                .enumerate()
                .all(|(i, c)| c == b'_' || c.is_ascii_alphabetic() || (i > 0 && c.is_ascii_digit()))
        {
            return Err(EngineError::Invalid("admin.token_env"));
        }
        if self.plugins.len() > 16 || self.lua_plugins.len() > 8 {
            return Err(EngineError::Invalid("plugins: máximo 16 WASM e 8 Lua"));
        }
        let g = &self.gameplay;
        if !g.horizontal_speed.is_finite()
            || !(1.0..=64.0).contains(&g.horizontal_speed)
            || !g.vertical_speed.is_finite()
            || !(1.0..=128.0).contains(&g.vertical_speed)
            || !(50..=1000).contains(&g.movement_burst_ms)
            || !g.block_actions_per_second.is_finite()
            || !(1.0..=80.0).contains(&g.block_actions_per_second)
            || !(1..=32).contains(&g.block_action_burst)
        {
            return Err(EngineError::Invalid("gameplay"));
        }
        if self.authentication.clock_skew_seconds > 120
            || self.authentication.trusted_keys.len() > 4
            || self
                .authentication
                .trusted_keys
                .iter()
                .any(|k| k.len() > 512 || k.is_empty())
            || (self.authentication.mode == AuthenticationMode::Trusted
                && self.authentication.trusted_keys.is_empty())
        {
            return Err(EngineError::Invalid("authentication"));
        }
        if !(1..=256).contains(&self.world.cache_mb)
            || (self.world.generator == WorldGenerator::Nether
                && self.world.dimension != Dimension::Nether)
            || (self.world.source.is_some()
                && (self.world.generator != WorldGenerator::Flat || self.world.spawn_on_surface))
            || !(1..=4).contains(&self.world.view_distance)
            || !(1..=8).contains(&self.world.chunks_per_tick)
            || self.world.path.as_os_str().is_empty()
            || self
                .world
                .spawn
                .iter()
                .any(|v| !v.is_finite() || v.abs() > 1_000_000.0)
            || !(1.0..=125.0).contains(&self.world.spawn[1])
            || self
                .world
                .source
                .as_ref()
                .is_some_and(|s| s.path.as_os_str().is_empty())
        {
            return Err(EngineError::Invalid("world"));
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nether_example_is_valid_and_cannot_be_selected_as_overworld() {
        let mut c: Config = toml::from_str(include_str!("../../../config/nether.toml")).unwrap();
        c.validate().unwrap();
        assert_eq!(c.world.generator, WorldGenerator::Nether);
        assert_eq!(c.world.dimension, Dimension::Nether);
        c.world.dimension = Dimension::Overworld;
        assert!(c.validate().is_err());
        c.world.generator = WorldGenerator::Flat;
        c.validate().unwrap();
    }
    #[test]
    fn weather_defaults_and_invalid_limits_are_checked() {
        let mut c: Config = toml::from_str(include_str!("../../../config/server.toml")).unwrap();
        assert!(c.gameplay.weather.cycle);
        assert_eq!(c.gameplay.weather.min_duration_seconds, 300);
        c.gameplay.weather.max_duration_seconds = 0;
        assert!(c.validate().is_err());
        c.gameplay.weather = WeatherConfig::default();
        c.gameplay.weather.storm_chance_percent = 101;
        assert!(c.validate().is_err());
        c.gameplay.weather = WeatherConfig::default();
        c.gameplay.weather.lightning_interval_seconds = 86401;
        assert!(c.validate().is_err());
        c.gameplay.weather = WeatherConfig::default();
        c.gameplay.weather.snow_max_layers = 0;
        assert!(c.validate().is_err());
        c.gameplay.weather.snow_max_layers = 9;
        assert!(c.validate().is_err());
        c.gameplay.weather = WeatherConfig::default();
        c.gameplay.weather.surface_random_tick_speed = 17;
        assert!(c.validate().is_err());
        let text = format!(
            "{}\n[gameplay.weather]\ncycle=false\nmin_duration_seconds=1\nmax_duration_seconds=2\n",
            include_str!("../../../config/server.toml")
        );
        let c: Config = toml::from_str(&text).unwrap();
        assert!(!c.gameplay.weather.cycle);
        c.validate().unwrap();
    }

    #[test]
    fn gameplay_and_generator_options_are_bounded_and_explicit() {
        let mut config: Config =
            toml::from_str(include_str!("../../../config/terrain.toml")).unwrap();
        config.validate().unwrap();
        assert_eq!(config.world.generator, WorldGenerator::Terrain);
        assert!(!config.gameplay.pvp);
        let enabled: GameplayConfig = toml::from_str("pvp = true").unwrap();
        assert!(enabled.pvp);
        assert!(toml::from_str::<GameplayConfig>("pvp = 1").is_err());
        config.gameplay.horizontal_speed = f64::NAN;
        assert!(config.validate().is_err());
        config.gameplay = GameplayConfig::default();
        config.gameplay.block_action_burst = 0;
        assert!(config.validate().is_err());
        config.gameplay = GameplayConfig::default();
        config.world.source = Some(WorldSourceConfig {
            format: WorldSourceFormat::Anvil,
            path: "example".into(),
        });
        assert!(config.validate().is_err());
    }
    #[test]
    fn biomes_is_opt_in_and_cannot_replace_a_historical_source() {
        let mut config: Config =
            toml::from_str(include_str!("../../../config/biomes.toml")).unwrap();
        config.validate().unwrap();
        assert_eq!(config.world.generator, WorldGenerator::Biomes);
        assert_eq!(WorldConfig::default().generator, WorldGenerator::Flat);
        config.world.source = Some(WorldSourceConfig {
            format: WorldSourceFormat::Leveldb,
            path: "snapshot".into(),
        });
        assert!(config.validate().is_err());
        assert!(toml::from_str::<WorldConfig>("generator = \"normal\"").is_err());
    }
    #[test]
    fn underground_preset_requires_an_explicit_generator_and_separate_source() {
        let mut config: Config =
            toml::from_str(include_str!("../../../config/underground.toml")).unwrap();
        config.validate().unwrap();
        assert_eq!(config.world.generator, WorldGenerator::Underground);
        assert!(config.world.spawn_on_surface);
        config.world.source = Some(WorldSourceConfig {
            format: WorldSourceFormat::Anvil,
            path: "snapshot".into(),
        });
        assert!(config.validate().is_err());
    }
    #[test]
    fn nature_preset_is_explicit_and_preserves_the_flat_default() {
        let config: Config = toml::from_str(include_str!("../../../config/nature.toml")).unwrap();
        config.validate().unwrap();
        assert_eq!(config.world.generator, WorldGenerator::Nature);
        assert_eq!(WorldConfig::default().generator, WorldGenerator::Flat);
    }
    #[test]
    fn legacy_local_requires_an_explicit_mode_and_never_changes_the_default() {
        assert_eq!(
            AuthenticationConfig::default().mode,
            AuthenticationMode::Trusted
        );
        let config: Config = toml::from_str(&include_str!("../../../config/server.toml").replace(
            "mode = \"trusted\"",
            "mode = \"legacy_local\"\ntrusted_keys = []",
        ))
        .unwrap();
        config.validate().unwrap();
        assert_eq!(config.authentication.mode, AuthenticationMode::LegacyLocal);
        assert!(toml::from_str::<AuthenticationConfig>("mode = \"offline\"").is_err());
    }
    #[test]
    fn checked_in_config_is_valid_and_rejects_unsafe_limits() {
        let mut c: Config = toml::from_str(include_str!("../../../config/server.toml")).unwrap();
        c.validate().unwrap();
        c.network.max_sessions = usize::MAX;
        assert!(c.validate().is_err());
    }
    #[test]
    fn unknown_keys_are_errors() {
        let text = format!(
            "unknown = 1\n{}",
            include_str!("../../../config/server.toml")
        );
        assert!(toml::from_str::<Config>(&text).is_err());
    }
    #[test]
    fn runtime_overrides_are_checked_and_transactional() {
        let mut c: Config = toml::from_str(include_str!("../../../config/server.toml")).unwrap();
        let original = c.network.bind;
        assert!(c.runtime_overrides(Some("[::]:20000"), None, None).is_err());
        assert_eq!(c.network.bind, original);
        c.runtime_overrides(Some("0.0.0.0:20000"), Some("127.0.0.1:20001"), None)
            .unwrap();
        assert_eq!(c.network.bind.port(), 20000);
        assert!(
            c.runtime_overrides(None, None, Some(std::ffi::OsStr::new("relative/world")))
                .is_err()
        );
    }
}
#[cfg(test)]
mod agriculture_tests {
    use super::*;
    #[test]
    fn agriculture_is_backward_compatible_and_speed_is_bounded() {
        let mut c = Config::load(std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../config/server.toml"
        )))
        .unwrap();
        assert_eq!(c.gameplay.agriculture_random_tick_speed, 3);
        assert!(c.gameplay.agriculture_mob_trampling);
        for speed in [0, 3, 4096] {
            c.gameplay.agriculture_random_tick_speed = speed;
            assert!(c.validate().is_ok());
        }
        c.gameplay.agriculture_random_tick_speed = 4097;
        assert!(c.validate().is_err());
    }
}
