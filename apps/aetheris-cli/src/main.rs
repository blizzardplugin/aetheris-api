//! Operações administrativas de licença assinada e inspeção somente leitura de mundos.
mod world_generate;
mod world_inspect;
mod world_migrate;
use aetheris_licensing::{
    InstanceStore, LicenseError, LicenseState, LicenseVerifier, MAX_ENVELOPE_BYTES, VerifierConfig,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const MAX_CONFIG_BYTES: usize = 16384;

#[derive(Debug, thiserror::Error)]
enum CliError {
    #[error(transparent)]
    Migration(#[from] aetheris_migration::Error),
    #[error("argumentos inválidos; use --help")]
    Arguments,
    #[error(transparent)]
    Activation(#[from] aetheris_licensing::activation::ActivationError),
    #[error("configuração de licenciamento inválida ou fora dos limites")]
    Config,
    #[error("arquivo excede o limite permitido")]
    Size,
    #[error("relógio do sistema anterior à época Unix")]
    Clock,
    #[error("{0}")]
    License(#[from] LicenseError),
    #[error("{0}")]
    Anvil(#[from] aetheris_anvil::AnvilError),
    #[error("falha de arquivo: {0}")]
    Io(#[from] std::io::Error),
    #[error("não foi possível serializar o resultado")]
    Output,
}

#[derive(Clone, Copy)]
enum Operation {
    Init,
    Import,
    Status,
    Activate,
}
struct Arguments {
    operation: Operation,
    data: Option<PathBuf>,
    config: Option<PathBuf>,
    license: Option<PathBuf>,
    instance: Option<Uuid>,
    json: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    issuer: String,
    trusted_spki: Vec<String>,
    data_path: Option<PathBuf>,
    #[serde(default = "default_grace")]
    max_offline_grace_seconds: u64,
    #[serde(default = "default_skew")]
    clock_skew_seconds: u64,
    #[serde(default = "default_language")]
    language: String,
    activation: Option<aetheris_licensing::activation::ActivationConfig>,
}
fn default_grace() -> u64 {
    86400
}
fn default_skew() -> u64 {
    60
}
fn default_language() -> String {
    "pt-BR".into()
}

struct Catalog {
    values: BTreeMap<String, String>,
}
impl Catalog {
    fn new(language: &str) -> Self {
        let source = if language == "en-US" {
            include_str!("../locales/en-US.toml")
        } else {
            include_str!("../locales/pt-BR.toml")
        };
        Self {
            values: toml::from_str(source).expect("catálogo incluído deve ser válido"),
        }
    }
    fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.values.get(key).map(String::as_str).unwrap_or(key)
    }
}
#[derive(Serialize)]
struct Report {
    operation: &'static str,
    instance_id: Uuid,
    license_state: Option<LicenseState>,
    online_activation_implemented: bool,
    server_policy_applied: bool,
}

fn arguments(input: impl IntoIterator<Item = OsString>) -> Result<Option<Arguments>, CliError> {
    let mut args = input.into_iter();
    let Some(first) = args.next() else {
        return Ok(None);
    };
    if first == "--help" || first == "-h" {
        return Ok(None);
    }
    if first != "license" {
        return Err(CliError::Arguments);
    }
    let operation = match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("init") => Operation::Init,
        Some("import") => Operation::Import,
        Some("status") => Operation::Status,
        Some("activate") | Some("refresh") => Operation::Activate,
        _ => return Err(CliError::Arguments),
    };
    let mut result = Arguments {
        operation,
        data: None,
        config: None,
        license: None,
        instance: None,
        json: false,
    };
    let mut count = 0;
    while let Some(arg) = args.next() {
        count += 1;
        if count > 16 {
            return Err(CliError::Arguments);
        }
        match arg.to_str() {
            Some("--data") if result.data.is_none() => {
                result.data = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?));
            }
            Some("--config") if result.config.is_none() => {
                result.config = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?));
            }
            Some("--license") if result.license.is_none() => {
                result.license = Some(PathBuf::from(args.next().ok_or(CliError::Arguments)?));
            }
            Some("--instance") if result.instance.is_none() => {
                let id = args.next().ok_or(CliError::Arguments)?;
                result.instance = Some(
                    id.to_str()
                        .and_then(|id| Uuid::parse_str(id).ok())
                        .filter(|id| !id.is_nil())
                        .ok_or(CliError::Arguments)?,
                );
            }
            Some("--json") if !result.json => result.json = true,
            Some("--help") | Some("-h") => return Ok(None),
            _ => return Err(CliError::Arguments),
        }
    }
    let valid = match result.operation {
        Operation::Init => {
            result.data.is_some() && result.config.is_none() && result.license.is_none()
        }
        Operation::Import => {
            result.config.is_some() && result.license.is_some() && result.instance.is_none()
        }
        Operation::Status | Operation::Activate => {
            result.config.is_some() && result.license.is_none() && result.instance.is_none()
        }
    };
    if !valid {
        return Err(CliError::Arguments);
    }
    Ok(Some(result))
}

fn read_bounded(path: &Path, max: usize) -> Result<Vec<u8>, CliError> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(CliError::Config);
    }
    let file = File::open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(CliError::Config);
    }
    if metadata.len() > max as u64 {
        return Err(CliError::Size);
    }
    let mut bytes = Vec::new();
    file.take((max + 1) as u64).read_to_end(&mut bytes)?;
    if bytes.len() > max {
        return Err(CliError::Size);
    }
    Ok(bytes)
}
fn settings(path: &Path) -> Result<Settings, CliError> {
    let bytes = read_bounded(path, MAX_CONFIG_BYTES)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| CliError::Config)?;
    let settings: Settings = toml::from_str(text).map_err(|_| CliError::Config)?;
    if !matches!(settings.language.as_str(), "pt-BR" | "en-US") {
        return Err(CliError::Config);
    }
    Ok(settings)
}
fn now() -> Result<u64, CliError> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| CliError::Clock)?
        .as_secs())
}
fn execute(arguments: &Arguments) -> Result<(Report, Catalog), CliError> {
    if matches!(arguments.operation, Operation::Init) {
        let root = arguments.data.as_deref().ok_or(CliError::Arguments)?;
        if root.as_os_str().is_empty() {
            return Err(CliError::Arguments);
        }
        let store = InstanceStore::open(root, arguments.instance)?;
        return Ok((
            Report {
                operation: "license_init",
                instance_id: store.instance_id(),
                license_state: None,
                online_activation_implemented: true,
                server_policy_applied: false,
            },
            Catalog::new("pt-BR"),
        ));
    }
    let config_path = arguments.config.as_deref().ok_or(CliError::Arguments)?;
    let settings = settings(config_path)?;
    let catalog = Catalog::new(&settings.language);
    let root = match &arguments.data {
        Some(path) => path.clone(),
        None => {
            let path = settings.data_path.ok_or(CliError::Config)?;
            if path.as_os_str().is_empty() {
                return Err(CliError::Config);
            }
            if path.is_absolute() {
                path
            } else {
                config_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(path)
            }
        }
    };
    if root.as_os_str().is_empty() {
        return Err(CliError::Config);
    }
    let verifier = LicenseVerifier::new(VerifierConfig {
        issuer: settings.issuer,
        trusted_spki: settings.trusted_spki,
        max_offline_grace_seconds: settings.max_offline_grace_seconds,
        clock_skew_seconds: settings.clock_skew_seconds,
    })?;
    let mut store = InstanceStore::open(&root, None)?;
    let now = now()?;
    let state = match arguments.operation {
        Operation::Import => store.accept(
            &verifier,
            &read_bounded(
                arguments.license.as_deref().ok_or(CliError::Arguments)?,
                MAX_ENVELOPE_BYTES,
            )?,
            now,
        )?,
        Operation::Status => store.evaluate(&verifier, now)?,
        Operation::Activate => settings
            .activation
            .ok_or(CliError::Config)?
            .activate(&verifier, &mut store, now)?,
        Operation::Init => unreachable!("init retorna antes de carregar configuração"),
    };
    Ok((
        Report {
            operation: if matches!(arguments.operation, Operation::Import) {
                "license_import"
            } else {
                if matches!(arguments.operation, Operation::Activate) {
                    "license_activate"
                } else {
                    "license_status"
                }
            },
            instance_id: store.instance_id(),
            license_state: Some(state),
            online_activation_implemented: true,
            server_policy_applied: false,
        },
        catalog,
    ))
}
fn state_key(state: &LicenseState) -> &'static str {
    match state {
        LicenseState::Missing => "missing",
        LicenseState::NotYetValid => "not_yet_valid",
        LicenseState::Active { .. } => "active",
        LicenseState::OfflineGrace { .. } => "offline_grace",
        LicenseState::Expired => "expired",
        LicenseState::OfflineGraceExpired => "offline_grace_expired",
        LicenseState::Revoked => "revoked",
    }
}
fn run() -> Result<u8, CliError> {
    let mut input = std::env::args_os().skip(1).peekable();
    if input.peek().is_some_and(|first| first == "world") {
        let args: Vec<_> = input.collect();
        if args.get(1).is_some_and(|v| v == "generate") {
            return world_generate::run(args);
        }
        if args.get(1).is_some_and(|v| v == "migrate") {
            return world_migrate::run(args);
        }
        return world_inspect::run(args);
    }
    let Some(arguments) = arguments(input)? else {
        let catalog = Catalog::new("pt-BR");
        println!(
            "{}\n{}\n{}",
            catalog.get("usage"),
            catalog.get("world_usage"),
            catalog.get("migration_usage")
        );
        return Ok(0);
    };
    let (report, catalog) = execute(&arguments)?;
    if arguments.json {
        println!(
            "{}",
            serde_json::to_string(&report).map_err(|_| CliError::Output)?
        );
    } else {
        let message = match arguments.operation {
            Operation::Init => "initialized",
            Operation::Import => "imported",
            Operation::Status => "evaluated",
            Operation::Activate => "activated",
        };
        println!(
            "{}\n{}: {}\n{}: {}\n{}",
            catalog.get(message),
            catalog.get("instance"),
            report.instance_id,
            catalog.get("state"),
            catalog.get(
                report
                    .license_state
                    .as_ref()
                    .map(state_key)
                    .unwrap_or("not_checked")
            ),
            catalog.get("policy")
        );
    }
    Ok(
        if matches!(arguments.operation, Operation::Init)
            || matches!(
                report.license_state,
                Some(LicenseState::Active { .. } | LicenseState::OfflineGrace { .. })
            )
        {
            0
        } else {
            2
        },
    )
}
fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("{}: {error}", Catalog::new("pt-BR").get("error"));
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogs_have_identical_keys() {
        let br = Catalog::new("pt-BR");
        let en = Catalog::new("en-US");
        assert_eq!(
            br.values.keys().collect::<Vec<_>>(),
            en.values.keys().collect::<Vec<_>>()
        );
        assert_ne!(br.get("initialized"), en.get("initialized"));
    }
    #[test]
    fn arguments_reject_ambiguous_and_missing_values() {
        for input in [
            vec!["license", "init"],
            vec!["license", "status", "--data", "data"],
            vec!["license", "import", "--config", "a"],
            vec!["license", "init", "--data", "a", "--data", "b"],
            vec![
                "license",
                "init",
                "--data",
                "a",
                "--instance",
                "00000000-0000-0000-0000-000000000000",
            ],
        ] {
            assert!(arguments(input.iter().map(OsString::from)).is_err());
        }
        assert!(
            arguments(
                ["license", "init", "--data", "a", "--json"]
                    .iter()
                    .map(OsString::from)
            )
            .unwrap()
            .is_some()
        );
    }
    #[test]
    fn oversized_configuration_is_rejected_before_parsing() {
        let temp = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(temp.path(), vec![b' '; MAX_CONFIG_BYTES + 1]).unwrap();
        assert!(matches!(settings(temp.path()), Err(CliError::Size)));
    }
}
