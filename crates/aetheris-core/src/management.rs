//! Configuração administrativa opcional; ausência mantém defaults seguros.
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::Read,
    path::{Path, PathBuf},
};
/// Módulos opcionais incorporados ao binário.
#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct BuiltIns {
    /// Teleporte entre mundos carregados.
    pub worldtp: bool,
    /// Inspeção e ciclo de vida dos mundos.
    pub world_manager: bool,
    /// Métricas de ticks e callbacks.
    pub profiler: bool,
    /// Diagnóstico e validação de configuração.
    pub doctor: bool,
    /// Snapshots consistentes do overlay.
    pub backup: bool,
    /// Inspeção de plugins e capacidades.
    pub plugin_tools: bool,
    /// Inspeção de acesso e auditoria.
    pub security_tools: bool,
}
impl Default for BuiltIns {
    fn default() -> Self {
        Self {
            worldtp: true,
            world_manager: true,
            profiler: true,
            doctor: true,
            backup: true,
            plugin_tools: true,
            security_tools: true,
        }
    }
}
/// Um mundo adicional usa a configuração de mundo de um TOML validado existente.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManagedWorld {
    /// TOML do mundo adicional, relativo a aetheris.yml.
    pub config: PathBuf,
}
/// Extensões administrativas, independentes dos comandos essenciais.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "kebab-case")]
pub struct ManagementConfig {
    /// Módulos ativados no startup.
    pub built_in_plugins: BuiltIns,
    /// Mundos permitidos para carregamento explícito.
    pub worlds: BTreeMap<String, ManagedWorld>,
    #[serde(skip)]
    /// Arquivo YAML lido, quando presente.
    pub source: Option<PathBuf>,
    #[serde(skip)]
    /// Arquivo TOML principal para validação em worker.
    pub server_config: Option<PathBuf>,
}
impl ManagementConfig {
    /// Lê no máximo 64 KiB. Dependências não reativam módulos desabilitados implicitamente.
    pub fn load(path: &Path) -> Result<Self, String> {
        let mut s = String::new();
        match std::fs::File::open(path) {
            Ok(f) => {
                f.take(65537)
                    .read_to_string(&mut s)
                    .map_err(|e| e.to_string())?;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e.to_string()),
        }
        if s.len() > 65536 {
            return Err("aetheris.yml excede 64 KiB".into());
        }
        let mut c: Self = serde_yaml_ng::from_str(&s).map_err(|e| e.to_string())?;
        if c.worlds.len() > 8 {
            return Err("máximo 8 mundos adicionais".into());
        }
        for (name, w) in &mut c.worlds {
            if name == "default"
                || name.is_empty()
                || name.len() > 32
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
            {
                return Err("nome de mundo inválido".into());
            }
            w.config = path.parent().unwrap_or(Path::new(".")).join(&w.config);
        }
        c.source = Some(path.into());
        Ok(c)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yaml_defaults_and_unknown_fields() {
        let c: ManagementConfig =
            serde_yaml_ng::from_str("built-in-plugins:\n  doctor: false\nworlds: {}\n").unwrap();
        assert!(!c.built_in_plugins.doctor);
        assert!(c.built_in_plugins.worldtp);
        assert!(
            serde_yaml_ng::from_str::<ManagementConfig>("built-in-plugins:\n  typo: true").is_err()
        );
    }
}
