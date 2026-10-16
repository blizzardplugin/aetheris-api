use aetheris_commercial_policy::{Policy, Reason, Usage, evaluate};
use aetheris_licensing::{
    IssuedStatus, LicenseClaims, LicenseVerifier, SIGNING_DOMAIN, SignedEnvelope, VerifierConfig,
};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use p384::{
    ecdsa::{Signature, SigningKey, signature::Signer},
    pkcs8::EncodePublicKey,
};
use uuid::Uuid;
fn key() -> SigningKey {
    SigningKey::from_slice(&[7; 48]).unwrap()
}
fn public() -> String {
    STANDARD.encode(key().verifying_key().to_public_key_der().unwrap())
}
fn verifier() -> LicenseVerifier {
    LicenseVerifier::new(VerifierConfig {
        issuer: "test".into(),
        trusted_spki: vec![public()],
        max_offline_grace_seconds: 30,
        clock_skew_seconds: 2,
    })
    .unwrap()
}
fn claims() -> LicenseClaims {
    LicenseClaims {
        schema_version: 1,
        issuer: "test".into(),
        license_id: Uuid::from_u128(2),
        instance_id: Uuid::from_u128(1),
        generation: 1,
        issued_at: 100,
        not_before: 100,
        expires_at: 200,
        refresh_after: 120,
        offline_grace_seconds: 50,
        status: IssuedStatus::Active,
    }
}
fn sign(c: &LicenseClaims) -> Vec<u8> {
    let payload = serde_json::to_vec(c).unwrap();
    let signature: Signature = key().sign(&[SIGNING_DOMAIN, payload.as_slice()].concat());
    serde_json::to_vec(&SignedEnvelope {
        schema_version: 1,
        algorithm: "ES384".into(),
        payload: URL_SAFE_NO_PAD.encode(payload),
        signature: URL_SAFE_NO_PAD.encode(signature.to_bytes()),
    })
    .unwrap()
}
fn policy() -> Policy {
    toml::from_str(&format!(
        r#"
schema_version=1
revision="brl50-v1"
[terms]
currency="BRL"
price_minor=5000
billing="one_time"
api_redistribution_allowed=false
[plans.enterprise]
features=["api"]
[bindings]
"{}"="enterprise"
"#,
        Uuid::from_u128(2)
    ))
    .unwrap()
}
fn usage() -> Usage {
    Usage {
        current_players: 0,
        instances_including_candidate: 1,
        ..Usage::default()
    }
}
#[test]
fn one_time_price_and_no_unrequested_capacity_limits() {
    let p = policy();
    let v = verifier();
    let l = v.verify(&sign(&claims()), Uuid::from_u128(1), 110).unwrap();
    let result = evaluate(
        &p,
        &v,
        &l,
        110,
        &Usage {
            current_players: 100_000,
            instances_including_candidate: 1000,
            ..usage()
        },
    )
    .unwrap();
    assert!(result.allow_start && result.allow_new_sessions && result.keep_existing_sessions);
    assert_eq!(result.max_players, None);
    assert_eq!(result.max_instances, None);
    assert_eq!(result.price_minor, 5000);
    assert_eq!(result.billing, "one_time");
    assert!(!result.api_redistribution_allowed);
    assert!(!result.server_policy_applied);
}
#[test]
fn redistribution_is_refused_for_an_otherwise_valid_license() {
    let v = verifier();
    let l = v.verify(&sign(&claims()), Uuid::from_u128(1), 110).unwrap();
    let result = evaluate(
        &policy(),
        &v,
        &l,
        110,
        &Usage {
            redistribute_api: true,
            ..usage()
        },
    )
    .unwrap();
    assert_eq!(result.reason, Reason::ApiRedistributionProhibited);
    assert!(!result.allow_start);
    assert!(result.keep_existing_sessions);
}
#[test]
fn signed_boundaries_revocation_and_grace_never_become_subscription() {
    let v = verifier();
    let l = v.verify(&sign(&claims()), Uuid::from_u128(1), 110).unwrap();
    for (time, expected, allowed) in [
        (99, Reason::NotYetValid, false),
        (100, Reason::Authorized, true),
        (119, Reason::Authorized, true),
        (120, Reason::OfflineGrace, true),
        (149, Reason::OfflineGrace, true),
        (150, Reason::OfflineGraceExpired, false),
        (200, Reason::Expired, false),
    ] {
        let result = evaluate(&policy(), &v, &l, time, &usage()).unwrap();
        assert_eq!(result.reason, expected);
        assert_eq!(result.allow_start, allowed);
        assert!(result.keep_existing_sessions);
    }
    let mut c = claims();
    c.status = IssuedStatus::Revoked;
    let l = v.verify(&sign(&c), Uuid::from_u128(1), 110).unwrap();
    assert_eq!(
        evaluate(&policy(), &v, &l, 110, &usage()).unwrap().reason,
        Reason::Revoked
    );
}
#[test]
fn optional_limits_and_requested_features_are_explicit() {
    let mut p = policy();
    p.plans.get_mut("enterprise").unwrap().max_players = Some(2);
    p.plans.get_mut("enterprise").unwrap().max_instances = Some(1);
    let v = verifier();
    let l = v.verify(&sign(&claims()), Uuid::from_u128(1), 110).unwrap();
    let r = evaluate(
        &p,
        &v,
        &l,
        110,
        &Usage {
            current_players: 2,
            requested_feature: Some("api".into()),
            ..usage()
        },
    )
    .unwrap();
    assert!(r.allow_start);
    assert!(!r.allow_new_sessions);
    assert_eq!(r.feature_allowed, Some(true));
    assert!(
        !evaluate(
            &p,
            &v,
            &l,
            110,
            &Usage {
                current_players: 3,
                ..usage()
            }
        )
        .unwrap()
        .allow_start
    );
    assert_eq!(
        evaluate(
            &p,
            &v,
            &l,
            110,
            &Usage {
                instances_including_candidate: 2,
                ..usage()
            }
        )
        .unwrap()
        .reason,
        Reason::InstanceLimit
    );
    assert_eq!(
        evaluate(
            &p,
            &v,
            &l,
            110,
            &Usage {
                requested_feature: Some("unknown".into()),
                ..usage()
            }
        )
        .unwrap()
        .feature_allowed,
        Some(false)
    );
}
#[test]
fn unknown_binding_and_grace_admissions_are_closed() {
    let mut p = policy();
    let v = verifier();
    let l = v.verify(&sign(&claims()), Uuid::from_u128(1), 110).unwrap();
    p.plans
        .get_mut("enterprise")
        .unwrap()
        .admit_during_offline_grace = false;
    assert_eq!(
        evaluate(&p, &v, &l, 120, &usage()).unwrap().reason,
        Reason::GraceAdmissionsDisabled
    );
    p.bindings.clear();
    assert_eq!(
        evaluate(&p, &v, &l, 110, &usage()).unwrap().reason,
        Reason::MissingBinding
    );
}
#[test]
fn malformed_or_changed_commercial_terms_fail_validation() {
    for source in [
        "price_minor = 5100",
        "billing = \"monthly\"",
        "api_redistribution_allowed = true",
    ] {
        let mut p = policy();
        match source {
            "price_minor = 5100" => p.terms.price_minor = 5100,
            "billing = \"monthly\"" => p.terms.billing = "monthly".into(),
            _ => p.terms.api_redistribution_allowed = true,
        };
        assert!(p.validate().is_err());
    }
    let mut p = policy();
    p.plans.get_mut("enterprise").unwrap().max_players = Some(0);
    assert!(p.validate().is_err());
    p = policy();
    p.bindings.insert(Uuid::nil(), "enterprise".into());
    assert!(p.validate().is_err());
}
#[test]
fn cli_checks_real_signatures_and_keeps_revocation_after_replay() {
    let d = tempfile::tempdir().unwrap();
    let config = d.path().join("policy.toml");
    let envelope = d.path().join("license.json");
    let data = d.path().join("state");
    let settings = format!(
        "issuer=\"test\"\ntrusted_spki=[\"{}\"]\nmax_offline_grace_seconds=30\nclock_skew_seconds=2\n",
        public()
    );
    let template = include_str!("../policy.example.toml");
    let part = template.split("[policy]").nth(1).unwrap();
    std::fs::write(
        &config,
        format!(
            "{settings}\n[policy]{part}\n\"{}\"=\"enterprise\"\n",
            Uuid::from_u128(2)
        ),
    )
    .unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let mut c = claims();
    c.issued_at = now - 5;
    c.not_before = now - 5;
    c.expires_at = now + 3600;
    c.refresh_after = now + 120;
    let active = sign(&c);
    std::fs::write(&envelope, &active).unwrap();
    let run = |purpose: &str| {
        std::process::Command::new(env!("CARGO_BIN_EXE_aetheris-commercial-policy"))
            .args(["check", "--config"])
            .arg(&config)
            .arg("--license")
            .arg(&envelope)
            .arg("--data")
            .arg(&data)
            .args([
                "--instance",
                &Uuid::from_u128(1).to_string(),
                "--players",
                "0",
                "--instances",
                "1",
                "--purpose",
                purpose,
            ])
            .output()
            .unwrap()
    };
    let result = run("run_server");
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let json: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(json["price_minor"], 5000);
    assert_eq!(json["server_policy_applied"], false);
    assert_eq!(run("redistribute_api").status.code(), Some(2));
    c.generation = 2;
    c.status = IssuedStatus::Revoked;
    std::fs::write(&envelope, sign(&c)).unwrap();
    assert_eq!(run("run_server").status.code(), Some(2));
    let cache = std::fs::read(data.join("license-cache.json")).unwrap();
    std::fs::write(&envelope, active).unwrap();
    assert_eq!(run("run_server").status.code(), Some(1));
    assert_eq!(
        std::fs::read(data.join("license-cache.json")).unwrap(),
        cache
    );
    std::fs::write(&envelope, b"invalid signature").unwrap();
    assert_eq!(run("run_server").status.code(), Some(1));
    assert_eq!(
        std::fs::read(data.join("license-cache.json")).unwrap(),
        cache
    );
}
