//! Workers possuem filas finitas; autenticação, compressão e fsync nunca rodam no tick.
use crate::source::Source;
use aetheris_auth::{Authenticator, Identity};
use aetheris_network::bridge::ConnectionId;
use aetheris_protocol::{decode_login, encode_batch, game};
use aetheris_storage::{ChunkStore, InventoryKey, InventorySnapshot};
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
    InventoryLoad {
        id: ConnectionId,
        key: InventoryKey,
    },
    InventorySave {
        key: InventoryKey,
        revision: u64,
        snapshot: Box<InventorySnapshot>,
    },
    Load(ChunkPos),
    Prepare {
        chunk: Chunk,
        revision: u64,
    },
    Save {
        chunk: Chunk,
        revision: u64,
    },
}
pub(crate) enum WorldResult {
    InventoryLoaded {
        id: ConnectionId,
        key: InventoryKey,
        result: Result<Option<Box<InventorySnapshot>>, String>,
    },
    InventorySaved {
        key: InventoryKey,
        revision: u64,
        result: Result<(), String>,
    },
    Loaded {
        chunk: Chunk,
        packet: Arc<[u8]>,
        has_water: bool,
    },
    Prepared {
        pos: ChunkPos,
        revision: u64,
        packet: Arc<[u8]>,
    },
    Saved {
        pos: ChunkPos,
        revision: u64,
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
    pub fn start(authenticator: Authenticator, store: ChunkStore, source: Source) -> Self {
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
            while !world_stop.load(Ordering::Acquire) {
                let request = match world_rx.recv_timeout(Duration::from_millis(50)) {
                    Ok(v) => v,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(_) => break,
                };
                let (pos, result) = match request {
                    WorldRequest::InventoryLoad { id, key } => (
                        ChunkPos { x: 0, z: 0 },
                        Ok(WorldResult::InventoryLoaded {
                            id,
                            key,
                            result: store
                                .load_inventory(key)
                                .map(|state| state.map(Box::new))
                                .map_err(|e| e.to_string()),
                        }),
                    ),
                    WorldRequest::InventorySave {
                        key,
                        revision,
                        snapshot,
                    } => (
                        ChunkPos { x: 0, z: 0 },
                        Ok(WorldResult::InventorySaved {
                            key,
                            revision,
                            result: store
                                .save_inventory(key, &snapshot)
                                .map_err(|e| e.to_string()),
                        }),
                    ),
                    WorldRequest::Load(pos) => {
                        let result = (|| {
                            let chunk = match store.load(pos).map_err(|e| e.to_string())? {
                                Some(c) => c,
                                None => {
                                    let c = source.load(pos)?;
                                    store.save(&c).map_err(|e| e.to_string())?;
                                    c
                                }
                            };
                            let packet = packet(&chunk)?;
                            let has_water = chunk.columns()[..aetheris_world::BLOCKS]
                                .iter()
                                .any(|id| matches!(id, 8 | 9));
                            Ok(WorldResult::Loaded {
                                chunk,
                                packet,
                                has_water,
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
                    WorldRequest::Save { chunk, revision } => {
                        let pos = chunk.position();
                        (
                            pos,
                            store
                                .save(&chunk)
                                .map(|()| WorldResult::Saved { pos, revision })
                                .map_err(|e| e.to_string()),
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
