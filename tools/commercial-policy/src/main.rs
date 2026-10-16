use aetheris_commercial_policy::{Policy, Usage, evaluate};
use aetheris_licensing::{InstanceStore, LicenseVerifier, VerifierConfig};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    io::Read,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    issuer: String,
    trusted_spki: Vec<String>,
    max_offline_grace_seconds: u64,
    clock_skew_seconds: u64,
    policy: Policy,
}
fn read(path: &str, max: usize) -> Result<Vec<u8>, String> {
    let metadata = std::fs::symlink_metadata(path).map_err(|_| "arquivo não encontrado")?;
    if !metadata.is_file() || metadata.len() > max as u64 {
        return Err("arquivo inválido ou excede cota".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(|_| "falha de leitura")?
        .take((max + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|_| "falha de leitura")?;
    if bytes.len() > max {
        return Err("arquivo excede cota".into());
    }
    Ok(bytes)
}
fn run() -> Result<bool, String> {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("check") {
        return Err("uso: aetheris-commercial-policy check --config ARQUIVO --license ENVELOPE --data DIRETÓRIO --instance UUID --players N --instances N [--feature NOME] [--purpose run_server|redistribute_api]".into());
    }
    let mut values = BTreeMap::new();
    while let Some(key) = args.next() {
        if ![
            "--config",
            "--license",
            "--data",
            "--instance",
            "--players",
            "--instances",
            "--feature",
            "--purpose",
        ]
        .contains(&key.as_str())
            || values.contains_key(&key)
        {
            return Err("argumento desconhecido ou duplicado".into());
        }
        values.insert(key, args.next().ok_or("argumento sem valor")?);
    }
    let arg = |name: &str| {
        values
            .get(name)
            .map(String::as_str)
            .ok_or_else(|| format!("argumento obrigatório: {name}"))
    };
    let bytes = read(arg("--config")?, 1_048_576)?;
    let settings: Settings =
        toml::from_str(std::str::from_utf8(&bytes).map_err(|_| "configuração não UTF-8")?)
            .map_err(|_| "configuração inválida")?;
    settings.policy.validate()?;
    let verifier = LicenseVerifier::new(VerifierConfig {
        issuer: settings.issuer,
        trusted_spki: settings.trusted_spki,
        max_offline_grace_seconds: settings.max_offline_grace_seconds,
        clock_skew_seconds: settings.clock_skew_seconds,
    })
    .map_err(|e| e.to_string())?;
    let instance = Uuid::parse_str(arg("--instance")?).map_err(|_| "UUID inválida")?;
    let redistribute_api = match values
        .get("--purpose")
        .map(String::as_str)
        .unwrap_or("run_server")
    {
        "run_server" => false,
        "redistribute_api" => true,
        _ => return Err("finalidade desconhecida".into()),
    };
    let usage = Usage {
        current_players: arg("--players")?
            .parse()
            .map_err(|_| "número de jogadores inválido")?,
        instances_including_candidate: arg("--instances")?
            .parse()
            .map_err(|_| "número de instâncias inválido")?,
        requested_feature: values.get("--feature").cloned(),
        redistribute_api,
    };
    if usage.instances_including_candidate == 0 {
        return Err("instâncias deve incluir a candidata e ser maior que zero".into());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "relógio inválido")?
        .as_secs();
    let envelope = read(arg("--license")?, aetheris_licensing::MAX_ENVELOPE_BYTES)?;
    let verified = verifier
        .verify(&envelope, instance, now)
        .map_err(|e| e.to_string())?;
    let mut decision = evaluate(&settings.policy, &verifier, &verified, now, &usage)?;
    // Diretório explícito: não abre world/config do servidor nem edita seus arquivos.
    let mut store = InstanceStore::open(&PathBuf::from(arg("--data")?), Some(instance))
        .map_err(|e| e.to_string())?;
    let state = store
        .accept(&verifier, &envelope, now)
        .map_err(|e| e.to_string())?;
    // O watermark do cache pode ajustar now dentro do skew. Use a decisão conservadora
    // correspondente à avaliação persistida, sem prolongar grace/expiração.
    if state != decision.license_state {
        return Err(
            "relógio inferior ao watermark; sincronize o relógio antes da avaliação".into(),
        );
    }
    decision.license_state = state;
    println!(
        "{}",
        serde_json::to_string_pretty(&decision).map_err(|_| "falha ao serializar decisão")?
    );
    Ok(decision.allow_start && decision.feature_allowed != Some(false))
}
fn main() {
    match run() {
        Ok(allowed) => std::process::exit(if allowed { 0 } else { 2 }),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
