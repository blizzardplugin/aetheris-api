//! Avaliação comercial pura, com planos definidos pelo operador e licença verificada pela API existente.
use aetheris_licensing::{LicenseState, LicenseVerifier, VerifiedLicense};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

/// Documento controlado pelo operador; não é um contrato assinado pelo emissor.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    pub schema_version: u32,
    /// Revise este identificador quando mudar preços/condições fora desta ferramenta.
    pub revision: String,
    pub terms: Terms,
    pub plans: BTreeMap<String, Plan>,
    /// Vincula o UUID assinado da licença ao plano local, sem opção de plano na CLI.
    pub bindings: BTreeMap<Uuid, String>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Terms {
    pub currency: String,
    pub price_minor: u32,
    pub billing: String,
    pub api_redistribution_allowed: bool,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub max_players: Option<u32>,
    pub max_instances: Option<u32>,
    pub features: BTreeSet<String>,
    #[serde(default = "yes")]
    pub admit_during_offline_grace: bool,
}
fn yes() -> bool {
    true
}
fn identifier(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}
impl Policy {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.schema_version != 1
            || !identifier(&self.revision)
            || self.plans.is_empty()
            || self.plans.len() > 32
            || self.bindings.len() > 4096
        {
            return Err("política comercial inválida");
        }
        if self.terms.currency != "BRL"
            || self.terms.price_minor != 5000
            || self.terms.billing != "one_time"
            || self.terms.api_redistribution_allowed
        {
            return Err(
                "condições devem preservar R$ 50 em pagamento único, sem redistribuição da API",
            );
        }
        for (name, plan) in &self.plans {
            if !identifier(name)
                || plan.max_players.is_some_and(|n| n == 0 || n > 1_000_000)
                || plan.max_instances.is_some_and(|n| n == 0 || n > 100_000)
                || plan.features.len() > 64
                || !plan.features.iter().all(|s| identifier(s))
            {
                return Err("plano fora dos limites");
            }
        }
        if self
            .bindings
            .iter()
            .any(|(id, plan)| id.is_nil() || !self.plans.contains_key(plan))
        {
            return Err("vínculo referencia licença/plano inválido");
        }
        Ok(())
    }
}
/// Contagens fornecidas por um operador/orquestrador confiável, incluindo a instância avaliada.
#[derive(Debug, Default)]
pub struct Usage {
    pub current_players: u32,
    pub instances_including_candidate: u32,
    pub requested_feature: Option<String>,
    /// Pedido explícito de redistribuição da API: proibido pela política definida.
    pub redistribute_api: bool,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    ApiRedistributionProhibited,
    Authorized,
    OfflineGrace,
    MissingBinding,
    NotYetValid,
    Expired,
    Revoked,
    OfflineGraceExpired,
    GraceAdmissionsDisabled,
    PlayerLimit,
    InstanceLimit,
}
/// Recomendações; não desconecta jogadores, aplica cobrança ou controla processos.
#[derive(Debug, Serialize)]
pub struct Decision {
    pub policy_revision: String,
    pub plan: Option<String>,
    pub license_state: LicenseState,
    pub allow_start: bool,
    pub allow_new_sessions: bool,
    pub keep_existing_sessions: bool,
    pub feature_allowed: Option<bool>,
    pub max_players: Option<u32>,
    pub max_instances: Option<u32>,
    pub next_check_at: Option<u64>,
    pub reason: Reason,
    pub server_policy_applied: bool,
    pub payment_verified: bool,
    pub currency: String,
    pub price_minor: u32,
    pub billing: String,
    pub api_redistribution_allowed: bool,
}
/// Recebe claims que passaram pelo verificador, nunca um plano ou estado arbitrário de JSON.
pub fn evaluate(
    policy: &Policy,
    verifier: &LicenseVerifier,
    license: &VerifiedLicense,
    now: u64,
    usage: &Usage,
) -> Result<Decision, &'static str> {
    policy.validate()?;
    if usage.instances_including_candidate == 0
        || usage
            .requested_feature
            .as_ref()
            .is_some_and(|name| !identifier(name))
    {
        return Err("consumo observado inválido");
    }
    let state = verifier.state(license, now);
    let (authorized, reason, next_check_at) = match state {
        LicenseState::Active { refresh_after, .. } => {
            (true, Reason::Authorized, Some(refresh_after))
        }
        LicenseState::OfflineGrace { grace_until, .. } => {
            (true, Reason::OfflineGrace, Some(grace_until))
        }
        LicenseState::NotYetValid => (
            false,
            Reason::NotYetValid,
            Some(license.claims().not_before),
        ),
        LicenseState::Expired => (false, Reason::Expired, None),
        LicenseState::Revoked => (false, Reason::Revoked, None),
        LicenseState::OfflineGraceExpired => (false, Reason::OfflineGraceExpired, None),
        LicenseState::Missing => unreachable!("VerifiedLicense sempre contém claims"),
    };
    let mut decision = Decision {
        policy_revision: policy.revision.clone(),
        plan: None,
        license_state: state,
        allow_start: false,
        allow_new_sessions: false,
        keep_existing_sessions: true,
        feature_allowed: usage.requested_feature.as_ref().map(|_| false),
        max_players: None,
        max_instances: None,
        next_check_at,
        reason,
        server_policy_applied: false,
        payment_verified: false,
        currency: policy.terms.currency.clone(),
        price_minor: policy.terms.price_minor,
        billing: policy.terms.billing.clone(),
        api_redistribution_allowed: false,
    };
    if usage.redistribute_api {
        decision.reason = Reason::ApiRedistributionProhibited;
        return Ok(decision);
    }
    let Some((name, plan)) = policy
        .bindings
        .get(&license.claims().license_id)
        .and_then(|name| policy.plans.get(name).map(|plan| (name, plan)))
    else {
        if authorized {
            decision.reason = Reason::MissingBinding;
        }
        return Ok(decision);
    };
    decision.plan = Some(name.clone());
    decision.max_players = plan.max_players;
    decision.max_instances = plan.max_instances;
    if !authorized {
        return Ok(decision);
    }
    if matches!(decision.license_state, LicenseState::OfflineGrace { .. })
        && !plan.admit_during_offline_grace
    {
        decision.reason = Reason::GraceAdmissionsDisabled;
        return Ok(decision);
    }
    if plan
        .max_instances
        .is_some_and(|max| usage.instances_including_candidate > max)
    {
        decision.reason = Reason::InstanceLimit;
        return Ok(decision);
    }
    if plan
        .max_players
        .is_some_and(|max| usage.current_players > max)
    {
        decision.reason = Reason::PlayerLimit;
        return Ok(decision);
    }
    decision.allow_start = true;
    decision.allow_new_sessions = plan
        .max_players
        .is_none_or(|max| usage.current_players < max);
    if !decision.allow_new_sessions {
        decision.reason = Reason::PlayerLimit;
    }
    decision.feature_allowed = usage
        .requested_feature
        .as_ref()
        .map(|feature| plan.features.contains(feature));
    Ok(decision)
}
