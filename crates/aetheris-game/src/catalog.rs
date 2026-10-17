//! Catálogo compartilhado com o importador; disponibilidade não implica mecânica.
use crate::catalog_data::VARIANTS;
use aetheris_protocol::game::ItemStack;
pub(crate) use aetheris_protocol::game::catalog::{allowed, durability, max_stack};

pub(crate) fn creative() -> Vec<ItemStack> {
    let mut items = Vec::with_capacity(600);
    for &(id, mask) in VARIANTS {
        for data in 0..64 {
            if mask & (1u64 << data) != 0 {
                items.push(ItemStack {
                    properties: Default::default(),
                    repair_cost: 0,
                    name: [0; 32],
                    enchantments: [0; 25],
                    id,
                    data,
                    count: max_stack(id),
                });
            }
        }
    }
    items
}
/// Só blocos de oito bits passam ao mundo; itens não podem sofrer truncamento de ID.
pub(crate) fn block(item: ItemStack) -> Option<aetheris_world::Block> {
    if allowed(item)
        && item.data == 0
        && let Some(id) = match item.id {
            323 => Some(63),
            380 => Some(118),
            379 => Some(117),
            389 => Some(199),
            331 => Some(55),
            287 => Some(132),
            356 => Some(93),
            404 => Some(149),
            324 => Some(64),
            330 => Some(71),
            427..=431 => Some(193 + (item.id - 427) as u8),
            410 => Some(154),
            _ => None,
        }
    {
        return Some(aetheris_world::Block { id, data: 0 });
    }
    if !allowed(item) || item.id == 0 || item.id > 255 || item.data > 15 {
        return None;
    }
    Some(aetheris_world::Block {
        id: item.id as u8,
        data: item.data as u8,
    })
}
pub(crate) fn armor_slot(id: u16) -> Option<usize> {
    if matches!(id, 86 | 397) {
        return Some(0);
    }
    (298..=317).contains(&id).then(|| ((id - 298) % 4) as usize)
}
/// Documentos editáveis não podem compartilhar uma pilha.
pub(crate) fn stack_limit(item: ItemStack) -> u8 {
    if item.properties.book_id != 0 {
        1
    } else {
        max_stack(item.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_catalog_variants_are_unique_bounded_and_serializable() {
        let items = creative();
        assert_eq!(items.len(), 577);
        assert!(items.iter().all(|&item| allowed(item)));
        assert!(
            items
                .windows(2)
                .all(|w| (w[0].id, w[0].data) < (w[1].id, w[1].data))
        );
        assert!(
            aetheris_protocol::game::creative_items(&items)
                .unwrap()
                .len()
                > 256 * 7
        );
        assert!(items.iter().any(|i| i.id == 351 && i.data == 15));
        assert!(items.iter().any(|i| i.id == 373 && i.data == 35));
        assert!(items.iter().any(|i| i.id == 459));
    }
    #[test]
    fn non_block_ids_invalid_variants_and_oversized_stacks_cannot_become_blocks() {
        assert_eq!(max_stack(325), 1);
        assert!(
            block(ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 64,
                data: 0
            })
            .is_none()
        );
        assert!(allowed(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 264,
            count: 64,
            data: 0
        }));
        assert!(!allowed(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 276,
            count: 64,
            data: 0
        }));
        assert!(!allowed(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 510,
            count: 1,
            data: 0
        }));
        assert!(!allowed(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 35,
            count: 1,
            data: 16
        }));
        assert!(!allowed(ItemStack {
            properties: Default::default(),
            repair_cost: 0,
            name: [0; 32],
            enchantments: [0; 25],
            id: 1,
            count: 1,
            data: u16::MAX
        }));
    }
}
