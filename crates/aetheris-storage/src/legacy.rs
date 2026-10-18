//! Executable historical state, distinct from the immutable source archive.
use crate::{InventoryKey, StoredItem};
use serde::{Deserialize, Serialize};
/// Slapper NPC, with independent identity and no player authentication.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyNpc {
    /// Persistent high-domain entity ID.
    pub id: u64,
    /// Human=63; other values use the historical mob network ID.
    pub kind: u8,
    /// Feet position.
    pub position: [f32; 3],
    /// Yaw and pitch in degrees.
    pub rotation: [f32; 2],
    /// Displayed name template; only player-name placeholders are substituted.
    pub name: String,
    /// Menu/tab-list name.
    pub menu_name: String,
    /// Historical visibility 0..2.
    pub visibility: u8,
    /// Skin identifier.
    pub skin_id: String,
    /// Exact historical skin bytes.
    pub skin: Vec<u8>,
    /// Held item and armor, preserving all item properties.
    pub equipment: [StoredItem; 5],
    /// Complete historical backpack, even when only the selected item is displayed.
    #[serde(default)]
    pub inventory: Vec<StoredItem>,
    /// Historical hotbar links into the retained backpack.
    #[serde(default)]
    pub hotbar: [Option<u8>; 9],
    /// Selected hotbar position.
    #[serde(default)]
    pub selected: u8,
    /// Original Slapper command strings, preserved without PHP execution.
    pub commands: Vec<String>,
}
impl LegacyNpc {
    /// Structural and protocol bounds.
    pub fn valid(&self) -> bool {
        self.id > 1 << 63
            && matches!(self.kind,10..=27|32..=48|63)
            && valid_position(self.position)
            && self
                .rotation
                .iter()
                .all(|n| n.is_finite() && n.abs() <= 360.)
            && self.name.len() <= 256
            && self.menu_name.len() <= 64
            && self.visibility <= 2
            && self.skin_id.len() <= 128
            && (self.kind != 63 || matches!(self.skin.len(), 8192 | 16384))
            && (self.kind == 63 || self.skin.is_empty())
            && self.commands.len() <= 32
            && self
                .commands
                .iter()
                .all(|c| !c.is_empty() && c.len() <= 256 && !c.chars().any(char::is_control))
            && self.equipment.iter().all(|i| i.valid())
            && matches!(self.inventory.len(), 0 | 36)
            && self.inventory.iter().all(|i| i.valid())
            && self.selected < 9
            && self
                .hotbar
                .iter()
                .flatten()
                .all(|i| usize::from(*i) < self.inventory.len())
            && self
                .hotbar
                .iter()
                .flatten()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.hotbar.iter().flatten().count()
    }
}
/// Resident-time mob spawner, retaining the configured species and limits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacySpawner {
    /// Global block position.
    pub position: [i32; 3],
    /// Historical entity network type.
    pub kind: u8,
    /// Remaining resident ticks.
    pub delay: u16,
    /// Inclusive bounds for the next delay.
    pub min_delay: u16,
    /// Maximum next delay.
    pub max_delay: u16,
    /// Attempts per activation.
    pub count: u8,
    /// Maximum neighboring entities of this species.
    pub nearby: u8,
    /// Required player distance.
    pub player_range: u8,
    /// Horizontal spawn radius.
    pub spawn_range: u8,
}
impl LegacySpawner {
    /// Bounded workload and spatial range, validated before activation.
    pub fn valid(&self) -> bool {
        self.position[0].unsigned_abs() <= 30_000_000
            && self.position[2].unsigned_abs() <= 30_000_000
            && (1..128).contains(&self.position[1])
            && matches!(self.kind,0|10..=27|32..=48)
            && self.min_delay > 0
            && self.min_delay <= self.max_delay
            && self.max_delay <= 32767
            && (1..=8).contains(&self.count)
            && (1..=32).contains(&self.nearby)
            && (1..=32).contains(&self.player_range)
            && (1..=8).contains(&self.spawn_range)
    }
}
/// Previously omitted persisted attributes for a living entity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyEntityState {
    /// Persistent mob carrier; session/player IDs are never stored here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub riding: Option<u64>,
    /// Historical villager profession or rabbit coat, restricted by species.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant: Option<u8>,
    /// Attached entity ID.
    pub id: u64,
    /// Exact historical yaw/pitch.
    pub rotation: [f32; 2],
    /// Remaining air, clamped only by validation, never by import.
    pub air: u16,
    /// Historical ground flag.
    pub on_ground: bool,
    /// Unresolved fall distance from the stopped source.
    pub fall_distance: f32,
    /// Custom name, independent of authenticated player names.
    pub name: String,
    /// Whether the custom name is shown.
    pub name_visible: bool,
    /// Historical damage immunity.
    pub invulnerable: bool,
}
/// Plugin data payload available to converted host plugins; never executed as PHP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyPluginFile {
    /// Portable plugin-relative source path.
    pub path: String,
    /// Exact file contents.
    pub bytes: Vec<u8>,
}
/// Additional tile fields sent to protocol 84 clients and retained after restart.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyTile {
    /// Global historical block position.
    pub position: [i32; 3],
    /// Block ID, preventing metadata from attaching to a replacement block.
    pub block: u8,
    /// Historical tile identifier.
    pub kind: String,
    /// LE compound with only additional fields; ID, coordinates and live items stay authoritative.
    pub nbt: Vec<u8>,
}
impl LegacyTile {
    /// Bounds and unique names; host-owned fields cannot be shadowed.
    pub fn valid(&self) -> bool {
        (0..128).contains(&self.position[1])
            && self.position[0].unsigned_abs() <= 30_000_000
            && self.position[2].unsigned_abs() <= 30_000_000
            && matches!(
                (self.kind.as_str(), self.block),
                ("FlowerPot", 140)
                    | ("Skull", 144)
                    | ("Cauldron", 118)
                    | ("DLDetector", 151 | 178)
                    | ("Chest", 54 | 146)
                    | ("Furnace", 61 | 62)
                    | ("Hopper", 154)
                    | ("Dropper", 125)
                    | ("Dispenser", 23)
                    | ("BrewingStand", 117)
                    | ("EnchantTable", 116)
                    | ("ItemFrame", 199)
            )
            && self.nbt.len() <= 65535
            && aetheris_items::opaque_nbt::valid(&self.nbt)
            && aetheris_items::opaque_nbt::fields(&self.nbt).all(|f| {
                !matches!(
                    f.name,
                    "id" | "x" | "y" | "z" | "Item" | "ItemRotation" | "pairx" | "pairz"
                ) && (f.name != "Items" || self.kind == "Cauldron")
            })
    }
}
/// Canonical fields without a built-in representation, indexed for explicitly ported plugins.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyNbtRecord {
    /// Stable entity, tile, player or map identifier; never a filesystem path.
    pub key: String,
    /// Additional LE compound; live modeled attributes are stored separately.
    pub bytes: Vec<u8>,
}
/// Additional world data sharing the normal redo journal.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LegacyState {
    /// Unmodeled historical fields available without the immutable source archive.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nbt_records: Vec<LegacyNbtRecord>,
    /// Historical tile properties without a native container slot representation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tiles: Vec<LegacyTile>,
    /// Historical map IDs, including zero, mapped to positive runtime document IDs.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub map_ids: std::collections::BTreeMap<u64, u64>,
    /// Fixed Slapper NPCs.
    pub npcs: Vec<LegacyNpc>,
    /// Active bounded spawners.
    pub spawners: Vec<LegacySpawner>,
    /// Imported entity attributes.
    pub entities: Vec<LegacyEntityState>,
    /// Plugin configuration/state, available by explicit path to converted code.
    pub plugins: Vec<LegacyPluginFile>,
    /// Explicit name/identity associations used in this import; grants no authentication.
    pub players: Vec<(String, InventoryKey)>,
}
fn valid_position(p: [f32; 3]) -> bool {
    p.iter().all(|n| n.is_finite())
        && (0.0..128.0).contains(&p[1])
        && p[0].abs() <= 30_000_000.
        && p[2].abs() <= 30_000_000.
}
impl LegacyState {
    /// No extension preserves old snapshot encodings.
    pub fn is_empty(&self) -> bool {
        self.nbt_records.is_empty()
            && self.tiles.is_empty()
            && self.map_ids.is_empty()
            && self.npcs.is_empty()
            && self.spawners.is_empty()
            && self.entities.is_empty()
            && self.plugins.is_empty()
            && self.players.is_empty()
    }
    /// Enforces aggregate and per-record limits, including duplicate identities/paths.
    pub fn valid(&self) -> bool {
        use std::collections::BTreeSet;
        self.nbt_records.len() <= 8192
            && self
                .nbt_records
                .iter()
                .map(|r| r.bytes.len())
                .sum::<usize>()
                <= 4 * 1024 * 1024
            && self.nbt_records.iter().all(|r| {
                !r.key.is_empty()
                    && r.key.len() <= 256
                    && r.key
                        .split('/')
                        .all(|p| !p.is_empty() && p != "." && p != "..")
                    && !r
                        .key
                        .bytes()
                        .any(|b| b.is_ascii_control() || b == b'\\' || b == b':')
                    && r.bytes.len() <= 65535
                    && aetheris_items::opaque_nbt::valid(&r.bytes)
            })
            && self
                .nbt_records
                .iter()
                .map(|r| &r.key)
                .collect::<BTreeSet<_>>()
                .len()
                == self.nbt_records.len()
            && self.tiles.len() <= 4096
            && self.tiles.iter().all(LegacyTile::valid)
            && self.tiles.iter().map(|t| t.nbt.len()).sum::<usize>() <= 4 * 1024 * 1024
            && self
                .tiles
                .iter()
                .map(|t| t.position)
                .collect::<BTreeSet<_>>()
                .len()
                == self.tiles.len()
            && self.map_ids.len() <= crate::MAX_MAPS
            && self
                .map_ids
                .values()
                .all(|id| *id > 0 && *id <= i64::MAX as u64)
            && self.map_ids.values().collect::<BTreeSet<_>>().len() == self.map_ids.len()
            && self.npcs.len() <= 256
            && self.npcs.iter().all(LegacyNpc::valid)
            && self
                .npcs
                .iter()
                .map(|n| n.id)
                .collect::<BTreeSet<_>>()
                .len()
                == self.npcs.len()
            && self.spawners.len() <= 1024
            && self.spawners.iter().all(LegacySpawner::valid)
            && self
                .spawners
                .iter()
                .map(|s| s.position)
                .collect::<BTreeSet<_>>()
                .len()
                == self.spawners.len()
            && self.entities.len() <= 1024
            && self.entities.iter().all(|e| {
                e.id > 1 << 63
                    && e.variant.is_none_or(|v| v <= 5)
                    && e.riding.is_none_or(|id| id > 1u64 << 63 && id != e.id)
                    && e.rotation.iter().all(|n| n.is_finite() && n.abs() <= 360.)
                    && e.air <= 300
                    && e.fall_distance.is_finite()
                    && (0.0..=144.0).contains(&e.fall_distance)
                    && e.name.len() <= 256
            })
            && self
                .entities
                .iter()
                .map(|e| e.id)
                .collect::<BTreeSet<_>>()
                .len()
                == self.entities.len()
            && self.plugins.len() <= 1024
            && self.plugins.iter().all(|f| {
                f.path.len() <= 256
                    && !f.path.is_empty()
                    && f.path
                        .split('/')
                        .all(|s| !s.is_empty() && s != "." && s != "..")
                    && !f.path.contains('\\')
                    && !f.path.bytes().any(|b| b.is_ascii_control() || b == b':')
                    && f.bytes.len() <= 1024 * 1024
            })
            && self
                .plugins
                .iter()
                .map(|f| &f.path)
                .collect::<BTreeSet<_>>()
                .len()
                == self.plugins.len()
            && self.plugins.iter().map(|f| f.bytes.len()).sum::<usize>() <= 4 * 1024 * 1024
            && self.players.len() <= 8192
            && self
                .players
                .iter()
                .all(|(n, k)| !n.is_empty() && n.len() <= 128 && k[0] <= 1)
            && self
                .players
                .iter()
                .map(|(_, k)| k)
                .collect::<BTreeSet<_>>()
                .len()
                == self.players.len()
    }
}
