//! Agendamento determinístico por instância, sem closures ou ponteiros do guest.
use std::collections::BTreeMap;
/// Quantidade máxima de tarefas ativas por plugin.
pub const MAX_TASKS: usize = 64;
/// Callbacks por tick; excesso é adiado sem repetir intervalos perdidos.
pub const TASKS_PER_TICK: usize = 8;
/// Prazo/intervalo máximo em ticks.
pub const MAX_DELAY: u64 = 1_728_000;
#[derive(Clone, Debug)]
struct Task {
    due: u64,
    period: u64,
}
/// Fila pertencente à instância: descarte, trap e reload liberam todas as tarefas.
#[derive(Clone, Debug, Default)]
pub struct GuestTasks {
    tick: u64,
    next: u32,
    taken: usize,
    tasks: BTreeMap<u32, Task>,
}
impl GuestTasks {
    /// Avança uma única vez por índice monotônico; ticks antigos não renovam prazos.
    pub fn advance(&mut self, tick: u64) {
        if tick > self.tick {
            self.tick = tick;
            self.taken = 0;
        }
    }
    /// Ajusta tarefas inicializadas antes de instalar a instância num servidor já em execução.
    pub fn rebase(&mut self, tick: u64) {
        if tick <= self.tick {
            return;
        }
        let shift = tick - self.tick;
        self.tasks.retain(|_, task| {
            if let Some(due) = task.due.checked_add(shift) {
                task.due = due;
                true
            } else {
                false
            }
        });
        self.tick = tick;
        self.taken = 0;
    }
    /// Zero indica rejeição. Delay zero executa no próximo tick, nunca recursivamente.
    pub fn schedule(&mut self, delay: u64, period: u64) -> u32 {
        if self.tasks.len() >= MAX_TASKS || delay > MAX_DELAY || period > MAX_DELAY {
            return 0;
        }
        let Some(next) = self.next.checked_add(1) else {
            return 0;
        };
        let Some(due) = self.tick.checked_add(delay.max(1)) else {
            return 0;
        };
        self.next = next;
        self.tasks.insert(next, Task { due, period });
        next
    }
    /// Cancela somente IDs desta instância; IDs não são reutilizados.
    pub fn cancel(&mut self, id: u32) -> bool {
        self.tasks.remove(&id).is_some()
    }
    /// Há uma tarefa devida dentro do orçamento deste tick.
    pub fn has_due(&self) -> bool {
        self.taken < TASKS_PER_TICK && self.tasks.values().any(|t| t.due <= self.tick)
    }
    /// Retira uma tarefa; cancelamentos do callback afetam as demais imediatamente.
    pub fn pop_due(&mut self) -> Option<u32> {
        if !self.has_due() {
            return None;
        }
        let id = self
            .tasks
            .iter()
            .filter(|(_, t)| t.due <= self.tick)
            .min_by_key(|(id, t)| (t.due, **id))
            .map(|(id, _)| *id)?;
        self.taken += 1;
        let t = self.tasks.get_mut(&id).expect("tarefa presente");
        if t.period == 0 {
            self.tasks.remove(&id);
        } else if let Some(next) = self.tick.checked_add(t.period) {
            t.due = next;
        } else {
            self.tasks.remove(&id);
        }
        Some(id)
    }
    /// Retira um lote limitado, para ferramentas sem callbacks reentrantes.
    pub fn due(&mut self) -> Vec<u32> {
        let mut ids = Vec::new();
        while let Some(id) = self.pop_due() {
            ids.push(id);
        }
        ids
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_monotonic_cancel_and_no_catchup() {
        let mut q = GuestTasks::default();
        let a = q.schedule(0, 2);
        assert_ne!(a, 0);
        assert!(q.due().is_empty());
        q.advance(1);
        assert_eq!(q.due(), vec![a]);
        q.advance(100);
        assert_eq!(q.due(), vec![a]);
        assert!(q.due().is_empty());
        q.advance(1);
        assert!(q.due().is_empty());
        assert!(q.cancel(a));
        assert!(!q.cancel(a));
        for _ in 0..MAX_TASKS {
            assert_ne!(q.schedule(0, 0), 0);
        }
        assert_eq!(q.schedule(0, 0), 0);
        q.advance(101);
        assert_eq!(q.due().len(), TASKS_PER_TICK);
    }
}

#[cfg(test)]
mod callback_order_tests {
    use super::*;
    #[test]
    fn rebase_preserves_delay_and_a_callback_can_cancel_a_due_peer() {
        let mut q = GuestTasks::default();
        let a = q.schedule(20, 0);
        q.rebase(100);
        q.advance(119);
        assert!(!q.has_due());
        q.advance(120);
        assert_eq!(q.pop_due(), Some(a));
        let a = q.schedule(0, 0);
        let b = q.schedule(0, 0);
        q.advance(121);
        assert_eq!(q.pop_due(), Some(a));
        assert!(q.cancel(b));
        assert_eq!(q.pop_due(), None);
        for _ in 0..20 {
            assert_ne!(q.schedule(0, 0), 0);
        }
        q.advance(122);
        assert_eq!(q.due().len(), 8);
        assert!(q.due().is_empty());
        q.advance(122);
        assert!(q.due().is_empty());
        q.advance(123);
        assert_eq!(q.due().len(), 8);
    }
}
