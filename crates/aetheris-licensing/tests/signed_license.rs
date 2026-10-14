//! Invariantes criptográficos, grace e recuperação do cache de licença.
use aetheris_licensing::{
    InstanceStore, IssuedStatus, LicenseClaims, LicenseError, LicenseState, LicenseVerifier,
    MAX_ENVELOPE_BYTES, MAX_OFFLINE_GRACE_SECONDS, SIGNING_DOMAIN, SignedEnvelope, VerifierConfig,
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

fn signing_key() -> SigningKey {
    SigningKey::from_slice(&[7; 48]).unwrap()
}
fn instance() -> Uuid {
    Uuid::from_u128(0x46ff7a6acf874590aec62405b55b5724)
}
fn config() -> VerifierConfig {
    let public = signing_key().verifying_key().to_public_key_der().unwrap();
    VerifierConfig {
        issuer: "aetheris.example".into(),
        trusted_spki: vec![STANDARD.encode(public.as_bytes())],
        max_offline_grace_seconds: 30,
        clock_skew_seconds: 2,
    }
}
fn verifier() -> LicenseVerifier {
    LicenseVerifier::new(config()).unwrap()
}
fn claims() -> LicenseClaims {
    LicenseClaims {
        schema_version: 1,
        issuer: "aetheris.example".into(),
        license_id: Uuid::from_u128(2),
        instance_id: instance(),
        generation: 1,
        issued_at: 100,
        not_before: 100,
        expires_at: 200,
        refresh_after: 120,
        offline_grace_seconds: 50,
        status: IssuedStatus::Active,
    }
}
fn envelope_payload(payload: &[u8]) -> Vec<u8> {
    let signed = [SIGNING_DOMAIN, payload].concat();
    let signature: Signature = signing_key().sign(&signed);
    serde_json::to_vec(&SignedEnvelope {
        schema_version: 1,
        algorithm: "ES384".into(),
        payload: URL_SAFE_NO_PAD.encode(payload),
        signature: URL_SAFE_NO_PAD.encode(signature.to_bytes()),
    })
    .unwrap()
}
fn envelope(claims: &LicenseClaims) -> Vec<u8> {
    envelope_payload(&serde_json::to_vec(claims).unwrap())
}

#[test]
fn validity_and_grace_obey_absolute_expiration_and_local_limit() {
    let verifier = verifier();
    let verified = verifier
        .verify(&envelope(&claims()), instance(), 110)
        .unwrap();
    assert_eq!(verifier.state(&verified, 99), LicenseState::NotYetValid);
    assert_eq!(
        verifier.state(&verified, 119),
        LicenseState::Active {
            expires_at: 200,
            refresh_after: 120
        }
    );
    assert_eq!(
        verifier.state(&verified, 120),
        LicenseState::OfflineGrace {
            expires_at: 200,
            grace_until: 150
        }
    );
    assert_eq!(
        verifier.state(&verified, 149),
        LicenseState::OfflineGrace {
            expires_at: 200,
            grace_until: 150
        }
    );
    assert_eq!(
        verifier.state(&verified, 150),
        LicenseState::OfflineGraceExpired
    );
    assert_eq!(verifier.state(&verified, 200), LicenseState::Expired);
    let mut short = claims();
    short.expires_at = 130;
    let verified = verifier.verify(&envelope(&short), instance(), 110).unwrap();
    assert_eq!(
        verifier.state(&verified, 129),
        LicenseState::OfflineGrace {
            expires_at: 130,
            grace_until: 130
        }
    );
    assert_eq!(verifier.state(&verified, 130), LicenseState::Expired);
}

#[test]
fn signature_covers_literal_payload_and_domain_not_reserialized_claims() {
    let verifier = verifier();
    let compact = serde_json::to_vec(&claims()).unwrap();
    let signed = envelope_payload(&compact);
    let mut parsed: SignedEnvelope = serde_json::from_slice(&signed).unwrap();
    parsed.payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec_pretty(&claims()).unwrap());
    assert!(matches!(
        verifier.verify(&serde_json::to_vec(&parsed).unwrap(), instance(), 110),
        Err(LicenseError::Signature)
    ));
    let signature: Signature = signing_key().sign(&compact);
    parsed.payload = URL_SAFE_NO_PAD.encode(&compact);
    parsed.signature = URL_SAFE_NO_PAD.encode(signature.to_bytes());
    assert!(matches!(
        verifier.verify(&serde_json::to_vec(&parsed).unwrap(), instance(), 110),
        Err(LicenseError::Signature)
    ));
}

#[test]
fn tampered_signature_wrong_instance_and_issuer_are_rejected() {
    let verifier = verifier();
    let mut parsed: SignedEnvelope = serde_json::from_slice(&envelope(&claims())).unwrap();
    let mut bytes = URL_SAFE_NO_PAD.decode(&parsed.signature).unwrap();
    bytes[4] ^= 1;
    parsed.signature = URL_SAFE_NO_PAD.encode(bytes);
    assert!(matches!(
        verifier.verify(&serde_json::to_vec(&parsed).unwrap(), instance(), 110),
        Err(LicenseError::Signature)
    ));
    assert!(matches!(
        verifier.verify(&envelope(&claims()), Uuid::from_u128(1), 110),
        Err(LicenseError::Instance)
    ));
    let mut wrong = claims();
    wrong.issuer = "another.example".into();
    assert!(matches!(
        verifier.verify(&envelope(&wrong), instance(), 110),
        Err(LicenseError::Issuer)
    ));
    let wrong_key = SigningKey::from_slice(&[8; 48]).unwrap();
    let mut policy = config();
    policy.trusted_spki = vec![
        STANDARD.encode(
            wrong_key
                .verifying_key()
                .to_public_key_der()
                .unwrap()
                .as_bytes(),
        ),
    ];
    assert!(matches!(
        LicenseVerifier::new(policy)
            .unwrap()
            .verify(&envelope(&claims()), instance(), 110),
        Err(LicenseError::Signature)
    ));
}

#[test]
fn malformed_unknown_duplicate_fields_and_oversized_input_fail_closed() {
    let verifier = verifier();
    for input in [
        b"{}".to_vec(),
        vec![0; MAX_ENVELOPE_BYTES + 1],
        b"null".to_vec(),
        b"[]".to_vec(),
    ] {
        assert!(matches!(
            verifier.verify(&input, instance(), 110),
            Err(LicenseError::Format)
        ));
    }
    let mut parsed: serde_json::Value = serde_json::from_slice(&envelope(&claims())).unwrap();
    parsed["algorithm"] = "HS384".into();
    assert!(matches!(
        verifier.verify(&serde_json::to_vec(&parsed).unwrap(), instance(), 110),
        Err(LicenseError::Format)
    ));
    parsed["algorithm"] = "ES384".into();
    parsed["x5u"] = "https://attacker.invalid".into();
    assert!(matches!(
        verifier.verify(&serde_json::to_vec(&parsed).unwrap(), instance(), 110),
        Err(LicenseError::Format)
    ));
    let duplicate = String::from_utf8(serde_json::to_vec(&claims()).unwrap())
        .unwrap()
        .replacen('{', "{\"generation\": 99,", 1);
    assert!(matches!(
        verifier.verify(&envelope_payload(duplicate.as_bytes()), instance(), 110),
        Err(LicenseError::Format)
    ));
    let large = envelope_payload(&vec![b' '; 4097]);
    assert!(matches!(
        verifier.verify(&large, instance(), 110),
        Err(LicenseError::Format)
    ));
}

#[test]
fn invalid_temporal_and_policy_bounds_are_rejected() {
    let verifier = verifier();
    let mut malformed = claims();
    malformed.expires_at = malformed.not_before;
    assert!(matches!(
        verifier.verify(&envelope(&malformed), instance(), 110),
        Err(LicenseError::Format)
    ));
    malformed = claims();
    malformed.refresh_after = malformed.expires_at + 1;
    assert!(matches!(
        verifier.verify(&envelope(&malformed), instance(), 110),
        Err(LicenseError::Format)
    ));
    malformed = claims();
    malformed.offline_grace_seconds = MAX_OFFLINE_GRACE_SECONDS + 1;
    assert!(matches!(
        verifier.verify(&envelope(&malformed), instance(), 110),
        Err(LicenseError::Format)
    ));
    assert!(matches!(
        verifier.verify(&envelope(&claims()), instance(), 97),
        Err(LicenseError::Future)
    ));
    assert!(
        verifier
            .verify(&envelope(&claims()), instance(), 98)
            .is_ok()
    );
    let mut policy = config();
    policy.clock_skew_seconds = 121;
    assert!(matches!(
        LicenseVerifier::new(policy),
        Err(LicenseError::Format)
    ));
    policy = config();
    policy.trusted_spki.clear();
    assert!(matches!(
        LicenseVerifier::new(policy),
        Err(LicenseError::Format)
    ));
}

#[test]
fn generation_revocation_and_clock_survive_restart() {
    let temp = tempfile::tempdir().unwrap();
    let verifier = verifier();
    let mut store = InstanceStore::open(temp.path(), Some(instance())).unwrap();
    assert_eq!(
        store.evaluate(&verifier, 109).unwrap(),
        LicenseState::Missing
    );
    assert!(matches!(
        store.accept(&verifier, &envelope(&claims()), 110).unwrap(),
        LicenseState::Active { .. }
    ));
    let mut revoked = claims();
    revoked.generation = 2;
    revoked.status = IssuedStatus::Revoked;
    assert_eq!(
        store.accept(&verifier, &envelope(&revoked), 140).unwrap(),
        LicenseState::Revoked
    );
    drop(store);
    let mut store = InstanceStore::open(temp.path(), None).unwrap();
    assert_eq!(store.instance_id(), instance());
    assert!(matches!(
        store.accept(&verifier, &envelope(&claims()), 141),
        Err(LicenseError::Replay)
    ));
    assert!(matches!(
        store.evaluate(&verifier, 137),
        Err(LicenseError::ClockRollback)
    ));
    assert_eq!(
        store.evaluate(&verifier, 138).unwrap(),
        LicenseState::Revoked
    );
    assert_eq!(
        store.evaluate(&verifier, 250).unwrap(),
        LicenseState::Revoked
    );
    revoked.status = IssuedStatus::Active;
    assert!(matches!(
        store.accept(&verifier, &envelope(&revoked), 250),
        Err(LicenseError::Replay)
    ));
    revoked.generation = 3;
    revoked.expires_at = 300;
    revoked.refresh_after = 270;
    assert!(matches!(
        store.accept(&verifier, &envelope(&revoked), 250).unwrap(),
        LicenseState::Active { .. }
    ));
}

#[test]
fn rejected_response_never_changes_cached_state_or_clock() {
    let temp = tempfile::tempdir().unwrap();
    let verifier = verifier();
    let mut store = InstanceStore::open(temp.path(), Some(instance())).unwrap();
    store.accept(&verifier, &envelope(&claims()), 110).unwrap();
    let before = std::fs::read(temp.path().join("license-cache.json")).unwrap();
    assert!(store.accept(&verifier, b"invalid", 500).is_err());
    assert_eq!(
        std::fs::read(temp.path().join("license-cache.json")).unwrap(),
        before
    );
    assert!(matches!(
        store.evaluate(&verifier, 111).unwrap(),
        LicenseState::Active { .. }
    ));
    assert!(matches!(
        store.accept(&verifier, &envelope(&claims()), 111).unwrap(),
        LicenseState::Active { .. }
    ));
}

#[test]
fn corrupt_cache_is_preserved_and_identity_is_not_regenerated() {
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(temp.path().join("license-cache.json"), b"corrupt").unwrap();
    assert!(matches!(
        InstanceStore::open(temp.path(), None),
        Err(LicenseError::Corrupt)
    ));
    assert_eq!(
        std::fs::read(temp.path().join("license-cache.json")).unwrap(),
        b"corrupt"
    );
}

#[test]
fn uncertain_persistence_requires_reopening_instead_of_serving_old_state() {
    let temp = tempfile::tempdir().unwrap();
    let verifier = verifier();
    let mut store = InstanceStore::open(temp.path(), Some(instance())).unwrap();
    store.accept(&verifier, &envelope(&claims()), 110).unwrap();
    let cache_path = temp.path().join("license-cache.json");
    let original = std::fs::read(&cache_path).unwrap();
    std::fs::remove_file(&cache_path).unwrap();
    std::fs::create_dir(&cache_path).unwrap();
    assert!(store.evaluate(&verifier, 111).is_err());
    std::fs::remove_dir(&cache_path).unwrap();
    std::fs::write(&cache_path, original).unwrap();
    assert!(matches!(
        store.evaluate(&verifier, 111),
        Err(LicenseError::PersistenceUncertain)
    ));
    assert!(matches!(
        store.accept(&verifier, &envelope(&claims()), 111),
        Err(LicenseError::PersistenceUncertain)
    ));
    drop(store);
    assert!(matches!(
        InstanceStore::open(temp.path(), None)
            .unwrap()
            .evaluate(&verifier, 111)
            .unwrap(),
        LicenseState::Active { .. }
    ));
}

#[test]
fn instance_store_is_exclusive_and_does_not_replace_another_uuid() {
    let temp = tempfile::tempdir().unwrap();
    let store = InstanceStore::open(temp.path(), Some(instance())).unwrap();
    assert!(matches!(
        InstanceStore::open(temp.path(), None),
        Err(LicenseError::Locked)
    ));
    drop(store);
    assert!(matches!(
        InstanceStore::open(temp.path(), Some(Uuid::from_u128(1))),
        Err(LicenseError::Instance)
    ));
    assert_eq!(
        InstanceStore::open(temp.path(), None)
            .unwrap()
            .instance_id(),
        instance()
    );
}

#[test]
fn generated_instance_is_random_v4_and_persistent() {
    let temp = tempfile::tempdir().unwrap();
    let store = InstanceStore::open(temp.path(), None).unwrap();
    let id = store.instance_id();
    assert!(!id.is_nil());
    assert_eq!(id.get_version_num(), 4);
    drop(store);
    assert_eq!(
        InstanceStore::open(temp.path(), None)
            .unwrap()
            .instance_id(),
        id
    );
    let second = tempfile::tempdir().unwrap();
    assert_ne!(
        InstanceStore::open(second.path(), None)
            .unwrap()
            .instance_id(),
        id
    );
}

#[cfg(unix)]
#[test]
fn unix_private_permissions_and_symlink_rejection() {
    use std::os::unix::{fs::PermissionsExt, fs::symlink};
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("private");
    let store = InstanceStore::open(&root, None).unwrap();
    assert_eq!(
        std::fs::metadata(&root).unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert_eq!(
        std::fs::metadata(root.join("license-cache.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    drop(store);
    let link = temp.path().join("linked");
    symlink(&root, &link).unwrap();
    assert!(matches!(
        InstanceStore::open(&link, None),
        Err(LicenseError::Corrupt)
    ));
    std::fs::remove_file(root.join("license-cache.json")).unwrap();
    let unrelated = temp.path().join("unrelated");
    std::fs::write(&unrelated, b"preservar").unwrap();
    symlink(&unrelated, root.join("license-cache.json")).unwrap();
    assert!(matches!(
        InstanceStore::open(&root, None),
        Err(LicenseError::Corrupt)
    ));
    assert_eq!(std::fs::read(&unrelated).unwrap(), b"preservar");
}
