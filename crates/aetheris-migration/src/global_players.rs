//! Bedrock global records use direct slots, not PHP's nine mirror slots.
use crate::{Error, Result, historical, nbt::*};
use aetheris_storage::{ChunkStore, InventoryKey, SimulationSnapshot};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn identity(name: &str, ids: &BTreeMap<String, InventoryKey>) -> Result<InventoryKey> {
    ids.iter().find(|(n,_)| n.eq_ignore_ascii_case(name)).map(|(_,k)|*k)
        .ok_or_else(|| Error::Unsupported(format!("{name} requires an explicit --identities association; source IDs do not authenticate")))
}

fn normalized<'a>(tag: &Tag<'a>) -> Result<Tag<'a>> {
    let mut out = fields(tag)?.to_vec();
    let mut items = Vec::new();
    let mut seen = BTreeSet::new();
    for entry in optional_list(tag, "Inventory")? {
        let slot = value(entry, "Slot", -1)?;
        if !(0..36).contains(&slot) || !seen.insert(slot) {
            return Err(Error::Data(
                "invalid/duplicate direct LevelDB inventory slot".into(),
            ));
        }
        let mut entry = fields(entry)?.to_vec();
        entry.retain(|(n, _)| *n != "Slot");
        entry.push(("Slot", Tag::Byte((slot + 9) as i8)));
        items.push(Tag::Compound(entry));
    }
    let armor = optional_list(tag, "Armor")?;
    if !armor.is_empty() && armor.len() != 4 {
        return Err(Error::Data("LevelDB Armor must have four entries".into()));
    }
    for (n, entry) in armor.iter().enumerate() {
        let mut entry = fields(entry)?.to_vec();
        entry.retain(|(n, _)| *n != "Slot");
        entry.push(("Slot", Tag::Byte(100 + n as i8)));
        items.push(Tag::Compound(entry));
    }
    // Empty hotbar links need no artificial item mirrors. Real links copy the exact source item.
    let mut links = [None; 9];
    if let Some(hotbar) = field(tag, "Hotbar")? {
        let hotbar = list(hotbar)?;
        if hotbar.len() != 9 {
            return Err(Error::Data(
                "LevelDB Hotbar must contain nine entries".into(),
            ));
        }
        let mut slots = BTreeSet::new();
        for (index, entry) in hotbar.iter().enumerate() {
            let (slot, real) = if matches!(entry, Tag::Compound(_)) {
                (
                    checked::<usize>(value(entry, "Slot", index as i64)?, "Hotbar.Slot")?,
                    value(entry, "TrueSlot", -1)?,
                )
            } else {
                (index, integer(entry)?)
            };
            if slot >= 9 || !slots.insert(slot) || !(-1..36).contains(&real) {
                return Err(Error::Data("invalid hotbar mapping".into()));
            }
            links[slot] = (real >= 0).then_some(real as usize);
        }
    } else {
        for (n, v) in links.iter_mut().enumerate() {
            *v = Some(n);
        }
    }
    for (slot, real) in links.into_iter().enumerate() {
        if let Some(real) = real {
            // An empty source slot remains a link, but PHP mirror validation needs a real air slot.
            let original = items
                .iter()
                .find(|t| value(t, "Slot", -1).ok() == Some(real as i64 + 9))
                .cloned()
                .unwrap_or_else(|| {
                    Tag::Compound(vec![
                        ("Slot", Tag::Byte((real + 9) as i8)),
                        ("id", Tag::Short(0)),
                        ("Count", Tag::Byte(0)),
                        ("Damage", Tag::Short(0)),
                    ])
                });
            if !items
                .iter()
                .any(|t| value(t, "Slot", -1).ok() == Some(real as i64 + 9))
            {
                items.push(original.clone());
            }
            let mut mirror = fields(&original)?.to_vec();
            mirror.retain(|(n, _)| *n != "Slot" && *n != "TrueSlot");
            mirror.push(("Slot", Tag::Byte(slot as i8)));
            mirror.push(("TrueSlot", Tag::Int(real as i32)));
            items.push(Tag::Compound(mirror));
        }
    }
    out.retain(|(n, _)| *n != "Inventory");
    out.push(("Inventory", Tag::List(10, items)));
    for (source, target) in [("PlayerLevel", "XpLevel"), ("PlayerLevelProgress", "XpP")] {
        if let Some(value) = field(tag, source)? {
            if let Some(old) = field(tag, target)? {
                if number(value)? != number(old)? {
                    return Err(Error::Data("conflicting player aliases".into()));
                }
            } else {
                out.push((target, value.clone()));
            }
        }
    }
    if let Some(health) = field(tag, "Health")? {
        let n = number(health)?;
        if !n.is_finite() || !(0. ..=20.).contains(&n) {
            return Err(Error::Unsupported(
                "player health outside native range".into(),
            ));
        }
        out.retain(|(name, _)| *name != "Health");
        out.push(("Health", Tag::Double(n)));
    }
    Ok(Tag::Compound(out))
}

pub(crate) fn import(
    db: &aetheris_leveldb::Database,
    dimension: &str,
    store: &ChunkStore,
    state: &mut SimulationSnapshot,
    ids: &BTreeMap<String, InventoryKey>,
    relations: &mut crate::relations::Relations,
) -> Result<usize> {
    let mut count = 0;
    for key in db.global_keys()? {
        if key.starts_with(b"map_") {
            continue;
        }
        let name = std::str::from_utf8(&key).map_err(|_| Error::Data("player key UTF-8".into()))?;
        let key_identity = identity(&format!("leveldb:{name}"), ids)?;
        let raw = db
            .get(&key)?
            .ok_or_else(|| Error::Data("player record disappeared".into()))?;
        let roots = aetheris_anvil::nbt::parse_many(&raw, true)?;
        if roots.len() != 1 {
            return Err(Error::Data("player record needs one compound".into()));
        }
        let tag = &roots[0];
        // Register all stable player IDs, even when their inventory belongs to another realm.
        relations.player(tag, key_identity)?;
        if crate::dimensions::profile_dimension(tag)? != dimension {
            continue;
        }
        let normalized = normalized(tag)?;
        let inv = historical::inventory(&normalized, state, ids)?;
        let seed = |value: &Tag<'_>| -> Result<u64> {
            Ok(match value {
                Tag::Long(n) => *n as u64,
                _ => u64::from(checked::<i32>(integer(value)?, "player seed")? as u32),
            })
        };
        let a = field(tag, "EnchantmentSeed")?.map(seed).transpose()?;
        let b = field(tag, "XpSeed")?.map(seed).transpose()?;
        if a.is_some() && b.is_some() && a != b {
            return Err(Error::Data("conflicting seed aliases".into()));
        }
        historical::apply_profile(
            historical::Profile {
                tag: &normalized,
                name,
                key: key_identity,
                inventory: inv,
                seed: a.or(b).unwrap_or(0),
            },
            store,
            state,
            ids,
        )?;
        count += 1;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leveldb_normalization_keeps_fractional_health() {
        let tag = Tag::Compound(vec![("Health", Tag::Float(17.875))]);
        let tag = normalized(&tag).unwrap();
        let inventory =
            historical::inventory(&tag, &mut Default::default(), &BTreeMap::new()).unwrap();
        assert_eq!(inventory.vitals.unwrap().precise_health(), 17.875);
        for value in [-1.0, f32::NAN, f32::INFINITY, 20.5] {
            let tag = Tag::Compound(vec![("Health", Tag::Float(value))]);
            assert!(normalized(&tag).is_err());
        }
    }
}
