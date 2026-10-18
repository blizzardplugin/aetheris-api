//! Workers possuem filas finitas; autenticação, compressão e fsync nunca rodam no tick.
use crate::source::Source;
use aetheris_auth::{Authenticator, Identity};
use aetheris_network::bridge::ConnectionId;
use aetheris_protocol::{decode_login, encode_batch, game};
use aetheris_storage::{BlockContainer, ChunkStore, DurableBatch, InventoryKey, InventorySnapshot};
use aetheris_world::{Chunk, ChunkPos};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
pub(crate) struct AuthRequest {
    pub id: ConnectionId,
    pub bytes: Vec<u8>,
}
pub(crate) struct AuthResult {
    pub id: ConnectionId,
    pub identity: Result<Identity, String>,
}
pub(crate) enum WorldRequest {
    EntityPortalSearch {
        id: u64,
        token: u64,
        at: [f32; 3],
        size: [u8; 2],
    },
    PortalSearch {
        id: ConnectionId,
        token: u64,
        at: [f32; 3],
    },
    Lease {
        reply: mpsc::SyncSender<ChunkStore>,
        resume: mpsc::Receiver<ChunkStore>,
    },
    Maintenance {
        job: u64,
        action: String,
    },
    InventoryLoad {
        id: ConnectionId,
        key: InventoryKey,
    },
    Commit {
        batch: Box<DurableBatch>,
        chunks: Vec<(ChunkPos, u64)>,
        inventories: Vec<(InventoryKey, u64)>,
    },
    Load(ChunkPos),
    Prepare {
        chunk: Chunk,
        revision: u64,
    },
}
pub(crate) enum WorldResult {
    EntityPortalFound {
        id: u64,
        token: u64,
        result: Result<crate::portals::search::Landing, String>,
    },
    PortalFound {
        id: ConnectionId,
        token: u64,
        result: Result<crate::portals::search::Landing, String>,
    },
    Traveler {
        id: ConnectionId,
        key: InventoryKey,
        route: aetheris_storage::Traveler,
    },
    Maintenance {
        job: u64,
        result: Result<String, String>,
    },
    InventoryLoaded {
        id: ConnectionId,
        key: InventoryKey,
        result: Result<Option<Box<InventorySnapshot>>, String>,
    },
    Committed {
        chunks: Vec<(ChunkPos, u64)>,
        inventories: Vec<(InventoryKey, u64)>,
        result: Result<(), String>,
    },
    Loaded {
        chunk: Chunk,
        packet: Arc<[u8]>,
        has_fluids: bool,
        containers: Vec<BlockContainer>,
    },
    Prepared {
        pos: ChunkPos,
        revision: u64,
        packet: Arc<[u8]>,
    },
    Error {
        pos: ChunkPos,
        message: String,
    },
}
pub(crate) struct Workers {
    pub auth: mpsc::SyncSender<AuthRequest>,
    pub identities: mpsc::Receiver<AuthResult>,
    pub world: mpsc::SyncSender<WorldRequest>,
    pub chunks: mpsc::Receiver<WorldResult>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}
fn packet(chunk: &Chunk) -> Result<Arc<[u8]>, String> {
    let pos = chunk.position();
    let raw = game::full_chunk(pos.x, pos.z, chunk.columns()).map_err(|e| e.to_string())?;
    Ok(Arc::from(encode_batch(&[&raw]).map_err(|e| e.to_string())?))
}
fn deliver<T>(tx: &mpsc::SyncSender<T>, mut value: T, stop: &AtomicBool) -> bool {
    loop {
        match tx.try_send(value) {
            Ok(()) => return true,
            Err(mpsc::TrySendError::Full(v)) => {
                value = v;
                if stop.load(Ordering::Acquire) {
                    return false;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(mpsc::TrySendError::Disconnected(_)) => return false,
        }
    }
}
impl Workers {
    pub fn start(
        authenticator: Authenticator,
        store: ChunkStore,
        source: Source,
        nether: bool,
    ) -> Self {
        let (auth, auth_rx) = mpsc::sync_channel::<AuthRequest>(16);
        let (identity_tx, identities) = mpsc::sync_channel(16);
        let (world, world_rx) = mpsc::sync_channel::<WorldRequest>(16);
        let (chunk_tx, chunks) = mpsc::sync_channel(16);
        let stop = Arc::new(AtomicBool::new(false));
        let auth_stop = stop.clone();
        let auth_thread = std::thread::spawn(move || {
            while !auth_stop.load(Ordering::Acquire) {
                let request = match auth_rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(v) => v,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                };
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|d| d.as_secs());
                let identity = now
                    .map_err(|_| "relógio anterior à época Unix".to_owned())
                    .and_then(|now| {
                        decode_login(&request.bytes)
                            .map_err(|e| e.to_string())
                            .and_then(|login| {
                                authenticator.verify(&login, now).map_err(|e| e.to_string())
                            })
                    });
                if !deliver(
                    &identity_tx,
                    AuthResult {
                        id: request.id,
                        identity,
                    },
                    &auth_stop,
                ) {
                    break;
                }
            }
        });
        let world_stop = stop.clone();
        let world_thread = std::thread::spawn(move || {
            let mut store = store;
            while !world_stop.load(Ordering::Acquire) {
                let request = match world_rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(v) => v,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                };
                if let WorldRequest::Lease { reply, resume } = request {
                    if reply.send(store).is_err() {
                        return;
                    }
                    loop {
                        match resume.recv_timeout(Duration::from_millis(50)) {
                            Ok(returned) => {
                                store = returned;
                                break;
                            }
                            Err(mpsc::RecvTimeoutError::Timeout)
                                if !world_stop.load(Ordering::Acquire) =>
                            {
                                continue;
                            }
                            Err(_) => return,
                        }
                    }
                    continue;
                }
                if let WorldRequest::Maintenance { job, action } = request {
                    if !deliver(
                        &chunk_tx,
                        WorldResult::Maintenance {
                            job,
                            result: if action == "check-integrity" {
                                store.check_integrity()
                            } else {
                                store.backup_command(&action)
                            },
                        },
                        &world_stop,
                    ) {
                        break;
                    }
                    continue;
                }
                let (pos, result) = match request {
                    WorldRequest::Maintenance { .. } | WorldRequest::Lease { .. } => unreachable!(),
                    WorldRequest::EntityPortalSearch {
                        id,
                        token,
                        at,
                        size,
                    } => (
                        ChunkPos { x: 0, z: 0 },
                        Ok(WorldResult::EntityPortalFound {
                            id,
                            token,
                            result: crate::portals::search::locate(&store, &source, at, size),
                        }),
                    ),
                    WorldRequest::PortalSearch { id, token, at } => (
                        ChunkPos { x: 0, z: 0 },
                        Ok(WorldResult::PortalFound {
                            id,
                            token,
                            result: crate::portals::search::locate(&store, &source, at, [2, 3]),
                        }),
                    ),
                    WorldRequest::InventoryLoad { id, key } => (
                        ChunkPos { x: 0, z: 0 },
                        Ok(match store.traveler(key) {
                            Ok(Some(route)) => WorldResult::Traveler { id, key, route },
                            route => WorldResult::InventoryLoaded {
                                id,
                                key,
                                result: route
                                    .and_then(|_| store.load_inventory(key))
                                    .map(|s| s.map(Box::new))
                                    .map_err(|e| e.to_string()),
                            },
                        }),
                    ),
                    WorldRequest::Commit {
                        batch,
                        chunks,
                        inventories,
                    } => (
                        ChunkPos { x: 0, z: 0 },
                        Ok(WorldResult::Committed {
                            chunks,
                            inventories,
                            result: store.commit(&batch).map_err(|e| e.to_string()),
                        }),
                    ),
                    WorldRequest::Load(pos) => {
                        let result = (|| {
                            let mut chunk = match store.load(pos).map_err(|e| e.to_string())? {
                                Some(c) => c,
                                None => {
                                    let c = source.load(pos)?;
                                    store.save(&c).map_err(|e| e.to_string())?;
                                    c
                                }
                            };
                            if nether {
                                chunk.clear_sky();
                            }
                            let containers =
                                store.load_containers(pos).map_err(|e| e.to_string())?;
                            let packet = packet(&chunk)?;
                            let has_fluids = chunk.columns()[..aetheris_world::BLOCKS]
                                .iter()
                                .any(|id| matches!(id, 8..=11 | 51));
                            Ok(WorldResult::Loaded {
                                chunk,
                                packet,
                                has_fluids,
                                containers,
                            })
                        })();
                        (pos, result)
                    }
                    WorldRequest::Prepare { chunk, revision } => {
                        let pos = chunk.position();
                        (
                            pos,
                            packet(&chunk).map(|packet| WorldResult::Prepared {
                                pos,
                                revision,
                                packet,
                            }),
                        )
                    }
                };
                let result = result.unwrap_or_else(|message| WorldResult::Error { pos, message });
                // Results cannot be discarded: pending maps and save revisions depend on them.
                let mut value = result;
                loop {
                    match chunk_tx.try_send(value) {
                        Ok(()) => break,
                        Err(mpsc::TrySendError::Full(v)) => {
                            value = v;
                            if world_stop.load(Ordering::Acquire) {
                                return;
                            }
                            std::thread::sleep(Duration::from_millis(1));
                        }
                        Err(mpsc::TrySendError::Disconnected(_)) => return,
                    }
                }
            }
        });
        Self {
            auth,
            identities,
            world,
            chunks,
            stop,
            threads: vec![auth_thread, world_thread],
        }
    }
    pub fn shutdown(&mut self) -> Result<(), String> {
        self.stop.store(true, Ordering::Release);
        for thread in self.threads.drain(..) {
            thread
                .join()
                .map_err(|_| "panic no worker de autenticação/persistência".to_string())?;
        }
        Ok(())
    }
    pub fn healthy(&self) -> bool {
        self.threads.iter().all(|t| !t.is_finished())
    }
}
impl Drop for Workers {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
