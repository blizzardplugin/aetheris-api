//! Executável Aetheris Enterprise: supervisor de I/O e um proprietário de simulação.
use aetheris_core::{
    config::{AuthenticationMode, Config},
    locale::Catalog,
    tick::{TICK_PERIOD, TickClock},
};
use aetheris_events::{EventManager, ServerTickEvent};
use aetheris_game::Game;
use aetheris_observability::{AdminState, Metrics};
use aetheris_plugin_wasm::PluginManager;
use aetheris_scheduler::TaskScheduler;
use std::{
    io::{IsTerminal, Read},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use tokio::{
    net::{TcpListener, UdpSocket},
    sync::watch,
};

#[derive(Debug, thiserror::Error)]
enum ServerError {
    #[error(transparent)]
    Config(#[from] aetheris_core::EngineError),
    #[error(transparent)]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Plugin(#[from] aetheris_plugin_wasm::PluginError),
    #[error(transparent)]
    Game(#[from] aetheris_game::GameError),
    #[error("{0}")]
    Operation(String),
}
struct Options {
    config: PathBuf,
    check: bool,
    ticks: Option<u64>,
    console: bool,
}
fn options() -> Result<Options, ServerError> {
    let mut out = Options {
        config: "config/server.toml".into(),
        check: false,
        ticks: None,
        console: true,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                out.config = args
                    .next()
                    .ok_or_else(|| ServerError::Operation("--config requer caminho".into()))?
                    .into()
            }
            "--check" => out.check = true,
            "--no-console" => out.console = false,
            "--run-ticks" => {
                out.ticks = Some(
                    args.next()
                        .ok_or_else(|| {
                            ServerError::Operation("--run-ticks requer inteiro positivo".into())
                        })?
                        .parse()
                        .map_err(|_| ServerError::Operation("ticks inválidos".into()))?,
                );
                if out.ticks == Some(0) {
                    return Err(ServerError::Operation("ticks deve ser positivo".into()));
                }
            }
            _ => {
                return Err(ServerError::Operation(format!(
                    "argumento desconhecido: {arg}"
                )));
            }
        }
    }
    Ok(out)
}
fn main() {
    if let Err(error) = start() {
        eprintln!("{}: {error}", Catalog::new("pt-BR").get("fatal"));
        std::process::exit(1);
    }
}
fn start() -> Result<(), ServerError> {
    let options = options()?;
    let mut config = Config::load(&options.config)?;
    fn optional_env(name: &'static str) -> Result<Option<String>, ServerError> {
        match std::env::var(name) {
            Ok(v) => Ok(Some(v)),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(_) => Err(ServerError::Operation(format!(
                "variável {name} não é UTF-8"
            ))),
        }
    }
    let udp = optional_env("AETHERIS_UDP_BIND")?;
    let admin = optional_env("AETHERIS_ADMIN_BIND")?;
    let world = std::env::var_os("AETHERIS_WORLD_PATH");
    config.runtime_overrides(udp.as_deref(), admin.as_deref(), world.as_deref())?;
    let locale = Catalog::new(&config.language);
    if options.check {
        println!("{}", locale.get("config_ok"));
        return Ok(());
    }
    let filter =
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let (writer, _log_guard) = tracing_appender::non_blocking::NonBlockingBuilder::default()
        .buffered_lines_limit(1024)
        .lossy(true)
        .finish(std::io::stdout());
    let log_errors = writer.error_counter();
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_env_filter(filter)
        .json()
        .try_init()
        .map_err(|e| ServerError::Operation(e.to_string()))?;
    if config.ascii_banner || !std::io::stderr().is_terminal() {
        eprintln!(
            "=== AETHERIS ENTERPRISE v{} | {} ===",
            env!("CARGO_PKG_VERSION"),
            locale.get("slogan")
        );
    } else {
        eprintln!(
            "\x1b[32m╔════════════════════════════════════════════════════╗\n║             AETHERIS ENTERPRISE                    ║\n╚════════════════════════════════════════════════════╝\x1b[0m\n\x1b[33m{}\x1b[0m | v{}\n\x1b[34m{}\x1b[0m",
            locale.get("banner_title"),
            env!("CARGO_PKG_VERSION"),
            locale.get("target")
        );
    }
    tracing::info!("{}", locale.get("starting"));
    if config.authentication.mode == AuthenticationMode::LegacyLocal {
        tracing::warn!("{}", locale.get("legacy_local_auth"));
    }
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(config.worker_threads)
        .max_blocking_threads(4)
        .enable_all()
        .build()?;
    runtime.block_on(run(config, options, log_errors))
}
fn admin_token(config: &Config) -> Result<Option<Arc<str>>, ServerError> {
    let token = match std::env::var(&config.admin.token_env) {
        Ok(value) => {
            if value.len() < 32 || value.len() > 256 || value.bytes().any(|b| !b.is_ascii_graphic())
            {
                return Err(ServerError::Operation(
                    "token administrativo deve conter 32..256 caracteres ASCII sem espaços".into(),
                ));
            }
            Some(Arc::from(value))
        }
        Err(std::env::VarError::NotPresent) => None,
        Err(_) => {
            return Err(ServerError::Operation(
                "token administrativo não é UTF-8".into(),
            ));
        }
    };
    if !config.admin.bind.ip().is_loopback() && token.is_none() {
        return Err(ServerError::Operation(format!(
            "bind administrativo público exige variável {} configurada",
            config.admin.token_env
        )));
    }
    Ok(token)
}
fn console(tx: mpsc::SyncSender<String>, shutdown: watch::Sender<bool>) {
    // Thread de console destacada: leitura bloqueante nunca prende o runtime Tokio no shutdown.
    std::thread::spawn(move || {
        let mut input = std::io::stdin().lock();
        let mut buf = [0; 256];
        let mut line = Vec::with_capacity(256);
        let mut oversized = false;
        loop {
            let n = match input.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            for b in &buf[..n] {
                if *b == b'\n' {
                    if !oversized && let Ok(text) = std::str::from_utf8(&line) {
                        let text = text.trim();
                        if text == "stop" {
                            let _ = shutdown.send(true);
                            return;
                        }
                        if !text.is_empty() && tx.try_send(text.to_owned()).is_err() {
                            tracing::warn!("fila de console cheia; comando descartado");
                        }
                    }
                    line.clear();
                    oversized = false;
                } else if line.len() < 256 && !oversized {
                    line.push(*b);
                } else {
                    oversized = true;
                }
            }
        }
    });
}
struct SimulationInputs {
    game: Game,
    commands: mpsc::Receiver<String>,
    stop: Arc<AtomicBool>,
    ticks: Option<u64>,
    language: String,
    log_errors: tracing_appender::non_blocking::ErrorCounter,
}
fn simulation(
    plugins: PluginManager,
    metrics: Metrics,
    inputs: SimulationInputs,
) -> Result<(), ServerError> {
    let SimulationInputs {
        mut game,
        commands,
        stop,
        ticks,
        language,
        log_errors,
    } = inputs;
    let locale = Catalog::new(&language);
    game.install_plugins(plugins)?;
    let mut clock = TickClock::new(Instant::now());
    let mut events = EventManager::<ServerTickEvent>::new(1024, 64);
    let mut scheduler = TaskScheduler::new(1024, 64, 64);
    let mut window = Instant::now();
    let mut window_ticks = 0;
    let mut failure = None;
    let mut last_log_drop = 0;
    let mut last_ready = false;
    loop {
        if stop.load(Ordering::Acquire) {
            break;
        }
        let wait = clock.deadline().saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        if stop.load(Ordering::Acquire) {
            break;
        }
        let start = Instant::now();
        if let Err(error) = game.tick(clock.tick()) {
            failure = Some(ServerError::Game(error));
            break;
        }
        for command in commands.try_iter().take(64) {
            if command == "status" {
                tracing::info!(
                    ticks = metrics.ticks(),
                    plugins = game
                        .plugin_manager()
                        .expect("runtime instalado")
                        .active_count(),
                    players = game.online(),
                    chunks = game.loaded_chunks(),
                    ready_for_login = metrics.ready_for_login(),
                    "status"
                );
            } else {
                match game
                    .plugin_manager()
                    .expect("runtime instalado")
                    .command(&command)
                {
                    Ok(true) => {}
                    Ok(false) => tracing::warn!("{}", locale.get("unknown_command")),
                    Err(error) => {
                        metrics.plugin_errors.inc();
                        tracing::error!(%error,"{}",locale.get("plugin_error"));
                    }
                }
            }
        }
        for command in game.drain_commands() {
            // Logs de eventos/console não pertencem à resposta deste comando de jogador.
            for output in game
                .plugin_manager()
                .expect("runtime instalado")
                .drain_output()
            {
                tracing::info!(plugin=%output.plugin,message=%output.message,"plugin_output");
            }
            match game
                .plugin_manager()
                .expect("runtime instalado")
                .command(&command.name)
            {
                Ok(true) => {
                    for output in game
                        .plugin_manager()
                        .expect("runtime instalado")
                        .drain_output()
                    {
                        game.reply(command.sender, &output.message);
                        tracing::info!(plugin=%output.plugin,message=%output.message,"plugin_output");
                    }
                }
                Ok(false) => {
                    if !game.lua_command(command.sender, &command.name) {
                        game.reply(command.sender, locale.get("unknown_command"));
                    }
                }
                Err(error) => {
                    metrics.plugin_errors.inc();
                    game.reply(command.sender, locale.get("plugin_error"));
                    tracing::error!(%error,"{}",locale.get("plugin_error"));
                }
            }
        }
        for (owner, error) in scheduler.run_due(clock.tick()) {
            tracing::error!(owner=owner.0,%error,"task_error");
        }
        let report = events.dispatch(&mut ServerTickEvent { tick: clock.tick() });
        for (owner, error) in report.failures {
            tracing::error!(owner=owner.0,%error,"event_error");
        }
        for (plugin, error) in game
            .plugin_manager()
            .expect("runtime instalado")
            .tick(clock.tick())
        {
            metrics.plugin_errors.inc();
            tracing::error!(%plugin,%error,"{}",locale.get("plugin_error"));
        }
        for output in game
            .plugin_manager()
            .expect("runtime instalado")
            .drain_output()
        {
            tracing::info!(plugin=%output.plugin,message=%output.message,"plugin_output");
        }
        metrics.plugins_loaded.set(
            game.plugin_manager()
                .expect("runtime instalado")
                .active_count() as i64
                + game.lua_active_count() as i64,
        );
        let dropped = log_errors.dropped_lines();
        metrics
            .log_dropped
            .inc_by(dropped.saturating_sub(last_log_drop) as u64);
        last_log_drop = dropped;
        let duration = start.elapsed();
        metrics.observe_tick(duration);
        let ready = metrics.ready_for_login();
        if ready && !last_ready {
            tracing::info!(ready_for_login = true, "{}", locale.get("ready"));
        }
        last_ready = ready;
        if duration > TICK_PERIOD {
            tracing::warn!(
                seconds = duration.as_secs_f64(),
                "{}",
                locale.get("tick_overrun")
            );
        }
        let skipped = clock.finish(Instant::now());
        if skipped > 0 {
            metrics.tick_skipped.inc_by(skipped);
            tracing::warn!(skipped, "{}", locale.get("tick_skipped"));
        }
        window_ticks += 1;
        if window.elapsed() >= Duration::from_secs(1) {
            metrics
                .tps
                .set(window_ticks as f64 / window.elapsed().as_secs_f64());
            window = Instant::now();
            window_ticks = 0;
        }
        if ticks.is_some_and(|n| clock.tick() >= n) {
            break;
        }
    }
    scheduler.clear();
    if let Err(error) = game.shutdown() {
        failure.get_or_insert(ServerError::Game(error));
    }
    for error in game.plugin_manager().expect("runtime instalado").shutdown() {
        metrics.plugin_errors.inc();
        tracing::error!(%error,"{}",locale.get("plugin_error"));
    }
    metrics.plugins_loaded.set(0);
    metrics.stop();
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
async fn signal() -> std::io::Result<()> {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;
        tokio::select! {result=tokio::signal::ctrl_c()=>result,_=term.recv()=>Ok(())}
    }
    #[cfg(not(unix))]
    {
        tokio::signal::ctrl_c().await
    }
}
async fn sample_process(metrics: Metrics, mut shutdown: watch::Receiver<bool>) {
    let clock_ticks = if cfg!(target_os = "linux") {
        std::process::Command::new("getconf")
            .arg("CLK_TCK")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| s.trim().parse::<f64>().ok())
            .unwrap_or(0.0)
    } else {
        0.0
    };
    let mut prior: Option<(Instant, f64)> = None;
    let mut timer = tokio::time::interval(Duration::from_secs(1));
    timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            biased;
            result=shutdown.changed()=>{if result.is_err() || *shutdown.borrow() {break;}},
            _=timer.tick()=>{
                let m=metrics.clone();
                if let Ok(Some(cpu))=tokio::task::spawn_blocking(move ||m.sample_process(clock_ticks)).await {
                    let now=Instant::now();if let Some((when,value))=prior {metrics.observe_cpu(cpu-value,now.duration_since(when));}prior=Some((now,cpu));
                }
            }
        }
    }
}
async fn run(
    config: Config,
    options: Options,
    log_errors: tracing_appender::non_blocking::ErrorCounter,
) -> Result<(), ServerError> {
    let locale = Catalog::new(&config.language);
    let token = admin_token(&config)?;
    let mut plugins = PluginManager::new()?;
    for p in &config.plugins {
        plugins.load_files(&p.manifest, &p.module)?;
        tracing::info!("{}", locale.get("plugin"));
    }
    let metrics = Metrics::new().map_err(|e| ServerError::Operation(e.to_string()))?;
    metrics.plugins_loaded.set(plugins.active_count() as i64);
    let (network_side, game_side) = aetheris_network::bridge::bridge();
    let game = Game::new(config.clone(), game_side, metrics.clone())?;
    tracing::info!(mode=?config.authentication.mode,"{}",locale.get("world_starting"));
    let udp = UdpSocket::bind(config.network.bind).await?;
    let http = TcpListener::bind(config.admin.bind).await?;
    tracing::info!(address=%udp.local_addr()?,"{}",locale.get("network"));
    tracing::info!(address=%http.local_addr()?,"{}",locale.get("admin"));
    let (tx, mut rx) = watch::channel(false);
    let stop = Arc::new(AtomicBool::new(false));
    let (command_tx, command_rx) = mpsc::sync_channel(128);
    if options.console {
        console(command_tx, tx.clone());
    }
    let mut network = tokio::spawn(aetheris_network::serve(
        udp,
        config.network,
        config.name,
        metrics.clone(),
        tx.subscribe(),
        network_side,
    ));
    let router = aetheris_observability::router(AdminState {
        metrics: metrics.clone(),
        token,
    });
    let mut admin_rx = tx.subscribe();
    let mut admin = tokio::spawn(async move {
        axum::serve(http, router)
            .with_graceful_shutdown(async move {
                if !*admin_rx.borrow() {
                    let _ = admin_rx.changed().await;
                }
            })
            .await
    });
    let samples = tokio::spawn(sample_process(metrics.clone(), tx.subscribe()));
    let sim_metrics = metrics.clone();
    let sim_stop = stop.clone();
    let language = config.language;
    let mut sim = tokio::task::spawn_blocking(move || {
        simulation(
            plugins,
            sim_metrics,
            SimulationInputs {
                game,
                commands: command_rx,
                stop: sim_stop,
                ticks: options.ticks,
                language,
                log_errors,
            },
        )
    });
    let mut sim_done = false;
    let mut network_done = false;
    let mut admin_done = false;
    let outcome = tokio::select! {
        result=signal()=>result.map_err(ServerError::Io),
        _=rx.changed()=>Ok(()),
        result=&mut network=>{network_done=true;match result {Ok(Ok(()))=>Ok(()),Ok(Err(e))=>Err(ServerError::Io(e)),Err(e)=>Err(ServerError::Operation(e.to_string()))}},
        result=&mut admin=>{admin_done=true;match result {Ok(Ok(()))=>Ok(()),Ok(Err(e))=>Err(ServerError::Io(e)),Err(e)=>Err(ServerError::Operation(e.to_string()))}},
        result=&mut sim=>{sim_done=true;result.map_err(|e|ServerError::Operation(e.to_string())).and_then(|r|r)},
    };
    stop.store(true, Ordering::Release);
    let mut cleanup_errors = Vec::new();
    if !sim_done {
        match sim.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => cleanup_errors.push(e.to_string()),
            Err(e) => cleanup_errors.push(e.to_string()),
        }
    }
    let _ = tx.send(true);
    if !network_done {
        match network.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => cleanup_errors.push(e.to_string()),
            Err(e) => cleanup_errors.push(e.to_string()),
        }
    }
    if !admin_done {
        match tokio::time::timeout(Duration::from_secs(5), &mut admin).await {
            Ok(Ok(Ok(()))) => {}
            Ok(Ok(Err(e))) => cleanup_errors.push(e.to_string()),
            Ok(Err(e)) => cleanup_errors.push(e.to_string()),
            Err(_) => {
                admin.abort();
                cleanup_errors.push("prazo de shutdown HTTP excedido".into());
            }
        }
    }
    if let Err(e) = samples.await {
        cleanup_errors.push(e.to_string());
    }
    tracing::info!(ticks = metrics.ticks(), "{}", locale.get("shutdown"));
    outcome?;
    if cleanup_errors.is_empty() {
        Ok(())
    } else {
        Err(ServerError::Operation(cleanup_errors.join("; ")))
    }
}
