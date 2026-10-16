//! Autorização de comandos independente de armazenamento e do runtime do plugin.
use crate::commands::{CommandSpec, PermissionDefault};
use std::collections::BTreeSet;

/// Identidade avaliada pelo host; o módulo nunca escolhe seu próprio nível de confiança.
#[derive(Clone, Copy, Debug)]
pub enum PermissionSubject<'a> {
    /// Console local confiável do proprietário da engine.
    Console,
    /// Jogador com autoridade e concessões obtidas pelo host.
    Player {
        /// Autoridade criptográfica efetiva da identidade, não o nome informado pelo cliente.
        trusted: bool,
        /// Associação atual à lista de operadores do servidor.
        operator: bool,
        /// Nós explícitos atribuídos ao jogador pelo operador; sem curingas implícitos.
        grants: &'a BTreeSet<String>,
    },
}
impl CommandSpec {
    /// Aplica a mesma política para núcleo, módulos integrados e plugins externos.
    /// Identidades autodeclaradas não obtêm privilégios por nome, operador ou grants.
    pub fn authorize(&self, subject: PermissionSubject<'_>) -> bool {
        match subject {
            PermissionSubject::Console => true,
            PermissionSubject::Player {
                trusted,
                operator,
                grants,
            } => match self.default {
                PermissionDefault::Everyone => true,
                PermissionDefault::Console => false,
                PermissionDefault::Denied => trusted && grants.contains(&self.permission),
                PermissionDefault::Operator => {
                    trusted && (operator || grants.contains(&self.permission))
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::Origin;
    #[test]
    fn denied_policy_requires_explicit_trusted_grant_even_for_an_operator() {
        let command = CommandSpec {
            name: "guard".into(),
            aliases: Vec::new(),
            permission: "plugin.GuardBR.guard".into(),
            default: PermissionDefault::Denied,
            usage: "guard".into(),
            origin: Origin::Wasm,
            owner: "GuardBR".into(),
        };
        let mut grants = BTreeSet::new();
        assert!(!command.authorize(PermissionSubject::Player {
            trusted: true,
            operator: true,
            grants: &grants
        }));
        grants.insert(command.permission.clone());
        assert!(command.authorize(PermissionSubject::Player {
            trusted: true,
            operator: false,
            grants: &grants
        }));
        assert!(!command.authorize(PermissionSubject::Player {
            trusted: false,
            operator: true,
            grants: &grants
        }));
        assert!(command.authorize(PermissionSubject::Console));
    }
    #[test]
    fn roles_trust_exact_nodes_and_console_restrictions() {
        let mut spec = CommandSpec {
            name: "inspect".into(),
            aliases: Vec::new(),
            permission: "plugin.example.inspect".into(),
            default: PermissionDefault::Operator,
            owner: "example".into(),
            origin: Origin::Wasm,
            usage: "inspect".into(),
        };
        let empty = BTreeSet::new();
        let exact = BTreeSet::from([spec.permission.clone()]);
        let wildcard = BTreeSet::from(["plugin.example.*".into()]);
        assert!(spec.authorize(PermissionSubject::Console));
        assert!(!spec.authorize(PermissionSubject::Player {
            trusted: true,
            operator: false,
            grants: &empty
        }));
        assert!(spec.authorize(PermissionSubject::Player {
            trusted: true,
            operator: true,
            grants: &empty
        }));
        assert!(spec.authorize(PermissionSubject::Player {
            trusted: true,
            operator: false,
            grants: &exact
        }));
        assert!(!spec.authorize(PermissionSubject::Player {
            trusted: true,
            operator: false,
            grants: &wildcard
        }));
        assert!(!spec.authorize(PermissionSubject::Player {
            trusted: false,
            operator: true,
            grants: &exact
        }));
        spec.default = PermissionDefault::Console;
        assert!(!spec.authorize(PermissionSubject::Player {
            trusted: true,
            operator: true,
            grants: &exact
        }));
        spec.default = PermissionDefault::Everyone;
        assert!(spec.authorize(PermissionSubject::Player {
            trusted: false,
            operator: false,
            grants: &empty
        }));
    }
}
