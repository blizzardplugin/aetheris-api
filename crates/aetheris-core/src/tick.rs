//! Prazos absolutos impedem drift; backlog atrasado tem limite explícito.
use std::time::{Duration, Instant};
/// Alvo da simulação, nunca garantia de desempenho.
pub const TICK_PERIOD: Duration = Duration::from_millis(50);
/// Fases normativas; fases de jogo serão adicionadas quando seus módulos existirem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickPhase {
    /// Mensagens inbound limitadas.
    Inbound,
    /// Input autoritativo.
    Input,
    /// Callbacks agendados.
    Tasks,
    /// Eventos síncronos.
    Events,
    /// Entidades.
    Entities,
    /// Mundo.
    World,
    /// Mensagens outbound.
    Outbound,
    /// Submissão de persistência.
    Persistence,
    /// Medições.
    Metrics,
}
/// Ordem contratual, não indicação de implementação das nove fases.
pub const PHASES: [TickPhase; 9] = [
    TickPhase::Inbound,
    TickPhase::Input,
    TickPhase::Tasks,
    TickPhase::Events,
    TickPhase::Entities,
    TickPhase::World,
    TickPhase::Outbound,
    TickPhase::Persistence,
    TickPhase::Metrics,
];
/// Relógio de simulação com no máximo dois intervalos atrasados.
pub struct TickClock {
    next: Instant,
    tick: u64,
    max_catch_up: u32,
}
impl TickClock {
    /// Primeiro tick ocorre no instante inicial.
    pub fn new(start: Instant) -> Self {
        Self {
            next: start,
            tick: 0,
            max_catch_up: 2,
        }
    }
    /// Prazo absoluto do próximo passo.
    pub fn deadline(&self) -> Instant {
        self.next
    }
    /// Ticks realmente concluídos; intervalos descartados não simulam gameplay.
    pub fn tick(&self) -> u64 {
        self.tick
    }
    /// Avança uma vez e descarta intervalos excessivos, preservando a grade de 50 ms.
    pub fn finish(&mut self, now: Instant) -> u64 {
        self.tick = self.tick.saturating_add(1);
        self.next += TICK_PERIOD;
        let lag = now.saturating_duration_since(self.next);
        if lag > TICK_PERIOD * self.max_catch_up {
            let skipped = (lag.as_nanos() / TICK_PERIOD.as_nanos()) as u64;
            self.next += Duration::from_millis(skipped.saturating_mul(50));
            skipped
        } else {
            0
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absolute_deadlines_do_not_accumulate_execution_time() {
        let start = Instant::now();
        let mut c = TickClock::new(start);
        for i in 0..100 {
            assert_eq!(c.deadline(), start + TICK_PERIOD * i);
            c.finish(c.deadline() + Duration::from_millis(5));
        }
        assert_eq!(c.tick(), 100);
    }
    #[test]
    fn stalls_discard_excess_backlog() {
        let start = Instant::now();
        let mut c = TickClock::new(start);
        assert_eq!(c.finish(start + Duration::from_secs(10)), 199);
        assert!(c.deadline() >= start + Duration::from_secs(10));
        assert_eq!(c.tick(), 1);
    }
}
