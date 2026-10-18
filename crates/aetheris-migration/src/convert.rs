//! Conversão explícita do estado histórico para os contratos executáveis do motor.
use crate::{Error, Result, nbt::*};
use aetheris_storage::*;
use aetheris_world::{Chunk, ChunkPos};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn item(
    tag: &Tag<'_>,
    snapshot: &mut SimulationSnapshot,
    identities: &BTreeMap<String, InventoryKey>,
) -> Result<StoredItem> {
    crate::historical::item(tag, snapshot, identities)
}

fn items(
    tag: &Tag<'_>,
    count: usize,
    snapshot: &mut SimulationSnapshot,
    identities: &BTreeMap<String, InventoryKey>,
) -> Result<Vec<StoredItem>> {
    let mut out = vec![StoredItem::default(); count];
    let mut seen = BTreeSet::new();
    for entry in optional_list(tag, "Items")? {
        let slot: usize = checked(value(entry, "Slot", -1)?, "Slot")?;
        if slot >= count || !seen.insert(slot) {
            return Err(Error::Data("slot inválido/duplicado".into()));
        }
        out[slot] = item(entry, snapshot, identities)?;
    }
    Ok(out)
}
pub(crate) fn containers(
    records: &[Tag<'_>],
    chunk: &Chunk,
    simulation: &mut SimulationSnapshot,
    identities: &BTreeMap<String, InventoryKey>,
) -> Result<Vec<BlockContainer>> {
    if records.len() > 1024 {
        return Err(Error::Data("cota de contêineres por chunk".into()));
    }
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for tag in records {
        let p = position(tag)?;
        if ChunkPos::from_block(p[0], p[2]) != chunk.position() || !seen.insert(p) {
            return Err(Error::Data("tile fora do chunk/duplicada".into()));
        }
        let name = text(required(tag, "id")?)?;
        let b = chunk
            .block(
                p[0].rem_euclid(16) as u8,
                p[1] as u8,
                p[2].rem_euclid(16) as u8,
            )
            .map_err(|e| Error::Data(e.to_string()))?;
        if matches!(name, "MobSpawner" | "MonsterSpawner") {
            crate::historical::spawner(tag, p, b.id, simulation)?;
            continue;
        }
        if name == "Sign" {
            crate::historical::retain_unknown(
                tag,
                &["id", "x", "y", "z", "Text1", "Text2", "Text3", "Text4"],
                simulation,
                format!("tile/{}/{}/{}", p[0], p[1], p[2]),
            )?;
            let mut lines: [String; 4] = std::array::from_fn(|_| String::new());
            for (n, line) in lines.iter_mut().enumerate() {
                if let Some(v) = field(tag, &format!("Text{}", n + 1))? {
                    *line = text(v)?.to_owned();
                }
            }
            let sign = StoredSign {
                position: p,
                block: b.id,
                lines,
            };
            if !sign.valid() {
                return Err(Error::Data("placa histórica inválida".into()));
            }
            simulation.signs.push(sign);
            continue;
        }
        if name == "Music" || name == "NoteBlock" {
            crate::historical::retain_unknown(
                tag,
                &["id", "x", "y", "z", "note"],
                simulation,
                format!("tile/{}/{}/{}", p[0], p[1], p[2]),
            )?;
            let note = checked(value(tag, "note", 0)?, "note")?;
            if b.id != 25 || note > 24 {
                return Err(Error::Data("note block incompatível".into()));
            }
            simulation.circuits.push(StoredCircuit {
                position: p,
                family: 25,
                input: note,
                ..Default::default()
            });
            continue;
        }
        if crate::historical::passive_tile(tag, p, b.id, simulation)? {
            continue;
        }
        let Some(kind) = ContainerKind::from_block(b.id) else {
            return Err(Error::Unsupported(format!("tile {name} no bloco {}", b.id)));
        };
        if kind.tile() != name {
            return Err(Error::Data(format!(
                "tile {name} diverge do bloco {}",
                b.id
            )));
        }
        crate::historical::retain_unknown(
            tag,
            &[
                "id",
                "x",
                "y",
                "z",
                "Items",
                "BurnTime",
                "CookTime",
                "MaxTime",
                "BurnTicks",
                "TransferCooldown",
                "pairx",
                "pairz",
                "CustomName",
                "Item",
                "ItemRotation",
                "ItemDropChance",
            ],
            simulation,
            format!("tile/{}/{}/{}", p[0], p[1], p[2]),
        )?;
        if field(tag, "pairx")?.is_some() != field(tag, "pairz")?.is_some() {
            return Err(Error::Data("par de baú incompleto".into()));
        }
        if field(tag, "pairx")?.is_some() {
            let px: i32 = checked(value(tag, "pairx", i64::MAX)?, "pairx")?;
            let pz: i32 = checked(value(tag, "pairz", i64::MAX)?, "pairz")?;
            if kind != ContainerKind::Chest
                || (i64::from(px) - i64::from(p[0])).abs() + (i64::from(pz) - i64::from(p[2])).abs()
                    != 1
            {
                return Err(Error::Data("par de baú inválido".into()));
            }
            // A simulação forma o par pela adjacência e orientação; itens permanecem por metade.
        }
        let mut c = BlockContainer::empty(p, kind);
        if kind == ContainerKind::ItemFrame {
            if !optional_list(tag, "Items")?.is_empty() {
                return Err(Error::Data("ItemFrame usa Item, não Items".into()));
            }
            if let Some(i) = field(tag, "Item")? {
                c.items[0] = item(i, simulation, identities)?;
                if c.items[0].count > 1 {
                    return Err(Error::Data("moldura com pilha maior que um".into()));
                }
            }
            c.burn = checked(value(tag, "ItemRotation", 0)?, "ItemRotation")?;
            if c.burn > 7 {
                return Err(Error::Data("rotação de moldura inválida".into()));
            }
            let chance = field(tag, "ItemDropChance")?
                .map(number)
                .transpose()?
                .unwrap_or(1.);
            if !(0. ..=1.).contains(&chance) {
                return Err(Error::Data("probabilidade de drop inválida".into()));
            }
        } else {
            if ["Item", "ItemRotation", "ItemDropChance"]
                .iter()
                .any(|name| field(tag, name).ok().flatten().is_some())
            {
                return Err(Error::Data("campos de moldura em outro recipiente".into()));
            }
            c.items = items(tag, kind.slots(), simulation, identities)?;
        }
        crate::historical::tile_fields(
            tag,
            p,
            b.id,
            simulation,
            &["CustomName", "ItemDropChance"],
        )?;
        if kind == ContainerKind::Furnace {
            c.burn = checked(value(tag, "BurnTime", 0)?, "BurnTime")?;
            c.burn_total = checked(value(tag, "MaxTime", i64::from(c.burn))?, "MaxTime")?;
            c.cook = checked(value(tag, "CookTime", 0)?, "CookTime")?;
        } else if kind == ContainerKind::Brewing {
            let remaining = value(tag, "CookTime", 400)?;
            if !(1..=400).contains(&remaining) {
                return Err(Error::Data("CookTime de brewing inválido".into()));
            }
            c.cook = (400 - remaining) as u16;
        } else if kind == ContainerKind::Hopper {
            c.burn = checked(value(tag, "TransferCooldown", 0)?, "TransferCooldown")?;
        } else if ["BurnTime", "MaxTime", "CookTime", "TransferCooldown"]
            .iter()
            .any(|n| value(tag, n, 0).unwrap_or(-1) != 0)
        {
            return Err(Error::Unsupported(
                "temporizador incompatível com tile".into(),
            ));
        }
        out.push(c);
    }
    Ok(out)
}
pub(crate) fn kind(id: &Tag<'_>) -> Result<u8> {
    let Tag::String(name) = id else {
        let id: u8 = checked(integer(id)?, "entity.id")?;
        return Ok(if id == 64 { 0 } else { id });
    };
    Ok(match *name {
        "Item" => 0,
        "Chicken" => 10,
        "Cow" => 11,
        "Pig" => 12,
        "Sheep" => 13,
        "Wolf" => 14,
        "Villager" => 15,
        "MushroomCow" | "Mooshroom" => 16,
        "Squid" => 17,
        "Rabbit" => 18,
        "Bat" => 19,
        "IronGolem" => 20,
        "SnowGolem" => 21,
        "Ocelot" => 22,
        "Horse" => 23,
        "Donkey" => 24,
        "Mule" => 25,
        "SkeletonHorse" => 26,
        "ZombieHorse" => 27,
        "Zombie" => 32,
        "Creeper" => 33,
        "Skeleton" => 34,
        "Spider" => 35,
        "PigZombie" | "ZombiePigman" => 36,
        "Slime" => 37,
        "Enderman" => 38,
        "Silverfish" => 39,
        "CaveSpider" => 40,
        "Ghast" => 41,
        "LavaSlime" | "MagmaCube" => 42,
        "Blaze" => 43,
        "ZombieVillager" => 44,
        "Witch" => 45,
        "Stray" => 46,
        "Husk" => 47,
        "WitherSkeleton" => 48,
        "PrimedTnt" | "PrimedTNT" => 65,
        "FallingSand" | "FallingBlock" => 66,
        "XPOrb" => 69,
        "ThrownPotion" => 86,
        "Arrow" => 80,
        "Snowball" => 81,
        "Egg" => 82,
        "Minecart" => 84,
        "Boat" => 90,
        "MinecartHopper" => 96,
        "MinecartTNT" => 97,
        "MinecartChest" => 98,
        _ => return Err(Error::Unsupported(format!("entidade histórica: {name}"))),
    })
}
fn historical_kind(tag: &Tag<'_>) -> Result<u8> {
    let kind = kind(required(tag, "id")?)?;
    let (field_name, kinds): (&str, &[u8]) = match kind {
        23 => ("Type", &[23, 24, 25, 27, 26]),
        34 => ("SkeletonType", &[34, 48, 46]),
        84 => ("Type", &[84, 98, 0, 97, 0, 96]),
        _ => {
            return Ok(
                if kind == 32 && historical_bool(tag, "IsVillager", false)? {
                    44
                } else {
                    kind
                },
            );
        }
    };
    let index: usize = checked(value(tag, field_name, 0)?, field_name)?;
    kinds
        .get(index)
        .copied()
        .filter(|k| *k != 0)
        .ok_or_else(|| Error::Unsupported(format!("unsupported {field_name} variant {index}")))
}
fn identity(tag: &Tag<'_>, map: &BTreeMap<String, InventoryKey>) -> Result<Option<InventoryKey>> {
    for key in ["OwnerUUID", "Owner"] {
        if let Some(v) = field(tag, key)? {
            let name = text(v)?;
            if !name.is_empty() {
                return crate::global_players::identity(name, map).map(Some);
            }
        }
    }
    Ok(None)
}
pub(crate) fn entities(
    records: &[Tag<'_>],
    pos: ChunkPos,
    snapshot: &mut SimulationSnapshot,
    identities: &BTreeMap<String, InventoryKey>,
) -> Result<()> {
    for tag in records {
        if field(tag, "id")?.is_some_and(|t| matches!(t,Tag::String(s) if s.starts_with("Slapper")))
        {
            crate::historical::npc(tag, snapshot, identities, pos)?;
            continue;
        }
        if snapshot.entities.len() >= MAX_ENTITIES {
            return Err(Error::Data("cota global de entidades".into()));
        }
        let nbt_key = format!("entity/{}", crate::historical::entity_id(snapshot)?);
        crate::historical::retain_unknown(
            tag,
            &[
                "id",
                "Riding",
                "Passengers",
                "Links",
                "Pos",
                "Motion",
                "Rotation",
                "FallDistance",
                "Fire",
                "Air",
                "OnGround",
                "Invulnerable",
                "Health",
                "Age",
                "PickupDelay",
                "Item",
                "ActiveEffects",
                "Color",
                "Sheared",
                "CatType",
                "Sitting",
                "CollarColor",
                "OwnerUUID",
                "Saddle",
                "Temper",
                "Size",
                "Fuse",
                "TileID",
                "Tile",
                "Data",
                "Equipment",
                "Items",
                "CustomName",
                "CustomNameVisible",
                "carried",
                "carriedData",
                "SaddleItem",
                "ArmorItem",
                "ChestedHorse",
                "Armor",
                "Experience",
                "PotionId",
                "Potion",
            ],
            snapshot,
            nbt_key,
        )?;
        let kind = historical_kind(tag)?;
        for (name, permitted) in [
            ("Item", kind == 0),
            (
                "Items",
                VehicleState::new(kind).is_some() || matches!(kind, 23..=25),
            ),
            ("Color", kind == 13),
            ("Sheared", kind == 13),
            ("CatType", kind == 22),
            ("Sitting", matches!(kind, 14 | 22..=25)),
            ("CollarColor", kind == 14),
            ("Saddle", matches!(kind, 12 | 23..=25)),
            ("Temper", matches!(kind, 23..=25)),
            ("SaddleItem", matches!(kind, 23..=25)),
            ("ArmorItem", kind == 23),
            ("ChestedHorse", matches!(kind, 24 | 25)),
            ("Size", matches!(kind, 37 | 42)),
            ("carried", kind == 38),
            ("carriedData", kind == 38),
            ("Fuse", kind == 65),
            ("TileID", kind == 66),
            ("Tile", kind == 66),
            ("Data", kind == 66),
            ("Experience", kind == 69),
            ("PotionId", kind == 86),
            ("Potion", kind == 80),
            (
                "Owner",
                matches!(kind, 0 | 14 | 22..=25 | 65 | 68 | 77 | 80..=82 | 85 | 86 | 94),
            ),
            (
                "OwnerUUID",
                matches!(kind, 14 | 22..=25 | 65 | 68 | 77 | 80..=82 | 85 | 86 | 94),
            ),
            ("Thrower", kind == 0),
        ] {
            if !permitted && field(tag, name)?.is_some() {
                return Err(Error::Unsupported(format!(
                    "campo {name} incompatível com espécie {kind}"
                )));
            }
        }
        if matches!(kind,10..=27|32..=48) {
            required(tag, "Health")?;
        }
        let position: [f32; 3] = vector(tag, "Pos", 3)?.try_into().expect("three");
        if ChunkPos::from_block(position[0].floor() as i32, position[2].floor() as i32) != pos {
            return Err(Error::Data("entidade fora do chunk".into()));
        }
        let motion = if field(tag, "Motion")?.is_some() {
            vector(tag, "Motion", 3)?.try_into().expect("three")
        } else {
            [0.; 3]
        };
        let rotation = if field(tag, "Rotation")?.is_some() {
            vector(tag, "Rotation", 2)?
        } else {
            vec![0.; 2]
        };
        // Rotação de mobs e estados transitórios de colisão não pertencem ao save Aetheris;
        // permanecem no arquivo histórico e constam na política do relatório.
        let age = value(tag, "Age", 0)?;
        let mut e = StoredEntity {
            health_debt: 0,
            id: crate::historical::entity_id(snapshot)?,
            kind,
            position,
            motion,
            health: 0,
            age: 0,
            item: StoredItem::default(),
            experience: None,
            owner: 0,
            portal_cooldown: 0,
            owner_key: None,
            delay: checked(value(tag, "PickupDelay", 0)?, "PickupDelay")?,
            hurt_ticks: 0,
            effects: Vec::new(),
            fire_ticks: checked(value(tag, "Fire", 0)?, "Fire")?,
            flags: 0,
            animal: None,
            armor: Default::default(),
            vehicle: VehicleState::new(kind),
            mob: None,
        };
        let health = field(tag, "Health")?
            .map(number)
            .transpose()?
            .unwrap_or(if kind == 0 {
                5.0
            } else if matches!(kind,10..=27|32..=48) {
                20.0
            } else {
                0.0
            });
        if !(0.0..=200.0).contains(&health) || !e.set_health(health as f32) {
            return Err(Error::Data("historical health outside range".into()));
        }

        if matches!(kind,10..=27|32..=48) {
            e.mob = Some(MobState::default());
        }
        if AnimalState::supports(kind) {
            e.animal = Some(AnimalState {
                growth_ticks: if age < 0 {
                    checked(
                        age.checked_neg()
                            .ok_or_else(|| Error::Data("Age overflow".into()))?,
                        "Age de filhote",
                    )?
                } else {
                    0
                },
                breed_ticks: if age > 0 {
                    checked(age, "Age de reprodução")?
                } else {
                    0
                },
                ..Default::default()
            });
        } else if kind == 15 {
            e.mob.as_mut().expect("villager").villager = Some(VillagerState {
                growth_ticks: if age < 0 {
                    checked(
                        age.checked_neg()
                            .ok_or_else(|| Error::Data("Age overflow".into()))?,
                        "villager age",
                    )?
                } else {
                    0
                },
                breed_ticks: if age > 0 {
                    checked(age, "villager breeding age")?
                } else {
                    0
                },
                ..Default::default()
            });
        } else {
            e.age = checked(age, "Age")?;
        }
        if kind == 90 {
            let wood = value(tag, "woodID", value(tag, "WoodID", 0)?)?;
            if !(0..=5).contains(&wood) {
                return Err(Error::Data("invalid boat wood variant".into()));
            }
            e.item = StoredItem {
                id: 333,
                count: 1,
                data: wood as u16,
                ..Default::default()
            };
        }
        if kind == 0 {
            e.item = item(required(tag, "Item")?, snapshot, identities)?;
            // The supplied PMMP Player pickup path does not enforce Owner/Thrower.
            // Preserve names for ported plugins without inventing player authentication.
            for name in ["Owner", "Thrower"] {
                if let Some(v) = field(tag, name)? {
                    let value = text(v)?;
                    if value.len() > 128 || value.chars().any(char::is_control) {
                        return Err(Error::Data("invalid item provenance name".into()));
                    }
                }
            }
        }
        if kind == 65 {
            e.delay = checked(value(tag, "Fuse", 80)?, "Fuse")?;
            e.age = 0;
        }
        if kind == 66 {
            e.item = StoredItem {
                id: checked(value(tag, "TileID", value(tag, "Tile", 12)?)?, "TileID")?,
                count: 1,
                data: checked(value(tag, "Data", 0)?, "Data")?,
                ..Default::default()
            };
        }
        if kind == 69 {
            let xp = checked(value(tag, "Experience", 0)?, "XPOrb.Experience")?;
            e.experience = Some(xp);
        }
        if kind == 86 {
            e.item = StoredItem {
                id: 438,
                count: 1,
                data: checked(value(tag, "PotionId", 0)?, "PotionId")?,
                ..Default::default()
            };
        }
        if kind == 80 {
            e.item = StoredItem {
                id: 262,
                count: 1,
                ..Default::default()
            };
            e.health = (motion.iter().map(|v| v * v).sum::<f32>().sqrt() * 2.)
                .ceil()
                .clamp(1., 255.) as u8;
            if historical_bool(tag, "OnGround", false)? {
                e.flags |= 2;
            }
        }
        if kind == 80 && value(tag, "Potion", 0)? != 0 {
            return Err(Error::Unsupported(
                "tipped historical arrows require an explicit effect contract".into(),
            ));
        }
        if let Some(v) = e.vehicle.as_mut() {
            v.yaw = rotation[0].rem_euclid(360.);
            v.items = items(tag, v.items.len(), snapshot, identities)?;
        }
        for effect in optional_list(tag, "ActiveEffects")? {
            known(
                effect,
                &["Id", "Amplifier", "Duration", "Ambient", "ShowParticles"],
            )?;
            e.effects.push(StoredEffect {
                id: checked(value(effect, "Id", -1)?, "effect.Id")?,
                amplifier: checked(value(effect, "Amplifier", 0)?, "Amplifier")?,
                ticks: checked(value(effect, "Duration", 0)?, "Duration")?,
            });
        }
        if let Some(m) = e.mob.as_mut() {
            if kind == 13 {
                m.fleece = Some(FleeceState {
                    color: checked(value(tag, "Color", 0)?, "Color")?,
                    sheared: value(tag, "Sheared", 0)? != 0,
                });
            }
            if matches!(kind, 14 | 22..=25)
                && let Some(owner) = identity(tag, identities)?
            {
                m.companion = Some(CompanionState {
                    owner,
                    sitting: value(tag, "Sitting", 0)? != 0,
                    collar: checked(value(tag, "CollarColor", 14)?, "CollarColor")?,
                    cat_type: checked(value(tag, "CatType", 0)?, "CatType")?,
                });
            }
            if kind == 38 && value(tag, "carried", 0)? != 0 {
                m.carried = Some([
                    checked(value(tag, "carried", 0)?, "carried")?,
                    checked(value(tag, "carriedData", 0)?, "carriedData")?,
                ]);
            }
            if value(tag, "Saddle", 0)? != 0 {
                m.saddled = Some(true);
            }
            m.temper = checked(value(tag, "Temper", 0)?, "Temper")?;
            if matches!(kind, 23..=25)
                && ["SaddleItem", "ArmorItem", "Items", "ChestedHorse"]
                    .iter()
                    .any(|n| field(tag, n).ok().flatten().is_some())
            {
                let chested = value(tag, "ChestedHorse", 0)? != 0;
                let saddle = field(tag, "SaddleItem")?
                    .map(|t| item(t, snapshot, identities))
                    .transpose()?
                    .unwrap_or_else(|| {
                        if m.saddled == Some(true) {
                            StoredItem {
                                id: 329,
                                count: 1,
                                ..Default::default()
                            }
                        } else {
                            StoredItem::default()
                        }
                    });
                let armor = field(tag, "ArmorItem")?
                    .map(|t| item(t, snapshot, identities))
                    .transpose()?
                    .unwrap_or_default();
                let cargo = items(tag, if chested { 15 } else { 0 }, snapshot, identities)?;
                m.saddled = (saddle.id != 0).then_some(true);
                m.equipment = Some(EquineEquipment {
                    saddle,
                    armor,
                    chested,
                    chest: chested.then_some(StoredItem {
                        id: 54,
                        count: 1,
                        ..Default::default()
                    }),
                    cargo,
                });
            }
            if matches!(kind, 37 | 42) {
                m.slime_size = Some(checked(value(tag, "Size", 2)?, "Size")?);
            }
        }
        if let Some(armor) = field(tag, "Armor")? {
            let armor = list(armor)?;
            if armor.len() != 4 {
                return Err(Error::Data("Armor deve conter quatro slots".into()));
            }
            for (slot, n) in armor.iter().enumerate() {
                e.armor[slot] = item(n, snapshot, identities)?;
            }
        }
        if let Some(equipment) = field(tag, "Equipment")? {
            let equipment = list(equipment)?;
            if equipment.len() != 5 {
                return Err(Error::Data(
                    "Equipment requires hand and four armor slots".into(),
                ));
            }
            e.item = item(&equipment[0], snapshot, identities)?;
            for (slot, t) in equipment[1..].iter().enumerate() {
                e.armor[slot] = item(t, snapshot, identities)?;
            }
        }
        crate::historical::entity_state(tag, &e, snapshot)?;
        if !e.valid() {
            return Err(Error::Data(format!(
                "entidade {kind} incompatível com limites do motor"
            )));
        }
        snapshot.entities.push(e);
    }
    Ok(())
}
pub(crate) fn ticks(
    records: &[Tag<'_>],
    chunk: &Chunk,
    snapshot: &mut SimulationSnapshot,
) -> Result<()> {
    for tag in records {
        known(tag, &["x", "y", "z", "i", "t", "p"])?;
        let p = position(tag)?;
        let id: u8 = checked(value(tag, "i", -1)?, "tick.i")?;
        if ChunkPos::from_block(p[0], p[2]) != chunk.position() {
            return Err(Error::Data("tick fora do chunk".into()));
        }
        let b = chunk
            .block(
                p[0].rem_euclid(16) as u8,
                p[1] as u8,
                p[2].rem_euclid(16) as u8,
            )
            .map_err(|e| Error::Data(e.to_string()))?;
        if b.id != id {
            return Err(Error::Data("tick não corresponde ao bloco salvo".into()));
        }
        let kind = match id {
            8 | 9 => 0,
            10 | 11 => 1,
            51 => 2,
            _ => return Err(Error::Unsupported(format!("tick de bloco {id}"))),
        };
        let _ = kind;
        if value(tag, "p", 0)? != 0 {
            return Err(Error::Unsupported("prioridade de tick não nula".into()));
        }
        snapshot.scheduled_ticks.push(ScheduledBlockTick {
            block: id,
            position: p,
            ticks: checked(value(tag, "t", 0)?, "tick.t")?,
        });
    }
    Ok(())
}
