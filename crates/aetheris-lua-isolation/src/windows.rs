//! AppContainer sem capacidades + Job Object, criado suspenso e limitado antes de executar.
use std::{
    ffi::{OsStr, c_void},
    fs::File,
    io,
    mem::{size_of, zeroed},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::ExitStatusExt,
    },
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Security::{Authorization::*, Isolation::*, *},
    Storage::FileSystem::{FILE_GENERIC_EXECUTE, FILE_GENERIC_READ},
    System::{JobObjects::*, Pipes::CreatePipe, Threading::*},
};
const MEMORY: usize = 512 * 1024 * 1024;
const FLAGS: u32 = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
    | JOB_OBJECT_LIMIT_PROCESS_MEMORY;
/// Entrada do worker; somente o pipe é herdado pelo filho.
pub type Input = File;
/// Processo com job proprietário e cópia executável privada, removida após encerramento.
pub struct Child {
    /// Pipe pai→worker.
    pub stdin: Option<File>,
    /// Pipe worker→pai.
    pub stdout: Option<File>,
    process: OwnedHandle,
    job: OwnedHandle,
    _bundle: tempfile::TempDir,
}
impl Child {
    /// Encerra todos os processos associados ao job.
    pub fn kill(&mut self) -> io::Result<()> {
        // SAFETY: job é um handle vivo, de propriedade exclusiva desta instância.
        check(unsafe { TerminateJobObject(self.job.as_raw_handle(), 1) })
    }
    /// Aguarda o processo e confirma que o handle segue válido.
    pub fn wait(&mut self) -> io::Result<std::process::ExitStatus> {
        // SAFETY: handle vivo; nenhum ponteiro é dereferenciado pela chamada.
        let result = unsafe { WaitForSingleObject(self.process.as_raw_handle(), INFINITE) };
        if result == WAIT_FAILED {
            Err(io::Error::last_os_error())
        } else {
            let mut code = 0;
            // SAFETY: handle vivo e saída DWORD válida após sinalização do processo.
            check(unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) })?;
            Ok(std::process::ExitStatus::from_raw(code))
        }
    }
}
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.kill();
        let _ = self.wait();
    }
}
fn wide(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut value: Vec<_> = value.encode_wide().collect();
    if value.contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "caminho contém NUL",
        ));
    }
    value.push(0);
    Ok(value)
}
fn check(ok: i32) -> io::Result<()> {
    if ok == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn status(code: u32) -> io::Result<()> {
    if code == 0 {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(code as i32))
    }
}
fn owned(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: chamador entrega um handle novo de uma API Create*, sem outro proprietário.
    Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
}
struct Sid(PSID);
impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: DeriveAppContainerSidFromAppContainerName exige liberação por FreeSid.
        unsafe {
            FreeSid(self.0);
        }
    }
}
struct Local(*mut c_void);
impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: ACL/descriptor retornados pelas APIs de segurança usam LocalAlloc.
        unsafe {
            LocalFree(self.0);
        }
    }
}
fn allow_read(path: &Path, sid: PSID) -> io::Result<()> {
    let path = wide(path.as_os_str())?;
    let mut acl = null_mut();
    let mut descriptor = null_mut();
    // SAFETY: path terminado em NUL; saídas têm armazenamento válido por toda a chamada.
    status(unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut acl,
            null_mut(),
            &mut descriptor,
        )
    })?;
    let _descriptor = Local(descriptor);
    let mut entry = EXPLICIT_ACCESS_W {
        grfAccessPermissions: FILE_GENERIC_READ | FILE_GENERIC_EXECUTE,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: 0,
        // SAFETY: campos zero são valores válidos de inicialização para TRUSTEE_W.
        Trustee: unsafe { zeroed() },
    };
    // SAFETY: SID permanece vivo; BuildTrusteeWithSidW armazena seu ponteiro até SetEntriesInAclW.
    unsafe {
        BuildTrusteeWithSidW(&mut entry.Trustee, sid);
    }
    let mut updated = null_mut();
    // SAFETY: entrada/ACL/SID válidos; saída é liberada por LocalFree.
    status(unsafe { SetEntriesInAclW(1, &entry, acl, &mut updated) })?;
    let _updated = Local(updated.cast());
    // SAFETY: somente a DACL da cópia privada recebe ACE de leitura; repo não é alterado.
    status(unsafe {
        SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            updated,
            null_mut(),
        )
    })
}
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let mut read = null_mut();
    let mut write = null_mut();
    let security = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: null_mut(),
        bInheritHandle: 1,
    };
    // SAFETY: saídas locais válidas; cada handle passa a um único OwnedHandle.
    check(unsafe { CreatePipe(&mut read, &mut write, &security, 0) })?;
    Ok((owned(read)?, owned(write)?))
}
struct Attributes {
    _buffer: Vec<usize>,
    pointer: LPPROC_THREAD_ATTRIBUTE_LIST,
}
impl Attributes {
    fn new() -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: primeira chamada consulta tamanho; retorno falso é esperado.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut bytes);
        }
        if bytes == 0 {
            return Err(io::Error::last_os_error());
        }
        let mut buffer = vec![0usize; bytes.div_ceil(size_of::<usize>())];
        let pointer = buffer.as_mut_ptr().cast();
        // SAFETY: buffer alinhado para ponteiros, tamanho consultado, retido até Delete*.
        check(unsafe { InitializeProcThreadAttributeList(pointer, 2, 0, &mut bytes) })?;
        Ok(Self {
            _buffer: buffer,
            pointer,
        })
    }
    fn set<T>(&mut self, attribute: u32, value: &T) -> io::Result<()> {
        // SAFETY: value não é movido até CreateProcessW retornar; tamanho corresponde a T.
        check(unsafe {
            UpdateProcThreadAttribute(
                self.pointer,
                0,
                attribute as usize,
                (value as *const T).cast(),
                size_of::<T>(),
                null_mut(),
                null(),
            )
        })
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: lista inicializada, liberada antes do buffer proprietário.
        unsafe {
            DeleteProcThreadAttributeList(self.pointer);
        }
    }
}
/// Lança uma cópia privada em AppContainer sem rede/capacidades; falha sem fallback permissivo.
pub fn spawn(worker: &Path) -> io::Result<Child> {
    launch(worker, None)
}
/// Executa a sonda de isolamento com arquivo-canário fornecido pelo teste nativo.
pub fn spawn_probe(worker: &Path, canary: &Path) -> io::Result<Child> {
    launch(worker, Some(canary))
}
fn launch(worker: &Path, canary: Option<&Path>) -> io::Result<Child> {
    let bundle = tempfile::Builder::new().prefix("aetheris-lua-").tempdir()?;
    let executable = bundle.path().join("aetheris-lua-worker.exe");
    std::fs::copy(worker, &executable)?;
    let name = wide(OsStr::new(&format!(
        "Aetheris.Lua.{}.{}",
        std::process::id(),
        bundle.path().file_name().unwrap().to_string_lossy()
    )))?;
    let mut sid = null_mut();
    // SAFETY: nome NUL e saída válida; SID derivado não cria perfil/diretório gravável.
    let hr = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
    if hr < 0 {
        return Err(io::Error::other(format!("AppContainer HRESULT {hr:#x}")));
    }
    let sid = Sid(sid);
    allow_read(bundle.path(), sid.0)?;
    allow_read(&executable, sid.0)?;
    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: sid.0,
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let (child_in, parent_in) = pipe()?;
    let (parent_out, child_out) = pipe()?;
    for handle in [&parent_in, &parent_out] {
        // SAFETY: handles vivos pertencem ao host e não devem ser herdados.
        check(unsafe { SetHandleInformation(handle.as_raw_handle(), HANDLE_FLAG_INHERIT, 0) })?;
    }
    // SAFETY: nenhum atributo de segurança/nome solicitado; novo handle retorna ao host.
    let job = owned(unsafe { CreateJobObjectW(null(), null()) })?;
    // SAFETY: estrutura Windows plain-data admite zero como estado inicial.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    limits.BasicLimitInformation.LimitFlags = FLAGS;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.ProcessMemoryLimit = MEMORY;
    // SAFETY: estrutura exata e tamanho exigidos pela classe informada.
    check(unsafe {
        SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        )
    })?;
    let handles = [child_in.as_raw_handle(), child_out.as_raw_handle()];
    let mut attributes = Attributes::new()?;
    attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
    attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;
    // SAFETY: STARTUPINFOEXW/PROCESS_INFORMATION são estruturas plain-data Windows.
    let mut startup: STARTUPINFOEXW = unsafe { zeroed() };
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = handles[0];
    startup.StartupInfo.hStdOutput = handles[1];
    startup.StartupInfo.hStdError = handles[1];
    startup.lpAttributeList = attributes.pointer;
    let executable = wide(executable.as_os_str())?;
    let cwd = wide(bundle.path().as_os_str())?;
    let mut command_line = format!(
        "\"{}\"",
        bundle.path().join("aetheris-lua-worker.exe").display()
    );
    if let Some(canary) = canary {
        // Caminho Windows não contém aspas; rejeitamos entradas não representáveis.
        if canary.as_os_str().encode_wide().any(|c| c == 34 || c == 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "canário inválido",
            ));
        }
        command_line.push_str(&format!(" --sandbox-probe \"{}\"", canary.display()));
    }
    let mut command = wide(OsStr::new(&command_line))?;
    let environment = [0u16, 0u16];
    // SAFETY: saídas inicializadas; buffers, SID, atributos e handles vivem até retorno.
    let mut info: PROCESS_INFORMATION = unsafe { zeroed() };
    // SAFETY: caminho explícito e linha citada; ambiente vazio UTF-16; processo nasce suspenso.
    check(unsafe {
        CreateProcessW(
            executable.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_SUSPENDED
                | CREATE_NO_WINDOW
                | CREATE_UNICODE_ENVIRONMENT
                | EXTENDED_STARTUPINFO_PRESENT,
            environment.as_ptr().cast(),
            cwd.as_ptr(),
            &startup.StartupInfo,
            &mut info,
        )
    })?;
    let process = owned(info.hProcess)?;
    let thread = owned(info.hThread)?;
    // SAFETY: processo suspenso, job configurado; nenhuma fonte Lua foi executada.
    let assigned =
        unsafe { AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) };
    if assigned == 0 {
        let error = io::Error::last_os_error();
        // SAFETY: processo ainda suspenso e pertencente ao host; encerra em erro de isolamento.
        unsafe {
            TerminateProcess(process.as_raw_handle(), 1);
            WaitForSingleObject(process.as_raw_handle(), INFINITE);
        }
        return Err(error);
    }
    // SAFETY: pipes criados nesta função, ownership movido uma única vez de OwnedHandle para File.
    let mut child = Child {
        stdin: Some(File::from(parent_in)),
        stdout: Some(File::from(parent_out)),
        process,
        job,
        _bundle: bundle,
    };
    // SAFETY: handle da thread primária suspensa, processo já confinado no job.
    if unsafe { ResumeThread(thread.as_raw_handle()) } == u32::MAX {
        let error = io::Error::last_os_error();
        let _ = child.kill();
        return Err(error);
    }
    Ok(child)
}
/// Recusa inicialização fora de AppContainer ou sem cotas obrigatórias de Job Object.
pub fn verify_worker() -> io::Result<()> {
    let mut token = null_mut();
    // SAFETY: pseudo-handle válido para este processo; saída token recebe ownership.
    check(unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) })?;
    let token = owned(token)?;
    let mut is_container = 0u32;
    let mut size = 0;
    // SAFETY: TokenIsAppContainer escreve DWORD; tamanho/ponteiro correspondem ao tipo.
    check(unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenIsAppContainer,
            (&mut is_container as *mut u32).cast(),
            size_of::<u32>() as u32,
            &mut size,
        )
    })?;
    if is_container != 1 {
        return Err(io::Error::other("worker sem AppContainer"));
    }
    // SAFETY: estrutura plain-data, consulta o job do processo corrente.
    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = unsafe { zeroed() };
    // SAFETY: saída e tamanho correspondem à classe; handle nulo consulta job atual.
    check(unsafe {
        QueryInformationJobObject(
            null_mut(),
            JobObjectExtendedLimitInformation,
            (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
            null_mut(),
        )
    })?;
    if limits.BasicLimitInformation.LimitFlags & FLAGS != FLAGS
        || limits.BasicLimitInformation.ActiveProcessLimit != 1
        || limits.ProcessMemoryLimit == 0
        || limits.ProcessMemoryLimit > MEMORY
    {
        return Err(io::Error::other("job do worker sem cotas obrigatórias"));
    }
    Ok(())
}
