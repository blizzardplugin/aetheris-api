//! Estado finito de ecologia; evolução ocorre somente durante simulação residente.
use super::*;
/// Blocos que o enderman pode transportar na geração histórica.
pub fn enderman_block(id: u8, data: u8) -> bool {
    match id {
        2 | 3 | 13 | 37 | 39 | 40 | 81 | 86 | 103 | 110 => data == 0,
        12 => data <= 1,
        38 => data <= 8,
        _ => false,
    }
}
/// Alimentação/idade/reputação de aldeão, sem interfaces modernas de comércio.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VillagerState {
    /// Porta inferior e célula interna que identificam a casa; revalidadas antes do uso.
    pub home: Option<[i32; 3]>,
    /// Unidades alimentares: pão vale quatro, cenoura/batata/beterraba valem uma.
    pub food: u8,
    /// Trigo físico armazenado pelo agricultor; três unidades produzem um pão.
    #[serde(default)]
    pub wheat: u8,
    /// Idade restante; zero significa adulto.
    pub growth_ticks: u32,
    /// Intervalo carregado antes de poder reproduzir novamente.
    pub breed_ticks: u16,
    /// Cortejo exige proximidade contínua e alimento de ambos os pais.
    pub courtship_ticks: u16,
    /// Reputação finita por UUID/domínio; não concede permissões administrativas.
    pub reputation: Vec<(InventoryKey, i8)>,
}
impl VillagerState {
    /// Limites e identidades únicos são verificados antes da recuperação.
    pub fn valid(&self) -> bool {
        let mut keys = std::collections::BTreeSet::new();
        self.home.is_none_or(valid_cell)
            && self.food <= 24
            && self.wheat <= 12
            && self.growth_ticks <= 24000
            && (self.growth_ticks == 0 || self.courtship_ticks == 0)
            && self.breed_ticks <= 6000
            && self.courtship_ticks <= 300
            && self.reputation.len() <= 16
            && self
                .reputation
                .iter()
                .all(|(k, r)| k[0] <= 1 && (-30..=10).contains(r) && keys.insert(*k))
    }
}
/// Golpes de zumbi sobre uma única porta; trocar porta reinicia o trabalho.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DoorBreakState {
    /// Metade inferior observada.
    pub position: [i32; 3],
    /// ID e metadata inferiores; alteração invalida o progresso.
    pub block: [u8; 2],
    /// Até doze segundos de simulação a 20 TPS.
    pub ticks: u16,
}
/// Porta aberta por aldeão, com fechamento diferido e revalidação.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MobDoorClose {
    /// Metade inferior.
    pub position: [i32; 3],
    /// IDs/metadatas inferior/superior após abertura.
    pub lower: [u8; 2],
    /// ID e metadata superiores observados na abertura.
    pub upper: [u8; 2],
    /// Tempo carregado restante; ocupantes adiam o fechamento.
    pub ticks: u16,
}
pub(crate) fn wooden_door(id: u8) -> bool {
    matches!(id, 64 | 193..=197)
}
fn valid_cell(p: [i32; 3]) -> bool {
    (1..127).contains(&p[1])
        && p[0].unsigned_abs() <= 29_999_999
        && p[2].unsigned_abs() <= 29_999_999
}
impl MobDoorClose {
    /// Não aceita porta de ferro, metadados impossíveis nem filas ilimitadas.
    pub fn valid(&self) -> bool {
        valid_cell(self.position)
            && wooden_door(self.lower[0])
            && self.upper[0] == self.lower[0]
            && self.lower[1] < 8
            && self.lower[1] & 4 != 0
            && (8..16).contains(&self.upper[1])
            && self.ticks <= 60
    }
}
impl DoorBreakState {
    pub(crate) fn valid(&self) -> bool {
        valid_cell(self.position)
            && wooden_door(self.block[0])
            && self.block[1] < 4
            && self.ticks <= 240
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn species_and_quotas_reject_forged_custody_reputation_and_doors() {
        for id in [7, 46, 49, 54, 61, 137, 255] {
            assert!(
                !MobState {
                    carried: Some([id, 0]),
                    ..Default::default()
                }
                .valid(38)
            );
        }
        assert!(
            MobState {
                carried: Some([12, 1]),
                ..Default::default()
            }
            .valid(38)
        );
        assert!(
            !MobState {
                carried: Some([12, 1]),
                ..Default::default()
            }
            .valid(15)
        );
        let mut v = VillagerState {
            food: 25,
            ..Default::default()
        };
        assert!(!v.valid());
        v.food = 12;
        v.reputation = vec![([0; 17], -1), ([0; 17], -2)];
        assert!(!v.valid());
        v.reputation.pop();
        assert!(v.valid());
        v.growth_ticks = 24001;
        assert!(!v.valid());
        let d = DoorBreakState {
            position: [1, 4, 1],
            block: [64, 0],
            ticks: 240,
        };
        assert!(
            MobState {
                door_break: Some(d),
                ..Default::default()
            }
            .valid(32)
        );
        assert!(
            !MobState {
                door_break: Some(d),
                ..Default::default()
            }
            .valid(15)
        );
        assert!(!DoorBreakState { ticks: 241, ..d }.valid());
        let close = MobDoorClose {
            position: [1, 4, 1],
            lower: [64, 4],
            upper: [64, 8],
            ticks: 60,
        };
        assert!(close.valid());
        assert!(
            !MobDoorClose {
                lower: [71, 4],
                upper: [71, 8],
                ..close
            }
            .valid()
        );
        assert!(!MobDoorClose { ticks: 61, ..close }.valid());
        assert!(
            !SimulationSnapshot {
                mob_doors: vec![close, close],
                ..Default::default()
            }
            .valid()
        );
    }
}
