//! Executável Lua restrito a Linux x86_64; outras plataformas falham explicitamente.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod runner;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod sandbox;
fn main() -> std::process::ExitCode {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        runner::main()
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        eprintln!("O runtime Lua isolado exige Linux x86_64.");
        std::process::ExitCode::FAILURE
    }
}
