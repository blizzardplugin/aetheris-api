//! Full historical custodians: PHP players, Slapper, spawners and typed documents.
use crate::{Error, Result, nbt::*};
use aetheris_storage::*;
use aetheris_world::ChunkPos;
use std::collections::{BTreeMap, BTreeSet};
fn data(message: &str) -> Error {
    Error::Data(message.into())
}
pub(crate) fn entity_id(s: &SimulationSnapshot) -> Result<u64> {
    s.entities
        .iter()
        .map(|e| e.id)
        .chain(s.legacy.npcs.iter().map(|n| n.id))
        .max()
        .unwrap_or(1 << 63)
        .checked_add(1)
        .ok_or_else(|| data("entity IDs exhausted"))
}
fn document_id(s: &SimulationSnapshot) -> Result<u64> {
    s.documents
        .books
        .iter()
        .map(|b| b.id)
        .chain(s.documents.maps.iter().map(|m| m.id))
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .filter(|v| *v <= i64::MAX as u64)
        .ok_or_else(|| data("document IDs exhausted"))
}
fn stored(i: aetheris_protocol::game::ItemStack) -> StoredItem {
    StoredItem {
        id: i.id,
        count: i.count,
        data: i.data,
        name: i.name,
        enchantments: i.enchantments,
        repair_cost: i.repair_cost,
        properties: i.properties,
    }
}
pub(crate) fn item(
    tag: &Tag<'_>,
    s: &mut SimulationSnapshot,
    identities: &BTreeMap<String, InventoryKey>,
) -> Result<StoredItem> {
    known(tag, &["id", "Count", "Damage", "Slot", "TrueSlot", "tag"])?;
    let mut id: u16 = checked(value(tag, "id", 0)?, "item.id")?;
    let count = checked(value(tag, "Count", 0)?, "item.Count")?;
    let meta = checked(value(tag, "Damage", 0)?, "item.Damage")?;
    if id == 0 {
        if count != 0 {
            return Err(data("air count"));
        }
        return Ok(StoredItem::default());
    }
    let mut properties = Default::default();
    let nbt = if let Some(extra) = field(tag, "tag")? {
        let book = matches!(id, 340 | 386 | 387) && field(extra, "pages")?.is_some();
        let mut selected = Vec::new();
        if book {
            let mut pages = Vec::new();
            for page in list(required(extra, "pages")?)? {
                pages.push(match page {
                    Tag::String(t) => (*t).to_owned(),
                    Tag::Compound(_) => text(required(page, "text")?)?.to_owned(),
                    _ => return Err(data("invalid historical book page")),
                });
            }
            let author = field(extra, "author")?
                .map(text)
                .transpose()?
                .filter(|name| !name.is_empty())
                .unwrap_or("Historical author")
                .to_owned();
            let title = field(extra, "title")?
                .map(text)
                .transpose()?
                .unwrap_or("")
                .to_owned();
            let owner = identities
                .iter()
                .find(|(n, _)| n.eq_ignore_ascii_case(&author))
                .map(|(_, k)| *k)
                .unwrap_or([0; 17]);
            let signed = id == 387 || !title.is_empty();
            let doc = BookDocument {
                id: document_id(s)?,
                owner,
                author,
                title,
                signed,
                pages,
                generation: checked(value(extra, "generation", 0)?, "book.generation")?,
                revision: 1,
            };
            if !doc.valid() {
                return Err(data("historical book exceeds document contract"));
            }
            // Preserve the source page representation, including extra compound
            // fields, while the native document owns the active editable text.
            let other: Vec<_> = fields(extra)?
                .iter()
                .filter_map(|(name, _)| {
                    (!matches!(
                        *name,
                        "pages" | "author" | "title" | "generation" | "resolved"
                    ))
                    .then_some(*name)
                })
                .collect();
            retain_unknown(extra, &other, s, format!("book/{}", doc.id))?;
            let mut p = aetheris_protocol::game::ItemStack::default().properties;
            p.book_id = doc.id;
            p.book_revision = 1;
            properties = p;
            s.documents.books.push(doc);
            id = 340;
        }
        for (name, value) in fields(extra)? {
            if book
                && matches!(
                    *name,
                    "pages" | "author" | "title" | "generation" | "resolved"
                )
            {
                continue;
            }
            if *name == "map_uuid" {
                let map = match value {
                    Tag::String(t) => t.parse::<u64>().map_err(|_| data("map_uuid"))?,
                    _ => checked(integer(value)?, "map_uuid")?,
                };
                let map = s.legacy.map_ids.get(&map).copied().unwrap_or(map);
                if !s.documents.maps.iter().any(|m| m.id == map) {
                    return Err(Error::Unsupported(format!(
                        "map document {map} absent from historical data"
                    )));
                }
                properties.map_id = map;
                continue;
            }
            selected.push((*name, value));
        }
        // Keep canonical numeric/tag values, including unmodeled plugin NBT.
        let mut out = vec![10, 0, 0];
        for (name, value) in selected {
            out.extend(named(name, value)?);
        }
        out.push(0);
        out
    } else {
        Vec::new()
    };
    let mut out =
        aetheris_protocol::game::item_with_nbt(id, count, if id == 340 { 0 } else { meta }, &nbt)
            .map_err(|e| Error::Data(format!("historical item: {e}")))?;
    if out.properties.external_nbt != [0; 16] {
        let bytes = aetheris_protocol::game::item_nbt_extensions(&nbt)
            .map_err(|e| data(&format!("historical NBT: {e}")))?;
        let key = out.properties.external_nbt;
        if let Some(existing) = s.documents.item_nbt.iter().find(|d| d.key == key) {
            if existing.bytes != bytes {
                return Err(data("historical NBT hash collision"));
            }
        } else {
            s.documents.item_nbt.push(NbtDocument { key, bytes });
            if !s.documents.valid() {
                return Err(data("historical NBT document quota"));
            }
        }
    }
    if properties.book_id != 0 {
        out.properties.book_id = properties.book_id;
        out.properties.book_revision = 1;
    }
    if id == 358 && properties.map_id == 0 {
        let source = u64::from(meta);
        let map = s.legacy.map_ids.get(&source).copied().unwrap_or(source);
        if !s.documents.maps.iter().any(|m| m.id == map) {
            return Err(Error::Unsupported(format!(
                "map {map} requires historical pixels"
            )));
        }
        properties.map_id = map;
    }
    if properties.map_id != 0 {
        out.properties.map_id = properties.map_id;
        out.data = 0;
    }
    if !aetheris_protocol::game::catalog::allowed(out) {
        return Err(data("historical item outside catalog"));
    }
    Ok(stored(out))
}
fn named(name: &str, tag: &Tag<'_>) -> Result<Vec<u8>> {
    let raw = encode(tag)?;
    let kind = match tag {
        Tag::Byte(_) => 1,
        Tag::Short(_) => 2,
        Tag::Int(_) => 3,
        Tag::Long(_) => 4,
        Tag::Float(_) => 5,
        Tag::Double(_) => 6,
        Tag::Bytes(_) => 7,
        Tag::String(_) | Tag::RawString(_) => 8,
        Tag::List(..) => 9,
        Tag::Compound(_) => 10,
        Tag::Ints(_) => 11,
    };
    let mut out = vec![kind];
    out.extend((name.len() as u16).to_le_bytes());
    out.extend(name.as_bytes());
    out.extend(&raw[3..]);
    Ok(out)
}
/// Real inventory slots are 9..44; 0..8 are mirrors, not additional possessions.
pub(crate) fn inventory(
    tag: &Tag<'_>,
    s: &mut SimulationSnapshot,
    ids: &BTreeMap<String, InventoryKey>,
) -> Result<InventorySnapshot> {
    let mut slots = [StoredItem::default(); 36];
    let mut armor = [StoredItem::default(); 4];
    let mut links = [None; 9];
    let mut seen = BTreeSet::new();
    let entries = optional_list(tag, "Inventory")?;
    for entry in entries {
        let slot: usize = checked(value(entry, "Slot", -1)?, "Inventory.Slot")?;
        if !seen.insert(slot) {
            return Err(data("duplicate inventory slot"));
        }
        match slot {
            0..=8 => {
                let real = value(entry, "TrueSlot", -1)?;
                if real >= 0 {
                    links[slot] = Some(checked(real, "TrueSlot")?);
                }
            }
            9..=44 => slots[slot - 9] = item(entry, s, ids)?,
            100..=103 => armor[slot - 100] = item(entry, s, ids)?,
            _ => {
                return Err(data(
                    "historical inventory slot outside 0..8/9..44/100..103",
                ));
            }
        }
    }
    let mut linked = BTreeSet::new();
    for entry in entries {
        let slot = value(entry, "Slot", -1)? as usize;
        if slot < 9
            && let Some(real) = links[slot]
        {
            if real >= 36 || !linked.insert(real) {
                return Err(data("invalid/duplicate TrueSlot"));
            }
            let original = entries
                .iter()
                .find(|e| value(e, "Slot", -1).ok() == Some(i64::from(real) + 9))
                .ok_or_else(|| data("hotbar mirror has no backpack slot"))?;
            for key in ["id", "Count", "Damage", "tag"] {
                let a = field(entry, key)?.map(encode).transpose()?;
                let b = field(original, key)?.map(encode).transpose()?;
                if a != b {
                    return Err(data("hotbar mirror diverges from backpack"));
                }
            }
        }
    }
    for (n, a) in armor.iter().enumerate() {
        if a.id != 0 && (!(298..=317).contains(&a.id) || usize::from((a.id - 298) % 4) != n) {
            return Err(data("invalid historical armor"));
        }
    }
    let selected = checked(value(tag, "SelectedInventorySlot", 0)?, "selected slot")?;
    let mut vitals = Vitals {
        health_debt: 0,
        health: 20,
        food: checked(value(tag, "foodLevel", 20)?, "foodLevel")?,
        saturation: fractional_vital(tag, "foodSaturationLevel", 5.)?,
        exhaustion: fractional_vital(tag, "foodExhaustionLevel", 0.)?,
    };
    let health = field(tag, "Health")?
        .map(number)
        .transpose()?
        .unwrap_or(20.0);
    if !(0.0..=40.0).contains(&health) || !vitals.set_health(health as f32) {
        return Err(data("historical health outside range"));
    }
    let out = InventorySnapshot {
        slots,
        armor,
        hotbar: links,
        selected,
        vitals: Some(vitals),
    };
    if !out.valid() {
        return Err(data("historical inventory/vitals invalid"));
    }
    Ok(out)
}
fn fractional_vital(tag: &Tag<'_>, key: &str, default: f64) -> Result<u16> {
    let value = field(tag, key)?.map(number).transpose()?.unwrap_or(default) * 100.;
    if !value.is_finite() || !(0. ..=f64::from(u16::MAX)).contains(&value) {
        return Err(data("historical fractional vital outside range"));
    }
    Ok(value.round() as u16)
}
pub(crate) fn npc(
    tag: &Tag<'_>,
    s: &mut SimulationSnapshot,
    ids: &BTreeMap<String, InventoryKey>,
    pos: ChunkPos,
) -> Result<()> {
    let name = text(required(tag, "id")?)?
        .strip_prefix("Slapper")
        .ok_or_else(|| data("Slapper id"))?;
    let kind = if name == "Human" {
        63
    } else {
        crate::convert::kind(&Tag::String(name))?
    };
    let position = vector(tag, "Pos", 3)?.try_into().expect("three");
    let rotation = if field(tag, "Rotation")?.is_some() {
        vector(tag, "Rotation", 2)?.try_into().expect("two")
    } else {
        [0.; 2]
    };
    let mut equipment = [StoredItem::default(); 5];
    let (mut backpack, mut hotbar, mut selected) = (Vec::new(), [None; 9], 0);
    if field(tag, "Inventory")?.is_some() {
        let inventory = inventory(tag, s, ids)?;
        equipment[0] = inventory.hotbar[usize::from(inventory.selected)]
            .map(|i| inventory.slots[usize::from(i)])
            .unwrap_or_default();
        equipment[1..].copy_from_slice(&inventory.armor);
        backpack = inventory.slots.to_vec();
        hotbar = inventory.hotbar;
        selected = inventory.selected;
    }
    let mut skin = Vec::new();
    let mut skin_id = String::new();
    if let Some(tag) = field(tag, "Skin")? {
        skin = binary(required(tag, "Data")?)?.to_vec();
        skin_id = field(tag, "Name")?
            .map(text)
            .transpose()?
            .unwrap_or("Standard_Custom")
            .to_owned();
    }
    let commands = match field(tag, "Commands")? {
        None => vec![],
        Some(Tag::Compound(v)) => v
            .iter()
            .map(|(_, v)| text(v).map(str::to_owned))
            .collect::<Result<Vec<_>>>()?,
        Some(t) => list(t)?
            .iter()
            .map(|v| text(v).map(str::to_owned))
            .collect::<Result<Vec<_>>>()?,
    };
    let npc = LegacyNpc {
        id: entity_id(s)?,
        kind,
        position,
        rotation,
        name: field(tag, "CustomName")?
            .map(text)
            .transpose()?
            .unwrap_or("")
            .to_owned(),
        menu_name: field(tag, "MenuName")?
            .map(text)
            .transpose()?
            .unwrap_or("")
            .to_owned(),
        visibility: checked(value(tag, "NameVisibility", 2)?, "NameVisibility")?,
        skin,
        skin_id,
        equipment,
        inventory: backpack,
        hotbar,
        selected,
        commands,
    };
    if !npc.valid()
        || ChunkPos::from_block(
            npc.position[0].floor() as i32,
            npc.position[2].floor() as i32,
        ) != pos
    {
        return Err(data("invalid Slapper NPC"));
    }
    if field(tag, "Scale")?.map(number).transpose()?.unwrap_or(1.) != 1. {
        return Err(Error::Unsupported(
            "Slapper Scale requires a protocol84 scale contract".into(),
        ));
    }
    retain_unknown(
        tag,
        &[
            "id",
            "Pos",
            "Motion",
            "Rotation",
            "Inventory",
            "SelectedInventorySlot",
            "Skin",
            "CustomName",
            "NameVisibility",
            "MenuName",
            "Commands",
            "Scale",
            "Health",
            "Fire",
            "Air",
            "FallDistance",
            "OnGround",
            "Invulnerable",
        ],
        s,
        format!("entity/{}", npc.id),
    )?;
    s.legacy.npcs.push(npc);
    Ok(())
}
pub(crate) fn spawner(
    tag: &Tag<'_>,
    p: [i32; 3],
    block: u8,
    s: &mut SimulationSnapshot,
) -> Result<()> {
    if block != 52 {
        return Err(data("MobSpawner tile requires block 52"));
    }
    let out = LegacySpawner {
        position: p,
        kind: checked(value(tag, "EntityId", 0)?, "EntityId")?,
        delay: checked(value(tag, "Delay", 200)?, "Delay")?,
        min_delay: checked(value(tag, "MinSpawnDelay", 200)?, "MinSpawnDelay")?,
        max_delay: checked(value(tag, "MaxSpawnDelay", 799)?, "MaxSpawnDelay")?,
        count: checked(value(tag, "SpawnCount", 4)?, "SpawnCount")?,
        nearby: checked(value(tag, "MaxNearbyEntities", 15)?, "MaxNearbyEntities")?,
        player_range: checked(
            value(tag, "RequiredPlayerRange", 15)?,
            "RequiredPlayerRange",
        )?,
        spawn_range: checked(value(tag, "SpawnRange", 4)?, "SpawnRange")?,
    };
    if !out.valid() {
        return Err(data("spawner limits/species invalid"));
    }
    retain_unknown(
        tag,
        &[
            "id",
            "x",
            "y",
            "z",
            "EntityId",
            "Delay",
            "MinSpawnDelay",
            "MaxSpawnDelay",
            "SpawnCount",
            "MaxNearbyEntities",
            "RequiredPlayerRange",
            "SpawnRange",
        ],
        s,
        format!("tile/{}/{}/{}", p[0], p[1], p[2]),
    )?;
    s.legacy.spawners.push(out);
    Ok(())
}
pub(crate) fn entity_state(
    tag: &Tag<'_>,
    e: &StoredEntity,
    s: &mut SimulationSnapshot,
) -> Result<()> {
    let state = LegacyEntityState {
        riding: None,
        variant: match e.kind {
            15 => field(tag, "Profession")?
                .map(|v| checked(integer(v)?, "Profession"))
                .transpose()?,
            18 => field(tag, "RabbitType")?
                .map(|v| checked(integer(v)?, "RabbitType"))
                .transpose()?,
            _ => None,
        },
        id: e.id,
        rotation: if field(tag, "Rotation")?.is_some() {
            vector(tag, "Rotation", 2)?.try_into().expect("two")
        } else {
            [0.; 2]
        },
        air: checked(value(tag, "Air", 300)?, "Air")?,
        on_ground: value(tag, "OnGround", 0)? != 0,
        fall_distance: field(tag, "FallDistance")?
            .map(number)
            .transpose()?
            .unwrap_or(0.) as f32,
        name: field(tag, "CustomName")?
            .map(text)
            .transpose()?
            .unwrap_or("")
            .to_owned(),
        name_visible: historical_bool(tag, "CustomNameVisible", true)?,
        invulnerable: value(tag, "Invulnerable", 0)? != 0,
    };
    if state.variant.is_some()
        || state.rotation != [0.; 2]
        || state.air != 300
        || state.on_ground
        || state.fall_distance != 0.
        || !state.name.is_empty()
        || state.invulnerable
    {
        s.legacy.entities.push(state);
    }
    Ok(())
}

pub(crate) fn player_experience(tag: &Tag<'_>) -> Result<u32> {
    if field(tag, "XpLevel")?.is_none() && field(tag, "XpP")?.is_none() {
        return checked(value(tag, "XpTotal", 0)?, "XpTotal");
    }
    // PMMP keeps lifetime XpTotal independently from levels spent at a station.
    let level: u64 = checked(value(tag, "XpLevel", 0)?, "XpLevel")?;
    let progress = field(tag, "XpP")?.map(number).transpose()?.unwrap_or(0.);
    if level > 21863 || !(0. ..=1.).contains(&progress) {
        return Err(data("historical XP level/progress outside range"));
    }
    let (base, span) = if level <= 16 {
        (level * level + 6 * level, 2 * level + 7)
    } else if level <= 31 {
        ((5 * level * level + 720 - 81 * level) / 2, 5 * level - 38)
    } else {
        (
            (9 * level * level + 4440 - 325 * level) / 2,
            9 * level - 158,
        )
    };
    u32::try_from(base + (progress * span as f64).round() as u64)
        .map_err(|_| data("historical XP overflow"))
}

pub(crate) fn profiles(
    root: &std::path::Path,
    store: &ChunkStore,
    s: &mut SimulationSnapshot,
    ids: &BTreeMap<String, InventoryKey>,
    dimension: &str,
) -> Result<usize> {
    let dir = root.join("players");
    if !dir.exists() {
        return Ok(0);
    }
    let mut entries = std::fs::read_dir(&dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    let mut count = 0;
    let mut used = BTreeSet::new();
    for file in entries {
        let filename = file
            .file_name()
            .into_string()
            .map_err(|_| data("player filename UTF-8"))?;
        let name = filename.strip_suffix(".dat").ok_or_else(|| {
            Error::Unsupported(format!(
                "player file {filename} requires an explicit decoder"
            ))
        })?;
        let key = ids
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, k)| *k)
            .ok_or_else(|| {
                Error::Unsupported(format!(
                    "player {name} requires --identities; names do not authenticate"
                ))
            })?;
        if !used.insert(key) {
            return Err(data("multiple historical players map to one identity"));
        }
        let bytes = crate::bounded(&file.path(), 1024 * 1024)?;
        let raw = crate::decompress(&bytes, bytes.starts_with(&[31, 139]))?;
        let parsed = aetheris_anvil::nbt::parse(&raw)?;
        let canonical = encode_from(&parsed, false)?;
        let trees = aetheris_anvil::nbt::parse_many(&canonical, true)?;
        let tag = &trees[0];
        if crate::dimensions::profile_dimension(tag)? != dimension {
            continue;
        }
        let inv = inventory(tag, s, ids)?;
        let seed = u64::from(
            i32::try_from(value(tag, "XpSeed", 0)?)
                .map_err(|_| data("XpSeed outside signed 32-bit range"))? as u32,
        );
        apply_profile(
            Profile {
                tag,
                name,
                key,
                inventory: inv,
                seed,
            },
            store,
            s,
            ids,
        )?;
        count += 1;
    }
    Ok(count)
}
pub(crate) struct Profile<'t, 'a> {
    pub tag: &'t Tag<'a>,
    pub name: &'t str,
    pub key: InventoryKey,
    pub inventory: InventorySnapshot,
    pub seed: u64,
}
pub(crate) fn apply_profile(
    profile: Profile<'_, '_>,
    store: &ChunkStore,
    s: &mut SimulationSnapshot,
    ids: &BTreeMap<String, InventoryKey>,
) -> Result<()> {
    let Profile {
        tag,
        name,
        key,
        inventory: inv,
        seed,
    } = profile;
    if s.players.iter().any(|p| p.key == key) {
        return Err(data("duplicate profile identity across historical sources"));
    }
    // Unsigned PHP books have no author/owner tag. The explicit profile identity
    // owns that editable custody; signed or explicitly attributed books stay unchanged.
    for item in &inv.slots {
        if let Some(book) = s
            .documents
            .books
            .iter_mut()
            .find(|b| b.id == item.properties.book_id)
            && !book.signed
            && book.owner == [0; 17]
            && book.author == "Historical author"
        {
            book.owner = key;
            book.author = ids
                .iter()
                .find(|(n, k)| **k == key && n.len() <= 32 && !n.chars().any(char::is_control))
                .map(|(n, _)| n.clone())
                .unwrap_or_else(|| {
                    if name.len() <= 32 {
                        name.to_owned()
                    } else {
                        "Historical player".to_owned()
                    }
                });
        }
    }
    retain_unknown(
        tag,
        &[
            "Inventory",
            "SelectedInventorySlot",
            "Health",
            "foodLevel",
            "foodSaturationLevel",
            "foodExhaustionLevel",
            "XpTotal",
            "XpLevel",
            "XpP",
            "XpSeed",
            "ActiveEffects",
            "Fire",
        ],
        s,
        format!(
            "player/{}",
            key.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ),
    )?;
    store.save_inventory(key, &inv)?;
    let mut effects = Vec::new();
    for e in optional_list(tag, "ActiveEffects")? {
        effects.push(StoredEffect {
            id: checked(value(e, "Id", -1)?, "effect.Id")?,
            amplifier: checked(value(e, "Amplifier", 0)?, "Amplifier")?,
            ticks: checked(value(e, "Duration", 0)?, "Duration")?,
        });
    }
    let experience = player_experience(tag)?;
    s.players.push(PlayerExtras {
        key,
        effects,
        experience,
        enchanting_seed: seed,
        absorption: 0,
        absorption_debt: 0,
        fire_ticks: checked(value(tag, "Fire", 0)?.max(0), "Fire")?,
        station: None,
    });
    s.legacy.players.push((name.to_owned(), key));
    Ok(())
}
pub(crate) fn plugin_data(root: &std::path::Path, s: &mut SimulationSnapshot) -> Result<usize> {
    let dir = root.join("plugins");
    if !dir.exists() {
        return Ok(0);
    }
    let files = crate::inventory(
        &dir,
        &crate::Limits {
            source_bytes: 4 * 1024 * 1024,
            files: 1024,
            chunks: 1,
        },
    )?;
    for f in &files {
        s.legacy.plugins.push(LegacyPluginFile {
            path: f.path.clone(),
            bytes: crate::bounded(&dir.join(&f.path), 1024 * 1024)?,
        });
    }
    Ok(files.len())
}
fn load_map(
    tag: &Tag<'_>,
    fallback: Option<u64>,
    s: &mut SimulationSnapshot,
    dimension: &str,
    format: crate::Format,
) -> Result<()> {
    let tag = field(tag, "data")?.unwrap_or(tag);
    let id = field(tag, "mapId")?
        .or(field(tag, "map_uuid")?)
        .map(|v| match v {
            Tag::String(t) => t.parse().map_err(|_| data("map ID")),
            _ => checked(integer(v)?, "map ID"),
        })
        .transpose()?
        .or(fallback)
        .ok_or_else(|| data("map ID absent"))?;
    let source_id = id;
    if s.legacy.map_ids.contains_key(&source_id) {
        return Err(data("duplicate source map"));
    }
    let id = if id > 0 && !s.documents.maps.iter().any(|m| m.id == id) {
        id
    } else {
        document_id(s)?
    };
    let pixels = binary(required(tag, "colors")?)?;
    for name in ["width", "height"] {
        if value(tag, name, 128)? != 128 {
            return Err(data("map dimensions must be 128x128"));
        }
    }
    let mut map_dimension = crate::dimensions::tag_dimension(tag, "dimension", "0")?;
    // Java indexed maps use -1/1 for Nether/End; Bedrock terrain keys use 1/2.
    if pixels.len() == 16384 && format == crate::Format::Leveldb {
        map_dimension = match map_dimension.as_str() {
            "-1" => "1".into(),
            "1" => "2".into(),
            _ => map_dimension,
        };
    }
    let locked = historical_bool(tag, "locked", false)? || map_dimension != dimension;
    let pixels = match pixels.len() {
        16384 => crate::palette::pixels(pixels)?,
        65536 => pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| u32::from_be_bytes(*b))
            .collect(),
        _ => return Err(data("map requires 128x128 palette indices or RGBA pixels")),
    };
    let doc = MapDocument {
        dimension: None,
        locked,
        id,
        center: [
            checked(value(tag, "xCenter", 0)?, "xCenter")?,
            checked(value(tag, "zCenter", 0)?, "zCenter")?,
        ],
        scale: checked(value(tag, "scale", 0)?, "scale")?,
        pixels,
        cursor: 0,
    };
    if !doc.valid() || s.documents.maps.iter().any(|m| m.id == id) {
        return Err(data("invalid/duplicate historical map"));
    }
    retain_unknown(
        tag,
        &["mapId", "map_uuid", "colors", "xCenter", "zCenter", "scale"],
        s,
        format!("map/{id}"),
    )?;
    s.legacy.map_ids.insert(source_id, id);
    s.documents.maps.push(doc);
    Ok(())
}
pub(crate) fn maps(
    root: &std::path::Path,
    s: &mut SimulationSnapshot,
    dimension: &str,
    format: crate::Format,
) -> Result<()> {
    let dir = root.join("data");
    if !dir.exists() {
        return Ok(());
    }
    let mut entries = std::fs::read_dir(dir)?.collect::<std::io::Result<Vec<_>>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let name = e
            .file_name()
            .into_string()
            .map_err(|_| data("map filename"))?;
        let Some(id) = name
            .strip_prefix("map_")
            .and_then(|n| n.strip_suffix(".dat"))
        else {
            continue;
        };
        let id = id.parse().map_err(|_| data("map filename ID"))?;
        let bytes = crate::bounded(&e.path(), 1024 * 1024)?;
        let raw = if bytes.starts_with(&[10, 0, 0]) {
            bytes
        } else {
            crate::decompress(&bytes, bytes.starts_with(&[31, 139]))?
        };
        // PocketMine files are BE NBT; numeric fields are parsed before pixel projection.
        let tag = aetheris_anvil::nbt::parse(&raw)?;
        let canonical = encode_from(&tag, false)?;
        let tags = aetheris_anvil::nbt::parse_many(&canonical, true)?;
        load_map(&tags[0], Some(id), s, dimension, format)?;
    }
    Ok(())
}
pub(crate) fn database_maps(
    db: &aetheris_leveldb::Database,
    s: &mut SimulationSnapshot,
    dimension: &str,
) -> Result<()> {
    for key in db.global_keys()? {
        if key.starts_with(b"map_") {
            let raw = db.get(&key)?.ok_or_else(|| data("map vanished"))?;
            let roots = aetheris_anvil::nbt::parse_many(&raw, true)?;
            if roots.len() != 1 {
                return Err(data("map NBT roots"));
            }
            let id = std::str::from_utf8(&key[4..])
                .ok()
                .and_then(|v| v.parse().ok());
            load_map(&roots[0], id, s, dimension, crate::Format::Leveldb)?;
        }
    }
    Ok(())
}

pub(crate) fn tile_fields(
    tag: &Tag<'_>,
    position: [i32; 3],
    block: u8,
    s: &mut SimulationSnapshot,
    selected: &[&str],
) -> Result<()> {
    let kind = text(required(tag, "id")?)?.to_owned();
    let mut bytes = vec![10, 0, 0];
    for (name, value) in fields(tag)? {
        if selected.contains(name) {
            if *name == "CustomName" {
                let name = text(value)?;
                if name.len() > 256 || name.chars().any(char::is_control) {
                    return Err(data("tile CustomName inválido"));
                }
            }
            bytes.extend(named(name, value)?);
        }
    }
    bytes.push(0);
    if bytes.len() == 4
        && !matches!(
            kind.as_str(),
            "FlowerPot" | "Skull" | "Cauldron" | "DLDetector"
        )
    {
        return Ok(());
    }
    let tile = LegacyTile {
        position,
        block,
        kind,
        nbt: bytes,
    };
    if !tile.valid() {
        return Err(data("campos adicionais da tile inválidos"));
    }
    s.legacy.tiles.push(tile);
    Ok(())
}
pub(crate) fn passive_tile(
    tag: &Tag<'_>,
    position: [i32; 3],
    block: u8,
    s: &mut SimulationSnapshot,
) -> Result<bool> {
    let kind = text(required(tag, "id")?)?;
    let selected: &[&str] = match kind {
        "FlowerPot" if block == 140 => {
            let id: u16 = checked(value(tag, "item", 0)?, "FlowerPot.item")?;
            let meta: u16 = checked(
                value(tag, "mData", value(tag, "data", 0)?)?,
                "FlowerPot.mData",
            )?;
            if (id == 0 && meta != 0)
                || (id != 0
                    && (!matches!(id, 6 | 31 | 32 | 37..=40 | 81)
                        || !aetheris_protocol::game::catalog::allowed(
                            aetheris_protocol::game::ItemStack {
                                id,
                                count: 1,
                                data: meta,
                                ..Default::default()
                            },
                        )))
            {
                return Err(data("planta de vaso histórica inválida"));
            }
            &["item", "mData", "data"]
        }
        "Skull" if block == 144 => {
            if !(0..=4).contains(&value(tag, "SkullType", 0)?)
                || !(0..=15).contains(&value(tag, "Rot", 0)?)
            {
                return Err(data("cabeça histórica inválida"));
            }
            &["SkullType", "Rot"]
        }
        "Cauldron" if block == 118 => {
            if !(-1..=36).contains(&value(tag, "PotionId", -1)?) {
                return Err(data("poção histórica inválida"));
            }
            historical_bool(tag, "SplashPotion", false)?;
            if let Some(color) = field(tag, "CustomColor")?
                && !(0..=0xffffff).contains(&integer(color)?)
            {
                return Err(data("cor do caldeirão inválida"));
            }
            optional_list(tag, "Items")?;
            &["PotionId", "SplashPotion", "CustomColor", "Items"]
        }
        "DLDetector" if matches!(block, 151 | 178) => &[],
        "FlowerPot" | "Skull" | "Cauldron" | "DLDetector" => {
            return Err(data("tile passiva diverge do bloco"));
        }
        _ => return Ok(false),
    };
    let mut allowed = vec!["id", "x", "y", "z"];
    allowed.extend(selected);
    // Creator is provenance written by the historical placer; not player authority.
    retain_unknown(
        tag,
        &allowed,
        s,
        format!("tile/{}/{}/{}", position[0], position[1], position[2]),
    )?;
    tile_fields(tag, position, block, s, selected)?;
    Ok(true)
}

pub(crate) fn retain_unknown(
    tag: &Tag<'_>,
    modeled: &[&str],
    s: &mut SimulationSnapshot,
    key: String,
) -> Result<()> {
    let mut bytes = vec![10, 0, 0];
    for (name, value) in fields(tag)? {
        if !modeled.contains(name) {
            bytes.extend(named(name, value)?);
        }
    }
    bytes.push(0);
    if bytes.len() == 4 {
        return Ok(());
    }
    if bytes.len() > 65535 || !aetheris_items::opaque_nbt::valid(&bytes) {
        return Err(data(
            "historical additional NBT exceeds indexed record contract",
        ));
    }
    if s.legacy.nbt_records.iter().any(|r| r.key == key) {
        return Err(data("duplicate historical NBT record"));
    }
    s.legacy.nbt_records.push(LegacyNbtRecord { key, bytes });
    if !s.legacy.valid() {
        return Err(data("historical indexed NBT quota"));
    }
    Ok(())
}
