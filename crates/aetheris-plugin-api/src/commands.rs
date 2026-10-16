//! Registro público compartilhado por comandos do núcleo, módulos oficiais e runtimes.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Origem do registro; comandos do núcleo não são plugins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Comando essencial incorporado ao núcleo.
    Core,
    /// Módulo oficial opcional incorporado ao binário.
    BuiltIn,
    /// Plugin externo no sandbox WASM.
    Wasm,
    /// Plugin externo em processo Lua isolado.
    Lua,
}
/// Política padrão; console é sempre autorizado, jogadores exigem concessão explícita.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDefault {
    /// Disponível a jogadores aceitos pela política de login.
    Everyone,
    /// Exige operador confiável ou concessão explícita do nó.
    Operator,
    /// Restrito ao console local do host.
    Console,
    /// Negado por padrão a jogadores, inclusive operadores; exige concessão explícita confiável.
    Denied,
}
/// Descrição pública de um comando e seus aliases atômicos.
#[derive(Clone, Debug)]
pub struct CommandSpec {
    /// Nome canônico, normalizado em ASCII minúsculo.
    pub name: String,
    /// Aliases reservados atomicamente junto com o nome.
    pub aliases: Vec<String>,
    /// Nó de permissão verificado antes de executar.
    pub permission: String,
    /// Política de acesso quando não há concessão explícita.
    pub default: PermissionDefault,
    /// Proprietário definido pelo host.
    pub owner: String,
    /// Runtime ou origem da implementação.
    pub origin: Origin,
    /// Sintaxe exibida na ajuda do host.
    pub usage: String,
}
/// Invocação limitada; argumentos preservados sem afetar o ABI v1 de eventos.
#[derive(Clone, Debug)]
pub struct Invocation {
    /// Nome canônico, normalizado em ASCII minúsculo.
    pub name: String,
    /// Argumentos validados, sem interpretação por shell.
    pub args: Vec<String>,
}
impl Invocation {
    /// Aceita ASCII no nome e argumentos UTF-8 sem controles. Não interpreta shell.
    pub fn parse(line: &str) -> Result<Self, String> {
        if line.len() > 256 || line.chars().any(char::is_control) {
            return Err("comando excede limite ou contém controles".into());
        }
        let mut words = line.trim().trim_start_matches('/').split_whitespace();
        let name = words.next().unwrap_or("").to_ascii_lowercase();
        if !valid_name(&name) {
            return Err("nome de comando inválido".into());
        }
        Ok(Self {
            name,
            args: words.map(str::to_owned).collect(),
        })
    }
}
pub(crate) fn valid_name(name: &str) -> bool {
    (name == "?" || !name.is_empty())
        && name.len() <= 32
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-?".contains(&b))
}
/// Registro único. Colisões nunca substituem silenciosamente outro proprietário.
#[derive(Clone, Debug, Default)]
pub struct CommandRegistry {
    commands: BTreeMap<String, CommandSpec>,
    names: BTreeMap<String, String>,
}
impl CommandRegistry {
    /// Reserva nome e aliases em uma transação; colisões preservam o registro anterior.
    pub fn register(&mut self, spec: CommandSpec) -> Result<(), String> {
        let names = std::iter::once(&spec.name)
            .chain(&spec.aliases)
            .collect::<Vec<_>>();
        let mut unique = BTreeSet::new();
        for n in &names {
            if !valid_name(n) || self.names.contains_key(*n) || !unique.insert(*n) {
                return Err(format!("conflito ou nome inválido: {n}"));
            }
        }
        if spec.permission.is_empty()
            || spec.permission.len() > 192
            || spec.permission.chars().any(char::is_control)
            || spec.owner.is_empty()
        {
            return Err("proprietário/permissão ausente ou inválida".into());
        }
        if self.commands.values().any(|existing| {
            existing.permission == spec.permission
                && (existing.default != spec.default
                    || existing.owner != spec.owner
                    || existing.origin != spec.origin)
        }) {
            return Err(format!(
                "conflito de política de permissão: {}",
                spec.permission
            ));
        }
        for n in names {
            self.names.insert(n.clone(), spec.name.clone());
        }
        self.commands.insert(spec.name.clone(), spec);
        Ok(())
    }
    /// Resolve nome ou alias sem executar código de plugin.
    pub fn resolve(&self, name: &str) -> Option<&CommandSpec> {
        self.names.get(name).and_then(|n| self.commands.get(n))
    }
    /// Itera sobre comandos canônicos em ordem lexical.
    pub fn commands(&self) -> impl Iterator<Item = &CommandSpec> {
        self.commands.values()
    }
}
/// Snapshot independente do runtime, incluindo instâncias desabilitadas por falha.
#[derive(Clone, Debug)]
pub struct PluginInfo {
    /// Nome canônico, normalizado em ASCII minúsculo.
    pub name: String,
    /// Versão declarada no manifesto ou binário.
    pub version: String,
    /// Runtime ou origem da implementação.
    pub origin: Origin,
    /// Estado atual observado pelo supervisor.
    pub enabled: bool,
    /// Nomes registrados por esta instância.
    pub commands: Vec<String>,
    /// Capacidades ou nós declarados pela instância.
    pub permissions: Vec<String>,
    /// Dependências obrigatórias por identidade exata.
    pub dependencies: Vec<String>,
}
/// Ordenação determinística; dependência ausente ou ciclo interrompem o startup.
pub fn dependency_order(plugins: &[PluginInfo]) -> Result<Vec<String>, String> {
    let mut pending: BTreeMap<_, _> = plugins
        .iter()
        .filter(|p| p.enabled)
        .map(|p| (p.name.clone(), p.dependencies.clone()))
        .collect();
    if pending.len() != plugins.iter().filter(|p| p.enabled).count() {
        return Err("plugin duplicado".into());
    }
    let mut done = Vec::new();
    while !pending.is_empty() {
        let next = pending
            .iter()
            .find(|(_, deps)| deps.iter().all(|d| done.contains(d)))
            .map(|(n, _)| n.clone());
        let Some(n) = next else {
            return Err("dependência ausente, desabilitada ou circular".into());
        };
        pending.remove(&n);
        done.push(n);
    }
    Ok(done)
}
/// API de comando nativa, também utilizável por módulos Rust de terceiros no host.
/// O host valida permissão e mantém I/O em workers antes de efetivar alterações.
pub trait ServerCommands {
    /// Executa uma invocação limitada com a identidade autoritativa do sender.
    fn execute(
        &mut self,
        sender: Option<PlayerHandle>,
        invocation: Invocation,
    ) -> Result<Vec<String>, String>;
}
use crate::PlayerHandle;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_aliases_and_parser() {
        let mut r = CommandRegistry::default();
        let s = CommandSpec {
            name: "help".into(),
            aliases: vec!["BAD".into()],
            permission: "help".into(),
            default: PermissionDefault::Everyone,
            owner: "core".into(),
            origin: Origin::Core,
            usage: "help".into(),
        };
        assert!(r.register(s.clone()).is_err());
        assert!(r.resolve("help").is_none());
        let mut s = s;
        s.aliases = vec!["h".into()];
        r.register(s.clone()).unwrap();
        assert!(r.register(s).is_err());
        assert_eq!(r.resolve("h").unwrap().name, "help");
        assert_eq!(
            Invocation::parse("/BAN-IP 127.0.0.1 reason")
                .unwrap()
                .args
                .len(),
            2
        );
    }
    #[test]
    fn dependency_graph_rejects_missing_disabled_and_cycles() {
        let p = |name: &str, dep: &str, enabled| PluginInfo {
            name: name.into(),
            version: "1".into(),
            origin: Origin::BuiltIn,
            enabled,
            commands: Vec::new(),
            permissions: Vec::new(),
            dependencies: if dep.is_empty() {
                Vec::new()
            } else {
                vec![dep.into()]
            },
        };
        assert!(dependency_order(&[p("a", "b", true)]).is_err());
        assert!(dependency_order(&[p("a", "b", true), p("b", "", false)]).is_err());
        assert!(dependency_order(&[p("a", "b", true), p("b", "a", true)]).is_err());
        assert_eq!(
            dependency_order(&[p("a", "b", true), p("b", "", true)]).unwrap(),
            vec!["b", "a"]
        );
    }
}
