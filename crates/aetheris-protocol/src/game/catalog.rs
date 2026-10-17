//! Catálogo criativo histórico; disponibilidade não implica mecânica implementada.
#[path = "catalog_data.rs"]
mod data;
use super::ItemStack;
pub use data::VARIANTS;

/// Máximo codificável por tipo; ferramentas/equipamentos não viram pilhas de 64.
pub fn max_stack(id: u16) -> u8 {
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
pub fn durability(id: u16) -> Option<u16> {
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
/// Valida variantes, durabilidade e propriedades no catálogo compartilhado.
pub fn allowed(item: ItemStack) -> bool {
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
