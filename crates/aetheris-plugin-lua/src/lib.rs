//! Supervisor LuaJIT em processo separado. IPC e espera ocorrem em thread própria.
pub mod data;
use aetheris_lua_isolation::{Child, Input as ChildStdin};
use aetheris_plugin_api::Manifest;
use data::{DataContext, DataWrite, WorkerMessage};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};
/// Limite de uma linha IPC, incluindo inicialização/fonte.
pub const MAX_IPC_BYTES: usize = 1024 * 1024;
/// Prazo de VM/IPC para a janela máxima; chamadas pequenas conservam 10 ms.
pub const LARGE_CALLBACK_TIMEOUT: Duration = Duration::from_millis(25);
/// Espera máxima do owner para serialização, fila e resposta de janela grande.
pub const LARGE_CALLBACK_WAIT: Duration = Duration::from_millis(40);
/// Mensagem pai→worker; decisões síncronas não são notificações de tick.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
pub enum Request {
    /// Fonte limitada e manifesto, enviados antes de executar código do plugin.
    Initialize {
        /// Contrato/cotas.
        manifest: Manifest,
        /// Código UTF-8 até 32 KiB.
        source: String,
    },
    /// Notificação monotônica de tick.
    Tick {
        /// Tick do engine.
        tick: u64,
    },
    /// Tick/tarefas com janela autoritativa de mundo.
    ContextTick {
        /// Tick monotônico.
        tick: u64,
        /// Janela capturada no enqueue.
        world: aetheris_plugin_api::access::WorldSnapshot,
    },
    /// Comando registrado, sem argumentos nesta versão.
    Command {
        /// Nome ASCII sem slash.
        name: String,
    },
    /// Decisão síncrona autoritativa, com janela de leitura limitada.
    Gameplay {
        /// Discriminante compartilhado do ABI v1.
        kind: i32,
        /// Janela independente do jogador.
        #[serde(default)]
        world: Option<aetheris_plugin_api::access::WorldSnapshot>,
        /// Handle/zero, nunca EID fictício.
        player: u64,
        /// Payload compartilhado com WASM.
        #[serde(with = "aetheris_plugin_api::wire_bytes")]
        payload: Vec<u8>,
        /// Snapshot do owner, sem ponteiros.
        snapshot: Option<aetheris_plugin_api::EngineSnapshot>,
        /// Veto anterior não pode ser desfeito.
        cancelled: bool,
    },
    /// Comando com argumentos e identidade fornecidos pelo executor.
    ContextCommand {
        /// Nome registrado.
        name: String,
        /// Handle ou zero para console.
        sender: u64,
        /// Argumentos validados.
        args: Vec<String>,
        /// Janela autoritativa.
        snapshot: Option<aetheris_plugin_api::EngineSnapshot>,
    },
    /// Resposta intermediária a uma operação histórica.
    DataReply(data::DataReply),
    /// Barreira sem executar callbacks guest.
    Fence,
    /// Rebaseia tarefas sem executar callbacks; barreira do supervisor.
    Rebase {
        /// Tick corrente do proprietário.
        tick: u64,
    },
    /// Lifecycle controlado.
    Shutdown,
}
impl Request {
    fn large_window(&self) -> bool {
        let slot_bytes = |snapshot: &aetheris_plugin_api::EngineSnapshot| {
            snapshot
                .access
                .inventory
                .iter()
                .map(|s| s.item.len())
                .sum::<usize>()
        };
        match self {
            Self::Gameplay {
                payload,
                snapshot,
                world,
                ..
            } => {
                payload.len()
                    + snapshot.as_ref().map_or(0, slot_bytes)
                    + world.as_ref().map_or(0, |w| {
                        w.access
                            .inventory
                            .iter()
                            .map(|s| s.item.len())
                            .sum::<usize>()
                    })
                    >= 32768
            }
            Self::ContextCommand { snapshot, .. } => {
                snapshot.as_ref().map_or(0, slot_bytes) >= 32768
            }
            _ => false,
        }
    }
}
/// Resposta limitada do worker. Falha desativa somente seu processo.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
    /// Escritas admitidas, confirmadas somente após callback e revalidação.
    #[serde(default)]
    pub mutations: Vec<aetheris_plugin_api::mutations::Mutation>,
    /// Somente transporte interno ao host; o worker não pode fornecer gravações confirmadas.
    #[serde(skip)]
    pub data_writes: Vec<DataWrite>,
    /// Assinaturas registradas apenas durante enable.
    #[serde(default)]
    pub subscriptions: BTreeMap<i32, i16>,
    /// Decisão monotônica; ignorada em notificações.
    #[serde(default)]
    pub cancelled: bool,
    /// Solicitações nativas do sender, reautorizadas pelo host.
    #[serde(default)]
    pub server_commands: Vec<String>,
    /// Callback terminou com sucesso.
    pub ok: bool,
    /// Registro apenas na inicialização, máximo 32 comandos.
    pub commands: Vec<String>,
    /// Máximo 32 mensagens de 1024 bytes.
    pub messages: Vec<String>,
}
/// Resultado assíncrono; sender não é reutilizado durante esta instância.
pub struct Output {
    /// Origem operacional para métricas/log.
    pub plugin: String,
    /// Zero indica console/notificação, não jogador.
    pub sender: u64,
    /// Falha do processo, timeout ou contrato.
    pub failed: bool,
    /// Texto limitado do plugin.
    pub messages: Vec<String>,
}
/// Erro sem conteúdo de fonte ou credenciais.
#[derive(Debug, thiserror::Error)]
#[error("runtime Lua isolado indisponível ou contrato inválido: {0}")]
pub struct LuaError(pub &'static str);
struct Process {
    child: Child,
    input: ChildStdin,
    responses: mpsc::Receiver<Option<WorkerMessage>>,
    manifest: Manifest,
    context: DataContext,
    pending: Vec<DataWrite>,
    reader: Option<JoinHandle<()>>,
}
impl Process {
    fn spawn(
        worker: &Path,
        manifest: Manifest,
        source: String,
        context: DataContext,
    ) -> Result<(Self, Response), LuaError> {
        if !cfg!(all(
            any(target_os = "linux", target_os = "windows"),
            target_arch = "x86_64"
        )) {
            return Err(LuaError("Linux ou Windows x86_64 obrigatório"));
        }
        manifest
            .validate_for("lua")
            .map_err(|_| LuaError("manifesto"))?;
        let mut child = aetheris_lua_isolation::spawn(worker)
            .map_err(|_| LuaError("executável worker ou isolamento do sistema operacional"))?;
        let input = child.stdin.take().ok_or(LuaError("stdin"))?;
        let stdout = child.stdout.take().ok_or(LuaError("stdout"))?;
        let (tx, responses) = mpsc::sync_channel(1);
        let reader = std::thread::spawn(move || {
            let mut input = BufReader::new(stdout);
            loop {
                let mut bytes = Vec::new();
                let read = (&mut input)
                    .take(MAX_IPC_BYTES as u64 + 1)
                    .read_until(b'\n', &mut bytes);
                let value = if read.is_ok()
                    && !bytes.is_empty()
                    && bytes.len() <= MAX_IPC_BYTES
                    && bytes.last() == Some(&b'\n')
                {
                    serde_json::from_slice::<serde_json::Value>(&bytes)
                        .ok()
                        .and_then(|value| {
                            if value.get("host_call").is_some() {
                                serde_json::from_value(value).ok()
                            } else {
                                // O desserializador untagged não preserva chaves numéricas
                                // de mapas JSON (prioridades dos eventos).
                                serde_json::from_slice::<Response>(&bytes)
                                    .ok()
                                    .map(WorkerMessage::Complete)
                            }
                        })
                        .filter(|message| {
                            let WorkerMessage::Complete(r) = message else {
                                return true;
                            };
                            r.mutations.len() <= 16
                                && r.mutations.iter().all(|m| {
                                    m.data.len() + 17
                                        <= aetheris_plugin_api::mutations::MAX_MUTATION_BYTES
                                })
                                && r.subscriptions.len() <= 21
                                && r.subscriptions.iter().all(|(k, p)| {
                                    aetheris_plugin_api::GameplayEventKind::from_id(*k).is_some()
                                        && (-1000..=1000).contains(p)
                                })
                                && r.server_commands.len() <= 4
                                && r.server_commands.iter().all(|s| {
                                    aetheris_plugin_api::commands::Invocation::parse(s).is_ok()
                                })
                                && r.commands.len() <= 32
                                && r.messages.len() <= 32
                                && r.commands.iter().all(|c| {
                                    !c.is_empty()
                                        && !["stop", "status"].contains(&c.as_str())
                                        && c.len() <= 32
                                        && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                                })
                                && r.messages.iter().all(|m| {
                                    !m.is_empty()
                                        && m.len() <= 1024
                                        && !m.chars().any(char::is_control)
                                })
                        })
                } else {
                    None
                };
                let failed = value.is_none();
                if tx.try_send(value).is_err() || failed {
                    break;
                }
            }
        });
        let mut process = Self {
            manifest: manifest.clone(),
            context,
            pending: Vec::new(),
            child,
            input,
            responses,
            reader: Some(reader),
        };
        let result = process.call(
            &Request::Initialize { manifest, source },
            Duration::from_secs(3),
        )?;
        Ok((process, result))
    }
    fn call(&mut self, request: &Request, timeout: Duration) -> Result<Response, LuaError> {
        let mut bytes = serde_json::to_vec(request).map_err(|_| LuaError("serialização"))?;
        if bytes.len() >= MAX_IPC_BYTES {
            return Err(LuaError("cota IPC"));
        }
        bytes.push(b'\n');
        self.input
            .write_all(&bytes)
            .and_then(|()| self.input.flush())
            .map_err(|_| LuaError("IPC encerrado"))?;
        let timeout = if request.large_window() {
            timeout.max(LARGE_CALLBACK_TIMEOUT)
        } else {
            timeout
        };
        let deadline = std::time::Instant::now() + timeout;
        let mut session = data::Session::new(self.context.clone(), &self.manifest);
        loop {
            let remaining = deadline.saturating_duration_since(std::time::Instant::now());
            let response = self
                .responses
                .recv_timeout(remaining)
                .map_err(|_| LuaError("timeout IPC"))?
                .ok_or(LuaError("resposta inválida"))?;
            match response {
                WorkerMessage::Data { host_call } => {
                    let reply = session.handle(host_call);
                    let mut line = serde_json::to_vec(&Request::DataReply(reply))
                        .map_err(|_| LuaError("resposta histórica"))?;
                    line.push(b'\n');
                    self.input
                        .write_all(&line)
                        .and_then(|()| self.input.flush())
                        .map_err(|_| LuaError("IPC histórico encerrado"))?;
                }
                WorkerMessage::Complete(response) => {
                    if !response.ok {
                        return Err(LuaError("callback ou quota"));
                    }
                    let (snapshot, world) = match request {
                        Request::Gameplay {
                            snapshot, world, ..
                        } => (snapshot.as_ref(), world.as_ref()),
                        Request::ContextCommand { snapshot, .. } => (snapshot.as_ref(), None),
                        Request::ContextTick { world, .. } => (None, Some(world)),
                        _ => (None, None),
                    };
                    if !response
                        .mutations
                        .iter()
                        .all(|m| m.authorized(&self.manifest.permissions, snapshot, world))
                    {
                        return Err(LuaError("escrita fora de capacidade/contexto"));
                    }
                    self.pending.extend(session.finish()?);
                    return Ok(response);
                }
            }
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}
struct Job {
    request: Request,
    data: DataContext,
    sender: u64,
    target: Option<String>,
    response: Option<mpsc::SyncSender<Result<Response, LuaError>>>,
    expires: Option<std::time::Instant>,
}
/// Filas finitas; try_send/try_recv nunca esperam execução Lua no tick.
#[derive(Default)]
struct DataHub {
    current: DataContext,
    pending: Vec<DataWrite>,
}
impl DataHub {
    fn context(&self, mut context: DataContext) -> DataContext {
        for w in self.pending.iter().filter(|w| w.world == context.world) {
            Arc::make_mut(&mut context.legacy)
                .insert(w.path.clone(), Arc::from(w.bytes.as_slice()));
        }
        context
    }
    fn publish(&mut self, writes: Vec<DataWrite>) -> Result<(), LuaError> {
        // Limita o backlog entre mundos mesmo se o consumidor parar de drenar.
        let mut sizes: BTreeMap<_, _> = self
            .pending
            .iter()
            .map(|w| ((w.world, w.path.as_str()), w.bytes.len()))
            .collect();
        for w in &writes {
            sizes.insert((w.world, w.path.as_str()), w.bytes.len());
        }
        if sizes.len() > 9216 || sizes.values().sum::<usize>() > 32 * 1024 * 1024 {
            return Err(LuaError("cota global de gravações pendentes"));
        }
        drop(sizes);
        for w in writes {
            if let Some(old) = self
                .pending
                .iter_mut()
                .find(|old| old.world == w.world && old.path == w.path)
            {
                *old = w;
            } else {
                self.pending.push(w);
            }
        }
        Ok(())
    }
}
/// Supervisor com processos e custódia de dados atribuída ao mundo capturado.
pub struct LuaManager {
    mutations: Arc<std::sync::Mutex<Vec<aetheris_plugin_api::mutations::Mutation>>>,
    data: Arc<std::sync::Mutex<DataHub>>,
    subscriptions: Vec<(i16, String, i32)>,
    budget: std::sync::Mutex<(Option<u64>, usize, Duration)>,
    infos: Vec<(Manifest, Arc<AtomicBool>)>,
    jobs: mpsc::SyncSender<Job>,
    outputs: mpsc::Receiver<Output>,
    commands: BTreeMap<String, String>,
    stop: Arc<AtomicBool>,
    active: Arc<AtomicUsize>,
    dropped: Arc<AtomicU64>,
    thread: Option<JoinHandle<()>>,
}
fn read(path: &Path, max: usize) -> Result<String, LuaError> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| LuaError("arquivo"))?
        .take(max as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| LuaError("leitura"))?;
    if bytes.len() > max {
        return Err(LuaError("arquivo excede cota"));
    }
    String::from_utf8(bytes).map_err(|_| LuaError("UTF-8"))
}
impl LuaManager {
    /// Inicializa processos antes da abertura de sockets; exige sandbox aplicado pelo worker.
    pub fn load(
        worker: &Path,
        plugins: &[(std::path::PathBuf, std::path::PathBuf)],
    ) -> Result<Self, LuaError> {
        Self::load_with_hook(worker, plugins, |_| Ok(()))
    }
    /// Inicializa cada processo após o host preparar suas dependências de outros runtimes.
    pub fn load_with_hook(
        worker: &Path,
        plugins: &[(std::path::PathBuf, std::path::PathBuf)],
        before_load: impl FnMut(&Manifest) -> Result<(), LuaError>,
    ) -> Result<Self, LuaError> {
        Self::load_with_data(worker, plugins, before_load, DataContext::default())
    }
    /// Seleciona os dados imutáveis antes de on_load/on_enable.
    pub fn load_with_data(
        worker: &Path,
        plugins: &[(std::path::PathBuf, std::path::PathBuf)],
        before_load: impl FnMut(&Manifest) -> Result<(), LuaError>,
        context: DataContext,
    ) -> Result<Self, LuaError> {
        let sources = plugins
            .iter()
            .map(|(manifest, module)| {
                let m: Manifest = toml::from_str(&read(manifest, 16384)?)
                    .map_err(|_| LuaError("manifesto TOML"))?;
                Ok((m, read(module, 32768)?))
            })
            .collect::<Result<Vec<_>, LuaError>>()?;
        Self::load_sources(worker, &sources, before_load, context)
    }
    /// Inicializa fontes já capturadas pelo host; não relê arquivos após validar o grafo.
    pub fn load_sources(
        worker: &Path,
        plugins: &[(Manifest, String)],
        mut before_load: impl FnMut(&Manifest) -> Result<(), LuaError>,
        context: DataContext,
    ) -> Result<Self, LuaError> {
        let data = Arc::new(std::sync::Mutex::new(DataHub {
            current: context,
            ..Default::default()
        }));
        if plugins.len() > 8 {
            return Err(LuaError("máximo oito processos"));
        }
        let mut processes = BTreeMap::new();
        let mut infos = Vec::new();
        let mut commands = BTreeMap::new();
        let mut initialized = Vec::new();
        let mut subscriptions = Vec::new();
        for (manifest, source) in plugins {
            let manifest = manifest.clone();
            if source.len() > 32768 {
                return Err(LuaError("fonte Lua excede cota"));
            }
            manifest
                .validate_for("lua")
                .map_err(|_| LuaError("política de manifesto inválida"))?;
            let name = manifest.name.clone();
            before_load(&manifest)?;
            if processes.contains_key(&name) {
                return Err(LuaError("nome duplicado"));
            }
            infos.push((manifest.clone(), Arc::new(AtomicBool::new(true))));
            let initial = {
                let hub = data.lock().expect("dados Lua");
                hub.context(hub.current.clone())
            };
            let (mut process, response) =
                Process::spawn(worker, manifest.clone(), source.clone(), initial)?;
            data.lock()
                .expect("dados Lua")
                .publish(std::mem::take(&mut process.pending))?;
            manifest
                .command_specs(
                    aetheris_plugin_api::commands::Origin::Lua,
                    &response.commands,
                )
                .map_err(|_| LuaError("comando declarado não registrado"))?;
            for (&kind, &priority) in &response.subscriptions {
                if !manifest.permissions.events {
                    return Err(LuaError("assinatura sem capacidade"));
                }
                subscriptions.push((priority, name.clone(), kind));
            }
            for command in response.commands {
                if commands.insert(command, name.clone()).is_some() {
                    return Err(LuaError("comando duplicado"));
                }
            }
            initialized.push(Output {
                plugin: name.clone(),
                sender: 0,
                failed: false,
                messages: response.messages,
            });
            processes.insert(name, process);
        }
        let (jobs, rx) = mpsc::sync_channel::<Job>(64);
        let (tx, outputs) = mpsc::sync_channel(64);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let active = Arc::new(AtomicUsize::new(processes.len()));
        let worker_active = active.clone();
        let dropped = Arc::new(AtomicU64::new(0));
        let worker_dropped = dropped.clone();
        for output in initialized {
            tx.try_send(output)
                .map_err(|_| LuaError("saída inicial excede cota"))?;
        }
        subscriptions.sort();
        let owners = commands.clone();
        let statuses: BTreeMap<_, _> = infos
            .iter()
            .map(|(m, s)| (m.name.clone(), s.clone()))
            .collect();
        let worker_data = data.clone();
        let mutations = Arc::new(std::sync::Mutex::new(Vec::new()));
        let worker_mutations = mutations.clone();
        let thread = std::thread::spawn(move || {
            while !worker_stop.load(Ordering::Acquire) {
                let job = match rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(job) => job,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                };
                if job
                    .expires
                    .is_some_and(|deadline| std::time::Instant::now() >= deadline)
                {
                    if let Some(reply) = job.response {
                        let _ = reply.try_send(Err(LuaError("decisão expirada antes da execução")));
                    }
                    continue;
                }
                let names: Vec<_> = if let Some(target) = &job.target {
                    vec![target.clone()]
                } else {
                    match &job.request {
                        Request::Command { name } => {
                            owners.get(name).cloned().into_iter().collect()
                        }
                        Request::Tick { .. } | Request::ContextTick { .. } => {
                            processes.keys().cloned().collect()
                        }
                        _ => Vec::new(),
                    }
                };
                for name in names {
                    let Some(process) = processes.get_mut(&name) else {
                        if let Some(reply) = &job.response {
                            let _ = reply.try_send(Err(LuaError("plugin desabilitado")));
                            continue;
                        }
                        if tx
                            .try_send(Output {
                                plugin: name,
                                sender: job.sender,
                                failed: true,
                                messages: Vec::new(),
                            })
                            .is_err()
                        {
                            worker_dropped.fetch_add(1, Ordering::Relaxed);
                        }
                        continue;
                    };
                    process.context = {
                        let hub = worker_data.lock().expect("dados Lua");
                        hub.context(job.data.clone())
                    };
                    let mut result = process.call(
                        &job.request,
                        if matches!(job.request, Request::Shutdown) {
                            Duration::from_millis(100)
                        } else if job.response.is_some() {
                            Duration::from_millis(10)
                        } else {
                            Duration::from_millis(100)
                        },
                    );
                    if let Ok(response) = &mut result {
                        let writes = std::mem::take(&mut process.pending);
                        if job.response.is_some() {
                            response.data_writes = writes;
                        } else {
                            let mut pending = worker_mutations.lock().expect("escritas Lua");
                            if pending.len() + response.mutations.len() > 512 {
                                result = Err(LuaError("backlog de escritas"));
                            } else if let Err(error) =
                                worker_data.lock().expect("dados Lua").publish(writes)
                            {
                                result = Err(error);
                            } else {
                                pending.extend(std::mem::take(&mut response.mutations));
                            }
                        }
                    }
                    let failed = result.is_err();
                    if matches!(job.request, Request::Gameplay { .. })
                        && let Ok(response) = &result
                        && !response.messages.is_empty()
                        && tx
                            .try_send(Output {
                                plugin: name.clone(),
                                sender: 0,
                                failed: false,
                                messages: response.messages.clone(),
                            })
                            .is_err()
                    {
                        worker_dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    let messages = if let Some(reply) = &job.response {
                        let _ = reply.try_send(result);
                        Vec::new()
                    } else {
                        result.map(|r| r.messages).unwrap_or_default()
                    };
                    if job.response.is_none()
                        && tx
                            .try_send(Output {
                                plugin: name.clone(),
                                sender: job.sender,
                                failed,
                                messages,
                            })
                            .is_err()
                    {
                        worker_dropped.fetch_add(1, Ordering::Relaxed);
                    }
                    if failed || matches!(job.request, Request::Shutdown) {
                        if let Some(s) = statuses.get(&name) {
                            s.store(false, Ordering::Release);
                        }
                        processes.remove(&name);
                        worker_active.store(processes.len(), Ordering::Release);
                    }
                }
            }
            for (_, mut process) in processes {
                // Shutdown é um novo callback, no contexto selecionado pelo host,
                // não no último mundo de um comando que pode ter sido descarregado.
                process.context = {
                    let hub = worker_data.lock().expect("dados Lua");
                    hub.context(hub.current.clone())
                };
                if process
                    .call(&Request::Shutdown, Duration::from_millis(100))
                    .is_ok()
                    && worker_data
                        .lock()
                        .expect("dados Lua")
                        .publish(std::mem::take(&mut process.pending))
                        .is_err()
                {
                    worker_dropped.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        Ok(Self {
            mutations,
            data,
            subscriptions,
            budget: std::sync::Mutex::new((None, 128, Duration::ZERO)),
            infos,
            jobs,
            outputs,
            commands,
            stop,
            active,
            dropped,
            thread: Some(thread),
        })
    }
    /// Gravações já confirmadas, sem consumi-las durante a validação de reload.
    pub fn pending_data(&self) -> Vec<DataWrite> {
        self.data.lock().expect("dados Lua").pending.clone()
    }
    /// Finaliza apenas uma instância para permitir cleanup entre runtimes por dependência.
    pub fn shutdown_plugin(&self, name: &str) -> Result<(), LuaError> {
        if !self
            .infos
            .iter()
            .any(|(m, s)| m.name == name && s.load(Ordering::Acquire))
        {
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        self.jobs
            .try_send(Job {
                request: Request::Shutdown,
                data: self.data.lock().expect("dados Lua").current.clone(),
                sender: 0,
                target: Some(name.into()),
                response: Some(tx),
                expires: Some(std::time::Instant::now() + Duration::from_secs(1)),
            })
            .map_err(|_| LuaError("fila cheia no shutdown"))?;
        let mut response = rx
            .recv_timeout(Duration::from_secs(1))
            .map_err(|_| LuaError("shutdown expirado"))??;
        self.data
            .lock()
            .expect("dados Lua")
            .publish(std::mem::take(&mut response.data_writes))?;
        Ok(())
    }
    /// Barreira FIFO e rebase de tarefas sem executar código guest.
    pub fn rebase(&self, tick: u64) -> Result<(), LuaError> {
        self.control(Some(tick))
    }
    /// Aguarda trabalhos anteriores sem alterar os prazos das tarefas.
    pub fn fence(&self) -> Result<(), LuaError> {
        self.control(None)
    }
    fn control(&self, tick: Option<u64>) -> Result<(), LuaError> {
        for (manifest, status) in &self.infos {
            if !status.load(Ordering::Acquire) {
                continue;
            }
            let (tx, rx) = mpsc::sync_channel(1);
            self.jobs
                .try_send(Job {
                    request: tick.map_or(Request::Fence, |tick| Request::Rebase { tick }),
                    data: self.data.lock().expect("dados Lua").current.clone(),
                    sender: 0,
                    target: Some(manifest.name.clone()),
                    response: Some(tx),
                    expires: Some(std::time::Instant::now() + Duration::from_secs(1)),
                })
                .map_err(|_| LuaError("fila cheia na barreira"))?;
            rx.recv_timeout(Duration::from_secs(1))
                .map_err(|_| LuaError("barreira expirada"))??;
        }
        Ok(())
    }
    /// Drena pedidos apenas de callbacks síncronos confirmados pelo proprietário.
    pub fn drain_mutations(&self) -> Vec<aetheris_plugin_api::mutations::Mutation> {
        std::mem::take(&mut *self.mutations.lock().expect("escritas Lua"))
    }
    /// Troca apenas o contexto dos callbacks futuros; trabalhos enfileirados retêm sua origem.
    pub fn set_data(&self, context: DataContext) {
        self.data.lock().expect("dados Lua").current = context;
    }
    /// Drena somente gravações do mundo corrente, após callbacks bem-sucedidos.
    pub fn drain_data(&self, world: u64) -> Vec<DataWrite> {
        let mut hub = self.data.lock().expect("dados Lua");
        let mut out = Vec::new();
        let mut keep = Vec::new();
        for w in hub.pending.drain(..) {
            if w.world == world {
                out.push(w)
            } else {
                keep.push(w)
            }
        }
        hub.pending = keep;
        out
    }
    /// Contratos completos de comandos Lua, com a mesma política usada pelo runtime WASM.
    pub fn command_specs(
        &self,
    ) -> Result<Vec<aetheris_plugin_api::commands::CommandSpec>, LuaError> {
        let mut specs = Vec::new();
        for (m, _) in &self.infos {
            let names = self
                .commands
                .iter()
                .filter(|(_, owner)| *owner == &m.name)
                .map(|(name, _)| name.clone())
                .collect::<Vec<_>>();
            specs.extend(
                m.command_specs(aetheris_plugin_api::commands::Origin::Lua, &names)
                    .map_err(|_| LuaError("política de comando inválida"))?,
            );
        }
        Ok(specs)
    }
    /// Leituras necessárias aos processos habilitados, sem IPC.
    pub fn snapshot_needs(&self) -> (bool, bool) {
        (
            self.infos.iter().any(|(m, s)| {
                s.load(Ordering::Acquire)
                    && (m.permissions.entities_read || m.permissions.entities_write)
            }),
            self.infos.iter().any(|(m, s)| {
                s.load(Ordering::Acquire)
                    && (m.permissions.inventory_read || m.permissions.inventory_write)
            }),
        )
    }
    /// Estado por processo observado pelo supervisor, sem IPC no tick.
    pub fn plugin_infos(&self) -> Vec<aetheris_plugin_api::commands::PluginInfo> {
        self.infos
            .iter()
            .map(|(m, s)| aetheris_plugin_api::commands::PluginInfo {
                name: m.name.clone(),
                version: m.version.clone(),
                origin: aetheris_plugin_api::commands::Origin::Lua,
                enabled: s.load(Ordering::Acquire),
                commands: self
                    .commands
                    .iter()
                    .filter(|(_, owner)| *owner == &m.name)
                    .map(|(n, _)| n.clone())
                    .collect(),
                permissions: std::iter::once(format!("{:?}", m.permissions))
                    .chain(m.declared_command_permissions())
                    .collect(),
                dependencies: m.dependencies.clone(),
            })
            .collect()
    }
    /// Comando só é consumido se existe e a fila aceita; o proprietário valida sender no retorno.
    pub fn command_names(&self) -> impl Iterator<Item = &str> {
        self.commands.keys().map(String::as_str)
    }
    /// Comando só é consumido se existe e a fila aceita; o proprietário valida sender no retorno.
    pub fn command(&self, name: &str, sender: u64) -> Result<bool, LuaError> {
        if !self.commands.contains_key(name) {
            return Ok(false);
        }
        self.jobs
            .try_send(Job {
                data: self.data.lock().expect("dados Lua").current.clone(),
                request: Request::Command { name: name.into() },
                sender,
                target: None,
                response: None,
                expires: None,
            })
            .map_err(|_| LuaError("fila cheia/encerrada"))?;
        Ok(true)
    }
    /// Notificação não cancelável, limitada pela fila; descarte é reportado ao chamador.
    pub fn tick(&self, tick: u64) -> Result<(), LuaError> {
        self.begin_tick(tick);
        self.jobs
            .try_send(Job {
                data: self.data.lock().expect("dados Lua").current.clone(),
                request: Request::Tick { tick },
                sender: 0,
                target: None,
                response: None,
                expires: None,
            })
            .map_err(|_| LuaError("fila cheia/encerrada"))
    }
    /// Enfileira tarefas com janela limitada, sem herdar jogador de comando anterior.
    pub fn tick_with_world(
        &self,
        tick: u64,
        world: aetheris_plugin_api::access::WorldSnapshot,
    ) -> Result<(), LuaError> {
        if !world.valid() {
            return Err(LuaError("janela inválida"));
        }
        self.begin_tick(tick);
        self.jobs
            .try_send(Job {
                data: self.data.lock().expect("dados Lua").current.clone(),
                request: Request::ContextTick { tick, world },
                sender: 0,
                target: None,
                response: None,
                expires: None,
            })
            .map_err(|_| LuaError("fila cheia/encerrada"))
    }
    /// Renova o orçamento global apenas quando o tick avança.
    pub fn begin_tick(&self, tick: u64) {
        let mut budget = self.budget.lock().expect("orçamento Lua");
        if budget.0.is_none_or(|old| tick > old) {
            *budget = (Some(tick), 128, Duration::ZERO);
        }
    }
    fn call_sync(&self, target: String, request: Request) -> Result<Response, LuaError> {
        {
            let mut b = self.budget.lock().expect("orçamento Lua");
            if b.1 == 0 || b.2 >= Duration::from_millis(10) {
                return Err(LuaError("cota global por tick"));
            }
            b.1 -= 1;
        }
        let wait = if request.large_window() {
            LARGE_CALLBACK_WAIT
        } else {
            Duration::from_millis(20)
        };
        let start = std::time::Instant::now();
        let (tx, rx) = mpsc::sync_channel(1);
        self.jobs
            .try_send(Job {
                data: self.data.lock().expect("dados Lua").current.clone(),
                request,
                sender: 0,
                target: Some(target),
                response: Some(tx),
                expires: Some(start + wait),
            })
            .map_err(|_| LuaError("fila cheia"))?;
        let result = rx
            .recv_timeout(wait)
            .map_err(|_| LuaError("prazo da decisão"));
        self.budget.lock().expect("orçamento Lua").2 += start.elapsed();
        let mut response = result??;
        let mut pending = self.mutations.lock().expect("escritas Lua");
        if pending.len() + response.mutations.len() > 512 {
            return Err(LuaError("backlog de escritas"));
        }
        self.data
            .lock()
            .expect("dados Lua")
            .publish(std::mem::take(&mut response.data_writes))?;
        pending.extend(std::mem::take(&mut response.mutations));
        Ok(response)
    }
    /// Decisão síncrona por prioridade/nome; qualquer erro veta antes do commit.
    pub fn dispatch(
        &self,
        event: &aetheris_plugin_api::GameplayEvent<'_>,
        snapshot: Option<&aetheris_plugin_api::EngineSnapshot>,
        cancelled: bool,
    ) -> Result<bool, LuaError> {
        self.dispatch_with_world(event, snapshot, None, cancelled)
    }
    /// Inclui janela de mundo em eventos sem jogador.
    pub fn dispatch_with_world(
        &self,
        event: &aetheris_plugin_api::GameplayEvent<'_>,
        snapshot: Option<&aetheris_plugin_api::EngineSnapshot>,
        world: Option<&aetheris_plugin_api::access::WorldSnapshot>,
        mut cancelled: bool,
    ) -> Result<bool, LuaError> {
        if world.is_some_and(|w| {
            !w.valid()
                || event.world().is_some_and(|id| id.0.get() != w.world)
                || snapshot.is_some_and(|s| s.player.world.0.get() != w.world)
        }) {
            return Err(LuaError("janela inválida"));
        }
        let payload = event.payload().map_err(|_| LuaError("evento inválido"))?;
        if snapshot.is_some_and(|s| !s.valid_for(event.player())) {
            return Err(LuaError("snapshot inválido"));
        }
        for (_, name, kind) in &self.subscriptions {
            if *kind != event.kind() as i32 {
                continue;
            }
            if self
                .infos
                .iter()
                .find(|(m, _)| &m.name == name)
                .is_none_or(|(_, s)| !s.load(Ordering::Acquire))
            {
                continue;
            }
            let response = self.call_sync(
                name.clone(),
                Request::Gameplay {
                    kind: *kind,
                    world: world.cloned(),
                    player: event.player().map_or(0, |p| p.get()),
                    payload: payload.clone(),
                    snapshot: snapshot.cloned(),
                    cancelled,
                },
            )?;
            cancelled |= response.cancelled;
        }
        Ok(cancelled)
    }
    /// Executa comando após autorização do registro público; preserva argumentos e sender.
    pub fn command_with_snapshot(
        &self,
        name: &str,
        sender: u64,
        args: &[String],
        snapshot: Option<&aetheris_plugin_api::EngineSnapshot>,
    ) -> Result<Option<Response>, LuaError> {
        let Some(owner) = self.commands.get(name) else {
            return Ok(None);
        };
        if snapshot.is_some_and(|s| !s.valid_for(aetheris_plugin_api::PlayerHandle::new(sender))) {
            return Err(LuaError("snapshot inválido"));
        }
        self.call_sync(
            owner.clone(),
            Request::ContextCommand {
                name: name.into(),
                sender,
                args: args.to_vec(),
                snapshot: snapshot.cloned(),
            },
        )
        .map(Some)
    }
    /// Quantidade de processos habilitados; timeout/trap reduz o contador.
    pub fn active_count(&self) -> usize {
        self.active.load(Ordering::Acquire)
    }
    /// Descartes por saturação da fila de saída, para métricas/diagnóstico explícitos.
    pub fn take_dropped_outputs(&self) -> u64 {
        self.dropped.swap(0, Ordering::AcqRel)
    }
    /// Drena até 64 resultados, sem espera.
    pub fn drain(&self) -> Vec<Output> {
        (0..64)
            .filter_map(|_| self.outputs.try_recv().ok())
            .collect()
    }
    /// Cancelamento e join liberam todos os filhos, inclusive após timeout.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        self.active.store(0, Ordering::Release);
    }
}
impl Drop for LuaManager {
    fn drop(&mut self) {
        self.shutdown();
    }
}
