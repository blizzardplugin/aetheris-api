//! Supervisor LuaJIT em processo separado. IPC e espera ocorrem em thread própria.
use aetheris_plugin_api::Manifest;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::{BufRead, BufReader, Read, Write},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};
/// Limite de uma linha IPC, incluindo inicialização/fonte.
pub const MAX_IPC_BYTES: usize = 65536;
/// Mensagem pai→worker; ticks e comandos são notificações sem cancelamento síncrono.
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
    /// Comando registrado, sem argumentos nesta versão.
    Command {
        /// Nome ASCII sem slash.
        name: String,
    },
    /// Lifecycle controlado.
    Shutdown,
}
/// Resposta limitada do worker. Falha desativa somente seu processo.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Response {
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
    responses: mpsc::Receiver<Option<Response>>,
    reader: Option<JoinHandle<()>>,
}
impl Process {
    fn spawn(
        worker: &Path,
        manifest: Manifest,
        source: String,
    ) -> Result<(Self, Response), LuaError> {
        if !cfg!(all(target_os = "linux", target_arch = "x86_64")) {
            return Err(LuaError("Linux x86_64 obrigatório"));
        }
        manifest
            .validate_for("lua")
            .map_err(|_| LuaError("manifesto"))?;
        if manifest.permissions.events
            || manifest.permissions.players_read
            || manifest.permissions.world_read
        {
            return Err(LuaError(
                "somente comandos/tick assíncrono disponíveis para Lua",
            ));
        }
        let mut child = Command::new(worker)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| LuaError("executável worker"))?;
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
                    serde_json::from_slice::<Response>(&bytes).ok().filter(|r| {
                        r.commands.len() <= 32
                            && r.messages.len() <= 32
                            && r.commands.iter().all(|c| {
                                !c.is_empty()
                                    && !["stop", "status"].contains(&c.as_str())
                                    && c.len() <= 32
                                    && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
                            })
                            && r.messages.iter().all(|m| {
                                !m.is_empty() && m.len() <= 1024 && !m.chars().any(char::is_control)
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
        let response = self
            .responses
            .recv_timeout(timeout)
            .map_err(|_| LuaError("timeout IPC"))?
            .ok_or(LuaError("resposta inválida"))?;
        if !response.ok {
            return Err(LuaError("callback ou quota"));
        }
        Ok(response)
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
    sender: u64,
}
/// Filas finitas; try_send/try_recv nunca esperam execução Lua no tick.
pub struct LuaManager {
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
        mut before_load: impl FnMut(&Manifest) -> Result<(), LuaError>,
    ) -> Result<Self, LuaError> {
        if plugins.len() > 8 {
            return Err(LuaError("máximo oito processos"));
        }
        let mut processes = BTreeMap::new();
        let mut infos = Vec::new();
        let mut commands = BTreeMap::new();
        let mut initialized = Vec::new();
        for (manifest_path, module_path) in plugins {
            let manifest: Manifest = toml::from_str(&read(manifest_path, 16384)?)
                .map_err(|_| LuaError("manifesto TOML"))?;
            manifest
                .validate_for("lua")
                .map_err(|_| LuaError("política de manifesto inválida"))?;
            let name = manifest.name.clone();
            before_load(&manifest)?;
            if processes.contains_key(&name) {
                return Err(LuaError("nome duplicado"));
            }
            infos.push((manifest.clone(), Arc::new(AtomicBool::new(true))));
            let (process, response) =
                Process::spawn(worker, manifest.clone(), read(module_path, 32768)?)?;
            manifest
                .command_specs(
                    aetheris_plugin_api::commands::Origin::Lua,
                    &response.commands,
                )
                .map_err(|_| LuaError("comando declarado não registrado"))?;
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
        let owners = commands.clone();
        let statuses: BTreeMap<_, _> = infos
            .iter()
            .map(|(m, s)| (m.name.clone(), s.clone()))
            .collect();
        let thread = std::thread::spawn(move || {
            while !worker_stop.load(Ordering::Acquire) {
                let job = match rx.recv_timeout(Duration::from_millis(20)) {
                    Ok(job) => job,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                };
                let names: Vec<_> = match &job.request {
                    Request::Command { name } => owners.get(name).cloned().into_iter().collect(),
                    Request::Tick { .. } => processes.keys().cloned().collect(),
                    _ => Vec::new(),
                };
                for name in names {
                    let Some(process) = processes.get_mut(&name) else {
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
                    let result = process.call(&job.request, Duration::from_millis(100));
                    let failed = result.is_err();
                    let messages = result.map(|r| r.messages).unwrap_or_default();
                    if tx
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
                    if failed {
                        if let Some(s) = statuses.get(&name) {
                            s.store(false, Ordering::Release);
                        }
                        processes.remove(&name);
                        worker_active.store(processes.len(), Ordering::Release);
                    }
                }
            }
            for (_, mut process) in processes {
                let _ = process.call(&Request::Shutdown, Duration::from_millis(100));
            }
        });
        Ok(Self {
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
                request: Request::Command { name: name.into() },
                sender,
            })
            .map_err(|_| LuaError("fila cheia/encerrada"))?;
        Ok(true)
    }
    /// Notificação não cancelável, limitada pela fila; descarte é reportado ao chamador.
    pub fn tick(&self, tick: u64) -> Result<(), LuaError> {
        self.jobs
            .try_send(Job {
                request: Request::Tick { tick },
                sender: 0,
            })
            .map_err(|_| LuaError("fila cheia/encerrada"))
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
