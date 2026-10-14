//! Exercita o executável: identidade, import, cache, revogação e saída de erro.
use aetheris_licensing::{IssuedStatus, LicenseClaims, SIGNING_DOMAIN, SignedEnvelope};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use p384::{
    ecdsa::{Signature, SigningKey, signature::Signer},
    pkcs8::EncodePublicKey,
};
use serde_json::Value;
use std::{
    path::Path,
    process::{Command, Output},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

fn cli(args: &[&std::ffi::OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aetheris-cli"))
        .args(args)
        .output()
        .unwrap()
}
fn parsed(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap()
}
fn sign(claims: &LicenseClaims) -> Vec<u8> {
    let payload = serde_json::to_vec(claims).unwrap();
    let signature: Signature = SigningKey::from_slice(&[9; 48])
        .unwrap()
        .sign(&[SIGNING_DOMAIN, payload.as_slice()].concat());
    serde_json::to_vec(&SignedEnvelope {
        schema_version: 1,
        algorithm: "ES384".into(),
        payload: URL_SAFE_NO_PAD.encode(payload),
        signature: URL_SAFE_NO_PAD.encode(signature.to_bytes()),
    })
    .unwrap()
}
fn config(path: &Path) {
    let key = SigningKey::from_slice(&[9; 48]).unwrap();
    let public = STANDARD.encode(key.verifying_key().to_public_key_der().unwrap().as_bytes());
    std::fs::write(path, format!("issuer = \"cli-test\"\ntrusted_spki = [\"{public}\"]\ndata_path = \"license-state\"\nmax_offline_grace_seconds = 60\nclock_skew_seconds = 2\n")).unwrap();
}
#[test]
fn real_cli_import_status_revocation_and_restart() {
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("license-state");
    let init = cli(&[
        "license".as_ref(),
        "init".as_ref(),
        "--data".as_ref(),
        data.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(init.status.success());
    let report = parsed(&init);
    assert!(report["license_state"].is_null());
    assert_eq!(report["online_activation_implemented"], true);
    assert_eq!(report["server_policy_applied"], false);
    let instance = Uuid::parse_str(report["instance_id"].as_str().unwrap()).unwrap();
    let settings = temp.path().join("licensing.toml");
    config(&settings);
    let status_args = [
        "license".as_ref(),
        "status".as_ref(),
        "--config".as_ref(),
        settings.as_os_str(),
        "--json".as_ref(),
    ];
    let missing = cli(&status_args);
    assert_eq!(missing.status.code(), Some(2));
    assert_eq!(parsed(&missing)["license_state"]["state"], "missing");
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut claims = LicenseClaims {
        schema_version: 1,
        issuer: "cli-test".into(),
        license_id: Uuid::from_u128(4),
        instance_id: instance,
        generation: 1,
        issued_at: now - 1,
        not_before: now - 1,
        expires_at: now + 300,
        refresh_after: now + 60,
        offline_grace_seconds: 60,
        status: IssuedStatus::Active,
    };
    let response = temp.path().join("response.json");
    std::fs::write(&response, sign(&claims)).unwrap();
    let import_args = [
        "license".as_ref(),
        "import".as_ref(),
        "--config".as_ref(),
        settings.as_os_str(),
        "--license".as_ref(),
        response.as_os_str(),
        "--json".as_ref(),
    ];
    let imported = cli(&import_args);
    assert!(imported.status.success());
    assert_eq!(parsed(&imported)["license_state"]["state"], "active");
    let active = cli(&status_args);
    assert!(active.status.success());
    assert_eq!(parsed(&active)["instance_id"], report["instance_id"]);
    claims.status = IssuedStatus::Revoked;
    claims.generation = 2;
    std::fs::write(&response, sign(&claims)).unwrap();
    let revoked = cli(&import_args);
    assert_eq!(revoked.status.code(), Some(2));
    assert_eq!(parsed(&revoked)["license_state"]["state"], "revoked");
    assert_eq!(
        parsed(&cli(&status_args))["license_state"]["state"],
        "revoked"
    );
    claims.status = IssuedStatus::Active;
    claims.generation = 1;
    std::fs::write(&response, sign(&claims)).unwrap();
    let replay = cli(&import_args);
    assert_eq!(replay.status.code(), Some(1));
    assert!(replay.stdout.is_empty());
    assert_eq!(
        parsed(&cli(&status_args))["license_state"]["state"],
        "revoked"
    );
}

#[test]
fn invalid_inputs_do_not_print_signed_response_or_replace_cache() {
    let temp = tempfile::tempdir().unwrap();
    let settings = temp.path().join("licensing.toml");
    config(&settings);
    let response = temp.path().join("response.json");
    let secret = "SEGREDO-NAO-DEVE-SAIR-NO-LOG";
    std::fs::write(&response, secret).unwrap();
    let failed = cli(&[
        "license".as_ref(),
        "import".as_ref(),
        "--config".as_ref(),
        settings.as_os_str(),
        "--license".as_ref(),
        response.as_os_str(),
        "--json".as_ref(),
    ]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&failed.stderr).contains(secret));
    assert!(failed.stdout.is_empty());
    let cache = temp.path().join("license-state/license-cache.json");
    let before = std::fs::read(&cache).unwrap();
    std::fs::write(&response, vec![b'x'; 8193]).unwrap();
    let oversized = cli(&[
        "license".as_ref(),
        "import".as_ref(),
        "--config".as_ref(),
        settings.as_os_str(),
        "--license".as_ref(),
        response.as_os_str(),
        "--json".as_ref(),
    ]);
    assert_eq!(oversized.status.code(), Some(1));
    assert_eq!(std::fs::read(&cache).unwrap(), before);
}

#[test]
fn real_cli_http_activation_and_outage_keep_signed_cache() {
    use std::io::{Read, Write};
    let temp = tempfile::tempdir().unwrap();
    let data = temp.path().join("license-state");
    let initialized = cli(&[
        "license".as_ref(),
        "init".as_ref(),
        "--data".as_ref(),
        data.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(initialized.status.success());
    let instance = Uuid::parse_str(parsed(&initialized)["instance_id"].as_str().unwrap()).unwrap();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let response = sign(&LicenseClaims {
        schema_version: 1,
        issuer: "cli-test".into(),
        license_id: Uuid::from_u128(4),
        instance_id: instance,
        generation: 1,
        issued_at: now,
        not_before: now,
        expires_at: now + 300,
        refresh_after: now + 60,
        offline_grace_seconds: 60,
        status: IssuedStatus::Active,
    });
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let authority = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        stream
            .set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut input = Vec::new();
        let mut bytes = [0u8; 2048];
        loop {
            let n = stream.read(&mut bytes).unwrap();
            assert!(n > 0);
            input.extend(&bytes[..n]);
            if let Some(start) = input.windows(4).position(|w| w == b"\r\n\r\n") {
                let headers = String::from_utf8_lossy(&input[..start]).to_lowercase();
                assert!(headers.contains("authorization: bearer aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
                let len = headers
                    .lines()
                    .find_map(|l| l.strip_prefix("content-length: "))
                    .unwrap()
                    .parse::<usize>()
                    .unwrap();
                if input.len() >= start + 4 + len {
                    let body: Value =
                        serde_json::from_slice(&input[start + 4..start + 4 + len]).unwrap();
                    assert_eq!(body["instance_id"], instance.to_string());
                    assert_eq!(body["schema_version"], 1);
                    break;
                }
            }
        }
        write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            response.len()
        )
        .unwrap();
        stream.write_all(&response).unwrap();
    });
    let settings = temp.path().join("licensing.toml");
    config(&settings);
    let mut text = std::fs::read_to_string(&settings).unwrap();
    text += &format!(
        "\n[activation]\nendpoint = \"http://{address}/api/v1/activate\"\ncredential_env = \"AETHERIS_LICENSE_TEST_SECRET\"\ntimeout_seconds = 2\nallow_http_loopback = true\n"
    );
    std::fs::write(&settings, text).unwrap();
    let operation = || {
        Command::new(env!("CARGO_BIN_EXE_aetheris-cli"))
            .args(["license", "activate", "--config"])
            .arg(&settings)
            .arg("--json")
            .env("AETHERIS_LICENSE_TEST_SECRET", "A".repeat(32))
            .output()
            .unwrap()
    };
    let active = operation();
    assert!(active.status.success());
    assert_eq!(parsed(&active)["operation"], "license_activate");
    assert_eq!(parsed(&active)["license_state"]["state"], "active");
    authority.join().unwrap();
    let outage = operation();
    assert!(!outage.status.success());
    assert!(!String::from_utf8_lossy(&outage.stderr).contains(&"A".repeat(32)));
    let status = cli(&[
        "license".as_ref(),
        "status".as_ref(),
        "--config".as_ref(),
        settings.as_os_str(),
        "--json".as_ref(),
    ]);
    assert!(status.status.success());
    assert_eq!(parsed(&status)["license_state"]["state"], "active");
}
