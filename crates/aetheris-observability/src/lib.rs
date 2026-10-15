//! Métricas sem labels não limitados e administração mínima autenticável.
use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use prometheus::{
    Encoder, Gauge, Histogram, HistogramOpts, IntCounter, IntGauge, Registry, TextEncoder,
};
use serde::Serialize;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// Métricas compartilhadas: somente observações reais, sem estimativas de jogadores.
#[derive(Clone)]
pub struct Metrics {
    registry: Registry,
    /// Ticks por segundo medidos numa janela.
    pub tps: Gauge,
    /// Histograma de tempo de execução, excluindo espera.
    pub tick_duration: Histogram,
    /// Datagrams recebidos, incluindo rejeitados.
    pub packets_received: IntCounter,
    /// Datagrams enviados com sucesso.
    pub packets_sent: IntCounter,
    /// Bytes UDP recebidos/enviados.
    pub network_bytes: IntCounter,
    /// Rejeições de formato/estado/cota.
    pub packets_rejected: IntCounter,
    /// Correções de posição efetivamente enfileiradas, com espaçamento por jogador.
    pub movement_corrections: IntCounter,
    /// Restaurações de bloco previsto após recusa/cancelamento da ação.
    pub block_corrections: IntCounter,
    /// Datagrams conectados descartados pela cota por IP/global.
    pub rate_limited_packets: IntCounter,
    /// Sessões RakNet conectadas; não são jogadores autenticados.
    pub active_connections: IntGauge,
    /// Sessões aguardando handshake conectado, separadas de conexões.
    pub pending_handshakes: IntGauge,
    /// Plugins habilitados.
    pub plugins_loaded: IntGauge,
    /// Erros/traps de plugin.
    pub plugin_errors: IntCounter,
    /// Ticks cujo tempo de execução ultrapassou 50 ms.
    pub tick_overruns: IntCounter,
    /// Intervalos descartados; não contam como ticks executados.
    pub tick_skipped: IntCounter,
    /// Jogadores com identidade aceita pela política configurada.
    pub players_online: IntGauge,
    /// Chunks realmente residentes no mundo.
    pub loaded_chunks: IntGauge,
    /// Falhas de assinatura/claims/login.
    pub auth_errors: IntCounter,
    /// Falhas de carregamento/persistência, sem labels de caminhos.
    pub storage_errors: IntCounter,
    /// Mensagens descartadas pela fila finita de logging, observadas do writer.
    pub log_dropped: IntCounter,
    /// Snapshots de inventário ainda não confirmados em disco.
    pub inventory_pending: IntGauge,
    /// Células explicitamente agendadas para água, excluindo cursores de scan.
    pub water_pending: IntGauge,
    /// Mutações de água realmente aplicadas pela simulação.
    pub water_updates: IntCounter,
    /// Crafts confirmados após validar materiais e espaço.
    pub crafts: IntCounter,
    /// Crafts rejeitados, sem commit de inventário.
    pub crafts_rejected: IntCounter,
    memory: Gauge,
    cpu: Gauge,
    ticks: Arc<AtomicU64>,
    live: Arc<AtomicBool>,
    last_tick: Arc<std::sync::Mutex<Instant>>,
    ready: Arc<AtomicBool>,
}
impl Metrics {
    /// Registra todas as métricas uma vez por instância.
    pub fn new() -> Result<Self, prometheus::Error> {
        let registry = Registry::new();
        macro_rules! metric {
            ($kind:ident,$name:literal,$help:literal) => {{
                let m = $kind::new($name, $help)?;
                registry.register(Box::new(m.clone()))?;
                m
            }};
        }
        let tick_duration = Histogram::with_opts(
            HistogramOpts::new(
                "aetheris_tick_duration_seconds",
                "Tempo de execução do tick",
            )
            .buckets(vec![
                0.0001, 0.0005, 0.001, 0.005, 0.01, 0.025, 0.05, 0.1, 0.5, 1.0,
            ]),
        )?;
        registry.register(Box::new(tick_duration.clone()))?;
        let m = Self {
            tps: metric!(Gauge, "aetheris_tps", "Ticks por segundo observados"),
            tick_duration,
            packets_received: metric!(
                IntCounter,
                "aetheris_packets_received_total",
                "Datagrams UDP recebidos"
            ),
            packets_sent: metric!(
                IntCounter,
                "aetheris_packets_sent_total",
                "Datagrams UDP enviados"
            ),
            network_bytes: metric!(
                IntCounter,
                "aetheris_network_bytes_total",
                "Bytes UDP recebidos e enviados"
            ),
            packets_rejected: metric!(
                IntCounter,
                "aetheris_packets_rejected_total",
                "Datagrams rejeitados"
            ),
            movement_corrections: metric!(
                IntCounter,
                "aetheris_movement_corrections_total",
                "Correções autoritativas de posição enfileiradas"
            ),
            block_corrections: metric!(
                IntCounter,
                "aetheris_block_corrections_total",
                "Correções autoritativas de blocos enfileiradas"
            ),
            rate_limited_packets: metric!(
                IntCounter,
                "aetheris_rate_limited_packets_total",
                "Datagrams conectados limitados por taxa"
            ),
            active_connections: metric!(
                IntGauge,
                "aetheris_active_connections",
                "Sessões conectadas"
            ),
            pending_handshakes: metric!(
                IntGauge,
                "aetheris_pending_handshakes",
                "Negociações offline pendentes"
            ),
            plugins_loaded: metric!(IntGauge, "aetheris_plugins_loaded", "Plugins habilitados"),
            plugin_errors: metric!(
                IntCounter,
                "aetheris_plugin_errors_total",
                "Erros de plugins"
            ),
            tick_overruns: metric!(
                IntCounter,
                "aetheris_tick_overruns_total",
                "Ticks acima de 50 ms"
            ),
            tick_skipped: metric!(
                IntCounter,
                "aetheris_tick_skipped_total",
                "Intervalos descartados"
            ),
            memory: metric!(
                Gauge,
                "aetheris_memory_bytes",
                "RSS do processo; NaN se não disponível"
            ),
            players_online: metric!(
                IntGauge,
                "aetheris_players_online",
                "Identidades de jogadores aceitas"
            ),
            loaded_chunks: metric!(IntGauge, "aetheris_loaded_chunks", "Chunks residentes"),
            auth_errors: metric!(
                IntCounter,
                "aetheris_auth_errors_total",
                "Logins rejeitados"
            ),
            storage_errors: metric!(
                IntCounter,
                "aetheris_storage_errors_total",
                "Falhas de persistência"
            ),
            log_dropped: metric!(
                IntCounter,
                "aetheris_log_messages_dropped_total",
                "Mensagens de log descartadas por cota"
            ),
            inventory_pending: metric!(
                IntGauge,
                "aetheris_inventory_pending_saves",
                "Inventários aguardando confirmação de escrita"
            ),
            water_pending: metric!(
                IntGauge,
                "aetheris_water_pending_updates",
                "Células de água agendadas"
            ),
            water_updates: metric!(
                IntCounter,
                "aetheris_water_updates_total",
                "Mutações de água executadas"
            ),
            crafts: metric!(IntCounter, "aetheris_crafts_total", "Crafts confirmados"),
            crafts_rejected: metric!(
                IntCounter,
                "aetheris_crafts_rejected_total",
                "Crafts recusados"
            ),
            cpu: metric!(
                Gauge,
                "aetheris_cpu_usage",
                "CPU em cores utilizadas; NaN se não disponível"
            ),
            registry: registry.clone(),
            ticks: Arc::new(AtomicU64::new(0)),
            live: Arc::new(AtomicBool::new(false)),
            last_tick: Arc::new(std::sync::Mutex::new(Instant::now())),
            ready: Arc::new(AtomicBool::new(false)),
        };
        m.memory.set(f64::NAN);
        m.cpu.set(f64::NAN);
        Ok(m)
    }
    /// Observa execução e alimenta watchdog.
    pub fn observe_tick(&self, duration: Duration) {
        self.tick_duration.observe(duration.as_secs_f64());
        self.ticks.fetch_add(1, Ordering::Relaxed);
        *self.last_tick.lock().expect("mutex de métricas") = Instant::now();
        self.live.store(true, Ordering::Release);
        if duration > Duration::from_millis(50) {
            self.tick_overruns.inc();
        }
    }
    /// Indica encerramento; não confundir processo vivo com mundo jogável.
    pub fn stop(&self) {
        self.live.store(false, Ordering::Release);
        self.ready.store(false, Ordering::Release);
    }
    /// Prontidão operacional depende de auth, mundo inicial e progresso do tick.
    pub fn set_ready(&self, value: bool) {
        self.ready.store(value, Ordering::Release);
    }
    /// Não equivale a um teste de compatibilidade com o cliente original.
    pub fn ready_for_login(&self) -> bool {
        self.ready.load(Ordering::Acquire) && self.healthy()
    }
    /// Contador autoritativo de passos realmente executados.
    pub fn ticks(&self) -> u64 {
        self.ticks.load(Ordering::Relaxed)
    }
    /// Watchdog detecta estagnação de ticks, sem reiniciar o processo automaticamente.
    pub fn healthy(&self) -> bool {
        self.live.load(Ordering::Acquire)
            && self.last_tick.lock().expect("mutex de métricas").elapsed() < Duration::from_secs(5)
    }
    /// Texto Prometheus, gerado fora da simulação.
    pub fn render(&self) -> Result<String, prometheus::Error> {
        let mut bytes = Vec::new();
        TextEncoder::new().encode(&self.registry.gather(), &mut bytes)?;
        Ok(String::from_utf8(bytes).expect("Prometheus gera UTF-8"))
    }
    /// Amostra RSS/CPU Linux fora do thread de simulação; outras plataformas mantêm NaN.
    pub fn sample_process(&self, clock_ticks: f64) -> Option<f64> {
        let status = std::fs::read_to_string("/proc/self/status").ok()?;
        let rss = status.lines().find_map(|line| {
            line.strip_prefix("VmRSS:")
                .and_then(|v| v.split_whitespace().next()?.parse::<f64>().ok())
        })?;
        self.memory.set(rss * 1024.0);
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        let tail = stat.get(stat.rfind(')')? + 2..)?;
        let fields: Vec<_> = tail.split_whitespace().collect();
        let user: f64 = fields.get(11)?.parse().ok()?;
        let system: f64 = fields.get(12)?.parse().ok()?;
        if clock_ticks > 0.0 {
            Some((user + system) / clock_ticks)
        } else {
            None
        }
    }
    /// Valor de CPU calculado com duas amostras e relógio monotônico.
    pub fn observe_cpu(&self, seconds: f64, elapsed: Duration) {
        self.cpu.set(seconds.max(0.0) / elapsed.as_secs_f64());
    }
}

/// Estado informativo; readiness de gameplay permanece falso neste marco.
#[derive(Serialize)]
struct Status {
    product: &'static str,
    version: &'static str,
    protocol: u32,
    target_client: &'static str,
    engine_healthy: bool,
    gameplay_ready: bool,
    ready_for_login: bool,
    client_compatibility_verified: bool,
    players_online: i64,
    loaded_chunks: i64,
    ticks: u64,
    plugins_active: i64,
}
/// Estado de administração clonável.
#[derive(Clone)]
pub struct AdminState {
    /// Métricas de processo e simulação.
    pub metrics: Metrics,
    /// Token real; não é registrado nem retornado.
    pub token: Option<Arc<str>>,
}
fn authenticated(headers: &HeaderMap, state: &AdminState) -> bool {
    let Some(expected) = &state.token else {
        return true;
    };
    let Some(candidate) = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
    else {
        return false;
    };
    if candidate.len() != expected.len() {
        return false;
    }
    candidate
        .bytes()
        .zip(expected.bytes())
        .fold(0u8, |acc, (a, b)| acc | (a ^ b))
        == 0
}
async fn health(State(state): State<AdminState>) -> StatusCode {
    if state.metrics.healthy() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
async fn ready(State(state): State<AdminState>) -> StatusCode {
    if state.metrics.ready_for_login() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
async fn status(State(state): State<AdminState>, headers: HeaderMap) -> Response {
    if !authenticated(&headers, &state) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    Json(Status {
        product: "AETHERIS ENTERPRISE",
        version: env!("CARGO_PKG_VERSION"),
        protocol: 84,
        target_client: "0.15.10",
        engine_healthy: state.metrics.healthy(),
        gameplay_ready: false,
        ready_for_login: state.metrics.ready_for_login(),
        client_compatibility_verified: false,
        players_online: state.metrics.players_online.get(),
        loaded_chunks: state.metrics.loaded_chunks.get(),
        ticks: state.metrics.ticks(),
        plugins_active: state.metrics.plugins_loaded.get(),
    })
    .into_response()
}
async fn metrics(State(state): State<AdminState>, headers: HeaderMap) -> Response {
    if !authenticated(&headers, &state) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    match state.metrics.render() {
        Ok(body) => (
            [(
                header::CONTENT_TYPE,
                "text/plain; version=0.0.4; charset=utf-8",
            )],
            body,
        )
            .into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
/// HTTP com health público mínimo; status/metrics exigem token quando configurado.
pub fn router(state: AdminState) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .route("/metrics", get(metrics))
        .route("/api/v1/status", get(status))
        .with_state(state)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metric_types_and_observations() {
        let m = Metrics::new().unwrap();
        assert!(!m.healthy());
        m.observe_tick(Duration::from_millis(60));
        assert!(m.healthy());
        assert_eq!(m.ticks(), 1);
        assert_eq!(m.tick_overruns.get(), 1);
        let text = m.render().unwrap();
        assert!(text.contains("# TYPE aetheris_tick_duration_seconds histogram"));
        assert!(text.contains("aetheris_tick_duration_seconds_count 1"));
        m.stop();
        assert!(!m.healthy());
    }
    #[test]
    fn bearer_auth_fails_closed() {
        let s = AdminState {
            metrics: Metrics::new().unwrap(),
            token: Some(Arc::from("valid-token")),
        };
        let mut h = HeaderMap::new();
        assert!(!authenticated(&h, &s));
        h.insert(header::AUTHORIZATION, "Bearer wrong-token".parse().unwrap());
        assert!(!authenticated(&h, &s));
        h.insert(header::AUTHORIZATION, "Bearer valid-token".parse().unwrap());
        assert!(authenticated(&h, &s));
    }
}
