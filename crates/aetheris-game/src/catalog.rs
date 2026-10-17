//! Catálogo criativo histórico; disponibilidade não implica mecânica implementada.
use crate::catalog_data::VARIANTS;
use aetheris_protocol::game::ItemStack;

/// Máximo codificável por tipo; ferramentas/equipamentos não viram pilhas de 64.
pub(crate) fn max_stack(id: u16) -> u8 {
    match id {
        256..=259
        | 261
        | 267..=279
        | 282..=286
        | 290..=294
        | 298..=317
        | 325
        | 328
        | 329
        | 333
        | 342
        | 346
        | 354
        | 355
        | 358
        | 359
        | 373
        | 386
        | 387
        | 398
        | 403
        | 407
        | 408
        | 413
        | 416..=419
        | 438
        | 459 => 1,
        323 | 332 | 344 | 368 => 16,
        _ => 64,
    }
}
/// Durabilidade nominal dos equipamentos legados implementados, exclusiva do limite de quebra.
pub(crate) fn durability(id: u16) -> Option<u16> {
    Some(match id {
        259 => 65,
        261 => 385,
        346 => 65,
        398 => 26,
        359 => 239,
        268..=271 | 290 => 60,
        272..=275 | 291 => 132,
        256..=258 | 267 | 292 => 251,
        276..=279 | 293 => 1562,
        283..=286 | 294 => 33,
        298 => 56,
        299 => 81,
        300 => 76,
        301 => 66,
        302 | 306 => 166,
        303 | 307 => 241,
        304 | 308 => 226,
        305 | 309 => 196,
        310 => 364,
        311 => 529,
        312 => 496,
        313 => 430,
        314 => 78,
        315 => 113,
        316 => 106,
        317 => 92,
        _ => return None,
    })
}
pub(crate) fn allowed(item: ItemStack) -> bool {
    if item.id == 0 {
        return item == ItemStack::default();
    }
    let end = item
        .name
        .iter()
        .position(|b| *b == 0)
        .unwrap_or(item.name.len());
    if item.name[end..].iter().any(|b| *b != 0)
        || !std::str::from_utf8(&item.name[..end]).is_ok_and(|s| !s.chars().any(char::is_control))
    {
        return false;
    }
    if !item.properties.valid_for(item.id, item.count)
        || item.repair_cost > i32::MAX as u32
        || item.enchantments.iter().any(|level| *level > 5)
        || (item.enchantments != [0; 25]
            && durability(item.id).is_none()
            && !matches!(item.id, 261 | 346 | 359 | 403))
    {
        return false;
    }
    if let Some(limit) = durability(item.id) {
        return item.count == 1 && item.data < limit;
    }
    item.count > 0
        && item.count <= max_stack(item.id)
        && item.data < 64
        && VARIANTS
            .binary_search_by_key(&item.id, |&(id, _)| id)
            .is_ok_and(|index| VARIANTS[index].1 & (1u64 << item.data) != 0)
}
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
