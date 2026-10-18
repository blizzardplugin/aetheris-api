//! Nether portals use the native world workers, public block hooks and durable custody journals.
use super::*;
use aetheris_core::config::Dimension;
use aetheris_plugin_api::block_updates::{BlockChange, BlockUpdateCause};
use aetheris_storage::{ChunkStore, DurableBatch, InventorySnapshot, SimulationSnapshot, Traveler};
use aetheris_world::portals::Frame;
use std::sync::mpsc;
mod blocks;
mod custody;
mod routing;
use custody::{carry_documents, launch_transit};
mod entities;
mod respawn;
pub(crate) mod search;
#[cfg(test)]
mod tests;
pub(super) struct Attempt {
    source: String,
    target: String,
    at: [f32; 3],
    token: u64,
    sent: bool,
    landing: Option<search::Landing>,
    error: Option<String>,
    since: u64,
}
pub(super) struct TransitJob {
    respawn: bool,
    entity: Option<(u64, u64)>,
    id: ConnectionId,
    source: String,
    destination: String,
    target: Position,
    survival: bool,
    rotation: [f32; 3],
    impulse: [f32; 3],
    runner: Option<std::thread::JoinHandle<Result<bool, String>>>,
    source_state: Option<SimulationSnapshot>,
    destination_state: Option<SimulationSnapshot>,
}
fn blank_inventory() -> InventorySnapshot {
    InventorySnapshot {
        slots: [aetheris_storage::StoredItem::default(); 36],
        armor: Default::default(),
        hotbar: std::array::from_fn(|i| Some(i as u8)),
        selected: 0,
        vitals: None,
    }
}
fn lease(
    tx: &mpsc::SyncSender<WorldRequest>,
) -> Result<(mpsc::Receiver<ChunkStore>, mpsc::SyncSender<ChunkStore>), String> {
    let (reply, rx) = mpsc::sync_channel(1);
    let (resume, return_rx) = mpsc::sync_channel(1);
    tx.try_send(WorldRequest::Lease {
        reply,
        resume: return_rx,
    })
    .map_err(|_| "worker ocupado ao preparar viagem".to_owned())?;
    Ok((rx, resume))
}
impl Game {
    pub(super) fn recover_portal_catalog(config: &Config) -> Result<(), GameError> {
        let mut roots = vec![config.world.path.clone()];
        for w in config.management.worlds.values() {
            if let Ok(loaded) = Config::load(&w.config) {
                roots.push(loaded.world.path);
            }
        }
        if roots.iter().any(|p| ChunkStore::has_pending_transit(p)) {
            ChunkStore::recover_transits(&roots)?;
        }
        Ok(())
    }

    pub(super) fn portal_search_result(
        &mut self,
        id: ConnectionId,
        token: u64,
        result: Result<search::Landing, String>,
    ) {
        if !self
            .portal_attempts
            .get(&id)
            .is_some_and(|a| a.token == token && a.target == self.active_realm)
        {
            return;
        }
        match result {
            Ok(landing) => self.portal_attempts.get_mut(&id).unwrap().landing = Some(landing),
            Err(e) => self.portal_attempts.get_mut(&id).unwrap().error = Some(e),
        }
    }

    pub(super) fn queue_portal_route(
        &mut self,
        id: ConnectionId,
        key: aetheris_storage::InventoryKey,
        route: Traveler,
    ) {
        if !self.players.get(&id).is_some_and(|p| {
            p.phase == Phase::LoadingInventory
                && p.identity.as_ref().map(inventory::key) == Some(key)
        }) {
            return;
        }
        let hops = self.portal_route_hops.get(&id).copied().unwrap_or(0) + 1;
        self.portal_routes.insert(id, (route, hops));
    }
}
