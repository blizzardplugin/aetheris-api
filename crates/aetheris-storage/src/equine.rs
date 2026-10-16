//! Custódia limitada de equipamento/carga de equinos, no journal da entidade.
use super::*;
/// Dois slots fixos e quinze de carga somente quando há baú.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EquineEquipment {
    /// Sela real; nomes/NBT tipado não são descartados.
    pub saddle: StoredItem,
    /// Armadura real; somente cavalo aceita 416..419.
    pub armor: StoredItem,
    /// Baú preso a burro/mula, removido somente na morte.
    pub chested: bool,
    /// Item de baú sob custódia; preserva o nome/NBT tipado até o drop.
    pub chest: Option<StoredItem>,
    /// Exatamente quinze slots quando chested, vazio nos demais casos.
    pub cargo: Vec<StoredItem>,
}
impl EquineEquipment {
    /// Layout e itens canônicos, sem depender da presença de uma janela aberta.
    pub fn valid(&self, kind: u8) -> bool {
        matches!(kind, 23..=25)
            && Self::accepts(kind, self.chested, 0, self.saddle)
            && Self::accepts(kind, self.chested, 1, self.armor)
            && (!self.chested || matches!(kind, 24 | 25))
            && self.chest.is_some() == self.chested
            && self
                .chest
                .is_none_or(|i| i.valid() && i.id == 54 && i.count == 1 && i.data == 0)
            && self.cargo.len() == if self.chested { 15 } else { 0 }
            && self.cargo.iter().all(|i| i.valid())
    }
    /// Restrições do slot, além da conservação global de itens feita pela simulação.
    pub fn accepts(kind: u8, chested: bool, slot: usize, item: StoredItem) -> bool {
        if !matches!(kind, 23..=25) || !item.valid() {
            return false;
        }
        match slot {
            0 => item.id == 0 || (item.id == 329 && item.count == 1 && item.data == 0),
            1 => {
                item.id == 0
                    || (kind == 23
                        && matches!(item.id, 416..=419)
                        && item.count == 1
                        && item.data == 0)
            }
            2..=16 => chested && matches!(kind, 24 | 25),
            _ => false,
        }
    }
    /// Conteúdo no mesmo índice usado na transação e na rede.
    pub fn items(&self) -> Vec<StoredItem> {
        let mut items = vec![self.saddle, self.armor];
        items.extend_from_slice(&self.cargo);
        items
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn slots_chest_species_and_equipment_counts_fail_closed() {
        let mut e = EquineEquipment::default();
        assert!(e.valid(23));
        assert!(!e.valid(12));
        e.saddle = StoredItem {
            id: 329,
            count: 1,
            ..Default::default()
        };
        assert!(e.valid(23));
        e.saddle.count = 2;
        assert!(!e.valid(23));
        e.saddle.count = 1;
        e.armor = StoredItem {
            id: 419,
            count: 1,
            ..Default::default()
        };
        assert!(e.valid(23));
        assert!(!e.valid(24));
        e.armor = StoredItem::default();
        e.chested = true;
        e.chest = Some(StoredItem {
            id: 54,
            count: 1,
            ..Default::default()
        });
        e.cargo = vec![StoredItem::default(); 15];
        assert!(e.valid(24));
        assert!(e.valid(25));
        assert!(!e.valid(23));
        e.cargo.pop();
        assert!(!e.valid(24));
        assert!(!EquineEquipment::accepts(
            24,
            false,
            2,
            StoredItem::default()
        ));
        assert!(!EquineEquipment::accepts(
            23,
            false,
            17,
            StoredItem::default()
        ));
    }
}
