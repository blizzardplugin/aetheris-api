//! Transações de recipientes sem ator jogador: automação usa on_event com actor=0.
use super::*;
/// Diferença em um slot de recipiente do mundo.
#[derive(Clone, Copy, Debug)]
pub struct WorldInventoryChange {
    /// Posição global do recipiente.
    pub position: [i32; 3],
    /// Slot autoritativo, menor que 54.
    pub slot: u8,
    /// Estado anterior.
    pub before: ItemSnapshot,
    /// Estado proposto.
    pub after: ItemSnapshot,
}
pub(crate) fn world_inventory_payload(
    changes: &[WorldInventoryChange],
) -> Result<Vec<u8>, GameplayEventError> {
    if changes.is_empty() || changes.len() > 16 {
        return Err(GameplayEventError);
    }
    let mut seen = std::collections::BTreeSet::new();
    let document = changes.iter().any(|c| {
        c.before.properties.external_nbt != [0; 16] || c.after.properties.external_nbt != [0; 16]
    });
    let opaque = changes
        .iter()
        .any(|c| c.before.properties.opaque_len > 0 || c.after.properties.opaque_len > 0);
    let properties = changes.iter().any(|c| {
        c.before.properties != Default::default() || c.after.properties != Default::default()
    });
    let worked = properties
        || changes
            .iter()
            .any(|c| c.before.repair_cost > 0 || c.after.repair_cost > 0);
    let named = worked
        || changes
            .iter()
            .any(|c| c.before.name != [0; 32] || c.after.name != [0; 32]);
    let extended = named
        || changes
            .iter()
            .any(|c| c.before.enchantments != [0; 25] || c.after.enchantments != [0; 25]);
    let mut out = vec![
        changes.len() as u8
            | if extended { 128 } else { 0 }
            | if named { 64 } else { 0 }
            | if worked { 32 } else { 0 },
    ];
    if properties {
        out.insert(
            0,
            if document {
                253
            } else if opaque {
                254
            } else {
                255
            },
        );
    }
    for c in changes {
        if !(1..128).contains(&c.position[1])
            || c.slot >= 54
            || c.before == c.after
            || !seen.insert((c.position, c.slot))
        {
            return Err(GameplayEventError);
        }
        for p in c.position {
            out.extend(p.to_le_bytes());
        }
        out.push(c.slot);
        for i in [c.before, c.after] {
            if !i.valid() {
                return Err(GameplayEventError);
            }
            out.extend(i.id.to_le_bytes());
            out.push(i.count);
            out.extend(i.data.to_le_bytes());
            if extended {
                out.extend(i.enchantments);
            }
            if named {
                out.extend(i.name);
            }
            if worked {
                out.extend(i.repair_cost.to_le_bytes());
            }
            if properties {
                if document {
                    out.extend(i.properties.to_document_bytes());
                } else if opaque {
                    out.extend(i.properties.to_extended_bytes());
                } else {
                    out.extend(i.properties.to_bytes());
                }
            }
        }
    }
    if out.len() > 32768 {
        return Err(GameplayEventError);
    }
    Ok(out)
}
