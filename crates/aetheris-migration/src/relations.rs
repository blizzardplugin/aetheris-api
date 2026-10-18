//! Stable source IDs are resolved after all chunks, never reused as live connection IDs.
use crate::{Error, Result, nbt::*};
use aetheris_storage::{InventoryKey, SimulationSnapshot};
use aetheris_world::ChunkPos;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(crate) struct Relations {
    entities: BTreeMap<String, u64>,
    players: BTreeMap<String, InventoryKey>,
    owners: Vec<(u64, String)>,
    links: Vec<(u64, u64)>,
    player_owners: Vec<(u64, InventoryKey)>,
    pending: Vec<(u64, String)>,
}

fn uuid(tag: &Tag<'_>) -> Result<String> {
    let hex = match tag {
        Tag::String(s) => {
            let raw = s.replace('-', "");
            if raw.len() != 32 || !raw.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(Error::Data("invalid UUID reference".into()));
            }
            raw.to_ascii_lowercase()
        }
        Tag::Ints(bytes) if bytes.len() == 16 => bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| format!("{:08x}", u32::from_le_bytes(*b)))
            .collect(),
        _ => {
            return Err(Error::Data(
                "UUID requires a string or four normalized ints".into(),
            ));
        }
    };
    if hex.bytes().all(|b| b == b'0') {
        return Err(Error::Data("zero entity UUID".into()));
    }
    Ok(format!("u:{hex}"))
}
fn source_ids(tag: &Tag<'_>) -> Result<BTreeSet<String>> {
    let mut out = BTreeSet::new();
    let mut id = None;
    for name in ["UniqueID", "EntityId", "EntityID"] {
        if let Some(value) = field(tag, name)? {
            let value = integer(value)?;
            if value == 0 || id.is_some_and(|old| old != value) {
                return Err(Error::Data("invalid/conflicting stable entity ID".into()));
            }
            id = Some(value);
            out.insert(format!("n:{value}"));
        }
    }
    let mut uuid_value = None;
    if let Some(value) = field(tag, "UUID")? {
        uuid_value = Some(uuid(value)?);
    }
    let most = field(tag, "UUIDMost")?;
    let least = field(tag, "UUIDLeast")?;
    if most.is_some() != least.is_some() {
        return Err(Error::Data("incomplete entity UUID".into()));
    }
    if let (Some(most), Some(least)) = (most, least) {
        let value = format!(
            "u:{:016x}{:016x}",
            integer(most)? as u64,
            integer(least)? as u64
        );
        if value == format!("u:{}", "0".repeat(32))
            || uuid_value.as_ref().is_some_and(|old| old != &value)
        {
            return Err(Error::Data("zero/conflicting entity UUID".into()));
        }
        uuid_value = Some(value);
    }
    if let Some(value) = uuid_value {
        out.insert(value);
    }
    Ok(out)
}
fn set_owner(
    entity: &mut aetheris_storage::StoredEntity,
    id: u64,
    key: Option<InventoryKey>,
) -> Result<()> {
    if (entity.owner != 0 || entity.owner_key.is_some())
        && (entity.owner != id || entity.owner_key != key)
    {
        return Err(Error::Data("conflicting launcher aliases".into()));
    }
    entity.owner = id;
    entity.owner_key = key;
    Ok(())
}

impl Relations {
    pub(crate) fn player(&mut self, tag: &Tag<'_>, key: InventoryKey) -> Result<()> {
        for id in source_ids(tag)? {
            if self.players.insert(id.clone(), key).is_some() || self.entities.contains_key(&id) {
                return Err(Error::Data("duplicate stable player/entity ID".into()));
            }
        }
        Ok(())
    }
    pub(crate) fn ingest(
        &mut self,
        records: &[Tag<'_>],
        pos: ChunkPos,
        s: &mut SimulationSnapshot,
        ids: &BTreeMap<String, InventoryKey>,
    ) -> Result<()> {
        for tag in records {
            self.entity(tag, pos, s, ids, 0)?;
        }
        Ok(())
    }
    fn entity(
        &mut self,
        tag: &Tag<'_>,
        pos: ChunkPos,
        s: &mut SimulationSnapshot,
        ids: &BTreeMap<String, InventoryKey>,
        depth: usize,
    ) -> Result<u64> {
        if depth > 16 {
            return Err(Error::Data("entity relationship depth limit".into()));
        }
        let count = s.entities.len();
        crate::convert::entities(std::slice::from_ref(tag), pos, s, ids)?;
        if count == s.entities.len() {
            if ["Riding", "Passengers", "Links", "OwnerID", "ShooterID"]
                .iter()
                .any(|n| field(tag, n).ok().flatten().is_some())
            {
                return Err(Error::Unsupported(
                    "static NPC relationships cannot be active entity links".into(),
                ));
            }
            return Ok(s
                .legacy
                .npcs
                .last()
                .ok_or_else(|| Error::Data("entity missing".into()))?
                .id);
        }
        let id = s.entities.last().expect("inserted entity").id;
        for source in source_ids(tag)? {
            if self.entities.insert(source.clone(), id).is_some()
                || self.players.contains_key(&source)
            {
                return Err(Error::Data("duplicate stable entity ID".into()));
            }
        }
        let mut owner = None;
        for name in ["OwnerID", "ShooterID", "OwnerNew"] {
            if let Some(value) = field(tag, name)? {
                let value = integer(value)?;
                if owner.is_some_and(|old| old != value) {
                    return Err(Error::Data("conflicting projectile owners".into()));
                }
                if value != 0 && value != -1 {
                    owner = Some(value);
                }
            }
        }
        if let Some(owner) = owner {
            self.owners.push((id, format!("n:{owner}")));
        }
        let kind = s
            .entities
            .iter()
            .find(|e| e.id == id)
            .expect("converted entity")
            .kind;
        if matches!(kind, 65 | 68 | 77 | 80..=82 | 85 | 86 | 94) {
            for name in ["OwnerUUID", "ShooterUUID", "Owner"] {
                if let Some(owner) = field(tag, name)? {
                    if matches!(owner, Tag::String("")) {
                        continue;
                    }
                    if let Tag::String(name) = owner
                        && let Some((_, key)) =
                            ids.iter().find(|(n, _)| n.eq_ignore_ascii_case(name))
                    {
                        self.player_owners.push((id, *key));
                    } else if name == "Owner" && !matches!(owner, Tag::String(_) | Tag::Ints(_)) {
                        let value = integer(owner)?;
                        if value != 0 && value != -1 {
                            self.owners.push((id, format!("n:{value}")));
                        }
                    } else {
                        self.owners.push((id, uuid(owner)?));
                    }
                }
            }
        }
        for link in optional_list(tag, "Links")? {
            let target = value(link, "entityID", value(link, "EntityID", 0)?)?;
            if target == 0 || !matches!(value(link, "linkID", 1)?, 1 | 2) {
                return Err(Error::Data("invalid persisted entity link".into()));
            }
            self.pending.push((id, format!("n:{target}")));
        }
        if let Some(vehicle) = field(tag, "Riding")? {
            let p = vector(vehicle, "Pos", 3)?;
            let vehicle = self.entity(
                vehicle,
                ChunkPos::from_block(p[0].floor() as i32, p[2].floor() as i32),
                s,
                ids,
                depth + 1,
            )?;
            self.links.push((vehicle, id));
        }
        for passenger in optional_list(tag, "Passengers")? {
            let p = vector(passenger, "Pos", 3)?;
            let rider = self.entity(
                passenger,
                ChunkPos::from_block(p[0].floor() as i32, p[2].floor() as i32),
                s,
                ids,
                depth + 1,
            )?;
            self.links.push((id, rider));
        }
        Ok(id)
    }
    pub(crate) fn resolve(self, s: &mut SimulationSnapshot) -> Result<()> {
        let mut links: BTreeSet<_> = self.links.into_iter().collect();
        for (vehicle, source) in self.pending {
            let rider = *self
                .entities
                .get(&source)
                .ok_or_else(|| Error::Data("dangling or cross-dimension passenger ID".into()))?;
            links.insert((vehicle, rider));
        }
        for (id, source) in self.owners {
            let entity = s
                .entities
                .iter_mut()
                .find(|e| e.id == id)
                .expect("converted owner");
            if !matches!(entity.kind, 65 | 68 | 77 | 80..=82 | 85 | 86 | 94) {
                return Err(Error::Data("launcher link on non-projectile entity".into()));
            }
            if let Some(owner) = self.entities.get(&source) {
                if *owner == id {
                    return Err(Error::Data("self projectile owner".into()));
                }
                set_owner(entity, *owner, None)?;
            } else if let Some(key) = self.players.get(&source) {
                // A persistent identity is not a live connection; bind only after login.
                set_owner(entity, 0, Some(*key))?;
            } else {
                return Err(Error::Data(
                    "dangling or cross-dimension launcher ID".into(),
                ));
            }
        }
        for (id, key) in self.player_owners {
            let entity = s
                .entities
                .iter_mut()
                .find(|e| e.id == id)
                .expect("converted entity");
            set_owner(entity, 0, Some(key))?;
        }
        let mut occupied = BTreeSet::new();
        let mut ridden = BTreeSet::new();
        for (vehicle, rider) in links {
            if vehicle == rider || !occupied.insert(vehicle) || !ridden.insert(rider) {
                return Err(Error::Data(
                    "duplicate, self, or multi-passenger relationship".into(),
                ));
            }
            let entity = s
                .entities
                .iter_mut()
                .find(|e| e.id == vehicle)
                .ok_or_else(|| Error::Data("missing vehicle".into()))?;
            if matches!(entity.kind, 84 | 90) {
                entity
                    .vehicle
                    .as_mut()
                    .ok_or_else(|| Error::Data("vehicle state missing".into()))?
                    .passenger = Some(rider);
            } else if matches!(entity.kind,10..=27|32..=48) {
                if !s.legacy.entities.iter().any(|state| state.id == rider) {
                    s.legacy.entities.push(aetheris_storage::LegacyEntityState {
                        id: rider,
                        riding: None,
                        variant: None,
                        rotation: [0.; 2],
                        air: 300,
                        on_ground: false,
                        fall_distance: 0.,
                        name: String::new(),
                        name_visible: true,
                        invulnerable: false,
                    });
                }
                s.legacy
                    .entities
                    .iter_mut()
                    .find(|state| state.id == rider)
                    .expect("rider state")
                    .riding = Some(vehicle);
            } else {
                return Err(Error::Unsupported(
                    "carrier must be a native mob, boat or rideable minecart".into(),
                ));
            }
        }
        if !s.valid() {
            return Err(Error::Data("invalid resolved entity relationships".into()));
        }
        Ok(())
    }
}
