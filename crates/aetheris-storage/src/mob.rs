//! Estado adicional de criaturas; proprietário é UUID/domínio, nunca EID de conexão.
use super::*;
/// Companhia domesticada sem acesso implícito a permissões do proprietário.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanionState {
    /// Identidade persistente, inclusive domínio local/autenticado.
    pub owner: InventoryKey,
    /// Ordem de permanecer sentado; não teleporta para o dono.
    pub sitting: bool,
    /// Cor histórica 0..15 da coleira.
    pub collar: u8,
    /// Pelagem de gato 1..3; zero para outras espécies.
    pub cat_type: u8,
}
/// Lã persistente; tempo offline não a regenera.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleeceState {
    /// Cor histórica 0..15.
    pub color: u8,
    /// Uma nova tosa só é possível após pastar com sucesso.
    pub sheared: bool,
}
/// Máquina de ataque persistente; o cronômetro usa StoredEntity.delay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobAttackState {
    /// Ghast: 0/1; blaze: 0..3; bruxa: zero.
    pub phase: u8,
    /// Poção defensiva em consumo; zero significa nenhuma.
    pub drink: u8,
}
/// Estado limitado e validado por espécie, compartilhando o journal do inventário.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobState {
    /// Repouso em teto, exclusivo do morcego e protegido por AESM0015.
    #[serde(default, skip_serializing_if = "is_false")]
    pub resting: bool,
    /// Cura de zumbi-aldeão, em ticks residentes; offline não avança.
    #[serde(default, skip_serializing_if = "is_zero_ticks")]
    pub cure_ticks: u16,
    /// Impulso do anzol antes de a navegação retomar o controle.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub fishing_pull_ticks: u8,
    /// Custódia física exclusiva; nenhuma pilha é simultaneamente bloco e item.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carried: Option<[u8; 2]>,
    /// Dinâmica histórica de aldeias, restrita à espécie 15.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub villager: Option<VillagerState>,
    /// Trabalho residente de quebra de porta por zumbi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub door_break: Option<DoorBreakState>,
    /// Equipamento/carga requer AESM0006; None mantém a sela legada no bool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub equipment: Option<EquineEquipment>,
    /// Ataques em progresso sobrevivem ao journal sem ocupação de jogador.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attack: Option<MobAttackState>,
    /// Temperamento de equinos 0..100, aumentado após uma tentativa montada recusada.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub temper: u8,
    /// Sela equipada; ocupação e controles nunca são persistidos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saddled: Option<bool>,
    /// Ausência significa animal selvagem.
    pub companion: Option<CompanionState>,
    /// Ausência significa ovelha branca não tosada.
    pub fleece: Option<FleeceState>,
    /// Agressor persistente para espécies neutras; não é autenticação adicional.
    pub anger: Option<InventoryKey>,
    /// Memória de agressão, até um minuto carregado.
    pub anger_ticks: u16,
    /// Progresso de fusível do creeper, até 30 ticks carregados.
    pub fuse_ticks: u8,
    /// Tentativas determinísticas persistentes; saturação não libera consumo ilimitado.
    pub tame_attempts: u16,
    /// Tamanho de slime/magma cube: 1, 2 ou 4; ausência mantém o tamanho médio legado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slime_size: Option<u8>,
}
fn is_false(value: &bool) -> bool {
    !*value
}
fn is_zero(value: &u8) -> bool {
    *value == 0
}
fn is_zero_ticks(value: &u16) -> bool {
    *value == 0
}
impl MobState {
    /// Rejeita combinações impossíveis antes de aceitar disco/journal.
    pub fn valid(&self, kind: u8) -> bool {
        matches!(kind, 10..=27 | 32..=48)
            && (!self.resting || kind == 19)
            && self.cure_ticks <= 6000
            && self.fishing_pull_ticks <= 8
            && (self.cure_ticks == 0 || kind == 44)
            && self
                .carried
                .is_none_or(|[id, data]| kind == 38 && enderman_block(id, data))
            && self
                .villager
                .as_ref()
                .is_none_or(|v| matches!(kind, 15 | 44) && v.valid())
            && self
                .door_break
                .is_none_or(|d| matches!(kind, 32 | 44 | 47) && d.valid())
            && self.equipment.as_ref().is_none_or(|e| {
                e.valid(kind)
                    && self.companion.is_some()
                    && (self.saddled == Some(true)) == (e.saddle.id != 0)
            })
            && self.temper <= 100
            && (self.temper == 0 || matches!(kind, 23..=25))
            && self.attack.is_none_or(|a| match kind {
                41 => a.phase <= 1 && a.drink == 0,
                43 => a.phase <= 3 && a.drink == 0,
                45 => a.phase == 0 && matches!(a.drink, 0 | 12 | 14 | 19 | 21),
                _ => false,
            })
            && self
                .saddled
                .is_none_or(|s| s && matches!(kind, 12 | 23..=25))
            && self
                .slime_size
                .is_none_or(|n| matches!(kind, 37 | 42) && matches!(n, 1 | 2 | 4))
            && self.companion.is_none_or(|c| {
                matches!(kind, 14 | 22..=25)
                    && c.owner[0] <= 1
                    && c.collar <= 15
                    && if kind == 22 {
                        (1..=3).contains(&c.cat_type)
                    } else {
                        c.cat_type == 0
                    }
            })
            && self.fleece.is_none_or(|f| kind == 13 && f.color <= 15)
            && self.anger_ticks <= 1200
            && self.anger.is_none_or(|k| k[0] <= 1)
            && (self.anger.is_some() == (self.anger_ticks > 0))
            && (self.anger.is_none() || matches!(kind, 14 | 20 | 35 | 36 | 38))
            && self.fuse_ticks <= 30
            && (kind == 33 || self.fuse_ticks == 0)
            && (matches!(kind, 14 | 22..=25) || self.tame_attempts == 0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn species_validation_rejects_foreign_states_impossible_flags_and_timers() {
        let companion = CompanionState {
            owner: [0; 17],
            sitting: false,
            collar: 14,
            cat_type: 0,
        };
        let mut state = MobState {
            companion: Some(companion),
            ..Default::default()
        };
        assert!(state.valid(14));
        assert!(!state.valid(13));
        assert!(!state.valid(22));
        state.companion.as_mut().unwrap().cat_type = 2;
        assert!(state.valid(22));
        assert!(!state.valid(14));
        state.companion.as_mut().unwrap().owner[0] = 2;
        assert!(!state.valid(22));
        state = MobState {
            fleece: Some(FleeceState {
                color: 16,
                sheared: true,
            }),
            ..Default::default()
        };
        assert!(!state.valid(13));
        state.fleece.as_mut().unwrap().color = 15;
        assert!(state.valid(13));
        assert!(!state.valid(11));
        state = MobState {
            anger: Some([0; 17]),
            anger_ticks: 0,
            ..Default::default()
        };
        assert!(!state.valid(14));
        state.anger_ticks = 1200;
        assert!(state.valid(14));
        assert!(!state.valid(13));
        state.anger_ticks = 1201;
        assert!(!state.valid(14));
        state = MobState {
            fuse_ticks: 30,
            ..Default::default()
        };
        assert!(state.valid(33));
        assert!(!state.valid(32));
        state.fuse_ticks = 31;
        assert!(!state.valid(33));
        for n in [0, 3, 5, 255] {
            assert!(
                !MobState {
                    slime_size: Some(n),
                    ..Default::default()
                }
                .valid(37)
            );
        }
    }
}

#[cfg(test)]
mod riding_tests {
    use super::*;
    #[test]
    fn riding_and_attack_states_are_strictly_species_bounded() {
        let mut m = MobState {
            saddled: Some(true),
            ..Default::default()
        };
        for kind in [12, 23, 24, 25] {
            assert!(m.valid(kind));
        }
        for kind in [10, 13, 14, 22, 26, 27, 41] {
            assert!(!m.valid(kind));
        }
        m.saddled = Some(false);
        assert!(!m.valid(12));
        for (kind, max) in [(41, 1), (43, 3)] {
            m = MobState {
                attack: Some(MobAttackState {
                    phase: max,
                    drink: 0,
                }),
                ..Default::default()
            };
            assert!(m.valid(kind));
            m.attack.as_mut().unwrap().phase += 1;
            assert!(!m.valid(kind));
        }
        m = MobState {
            attack: Some(MobAttackState {
                phase: 0,
                drink: 21,
            }),
            ..Default::default()
        };
        assert!(m.valid(45));
        assert!(!m.valid(43));
        assert!(!m.valid(14));
        m.attack.as_mut().unwrap().drink = 255;
        assert!(!m.valid(45));
    }
}
