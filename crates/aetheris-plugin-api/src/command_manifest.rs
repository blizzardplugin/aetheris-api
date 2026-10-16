//! Metadados declarativos aditivos ao ABI v1; execução continua em on_command(i32).
use crate::{
    Manifest, ManifestError,
    commands::{CommandSpec, Origin, PermissionDefault, valid_name},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Política opcional de comando registrado pelo módulo em on_enable/on_load.
/// A declaração não registra callbacks nem reserva comandos ausentes do runtime.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct CommandDeclaration {
    /// Aliases reservados junto com o nome canônico; máximo oito por comando.
    pub aliases: Vec<String>,
    /// Nó opcional dentro de plugin.<nome-exato-do-plugin>.; sem curingas.
    pub permission: Option<String>,
    /// Acesso padrão de um comando declarado; omissão exige operador confiável/grant.
    pub default: PermissionDefault,
    /// Sintaxe opcional, até 256 bytes UTF-8 sem controles.
    pub usage: Option<String>,
}
impl Default for CommandDeclaration {
    fn default() -> Self {
        Self {
            aliases: Vec::new(),
            permission: None,
            default: PermissionDefault::Operator,
            usage: None,
        }
    }
}
impl Manifest {
    /// Verifica cotas, nomes, aliases, nós e consistência das políticas antes dos callbacks.
    pub fn validate_command_declarations(&self) -> Result<(), ManifestError> {
        if self.commands.len() > 16 || (!self.commands.is_empty() && !self.permissions.commands) {
            return Err(ManifestError);
        }
        let namespace = format!("plugin.{}.", self.name);
        let mut names = BTreeSet::new();
        let mut policies = BTreeMap::new();
        for (name, declaration) in &self.commands {
            for label in std::iter::once(name).chain(&declaration.aliases) {
                if !valid_name(label) || !names.insert(label) {
                    return Err(ManifestError);
                }
            }
            let permission = self.command_permission(name);
            if declaration.aliases.len() > 8
                || !permission.starts_with(&namespace)
                || permission.len() > 192
                || permission.split('.').any(|part| {
                    part.is_empty()
                        || !part
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
                })
                || declaration.usage.as_ref().is_some_and(|s| {
                    s.is_empty() || s.len() > 256 || s.chars().any(char::is_control)
                })
            {
                return Err(ManifestError);
            }
            if let Some(previous) = policies.insert(permission, declaration.default)
                && previous != declaration.default
            {
                return Err(ManifestError);
            }
        }
        Ok(())
    }
    /// Nó derivado pelo host, incluindo o fallback de manifestos antigos.
    pub fn command_permission(&self, name: &str) -> String {
        self.commands
            .get(name)
            .and_then(|d| d.permission.clone())
            .unwrap_or_else(|| format!("plugin.{}.{name}", self.name))
    }
    /// Nós declarados para inspeção, incluindo módulos desabilitados pelo supervisor.
    pub fn declared_command_permissions(&self) -> Vec<String> {
        self.commands
            .iter()
            .map(|(name, decl)| {
                format!(
                    "{} default={:?}",
                    self.command_permission(name),
                    decl.default
                )
            })
            .collect()
    }
    /// Produz contratos de comandos efetivamente registrados pelo runtime escolhido pelo host.
    /// Comandos legados sem declaração conservam acesso público e não ganham aliases implícitos.
    pub fn command_specs(
        &self,
        origin: Origin,
        registered: &[String],
    ) -> Result<Vec<CommandSpec>, ManifestError> {
        let runtime = match origin {
            Origin::Wasm => "wasm",
            Origin::Lua => "lua",
            _ => return Err(ManifestError),
        };
        self.validate_for(runtime)?;
        let names = registered.iter().collect::<BTreeSet<_>>();
        if (!registered.is_empty() && !self.permissions.commands)
            || registered.len() > 16
            || names.len() != registered.len()
            || registered.iter().any(|name| !valid_name(name))
            || self.commands.keys().any(|name| !names.contains(name))
        {
            return Err(ManifestError);
        }
        Ok(registered
            .iter()
            .map(|name| {
                let declaration = self.commands.get(name);
                CommandSpec {
                    name: name.clone(),
                    aliases: declaration.map_or_else(Vec::new, |d| d.aliases.clone()),
                    permission: self.command_permission(name),
                    default: declaration.map_or(PermissionDefault::Everyone, |d| d.default),
                    owner: self.name.clone(),
                    origin: origin.clone(),
                    usage: declaration
                        .and_then(|d| d.usage.clone())
                        .unwrap_or_else(|| name.clone()),
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{API_VERSION, Capabilities, Limits, commands::CommandRegistry};
    fn manifest() -> Manifest {
        Manifest {
            name: "example".into(),
            version: "1".into(),
            author: "Aetheris".into(),
            description: String::new(),
            api_version: API_VERSION,
            runtime: "wasm".into(),
            dependencies: Vec::new(),
            commands: BTreeMap::new(),
            permissions: Capabilities {
                commands: true,
                ..Default::default()
            },
            limits: Limits {
                memory_mb: 1,
                execution_fuel: 10000,
            },
        }
    }
    #[test]
    fn declared_defaults_are_restricted_and_legacy_commands_stay_compatible() {
        let mut m = manifest();
        let names = vec!["hello".into()];
        assert_eq!(
            m.command_specs(Origin::Wasm, &names).unwrap()[0].default,
            PermissionDefault::Everyone
        );
        m.commands.insert(
            "hello".into(),
            CommandDeclaration {
                aliases: vec!["hi".into()],
                usage: Some("hello [name]".into()),
                ..Default::default()
            },
        );
        let specs = m.command_specs(Origin::Wasm, &names).unwrap();
        assert_eq!(specs[0].default, PermissionDefault::Operator);
        assert_eq!(specs[0].permission, "plugin.example.hello");
        assert_eq!(specs[0].aliases, vec!["hi"]);
        assert_eq!(specs[0].usage, "hello [name]");
        assert!(m.command_specs(Origin::Core, &names).is_err());
        assert!(m.command_specs(Origin::Lua, &names).is_err());
    }
    #[test]
    fn declarations_must_match_real_registration() {
        let mut m = manifest();
        m.commands
            .insert("missing".into(), CommandDeclaration::default());
        assert!(m.command_specs(Origin::Wasm, &["hello".into()]).is_err());
        assert!(m.command_specs(Origin::Wasm, &[]).is_err());
        m.commands.clear();
        m.permissions.commands = false;
        assert!(m.command_specs(Origin::Wasm, &["hello".into()]).is_err());
    }
    #[test]
    fn aliases_and_permission_namespaces_cannot_impersonate_other_owners() {
        let mut m = manifest();
        m.commands.insert(
            "hello".into(),
            CommandDeclaration {
                permission: Some("aetheris.command.stop".into()),
                ..Default::default()
            },
        );
        assert!(m.validate().is_err());
        m.commands.get_mut("hello").unwrap().permission = Some("plugin.other.hello".into());
        assert!(m.validate().is_err());
        m.commands.get_mut("hello").unwrap().permission = Some("plugin.example.*".into());
        assert!(m.validate().is_err());
        m.commands.get_mut("hello").unwrap().permission = None;
        m.commands.get_mut("hello").unwrap().aliases = vec!["hello".into()];
        assert!(m.validate().is_err());
        m.commands.get_mut("hello").unwrap().aliases = vec!["hi".into()];
        m.commands
            .insert("hi".into(), CommandDeclaration::default());
        assert!(m.validate().is_err());
    }
    #[test]
    fn bounded_metadata_rejects_ambiguous_policy_and_controls() {
        let mut m = manifest();
        m.commands.insert(
            "hello".into(),
            CommandDeclaration {
                permission: Some("plugin.example.shared".into()),
                ..Default::default()
            },
        );
        m.commands.insert(
            "other".into(),
            CommandDeclaration {
                permission: Some("plugin.example.shared".into()),
                default: PermissionDefault::Everyone,
                ..Default::default()
            },
        );
        assert!(m.validate().is_err());
        m.commands.remove("other");
        m.commands.get_mut("hello").unwrap().usage = Some("hello\nstop".into());
        assert!(m.validate().is_err());
        m.commands.get_mut("hello").unwrap().usage = Some("x".repeat(257));
        assert!(m.validate().is_err());
        m.commands.get_mut("hello").unwrap().usage = None;
        m.commands.get_mut("hello").unwrap().aliases = (0..9).map(|i| format!("hi{i}")).collect();
        assert!(m.validate().is_err());
        m.commands.clear();
        m.name = "bad?name".into();
        assert!(m.validate().is_err());
    }
    #[test]
    fn alias_and_permission_collisions_preserve_the_previous_registry() {
        let m = manifest();
        let mut registry = CommandRegistry::default();
        let mut first = m
            .command_specs(Origin::Wasm, &["hello".into()])
            .unwrap()
            .remove(0);
        first.aliases = vec!["hi".into()];
        registry.register(first.clone()).unwrap();
        let mut conflict = first.clone();
        conflict.name = "other".into();
        conflict.aliases = vec!["fresh".into(), "hi".into()];
        assert!(registry.register(conflict).is_err());
        assert!(registry.resolve("fresh").is_none());
        assert_eq!(registry.resolve("hi").unwrap().name, "hello");
        let mut conflict = first;
        conflict.name = "other".into();
        conflict.aliases.clear();
        conflict.default = PermissionDefault::Console;
        assert!(registry.register(conflict).is_err());
        assert!(registry.resolve("other").is_none());
    }
}
