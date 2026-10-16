//! Configuração validada, localização e relógio monotônico de simulação.
pub mod config;
pub mod locale;
pub mod management;
pub mod tick;

/// Erros de inicialização com contexto, sem valores de credenciais.
#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    /// Falha de leitura de configuração.
    #[error("configuração: {0}")]
    Io(#[from] std::io::Error),
    /// TOML inválido.
    #[error("TOML inválido: {0}")]
    Toml(#[from] toml::de::Error),
    /// Valor não suportado ou fora dos limites.
    #[error("configuração inválida: {0}")]
    Invalid(&'static str),
}
