//! Verificação ES384 histórica: confiança vem da configuração, jamais de x5u remoto.
use aetheris_core::config::{AuthenticationConfig, AuthenticationMode};
use aetheris_protocol::UnverifiedLogin;
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use p384::{
    ecdsa::{Signature, VerifyingKey, signature::Verifier},
    pkcs8::DecodePublicKey,
};
use serde::Deserialize;
use uuid::Uuid;

/// Falhas de autenticação sem incluir JWT, skin, chave ou claims nos logs.
#[derive(Debug, thiserror::Error, Clone, PartialEq, Eq)]
pub enum AuthError {
    /// Cabeçalho, algoritmo, encoding ou tamanho não suportado.
    #[error("formato de autenticação inválido")]
    Format,
    /// Assinatura não corresponde à chave autorizada.
    #[error("assinatura ES384 inválida")]
    Signature,
    /// Intervalo nbf/exp inconsistente ou incompleto.
    #[error("intervalo de validade do token inválido ou incompleto")]
    Time,
    /// Expiração autenticada já ultrapassada, inclusive a tolerância configurada.
    #[error("token expirado; renove o login no aplicativo")]
    Expired,
    /// Início de validade autenticado posterior ao relógio do servidor e sua tolerância.
    #[error("token ainda não válido; confira os relógios do aparelho e do servidor")]
    NotYetValid,
    /// Cadeia não alcança autoridade exigida.
    #[error("autoridade da identidade não confiável")]
    Trust,
    /// Dados de jogador/skin inválidos.
    #[error("identidade ou skin inválida")]
    Identity,
}
/// Nível de confiança da identidade, preservado em todo o lifecycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityAuthority {
    /// Assinatura ancorada em chave pública do operador.
    Trusted,
    /// UUID/nome autodeclarados; nenhuma permissão administrativa implícita.
    SelfSigned,
}
/// Identidade validada criptograficamente; a origem da confiança permanece explícita.
#[derive(Clone)]
pub struct Identity {
    /// UUID sintaticamente válido, sem privilégio implícito.
    pub uuid: Uuid,
    /// Nome ASCII histórico, 1..16 caracteres.
    pub name: String,
    /// Autoridade efetiva.
    pub authority: IdentityAuthority,
    /// ID de cliente declarado no JWT de skin.
    pub client_id: i64,
    /// Nome limitado da skin.
    pub skin_id: String,
    /// RGBA 64x32 ou 64x64, verificado depois da assinatura.
    pub skin: Vec<u8>,
}
#[derive(Deserialize)]
struct Chain {
    chain: Vec<String>,
}
#[derive(Deserialize)]
struct Header {
    alg: String,
    #[serde(default)]
    x5u: Option<String>,
    #[serde(default)]
    crit: Vec<String>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Claims {
    nbf: u64,
    exp: u64,
    identity_public_key: String,
    #[serde(default)]
    extra_data: Option<Extra>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Extra {
    display_name: String,
    identity: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SkinClaims {
    client_random_id: i64,
    skin_id: String,
    skin_data: String,
    #[serde(default, rename = "nbf")]
    nbf: Option<u64>,
    #[serde(default, rename = "exp")]
    exp: Option<u64>,
}
fn key(text: &str) -> Result<VerifyingKey, AuthError> {
    if text.len() > 512 {
        return Err(AuthError::Format);
    }
    let der = STANDARD.decode(text).map_err(|_| AuthError::Format)?;
    VerifyingKey::from_public_key_der(&der).map_err(|_| AuthError::Format)
}
fn segments(token: &str) -> Result<(&str, &str, &str), AuthError> {
    if token.len() > 65536 {
        return Err(AuthError::Format);
    }
    let mut pieces = token.split('.');
    let h = pieces.next().ok_or(AuthError::Format)?;
    let p = pieces.next().ok_or(AuthError::Format)?;
    let s = pieces.next().ok_or(AuthError::Format)?;
    if pieces.next().is_some()
        || h.is_empty()
        || p.is_empty()
        || s.is_empty()
        || h.len() > 2048
        || s.len() != 128
    {
        return Err(AuthError::Format);
    }
    Ok((h, p, s))
}
fn header(token: &str) -> Result<Header, AuthError> {
    let (h, _, _) = segments(token)?;
    let bytes = URL_SAFE_NO_PAD.decode(h).map_err(|_| AuthError::Format)?;
    let header: Header = serde_json::from_slice(&bytes).map_err(|_| AuthError::Format)?;
    if header.alg != "ES384" || !header.crit.is_empty() {
        return Err(AuthError::Format);
    }
    Ok(header)
}
fn verified_claims<T: serde::de::DeserializeOwned>(
    token: &str,
    verifying: &VerifyingKey,
) -> Result<T, AuthError> {
    let parsed = header(token)?;
    if let Some(x5u) = parsed.x5u
        && key(&x5u)?.to_encoded_point(false) != verifying.to_encoded_point(false)
    {
        return Err(AuthError::Trust);
    }
    let (_, payload, sig) = segments(token)?;
    let signature =
        Signature::from_slice(&URL_SAFE_NO_PAD.decode(sig).map_err(|_| AuthError::Format)?)
            .map_err(|_| AuthError::Format)?;
    let signed = token.rsplit_once('.').ok_or(AuthError::Format)?.0;
    verifying
        .verify(signed.as_bytes(), &signature)
        .map_err(|_| AuthError::Signature)?;
    let data = URL_SAFE_NO_PAD
        .decode(payload)
        .map_err(|_| AuthError::Format)?;
    serde_json::from_slice(&data).map_err(|_| AuthError::Format)
}
fn time_bounds(nbf: u64, exp: u64, now: u64, skew: u64) -> Result<(), AuthError> {
    if exp <= nbf {
        return Err(AuthError::Time);
    }
    if nbf > now.saturating_add(skew) {
        return Err(AuthError::NotYetValid);
    }
    if exp.saturating_add(skew) <= now {
        return Err(AuthError::Expired);
    }
    Ok(())
}
/// Política compilada uma vez; chaves privadas nunca fazem parte da instância.
#[derive(Clone)]
pub struct Authenticator {
    mode: AuthenticationMode,
    roots: Vec<VerifyingKey>,
    skew: u64,
}
impl Authenticator {
    /// Valida raízes públicas e limites antes de receber clientes.
    pub fn new(config: &AuthenticationConfig) -> Result<Self, AuthError> {
        if config.trusted_keys.len() > 4 || config.clock_skew_seconds > 120 {
            return Err(AuthError::Format);
        }
        let roots = config
            .trusted_keys
            .iter()
            .map(|s| key(s))
            .collect::<Result<Vec<_>, _>>()?;
        if config.mode == AuthenticationMode::Trusted && roots.is_empty() {
            return Err(AuthError::Trust);
        }
        Ok(Self {
            mode: config.mode,
            roots,
            skew: config.clock_skew_seconds,
        })
    }
    fn check_chain_time(&self, nbf: u64, exp: u64, now: u64) -> Result<(), AuthError> {
        match time_bounds(nbf, exp, now, self.skew) {
            Err(AuthError::Expired) if self.mode == AuthenticationMode::LegacyLocal => Ok(()),
            result => result,
        }
    }
    /// Percorre cadeia ancorada em raízes mesmo quando o array é reordenado.
    /// Prefixo redundante não concede identidade. LegacyLocal tolera somente a
    /// expiração de um certificado local; nunca dispensa assinatura ou vínculo da skin.
    pub fn verify(&self, login: &UnverifiedLogin, now: u64) -> Result<Identity, AuthError> {
        if login.chain_json.len() > 65536 || login.skin_jwt.len() > 65536 {
            return Err(AuthError::Format);
        }
        let chain: Chain =
            serde_json::from_str(&login.chain_json).map_err(|_| AuthError::Format)?;
        if chain.chain.is_empty() || chain.chain.len() > 4 {
            return Err(AuthError::Format);
        }
        if self.mode == AuthenticationMode::LegacyLocal && chain.chain.len() != 1 {
            return Err(AuthError::Format);
        }
        let mut candidates = match self.mode {
            AuthenticationMode::Trusted => self.roots.clone(),
            AuthenticationMode::SelfSigned | AuthenticationMode::LegacyLocal => {
                vec![key(&header(&chain.chain[0])?
                    .x5u
                    .ok_or(AuthError::Trust)?)?]
            }
        };
        let mut extra = None;
        let mut remaining: Vec<usize> = (0..chain.chain.len()).collect();
        // A ordem física do array não concede confiança; percorre links assinados a partir das raízes.
        loop {
            let mut selected = None;
            for index in &remaining {
                for verifying in &candidates {
                    if let Ok(claims) = verified_claims::<Claims>(&chain.chain[*index], verifying) {
                        let next = key(&claims.identity_public_key)?;
                        let root_binding = self.mode == AuthenticationMode::Trusted
                            && claims.extra_data.is_none()
                            && self.roots.iter().any(|root| {
                                root.to_encoded_point(false) == next.to_encoded_point(false)
                            });
                        if root_binding {
                            continue;
                        }
                        selected = Some((*index, claims, next));
                        break;
                    }
                }
                if selected.is_some() {
                    break;
                }
            }
            let Some((index, claims, next)) = selected else {
                break;
            };
            self.check_chain_time(claims.nbf, claims.exp, now)?;
            if let Some(identity) = claims.extra_data
                && extra.replace(identity).is_some()
            {
                return Err(AuthError::Identity);
            }
            remaining.retain(|i| *i != index);
            candidates = vec![next];
        }
        let extra = extra.ok_or(AuthError::Signature)?;
        // Prefixo histórico redundante só é aceito quando assinado pela própria folha,
        // aponta para uma raiz configurada e não contém identidade que possa sobrescrever a confiável.
        for index in remaining {
            let claims: Claims = verified_claims(&chain.chain[index], &candidates[0])?;
            self.check_chain_time(claims.nbf, claims.exp, now)?;
            let binding = key(&claims.identity_public_key)?;
            if self.mode != AuthenticationMode::Trusted
                || claims.extra_data.is_some()
                || !self
                    .roots
                    .iter()
                    .any(|root| root.to_encoded_point(false) == binding.to_encoded_point(false))
            {
                return Err(AuthError::Trust);
            }
        }
        if extra.display_name.is_empty()
            || extra.display_name.len() > 16
            || !extra
                .display_name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(AuthError::Identity);
        }
        let uuid = Uuid::parse_str(&extra.identity).map_err(|_| AuthError::Identity)?;
        if uuid.is_nil() {
            return Err(AuthError::Identity);
        }
        let skin: SkinClaims = verified_claims(&login.skin_jwt, &candidates[0])?;
        match (skin.nbf, skin.exp) {
            (Some(nbf), Some(exp)) => time_bounds(nbf, exp, now, self.skew)?,
            (None, None) => {}
            _ => return Err(AuthError::Time),
        }
        if skin.skin_id.len() > 128
            || skin.skin_id.is_empty()
            || skin.skin_id.chars().any(char::is_control)
            || skin.skin_data.len() > 24000
        {
            return Err(AuthError::Identity);
        }
        let pixels = STANDARD
            .decode(&skin.skin_data)
            .map_err(|_| AuthError::Identity)?;
        if ![8192, 16384].contains(&pixels.len()) {
            return Err(AuthError::Identity);
        }
        Ok(Identity {
            uuid,
            name: extra.display_name,
            authority: if self.mode == AuthenticationMode::Trusted {
                IdentityAuthority::Trusted
            } else {
                IdentityAuthority::SelfSigned
            },
            client_id: skin.client_random_id,
            skin_id: skin.skin_id,
            skin: pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p384::{
        ecdsa::{SigningKey, signature::Signer},
        pkcs8::EncodePublicKey,
    };
    fn signing(n: u8) -> SigningKey {
        SigningKey::from_slice(&[n; 48]).unwrap()
    }
    fn public(k: &SigningKey) -> String {
        STANDARD.encode(k.verifying_key().to_public_key_der().unwrap().as_bytes())
    }
    fn token(k: &SigningKey, value: serde_json::Value) -> String {
        let h = URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&serde_json::json!({"alg":"ES384","x5u":public(k)})).unwrap(),
        );
        let p = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&value).unwrap());
        let data = format!("{h}.{p}");
        let signature: Signature = k.sign(data.as_bytes());
        format!("{data}.{}", URL_SAFE_NO_PAD.encode(signature.to_bytes()))
    }
    fn login(root: &SigningKey, client: &SigningKey, now: u64) -> UnverifiedLogin {
        let jwt = token(
            root,
            serde_json::json!({"nbf":now-10,"exp":now+1000,"identityPublicKey":public(client),"extraData":{"displayName":"Brasileiro","identity":"00112233-4455-4677-8899-aabbccddeeff"}}),
        );
        let skin = token(
            client,
            serde_json::json!({"ClientRandomId":123,"SkinId":"Standard_Custom","SkinData":STANDARD.encode(vec![0;8192])}),
        );
        UnverifiedLogin {
            chain_json: serde_json::json!({"chain":[jwt]}).to_string(),
            skin_jwt: skin,
        }
    }
    #[test]
    fn pinned_chain_and_skin_signature() {
        let root = signing(1);
        let client = signing(2);
        let cfg = AuthenticationConfig {
            trusted_keys: vec![public(&root)],
            ..Default::default()
        };
        let auth = Authenticator::new(&cfg).unwrap();
        let identity = auth.verify(&login(&root, &client, 10000), 10000).unwrap();
        assert_eq!(identity.name, "Brasileiro");
        assert_eq!(identity.authority, IdentityAuthority::Trusted);
        assert_eq!(identity.skin.len(), 8192);
        assert!(
            auth.verify(&login(&signing(3), &client, 10000), 10000)
                .is_err()
        );
    }
    #[test]
    fn signature_tampering_expiry_and_skin_key_fail_closed() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            trusted_keys: vec![public(&root)],
            ..Default::default()
        })
        .unwrap();
        let mut data = login(&root, &client, 10000);
        assert!(matches!(auth.verify(&data, 12000), Err(AuthError::Expired)));
        data.skin_jwt = login(&root, &signing(3), 10000).skin_jwt;
        assert!(auth.verify(&data, 10000).is_err());
        let mut data = login(&root, &client, 10000);
        let bytes = unsafe_free_tamper(&data.skin_jwt);
        data.skin_jwt = bytes;
        assert!(auth.verify(&data, 10000).is_err());
    }
    fn unsafe_free_tamper(jwt: &str) -> String {
        let mut bytes = jwt.as_bytes().to_vec();
        let n = bytes.len() - 2;
        bytes[n] = if bytes[n] == b'A' { b'B' } else { b'A' };
        String::from_utf8(bytes).unwrap()
    }
    #[test]
    fn self_signed_is_explicit_and_never_trusted() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            mode: AuthenticationMode::SelfSigned,
            trusted_keys: vec![],
            clock_skew_seconds: 0,
        })
        .unwrap();
        assert_eq!(
            auth.verify(&login(&root, &client, 10000), 10000)
                .unwrap()
                .authority,
            IdentityAuthority::SelfSigned
        );
        Authenticator::new(&AuthenticationConfig::default()).unwrap();
    }
    #[test]
    fn reused_local_login_checks_current_time_on_every_connection() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            mode: AuthenticationMode::SelfSigned,
            trusted_keys: vec![],
            clock_skew_seconds: 30,
        })
        .unwrap();
        let cached = login(&root, &client, 10000);
        assert_eq!(
            auth.verify(&cached, 9959).err(),
            Some(AuthError::NotYetValid)
        );
        assert!(auth.verify(&cached, 9960).is_ok());
        assert!(auth.verify(&cached, 11029).is_ok());
        assert_eq!(auth.verify(&cached, 11030).err(), Some(AuthError::Expired));
        // Renovação com nova assinatura é aceita, sem cache negativo por jogador.
        assert!(auth.verify(&login(&root, &client, 11030), 11030).is_ok());
        assert_eq!(time_bounds(100, 100, 100, 30), Err(AuthError::Time));
    }
    #[test]
    fn expired_local_certificate_is_only_accepted_in_explicit_legacy_mode() {
        let root = signing(1);
        let client = signing(2);
        let cached = login(&root, &client, 10000);
        for mode in [
            AuthenticationMode::Trusted,
            AuthenticationMode::SelfSigned,
            AuthenticationMode::LegacyLocal,
        ] {
            let auth = Authenticator::new(&AuthenticationConfig {
                mode,
                trusted_keys: vec![public(&root)],
                clock_skew_seconds: 30,
            })
            .unwrap();
            for now in [12000, 86400] {
                let result = auth.verify(&cached, now);
                if mode == AuthenticationMode::LegacyLocal {
                    assert_eq!(result.unwrap().authority, IdentityAuthority::SelfSigned);
                } else {
                    assert_eq!(result.err(), Some(AuthError::Expired));
                }
            }
        }
    }
    #[test]
    fn legacy_mode_rejects_tampering_future_invalid_intervals_and_multiple_certificates() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            mode: AuthenticationMode::LegacyLocal,
            trusted_keys: vec![],
            clock_skew_seconds: 0,
        })
        .unwrap();
        let mut cached = login(&root, &client, 10000);
        assert_eq!(
            auth.verify(&cached, 9989).err(),
            Some(AuthError::NotYetValid)
        );
        cached.skin_jwt = unsafe_free_tamper(&cached.skin_jwt);
        assert!(auth.verify(&cached, 12000).is_err());
        let mut cached = login(&root, &client, 10000);
        let mut chain: Chain = serde_json::from_str(&cached.chain_json).unwrap();
        cached.chain_json =
            serde_json::json!({"chain": [unsafe_free_tamper(&chain.chain[0])]}).to_string();
        assert!(auth.verify(&cached, 12000).is_err());
        cached.chain_json =
            serde_json::json!({"chain": [&chain.chain[0], &chain.chain[0]]}).to_string();
        assert_eq!(auth.verify(&cached, 12000).err(), Some(AuthError::Format));
        chain.chain[0] = token(
            &root,
            serde_json::json!({"nbf":10000,"exp":10000,"identityPublicKey":public(&client),"extraData":{"displayName":"Brasileiro","identity":"00112233-4455-4677-8899-aabbccddeeff"}}),
        );
        cached.chain_json = serde_json::json!({"chain":chain.chain}).to_string();
        assert_eq!(auth.verify(&cached, 12000).err(), Some(AuthError::Time));
    }
    #[test]
    fn legacy_expiry_exception_never_applies_to_skin_time_or_binding() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            mode: AuthenticationMode::LegacyLocal,
            trusted_keys: vec![],
            clock_skew_seconds: 0,
        })
        .unwrap();
        let mut cached = login(&root, &client, 10000);
        cached.skin_jwt = token(
            &client,
            serde_json::json!({"nbf":9990,"exp":11000,"ClientRandomId":123,"SkinId":"Standard_Custom","SkinData":STANDARD.encode(vec![0;8192])}),
        );
        assert_eq!(auth.verify(&cached, 12000).err(), Some(AuthError::Expired));
        cached.skin_jwt = login(&root, &signing(3), 10000).skin_jwt;
        assert!(auth.verify(&cached, 12000).is_err());
    }
    #[test]
    fn algorithm_confusion_malformed_keys_and_identity_are_rejected() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            trusted_keys: vec![public(&root)],
            ..Default::default()
        })
        .unwrap();
        let mut data = login(&root, &client, 10000);
        let (_, payload, sig) = segments(&data.skin_jwt).unwrap();
        data.skin_jwt = format!(
            "{}.{}.{}",
            URL_SAFE_NO_PAD.encode(br#"{"alg":"none"}"#),
            payload,
            sig
        );
        assert!(auth.verify(&data, 10000).is_err());
        assert!(
            Authenticator::new(&AuthenticationConfig {
                trusted_keys: vec!["https://evil.invalid/key".into()],
                ..Default::default()
            })
            .is_err()
        );
    }
    #[test]
    fn unordered_chain_and_redundant_client_prefix_keep_pinned_authority() {
        let root = signing(1);
        let intermediate = signing(2);
        let client = signing(3);
        let auth = Authenticator::new(&AuthenticationConfig {
            trusted_keys: vec![public(&root)],
            ..Default::default()
        })
        .unwrap();
        let parent = token(
            &root,
            serde_json::json!({"nbf":9990,"exp":11000,"identityPublicKey":public(&intermediate)}),
        );
        let base = login(&intermediate, &client, 10000);
        let leaf: serde_json::Value = serde_json::from_str(&base.chain_json).unwrap();
        let leaf = leaf["chain"][0].as_str().unwrap().to_owned();
        let prefix = token(
            &client,
            serde_json::json!({"nbf":9990,"exp":11000,"identityPublicKey":public(&root)}),
        );
        let data = UnverifiedLogin {
            chain_json: serde_json::json!({"chain":[prefix,leaf,parent]}).to_string(),
            skin_jwt: base.skin_jwt,
        };
        assert_eq!(auth.verify(&data, 10000).unwrap().name, "Brasileiro");
    }
    #[test]
    fn client_prefix_cannot_inject_identity_or_unrelated_certificate() {
        let root = signing(1);
        let client = signing(2);
        let auth = Authenticator::new(&AuthenticationConfig {
            trusted_keys: vec![public(&root)],
            ..Default::default()
        })
        .unwrap();
        let mut data = login(&root, &client, 10000);
        let mut chain: serde_json::Value = serde_json::from_str(&data.chain_json).unwrap();
        chain["chain"].as_array_mut().unwrap().push(serde_json::Value::String(token(&client,serde_json::json!({"nbf":9990,"exp":11000,"identityPublicKey":public(&root),"extraData":{"displayName":"Forjado","identity":"00112233-4455-4677-8899-aabbccddeeff"}}))));
        data.chain_json = chain.to_string();
        assert!(auth.verify(&data, 10000).is_err());
    }
}
