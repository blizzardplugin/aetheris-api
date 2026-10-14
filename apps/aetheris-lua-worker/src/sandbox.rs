//! Filtro allowlist após inicialização do VM, antes de executar fonte não confiável.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn limits() -> Result<(), Box<dyn std::error::Error>> {
    rlimit::Resource::AS.set(512 * 1024 * 1024, 512 * 1024 * 1024)?;
    rlimit::Resource::CORE.set(0, 0)?;
    rlimit::Resource::FSIZE.set(0, 0)?;
    rlimit::Resource::NOFILE.set(3, 3)?;
    Ok(())
}
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub fn apply() -> Result<(), Box<dyn std::error::Error>> {
    use seccompiler::{
        BpfProgram, SeccompAction as Action, SeccompCmpArgLen as Len, SeccompCmpOp as Op,
        SeccompCondition as Condition, SeccompFilter, SeccompRule as Rule,
    };
    use std::collections::BTreeMap;
    let mut rules = BTreeMap::new();
    for syscall in [
        libc::SYS_brk,
        libc::SYS_munmap,
        libc::SYS_madvise,
        libc::SYS_futex,
        libc::SYS_clock_gettime,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigreturn,
        libc::SYS_sigaltstack,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ] {
        rules.insert(syscall, Vec::new());
    }
    rules.insert(
        libc::SYS_read,
        vec![Rule::new(vec![Condition::new(0, Len::Dword, Op::Eq, 0)?])?],
    );
    rules.insert(
        libc::SYS_write,
        vec![Rule::new(vec![Condition::new(0, Len::Dword, Op::Eq, 1)?])?],
    );
    let no_exec = Condition::new(2, Len::Dword, Op::MaskedEq(libc::PROT_EXEC as u64), 0)?;
    rules.insert(libc::SYS_mprotect, vec![Rule::new(vec![no_exec.clone()])?]);
    rules.insert(
        libc::SYS_mmap,
        vec![Rule::new(vec![
            no_exec,
            Condition::new(4, Len::Dword, Op::Eq, u32::MAX as u64)?,
        ])?],
    );
    let filter: BpfProgram = SeccompFilter::new(
        rules,
        Action::Errno(libc::EPERM as u32),
        Action::Allow,
        std::env::consts::ARCH.try_into()?,
    )?
    .try_into()?;
    seccompiler::apply_filter_all_threads(&filter)?;
    Ok(())
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn limits() -> Result<(), Box<dyn std::error::Error>> {
    Err("sandbox Lua exige Linux x86_64".into())
}
#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn apply() -> Result<(), Box<dyn std::error::Error>> {
    Err("sandbox Lua exige Linux x86_64".into())
}
