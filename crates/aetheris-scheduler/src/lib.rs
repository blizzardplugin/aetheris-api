//! Agendamento em ticks: filas e trabalho por passo estritamente limitados.
use aetheris_plugin_api::PluginId;
use std::{
    collections::BTreeMap,
    panic::{AssertUnwindSafe, catch_unwind},
};

/// Identificador de tarefa.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct TaskId(u64);
struct Task {
    owner: PluginId,
    due: u64,
    period: Option<u64>,
    callback: Box<dyn FnMut() -> Result<(), String> + Send>,
}
/// Erro explícito de cota ou argumento.
#[derive(Debug, thiserror::Error)]
#[error("cota de tarefas atingida ou intervalo inválido")]
pub struct ScheduleError;
/// Scheduler de um único proprietário de simulação.
pub struct TaskScheduler {
    tasks: BTreeMap<TaskId, Task>,
    next: u64,
    capacity: usize,
    per_owner: usize,
    per_tick: usize,
}
impl TaskScheduler {
    /// Cotas global, por plugin e de callbacks por tick.
    pub fn new(capacity: usize, per_owner: usize, per_tick: usize) -> Self {
        Self {
            tasks: BTreeMap::new(),
            next: 0,
            capacity,
            per_owner,
            per_tick,
        }
    }
    /// `due` é absoluto; `None` executa uma vez. Período zero é inválido.
    pub fn schedule(
        &mut self,
        owner: PluginId,
        due: u64,
        period: Option<u64>,
        callback: impl FnMut() -> Result<(), String> + Send + 'static,
    ) -> Result<TaskId, ScheduleError> {
        if period == Some(0)
            || self.tasks.len() >= self.capacity
            || self.tasks.values().filter(|t| t.owner == owner).count() >= self.per_owner
        {
            return Err(ScheduleError);
        }
        let id = TaskId(self.next);
        self.next = self.next.checked_add(1).ok_or(ScheduleError)?;
        self.tasks.insert(
            id,
            Task {
                owner,
                due,
                period,
                callback: Box::new(callback),
            },
        );
        Ok(id)
    }
    /// Cancela uma tarefa.
    pub fn cancel(&mut self, id: TaskId) {
        self.tasks.remove(&id);
    }
    /// Cancela todas as tarefas de um plugin.
    pub fn cancel_owner(&mut self, owner: PluginId) {
        self.tasks.retain(|_, t| t.owner != owner);
    }
    /// Executa vencidas em ordem de prazo/registro. Falhas cancelam a tarefa.
    pub fn run_due(&mut self, tick: u64) -> Vec<(PluginId, String)> {
        let mut due: Vec<_> = self
            .tasks
            .iter()
            .filter(|(_, t)| t.due <= tick)
            .map(|(id, t)| (t.due, *id))
            .collect();
        due.sort_unstable();
        due.truncate(self.per_tick);
        let mut failures = Vec::new();
        for (_, id) in due {
            let mut t = self.tasks.remove(&id).expect("tarefa selecionada existe");
            match catch_unwind(AssertUnwindSafe(|| (t.callback)())) {
                Ok(Ok(())) => {
                    if let Some(period) = t.period {
                        if let Some(next) = tick.checked_add(period) {
                            t.due = next;
                            self.tasks.insert(id, t);
                        } else {
                            failures.push((t.owner, "prazo excede u64".into()));
                        }
                    }
                }
                Ok(Err(e)) => failures.push((t.owner, e.chars().take(512).collect())),
                Err(_) => failures.push((t.owner, "panic na tarefa; tarefa cancelada".into())),
            }
        }
        failures
    }
    /// Libera callbacks durante shutdown.
    pub fn clear(&mut self) {
        self.tasks.clear();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    #[test]
    fn bounded_repeat_and_owner_cleanup() {
        let n = Arc::new(AtomicUsize::new(0));
        let c = n.clone();
        let mut s = TaskScheduler::new(2, 1, 1);
        s.schedule(PluginId(1), 2, Some(2), move || {
            c.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
        .unwrap();
        assert!(s.schedule(PluginId(1), 0, None, || Ok(())).is_err());
        s.run_due(1);
        assert_eq!(n.load(Ordering::SeqCst), 0);
        s.run_due(2);
        s.run_due(100);
        assert_eq!(n.load(Ordering::SeqCst), 2);
        s.cancel_owner(PluginId(1));
        s.run_due(102);
        assert_eq!(n.load(Ordering::SeqCst), 2);
    }
}
