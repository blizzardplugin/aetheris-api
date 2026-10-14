//! Verificação offline e ativação HTTPS de respostas assinadas, fora do tick.
//!
//! A assinatura protege os claims, enquanto o cache local mantém um watermark operacional.
//! Um administrador que pode alterar/restaurar o diretório não é contido por esse watermark.
pub mod activation;
mod store;

pub use store::InstanceStore;

use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD},
};
use p384::{
    ecdsa::{Signature, VerifyingKey, signature::Verifier},
    pkcs8::DecodePublicKey,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Prefixo incluído nos bytes assinados, seguido do payload JSON decodificado literalmente.
pub const SIGNING_DOMAIN: &[u8] = b"AETHERIS-LICENSE-V1\0";
/// Limite do envelope JSON inteiro antes de qualquer decodificação.
pub const MAX_ENVELOPE_BYTES: usize = 8192;
/// Limite dos bytes JSON assinados antes da deserialização dos claims.
pub const MAX_PAYLOAD_BYTES: usize = 4096;
/// Limite absoluto de grace permitido pelo contrato: 30 dias.
pub const MAX_OFFLINE_GRACE_SECONDS: u64 = 30 * 24 * 60 * 60;

/// Erros operacionais sem inserir envelope, chave, UUID ou credenciais em logs.
#[derive(Debug, thiserror::Error)]
pub enum LicenseError {
    /// Política ou formato excede os limites definidos.
    #[error("formato ou configuração de licença inválido")]
    Format,
    /// Nenhuma chave pública autorizada valida a assinatura.
    #[error("assinatura de licença inválida")]
    Signature,
    /// Resposta pertence a outro emissor.
    #[error("emissor da licença não autorizado")]
    Issuer,
    /// Licença ou diretório pertence a outra instância.
    #[error("licença não pertence a esta instância")]
    Instance,
    /// Geração inferior ou conteúdo ambíguo na mesma geração.
    #[error("resposta de licença antiga ou conflitante")]
    Replay,
    /// Relógio retrocedeu além da tolerância configurada.
    #[error("relógio retrocedeu; verifique a sincronização de horário")]
    ClockRollback,
    /// Data de emissão está além da tolerância configurada.
    #[error("licença emitida no futuro; verifique a sincronização de horário")]
    Future,
    /// Cache existente inválido; não é substituído automaticamente.
    #[error("cache de licença corrompido ou incompatível")]
    Corrupt,
    /// Write falhou e pode ter feito rename antes do erro; é necessário reabrir o cache.
    #[error("persistência de licença incerta; reabra o cache antes de continuar")]
    PersistenceUncertain,
    /// Outro processo já opera o diretório.
    #[error("diretório de licença utilizado por outra instância")]
    Locked,
    /// Entropia segura indisponível; nenhum UUID previsível é usado.
    #[error("não foi possível obter entropia segura para identificar a instância")]
    Randomness,
    /// Falha de arquivo, sincronização ou permissões.
    #[error("falha de persistência da licença: {0}")]
    Io(#[from] std::io::Error),
}

/// Política do operador, compilada antes de processar respostas.
#[derive(Clone, Debug)]
pub struct VerifierConfig {
    /// Identificador literal do emissor, 1..128 caracteres ASCII.
    pub issuer: String,
    /// Uma a quatro chaves públicas P-384 SPKI DER em base64 padrão.
    pub trusted_spki: Vec<String>,
    /// Limite local; o grace efetivo também respeita o valor assinado e a expiração.
    pub max_offline_grace_seconds: u64,
    /// Tolerância de emissão/rollback, 0..120 segundos; não estende expiração.
    pub clock_skew_seconds: u64,
}

/// Estado declarado pelo emissor e protegido pela assinatura.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum IssuedStatus {
    /// Instância autorizada, sujeita a validade e refresh/grace.
    Active,
    /// Revogação explícita, sem grace após o recebimento dessa resposta.
    Revoked,
}

/// Claims do contrato v1; UUIDs não podem ser nil e tempos são Unix em segundos.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LicenseClaims {
    /// Deve ser 1; nova semântica exige uma nova versão explícita.
    pub schema_version: u32,
    /// Identificador literal correspondente à política do operador.
    pub issuer: String,
    /// Identificador público da licença comercial.
    pub license_id: Uuid,
    /// UUID persistente desta instalação, sem fingerprint invasivo da máquina.
    pub instance_id: Uuid,
    /// Contador crescente por instância/emissor, inclusive em renovação/revogação.
    pub generation: u64,
    /// Momento de emissão.
    pub issued_at: u64,
    /// Primeiro segundo em que a licença ativa é válida.
    pub not_before: u64,
    /// Primeiro segundo em que a licença ativa está expirada.
    pub expires_at: u64,
    /// Primeiro segundo em que é esperado um refresh; falha de rede usa grace.
    pub refresh_after: u64,
    /// Grace solicitado pelo emissor, limitado pela política e expiração.
    pub offline_grace_seconds: u64,
    /// Autorização ou revogação explícita.
    pub status: IssuedStatus,
}

/// Envelope v1 sem lookup remoto de chave ou escolha dinâmica de algoritmo.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SignedEnvelope {
    /// Deve ser 1.
    pub schema_version: u32,
    /// Literal ES384; outros algoritmos são rejeitados.
    pub algorithm: String,
    /// JSON literal dos claims, codificado como base64url sem padding.
    pub payload: String,
    /// Assinatura P-384 de 96 bytes r||s, base64url sem padding.
    pub signature: String,
}

/// Estado operacional calculado, sem executar políticas destrutivas no servidor.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum LicenseState {
    /// Instância criada; nenhuma resposta recebida.
    Missing,
    /// Resposta ativa com not_before no futuro.
    NotYetValid,
    /// Dentro da validade e do intervalo anterior ao refresh.
    Active {
        /// Expiração absoluta da licença.
        expires_at: u64,
        /// Primeiro segundo do período de grace.
        refresh_after: u64,
    },
    /// Refresh atrasado, mas ainda no grace limitado.
    OfflineGrace {
        /// Expiração absoluta, nunca prolongada pelo grace.
        expires_at: u64,
        /// Primeiro segundo fora do grace.
        grace_until: u64,
    },
    /// Expiração absoluta alcançada.
    Expired,
    /// Expiração não alcançada, mas grace de refresh esgotado.
    OfflineGraceExpired,
    /// Revogação assinada recebida e persistida.
    Revoked,
}

/// Claims verificados; acesso somente por referência para preservar integridade.
pub struct VerifiedLicense {
    claims: LicenseClaims,
    payload: Vec<u8>,
}
impl VerifiedLicense {
    /// Claims autenticados; sua validade operacional é avaliada separadamente.
    pub fn claims(&self) -> &LicenseClaims {
        &self.claims
    }
}

/// Verificador ES384 sem acesso à rede, chave privada ou memória do engine.
pub struct LicenseVerifier {
    config: VerifierConfig,
    keys: Vec<VerifyingKey>,
}
impl LicenseVerifier {
    /// Valida política/chaves uma vez. Uma lista vazia nunca ativa licenciamento.
    pub fn new(config: VerifierConfig) -> Result<Self, LicenseError> {
        if !valid_issuer(&config.issuer)
            || config.trusted_spki.is_empty()
            || config.trusted_spki.len() > 4
            || config.max_offline_grace_seconds > MAX_OFFLINE_GRACE_SECONDS
            || config.clock_skew_seconds > 120
        {
            return Err(LicenseError::Format);
        }
        let keys = config
            .trusted_spki
            .iter()
            .map(|text| {
                if text.len() > 512 {
                    return Err(LicenseError::Format);
                }
                let der = STANDARD.decode(text).map_err(|_| LicenseError::Format)?;
                VerifyingKey::from_public_key_der(&der).map_err(|_| LicenseError::Format)
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self { config, keys })
    }

    /// Verifica limites, assinatura, emissor, instância e emissão; expiração/revogação
    /// são estados, para que respostas que revogam uma licença antiga sejam persistidas.
    pub fn verify(
        &self,
        envelope: &[u8],
        instance_id: Uuid,
        now: u64,
    ) -> Result<VerifiedLicense, LicenseError> {
        if envelope.len() > MAX_ENVELOPE_BYTES || instance_id.is_nil() {
            return Err(LicenseError::Format);
        }
        let envelope: SignedEnvelope =
            serde_json::from_slice(envelope).map_err(|_| LicenseError::Format)?;
        if envelope.schema_version != 1
            || envelope.algorithm != "ES384"
            || envelope.signature.len() != 128
            || envelope.payload.len() > MAX_PAYLOAD_BYTES.div_ceil(3) * 4
        {
            return Err(LicenseError::Format);
        }
        let payload = URL_SAFE_NO_PAD
            .decode(&envelope.payload)
            .map_err(|_| LicenseError::Format)?;
        if payload.is_empty() || payload.len() > MAX_PAYLOAD_BYTES {
            return Err(LicenseError::Format);
        }
        let signature = Signature::from_slice(
            &URL_SAFE_NO_PAD
                .decode(&envelope.signature)
                .map_err(|_| LicenseError::Format)?,
        )
        .map_err(|_| LicenseError::Format)?;
        let mut signed = Vec::with_capacity(SIGNING_DOMAIN.len() + payload.len());
        signed.extend_from_slice(SIGNING_DOMAIN);
        signed.extend_from_slice(&payload);
        if !self
            .keys
            .iter()
            .any(|key| key.verify(&signed, &signature).is_ok())
        {
            return Err(LicenseError::Signature);
        }
        let claims: LicenseClaims =
            serde_json::from_slice(&payload).map_err(|_| LicenseError::Format)?;
        if claims.schema_version != 1
            || !valid_issuer(&claims.issuer)
            || claims.license_id.is_nil()
            || claims.instance_id.is_nil()
            || claims.generation == 0
            || claims.issued_at > claims.not_before
            || claims.not_before >= claims.expires_at
            || claims.refresh_after < claims.not_before
            || claims.refresh_after > claims.expires_at
            || claims.offline_grace_seconds > MAX_OFFLINE_GRACE_SECONDS
        {
            return Err(LicenseError::Format);
        }
        if claims.issuer != self.config.issuer {
            return Err(LicenseError::Issuer);
        }
        if claims.instance_id != instance_id {
            return Err(LicenseError::Instance);
        }
        if claims.issued_at > now.saturating_add(self.config.clock_skew_seconds) {
            return Err(LicenseError::Future);
        }
        Ok(VerifiedLicense { claims, payload })
    }

    /// Avaliação pura; não desconecta jogadores nem grava arquivos.
    pub fn state(&self, license: &VerifiedLicense, now: u64) -> LicenseState {
        let claims = license.claims();
        if claims.status == IssuedStatus::Revoked {
            return LicenseState::Revoked;
        }
        if now < claims.not_before {
            return LicenseState::NotYetValid;
        }
        if now >= claims.expires_at {
            return LicenseState::Expired;
        }
        if now < claims.refresh_after {
            return LicenseState::Active {
                expires_at: claims.expires_at,
                refresh_after: claims.refresh_after,
            };
        }
        let grace_until = claims
            .refresh_after
            .saturating_add(
                claims
                    .offline_grace_seconds
                    .min(self.config.max_offline_grace_seconds),
            )
            .min(claims.expires_at);
        if now < grace_until {
            LicenseState::OfflineGrace {
                expires_at: claims.expires_at,
                grace_until,
            }
        } else {
            LicenseState::OfflineGraceExpired
        }
    }
}

fn valid_issuer(issuer: &str) -> bool {
    !issuer.is_empty()
        && issuer.len() <= 128
        && issuer
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._:/".contains(&b))
}
