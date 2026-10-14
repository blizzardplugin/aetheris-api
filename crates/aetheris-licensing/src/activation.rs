//! Cliente de ativação com TLS, timeout total e envelope limitado/verificado antes do cache.
use crate::{InstanceStore, LicenseError, LicenseState, LicenseVerifier, MAX_ENVELOPE_BYTES};
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde::{Deserialize, Serialize};
use std::{io::Read, time::Duration};
/// Configuração sem credenciais literais.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActivationConfig {
    /// Endpoint HTTPS completo do emissor (POST).
    pub endpoint: String,
    /// Variável de ambiente contendo o Bearer; nunca é incluído em erros.
    pub credential_env: String,
    /// Timeout total em segundos, 1..30.
    pub timeout_seconds: u64,
    /// Exceção explícita para teste HTTP em IP loopback, nunca DNS/público.
    #[serde(default)]
    pub allow_http_loopback: bool,
}
/// Erros sem URL, payload, token nem identidade em mensagens.
#[derive(Debug, thiserror::Error)]
pub enum ActivationError {
    /// Política de endpoint ou limites inválidos.
    #[error("configuração de ativação inválida")]
    Config,
    /// Variável ausente ou conteúdo inválido.
    #[error("credencial de ativação ausente ou inválida na variável configurada")]
    Credential,
    /// Falha de conexão/TLS/timeout, sem substituir cache válido.
    #[error("serviço de ativação indisponível; consulte o estado offline da licença")]
    Unavailable,
    /// HTTP não bem-sucedido ou envelope excessivo.
    #[error("serviço de ativação rejeitou a solicitação ou enviou resposta inválida")]
    Response,
    /// Assinatura/instância/generation/revogação seguem o mesmo verificador offline.
    #[error(transparent)]
    License(#[from] LicenseError),
}
#[derive(Serialize)]
struct Request {
    schema_version: u32,
    instance_id: uuid::Uuid,
}
impl ActivationConfig {
    /// Rejeita redirects, userinfo, query/fragment, HTTP público e variáveis ambíguas.
    pub fn validate(&self) -> Result<Url, ActivationError> {
        let url = Url::parse(&self.endpoint).map_err(|_| ActivationError::Config)?;
        let loopback = url
            .host_str()
            .and_then(|h| h.trim_matches(['[', ']']).parse::<std::net::IpAddr>().ok())
            .is_some_and(|ip| ip.is_loopback());
        if !(1..=30).contains(&self.timeout_seconds)
            || url.host().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
            || !(url.scheme() == "https"
                || (url.scheme() == "http" && self.allow_http_loopback && loopback))
            || self.credential_env.is_empty()
            || self.credential_env.len() > 128
            || !self
                .credential_env
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(ActivationError::Config);
        }
        Ok(url)
    }
    /// Lê o segredo do ambiente e realiza E/S bloqueante; nunca chamar no tick/async executor.
    pub fn activate(
        &self,
        verifier: &LicenseVerifier,
        store: &mut InstanceStore,
        now: u64,
    ) -> Result<LicenseState, ActivationError> {
        let token = std::env::var(&self.credential_env).map_err(|_| ActivationError::Credential)?;
        self.activate_with_credential(verifier, store, now, &token)
    }
    /// Variante para gestores de segredos; o token não é persistido no cache/configuração.
    pub fn activate_with_credential(
        &self,
        verifier: &LicenseVerifier,
        store: &mut InstanceStore,
        now: u64,
        token: &str,
    ) -> Result<LicenseState, ActivationError> {
        let url = self.validate()?;
        if !(32..=1024).contains(&token.len()) || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(ActivationError::Credential);
        }
        let client = Client::builder()
            .redirect(Policy::none())
            .timeout(Duration::from_secs(self.timeout_seconds))
            .connect_timeout(Duration::from_secs(self.timeout_seconds))
            .build()
            .map_err(|_| ActivationError::Config)?;
        let response = client
            .post(url)
            .bearer_auth(token)
            .json(&Request {
                schema_version: 1,
                instance_id: store.instance_id(),
            })
            .send()
            .map_err(|_| ActivationError::Unavailable)?;
        if !response.status().is_success()
            || response
                .content_length()
                .is_some_and(|n| n > MAX_ENVELOPE_BYTES as u64)
        {
            return Err(ActivationError::Response);
        }
        let mut bytes = Vec::new();
        response
            .take(MAX_ENVELOPE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| ActivationError::Unavailable)?;
        if bytes.len() > MAX_ENVELOPE_BYTES {
            return Err(ActivationError::Response);
        }
        Ok(store.accept(verifier, &bytes, now)?)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use base64::{
        Engine as _,
        engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
    };
    use p384::{
        ecdsa::{Signature, SigningKey, signature::Signer},
        pkcs8::EncodePublicKey,
    };
    fn authority() -> (SigningKey, LicenseVerifier) {
        let key = SigningKey::from_bytes((&[7; 48]).into()).unwrap();
        let verifier = LicenseVerifier::new(crate::VerifierConfig {
            issuer: "teste".into(),
            trusted_spki: vec![
                STANDARD.encode(key.verifying_key().to_public_key_der().unwrap().as_bytes()),
            ],
            max_offline_grace_seconds: 60,
            clock_skew_seconds: 0,
        })
        .unwrap();
        (key, verifier)
    }
    fn envelope(
        key: &SigningKey,
        id: uuid::Uuid,
        status: crate::IssuedStatus,
        generation: u64,
    ) -> Vec<u8> {
        let claims = crate::LicenseClaims {
            schema_version: 1,
            issuer: "teste".into(),
            license_id: uuid::Uuid::from_u128(1),
            instance_id: id,
            generation,
            issued_at: 100,
            not_before: 100,
            expires_at: 200,
            refresh_after: 110,
            offline_grace_seconds: 60,
            status,
        };
        let payload = serde_json::to_vec(&claims).unwrap();
        let mut data = crate::SIGNING_DOMAIN.to_vec();
        data.extend(&payload);
        let signature: Signature = key.sign(&data);
        serde_json::to_vec(&crate::SignedEnvelope {
            schema_version: 1,
            algorithm: "ES384".into(),
            payload: URL_SAFE_NO_PAD.encode(payload),
            signature: URL_SAFE_NO_PAD.encode(signature.to_bytes()),
        })
        .unwrap()
    }
    fn serve(body: Vec<u8>, status: &str) -> (ActivationConfig, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let status = status.to_owned();
        let thread = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut request = Vec::new();
            let mut buf = [0; 2048];
            loop {
                let n = stream.read(&mut buf).unwrap();
                request.extend(&buf[..n]);
                if request.windows(4).any(|w| w == b"\r\n\r\n") {
                    break;
                }
            }
            let request = String::from_utf8(request).unwrap();
            assert!(
                request
                    .to_lowercase()
                    .contains("authorization: bearer aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
            );
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        });
        (
            ActivationConfig {
                endpoint: format!("http://{addr}/api/v1/activate"),
                credential_env: "AETHERIS_TEST_LICENSE".into(),
                timeout_seconds: 2,
                allow_http_loopback: true,
            },
            thread,
        )
    }
    #[test]
    fn activation_revocation_signature_and_outage_preserve_cache() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = InstanceStore::open(temp.path(), Some(uuid::Uuid::from_u128(2))).unwrap();
        let (key, verifier) = authority();
        let (config, thread) = serve(
            envelope(&key, store.instance_id(), crate::IssuedStatus::Active, 1),
            "200 OK",
        );
        assert!(matches!(
            config
                .activate_with_credential(&verifier, &mut store, 100, &"A".repeat(32))
                .unwrap(),
            LicenseState::Active { .. }
        ));
        thread.join().unwrap();
        assert!(
            config
                .activate_with_credential(&verifier, &mut store, 120, &"A".repeat(32))
                .is_err()
        );
        assert!(matches!(
            store.evaluate(&verifier, 120).unwrap(),
            LicenseState::OfflineGrace { .. }
        ));
        let (config, thread) = serve(b"{}".to_vec(), "200 OK");
        assert!(
            config
                .activate_with_credential(&verifier, &mut store, 120, &"A".repeat(32))
                .is_err()
        );
        thread.join().unwrap();
        assert!(matches!(
            store.evaluate(&verifier, 120).unwrap(),
            LicenseState::OfflineGrace { .. }
        ));
        let (config, thread) = serve(
            envelope(&key, store.instance_id(), crate::IssuedStatus::Revoked, 2),
            "200 OK",
        );
        assert_eq!(
            config
                .activate_with_credential(&verifier, &mut store, 120, &"A".repeat(32))
                .unwrap(),
            LicenseState::Revoked
        );
        thread.join().unwrap();
    }
    #[test]
    fn endpoint_policies_reject_public_http_and_credentials() {
        for url in [
            "http://example.com/a",
            "http://localhost/a",
            "https://token@example.com/a",
            "https://example.com/a?token=x",
            "https://example.com/a#x",
        ] {
            let config = ActivationConfig {
                endpoint: url.into(),
                credential_env: "AETHERIS_LICENSE_TOKEN".into(),
                timeout_seconds: 10,
                allow_http_loopback: true,
            };
            assert!(config.validate().is_err());
        }
    }
    #[test]
    fn non_success_and_oversized_responses_not_cached() {
        let temp = tempfile::tempdir().unwrap();
        let mut store = InstanceStore::open(temp.path(), Some(uuid::Uuid::from_u128(2))).unwrap();
        let (_, verifier) = authority();
        for (body, status) in [
            (b"error".to_vec(), "503 Unavailable"),
            (vec![b' '; MAX_ENVELOPE_BYTES + 1], "200 OK"),
        ] {
            let (config, thread) = serve(body, status);
            assert!(matches!(
                config.activate_with_credential(&verifier, &mut store, 100, &"A".repeat(32)),
                Err(ActivationError::Response)
            ));
            thread.join().unwrap();
            assert_eq!(
                store.evaluate(&verifier, 100).unwrap(),
                LicenseState::Missing
            );
        }
    }
}
