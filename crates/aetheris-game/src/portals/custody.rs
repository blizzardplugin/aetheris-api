//! Pause, drain and commit both world journals without disk I/O on the tick.
use super::*;
impl Game {
    pub(crate) fn poll_portal_transit(&mut self) -> Result<(), GameError> {
        let Some(mut job) = self.portal_job.take() else {
            return Ok(());
        };
        if let Some(runner) = &job.runner {
            if !runner.is_finished() {
                let prior = self.active_realm.clone();
                for name in [&job.source, &job.destination] {
                    self.activate_realm(name);
                    self.results()?;
                }
                self.activate_realm(&prior);
                self.portal_job = Some(job);
                return Ok(());
            }
            return self.finish_portal_transit(job);
        }
        // Drain both existing journals without advancing either simulation or accepting input.
        let prior = self.active_realm.clone();
        let mut ready = true;
        for name in [&job.source, &job.destination] {
            self.activate_realm(name);
            self.results()?;
            self.checkpoint_realm_inventories();
            self.checkpoint_extras();
            if self.persisting
                || self.inventory_pending()
                || !self.world.dirty().is_empty()
                || self.dynamics.dirty
            {
                self.save_dirty_mode(true);
                ready = false;
            }
        }
        if !ready {
            self.activate_realm(&prior);
            self.portal_job = Some(job);
            return Ok(());
        }
        self.activate_realm(&job.source);
        if job.entity.is_some() {
            self.start_entity_portal_transit(job)?;
            self.activate_realm(&prior);
            return Ok(());
        }
        let Some(p) = self.players.get(&job.id) else {
            return Ok(());
        };
        let key = inventory::key(
            p.identity
                .as_ref()
                .ok_or_else(|| GameError::Service("viajante sem identidade".into()))?,
        );
        let mut inventory = p.inventory_snapshot();
        if job.respawn {
            inventory.vitals = Some(Default::default());
        }
        let mut extra = self
            .dynamics
            .players
            .get(&key)
            .cloned()
            .ok_or_else(|| GameError::Service("viajante sem extras persistentes".into()))?;
        if job.respawn {
            extra.effects.clear();
            extra.fire_ticks = 0;
            extra.absorption = 0;
            extra.absorption_debt = 0;
        }
        if extra.station.is_some() {
            self.reply(job.id, "feche a estação antes de viajar");
            return Ok(());
        }
        let source_docs = self.dynamics.documents.clone();
        let source_dimension = self.config.world.dimension.network_id();
        let mut source = self.dynamics.snapshot();
        source.players.retain(|p| p.key != key);
        let source_sender = self.workers.world.clone();
        self.activate_realm(&job.destination);
        if self.dynamics.players.get(&key).is_some_and(|p| {
            p.experience > 0 || p.station.is_some() || !p.effects.is_empty() || p.absorption > 0
        }) {
            self.activate_realm(&job.source);
            self.reply(job.id,"Destino já tem outro perfil: esvazie/reconcilie as custódias antes de vinculá-lo por portal");
            return Ok(());
        }
        let mut destination = self.dynamics.snapshot();
        let inventory = match carry_documents(
            inventory,
            &source_docs,
            &mut destination.documents,
            source_dimension,
        ) {
            Ok(v) => v,
            Err(e) => {
                self.activate_realm(&job.source);
                self.reply(job.id, &e);
                if let Some(p) = self.players.get_mut(&job.id) {
                    p.portal_cooldown = 100;
                }
                return Ok(());
            }
        };
        destination.players.retain(|p| p.key != key);
        destination.players.push(extra);
        job.source_state = Some(source.clone());
        job.destination_state = Some(destination.clone());
        let source_batch = DurableBatch {
            inventories: vec![(key, blank_inventory())],
            simulation: Some(source),
            ..Default::default()
        };
        let destination_batch = DurableBatch {
            inventories: vec![(key, inventory)],
            simulation: Some(destination),
            ..Default::default()
        };
        let arrival = Traveler {
            world: job.destination.clone(),
            survival: job.survival,
            position: [job.target.x, job.target.y, job.target.z],
        };
        job.runner = Some(
            launch_transit(
                &source_sender,
                &self.workers.world,
                Some((key, arrival)),
                source_batch,
                destination_batch,
            )
            .map_err(GameError::Service)?,
        );
        self.activate_realm(&prior);
        self.portal_job = Some(job);
        Ok(())
    }
    pub(crate) fn finish_portal_transit(&mut self, mut job: TransitJob) -> Result<(), GameError> {
        let Some(runner) = job.runner.take() else {
            self.portal_attempts.clear();
            return Ok(());
        };
        let committed = match runner.join() {
            Ok(Ok(value)) => value,
            result => {
                self.portal_failed = true;
                return Err(GameError::Service(match result {
                    Ok(Err(e)) => e,
                    _ => "worker de viagem falhou; recuperar AETR antes de reiniciar".into(),
                }));
            }
        };
        self.activate_realm(&job.source);
        if !committed {
            self.reply(job.id,"Destino possui inventário independente; transfira os itens para um baú antes de parear as dimensões");
            if let Some(p) = self.players.get_mut(&job.id) {
                p.portal_cooldown = 100;
            }
            return Ok(());
        }
        if let Some((old_id, _)) = job.entity {
            self.remove_world_entity(old_id);
            self.install_portal_state(job.source_state.take().unwrap());
            self.activate_realm(&job.destination);
            self.install_portal_state(job.destination_state.take().unwrap());
            return Ok(());
        }
        self.dynamics.players = job
            .source_state
            .take()
            .unwrap()
            .players
            .into_iter()
            .map(|p| (p.key, p))
            .collect();
        if let Some(p) = self.players.get_mut(&job.id) {
            p.phase = Phase::LoadingInventory;
            p.checkpoint = Some(blank_inventory());
            p.inventory_requested = true;
        }
        self.activate_realm(&job.destination);
        let state = job.destination_state.take().unwrap();
        self.dynamics.players = state.players.into_iter().map(|p| (p.key, p)).collect();
        self.dynamics.documents = state.documents;
        self.activate_realm(&job.source);
        self.relocate_player(job.id, &job.destination, job.target, Some(job.survival))
            .map_err(GameError::Service)?;
        if let Some(p) = self.players.get_mut(&job.id) {
            p.rotation = job.rotation;
            p.impulse = job.impulse;
        }
        if job.respawn {
            self.send_checked(job.id, game::respawn(job.target));
        }
        self.portal_attempts.remove(&job.id);
        self.portal_route_hops.remove(&job.id);
        Ok(())
    }
}

pub(super) fn carry_documents(
    mut inventory: InventorySnapshot,
    source: &aetheris_storage::Documents,
    destination: &mut aetheris_storage::Documents,
    source_dimension: u8,
) -> Result<InventorySnapshot, String> {
    let mut books = BTreeMap::new();
    let mut maps = BTreeMap::new();
    for item in inventory.slots.iter_mut().chain(&mut inventory.armor) {
        let props = &mut item.properties;
        if props.external_nbt != [0; 16]
            && !destination
                .item_nbt
                .iter()
                .any(|d| d.key == props.external_nbt)
        {
            destination.item_nbt.push(
                source
                    .item_nbt
                    .iter()
                    .find(|d| d.key == props.external_nbt)
                    .ok_or("NBT ausente na origem")?
                    .clone(),
            );
        }
        if props.book_id != 0 {
            let id = *books.entry(props.book_id).or_insert_with(|| {
                let Some(old) = source.books.iter().find(|d| d.id == props.book_id) else {
                    return 0;
                };
                let mut doc = old.clone();
                if destination
                    .books
                    .iter()
                    .any(|d| d.id == doc.id && d != &doc)
                    || destination.maps.iter().any(|d| d.id == doc.id)
                {
                    doc.id = random::next() & i64::MAX as u64;
                }
                if !destination.books.iter().any(|d| d == &doc) {
                    destination.books.push(doc.clone());
                }
                doc.id
            });
            if id == 0 {
                return Err("livro ausente/UUID indisponível".into());
            }
            props.book_id = id;
        }
        if props.map_id != 0 {
            let id = *maps.entry(props.map_id).or_insert_with(|| {
                let Some(old) = source.maps.iter().find(|d| d.id == props.map_id) else {
                    return 0;
                };
                let mut doc = old.clone();
                if doc.dimension.is_none() {
                    doc.dimension = Some(source_dimension);
                }
                if destination.maps.iter().any(|d| d.id == doc.id && d != &doc)
                    || destination.books.iter().any(|d| d.id == doc.id)
                {
                    doc.id = random::next() & i64::MAX as u64;
                }
                if !destination.maps.iter().any(|d| d == &doc) {
                    destination.maps.push(doc.clone());
                }
                doc.id
            });
            if id == 0 {
                return Err("mapa ausente/UUID indisponível".into());
            }
            props.map_id = id;
        }
    }
    if !destination.valid() || !inventory.valid() {
        return Err("cota de documentos excedida no destino".into());
    }
    Ok(inventory)
}

pub(super) fn launch_transit(
    source_tx: &mpsc::SyncSender<WorldRequest>,
    destination_tx: &mpsc::SyncSender<WorldRequest>,
    custody: Option<(aetheris_storage::InventoryKey, Traveler)>,
    source_batch: DurableBatch,
    destination_batch: DurableBatch,
) -> Result<std::thread::JoinHandle<Result<bool, String>>, String> {
    let source_lease = lease(source_tx)?;
    let dest_lease = match lease(destination_tx) {
        Ok(v) => v,
        Err(e) => {
            std::thread::spawn(move || {
                if let Ok(s) = source_lease.0.recv() {
                    let _ = source_lease.1.send(s);
                }
            });
            return Err(e);
        }
    };
    Ok(std::thread::spawn(move || {
        let source = source_lease
            .0
            .recv()
            .map_err(|_| "lease da origem encerrado")?;
        let destination = match dest_lease.0.recv() {
            Ok(v) => v,
            Err(_) => {
                let _ = source_lease.1.send(source);
                return Err("lease do destino encerrado".into());
            }
        };
        let result = (|| {
            if let Some((key, arrival)) = custody {
                if destination
                    .load_inventory(key)
                    .map_err(|e| e.to_string())?
                    .is_some_and(|s| s.slots.iter().chain(&s.armor).any(|s| s.id != 0))
                {
                    return Ok(false);
                }
                source
                    .transit_to(
                        &destination,
                        key,
                        arrival,
                        &source_batch,
                        &destination_batch,
                    )
                    .map_err(|e| e.to_string())?;
            } else {
                source
                    .transit_entity_to(&destination, &source_batch, &destination_batch)
                    .map_err(|e| e.to_string())?;
            }
            Ok(true)
        })();
        source_lease
            .1
            .send(source)
            .map_err(|_| "origem encerrou durante viagem")?;
        dest_lease
            .1
            .send(destination)
            .map_err(|_| "destino encerrou durante viagem")?;
        result
    }))
}
