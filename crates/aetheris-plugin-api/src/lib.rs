//! Contrato ABI v1: handles opacos, capacidades explícitas e limites finitos.
use serde::Deserialize;

/// Versão do ABI, independente da versão do produto.
pub const API_VERSION: u32 = 1;

/// Identidade de proprietário atribuída pelo servidor, nunca pelo módulo.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PluginId(pub u64);

/// Capacidades inicialmente implementadas; filesystem e rede não são concedidas.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Capabilities {
    /// Autoriza registro e execução de comandos.
    pub commands: bool,
    /// Autoriza assinatura de ServerTickEvent.
    pub events: bool,
    /// Solicitação não suportada nesta versão.
    pub filesystem: bool,
    /// Solicitação não suportada nesta versão.
    pub network: bool,
}

/// Cotas validadas antes de criar a instância.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limits {
    /// Memória linear máxima, em MiB.
    pub memory_mb: u32,
    /// Combustível renovado para cada chamada.
    pub execution_fuel: u64,
}

/// Manifesto obrigatório, sem concessões implícitas.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Nome estável do plugin.
    pub name: String,
    /// Versão de distribuição.
    pub version: String,
    /// Autoria declarada.
    pub author: String,
    /// Descrição do módulo.
    pub description: String,
    /// ABI requerido.
    pub api_version: u32,
    /// Somente wasm é implementado.
    pub runtime: String,
    /// Capacidades solicitadas.
    pub permissions: Capabilities,
    /// Cotas de execução.
    pub limits: Limits,
}

/// Erro de contrato antes da execução.
#[derive(Debug, thiserror::Error)]
#[error("manifesto incompatível ou fora dos limites")]
pub struct ManifestError;

impl Manifest {
    /// Verifica limites e capacidades; permissões não suportadas são rejeitadas.
    pub fn validate(&self) -> Result<(), ManifestError> {
        let valid = !self.name.is_empty()
            && self.name.len() <= 64
            && self
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
            && !self.version.is_empty()
            && self.author.len() <= 128
            && self.description.len() <= 1024
            && self.api_version == API_VERSION
            && self.runtime == "wasm"
            && !self.permissions.filesystem
            && !self.permissions.network
            && (1..=64).contains(&self.limits.memory_mb)
            && (1..=1_000_000).contains(&self.limits.execution_fuel);
        if valid { Ok(()) } else { Err(ManifestError) }
    }
}
