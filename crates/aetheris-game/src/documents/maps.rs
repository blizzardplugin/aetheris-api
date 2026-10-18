use super::*;
impl Game {
    /// Mapa em mãos, sem permitir consultar UUIDs de terceiros ou mapas de outro mundo.
    pub fn read_map(&self, id: ConnectionId) -> Result<&MapDocument, String> {
        let (p, slot) = self.document_player(id)?;
        self.dynamics
            .documents
            .maps
            .iter()
            .find(|m| m.id == p.inventory[slot].properties.map_id)
            .ok_or("segure um mapa preenchido neste mundo".into())
    }
    /// Cria mapa de escala zero no lugar do mapa vazio em mãos. Todas as cópias usam o mesmo UUID.
    pub fn create_map(&mut self, id: ConnectionId) -> Result<u64, String> {
        let (p, slot) = self.document_player(id)?;
        let held = p.inventory[slot];
        if !matches!(held.id, 395 | 358)
            || held.properties != Default::default()
            || held.data != 0
            || held.enchantments != [0; 25]
            || held.name != [0; 32]
            || held.repair_cost != 0
        {
            return Err("segure um mapa vazio".into());
        }
        if self.dynamics.documents.maps.len() >= MAX_MAPS {
            return Err("cota de mapas do mundo atingida".into());
        }
        let doc = MapDocument {
            dimension: Some(self.config.world.dimension.network_id()),
            locked: false,
            id: self.document_id()?,
            center: [
                ((p.position.x.floor() as i32 + 64).div_euclid(128)) * 128,
                ((p.position.z.floor() as i32 + 64).div_euclid(128)) * 128,
            ],
            scale: 0,
            pixels: vec![0; 16384],
            cursor: 0,
        };
        if !doc.valid() {
            return Err("mapa fora dos limites do mundo".into());
        }
        let mut next = p.inventory;
        next[slot] = plain(358, 1);
        next[slot].properties.map_id = doc.id;
        if held.count > 1
            && !containers::insert(
                &mut next,
                ItemStack {
                    count: held.count - 1,
                    ..held
                },
            )
        {
            return Err("inventário cheio".into());
        }
        self.document_commit(id, next)?;
        let result = doc.id;
        self.dynamics.documents.maps.push(doc);
        self.dynamics.dirty = true;
        self.request_map(id, result);
        Ok(result)
    }
    /// Cópia compartilha os pixels autoritativos e consome um mapa vazio, sem duplicar o raster.
    pub fn copy_map(&mut self, id: ConnectionId) -> Result<(), String> {
        self.read_map(id)?;
        let (p, slot) = self.document_player(id)?;
        let mut next = p.inventory;
        if !take_plain(&mut next, 395, 1) {
            return Err("falta um mapa vazio".into());
        }
        if !containers::insert(&mut next, p.inventory[slot]) {
            return Err("inventário cheio".into());
        }
        self.document_commit(id, next)
    }
    /// Amplia para novo UUID, preserva as cópias antigas e cobra oito papéis. Escala máxima quatro.
    pub fn zoom_map(&mut self, id: ConnectionId) -> Result<u64, String> {
        let old = self.read_map(id)?;
        if old.locked
            || old
                .dimension
                .is_some_and(|d| d != self.config.world.dimension.network_id())
            || old.scale >= 4
            || self.dynamics.documents.maps.len() >= MAX_MAPS
        {
            return Err("escala máxima ou cota de mapas atingida".into());
        }
        let scale = old.scale + 1;
        let span = 128_i32 << scale;
        let doc = MapDocument {
            dimension: Some(self.config.world.dimension.network_id()),
            locked: false,
            id: self.document_id()?,
            center: old
                .center
                .map(|c| (c + 64).div_euclid(span) * span + span / 2 - 64),
            scale,
            pixels: vec![0; 16384],
            cursor: 0,
        };
        if !doc.valid() {
            return Err("mapa fora dos limites".into());
        }
        let (p, slot) = self.document_player(id)?;
        let mut next = p.inventory;
        if !take_plain(&mut next, 339, 8) {
            return Err("faltam oito papéis sem propriedades".into());
        }
        next[slot].properties.map_id = doc.id;
        self.document_commit(id, next)?;
        let result = doc.id;
        self.dynamics.documents.maps.push(doc);
        self.dynamics.dirty = true;
        self.dynamics.map_requests.remove(&id);
        self.dynamics
            .map_cooldowns
            .retain(|(player, _), _| *player != id);
        self.request_map(id, result);
        Ok(result)
    }
    pub(crate) fn map_command(
        &mut self,
        id: ConnectionId,
        args: &[String],
    ) -> Result<String, String> {
        if args.len() > 1 {
            return Err("/map create|info|copy|zoom".into());
        }
        match args.first().map(String::as_str).unwrap_or("info") {
            "create" => self.create_map(id).map(|id| format!("Mapa {id} criado")),
            "copy" => self.copy_map(id).map(|()| "Mapa copiado".into()),
            "zoom" => self.zoom_map(id).map(|id| format!("Mapa {id} ampliado")),
            "info" => {
                let m = self.read_map(id)?;
                Ok(format!(
                    "Mapa {} | centro {},{} | escala {} | {} pixels explorados",
                    m.id,
                    m.center[0],
                    m.center[1],
                    m.scale,
                    m.pixels.iter().filter(|p| **p != 0).count()
                ))
            }
            _ => Err("/map create|info|copy|zoom".into()),
        }
    }
    fn possesses_map(&self, id: ConnectionId, map: u64) -> bool {
        self.players.get(&id).is_some_and(|p| {
            matches!(p.phase, Phase::Streaming | Phase::Spawned)
                && (p
                    .inventory
                    .iter()
                    .any(|i| i.id == 358 && i.properties.map_id == map)
                    || p.sent
                        .iter()
                        .filter_map(|pos| self.containers.get(pos))
                        .flatten()
                        .any(|c| {
                            c.kind == aetheris_storage::ContainerKind::ItemFrame
                                && c.items[0].properties.map_id == map
                        }))
        }) && self.dynamics.documents.maps.iter().any(|m| m.id == map)
    }
    pub(crate) fn request_map(&mut self, id: ConnectionId, map: u64) {
        if map == 0 {
            return;
        }
        if self
            .dynamics
            .map_requests
            .get(&id)
            .is_some_and(|q| q.len() >= MAX_MAPS || q.iter().any(|(m, _)| *m == map))
            || self
                .dynamics
                .map_cooldowns
                .get(&(id, map))
                .is_some_and(|t| self.tick.saturating_sub(*t) < 20)
        {
            return;
        }
        let Some(p) = self.players.get_mut(&id) else {
            return;
        };
        p.actions.refill(self.now);
        if !p.actions.spend(1.0) {
            return;
        }
        if !self.possesses_map(id, map) {
            self.metrics.packets_rejected.inc();
            return;
        }
        self.dynamics
            .map_requests
            .entry(id)
            .or_default()
            .push_back((map, 0));
        self.dynamics.map_cooldowns.insert((id, map), self.tick);
    }
    pub(crate) fn use_document(&mut self, id: ConnectionId, held: ItemStack) -> bool {
        if !matches!(held.id, 395 | 358) && held.properties.book_id == 0 {
            return false;
        }
        let p = self.players.get_mut(&id).expect("validado");
        p.actions.refill(self.now);
        if !p.actions.spend(1.0) {
            return true;
        }
        let result = if held.properties.book_id != 0 {
            self.book_command(id, &["read".into()])
        } else if held.properties.map_id == 0 {
            self.create_map(id).map(|_| "Mapa criado".into())
        } else {
            self.request_map(id, held.properties.map_id);
            Ok(String::new())
        };
        let text = result.unwrap_or_else(|s| s);
        if !text.is_empty() {
            self.document_text(id, &text);
        }
        true
    }
    fn surface_pixel(&mut self, x: i32, z: i32) -> Option<(u32, u8)> {
        if self.world.is_nether() {
            if !self.world.contains(ChunkPos::from_block(x, z)) {
                return None;
            }
            let n = x.wrapping_add(z.wrapping_mul(231871));
            let n = n
                .wrapping_mul(n)
                .wrapping_mul(31287121)
                .wrapping_add(n.wrapping_mul(11));
            return Some((
                if (n >> 20) & 1 == 0 {
                    0x976d4d
                } else {
                    0x707070
                },
                100,
            ));
        }
        let c = self.world.chunk(ChunkPos::from_block(x, z)).ok()?;
        let lx = x.rem_euclid(16) as u8;
        let lz = z.rem_euclid(16) as u8;
        let y = c.highest_block(lx, lz).ok()?;
        let b = c.block(lx, y, lz).ok()?;
        let rgb = match b.id {
            0 => return None,
            2 | 31 | 32 => 0x7fb238,
            3 | 60 | 208 => 0x976d4d,
            8 | 9 => 0x3f76e4,
            10 | 11 | 51 => 0xff6a00,
            12 | 24 | 128 | 179 | 180 | 181 | 182 => 0xdbd3a0,
            17 | 162 => 0x695332,
            18 | 161 | 106 => 0x477a24,
            20 | 95 | 160 => 0xa7d6d6,
            35 | 159 | 171 => {
                let colors = [
                    0xe9ecec, 0xf07613, 0xbd44b3, 0x3aafd9, 0xf8c627, 0x70b919, 0xed8dac, 0x3e4447,
                    0x8e8e86, 0x158991, 0x792aac, 0x35399d, 0x724728, 0x546d1b, 0xa12722, 0x141519,
                ];
                colors[b.data as usize % 16]
            }
            41 => 0xfaee4d,
            42 => 0xd8d8d8,
            57 => 0x5cdbd5,
            73 | 74 | 152 => 0xad2722,
            78 | 80 => 0xf5faff,
            79 | 174 => 0x91b8f5,
            81 => 0x317a2a,
            87 | 112 => 0x6e3434,
            88 => 0x514039,
            89 => 0xddaa45,
            110 => 0x886982,
            121 => 0xd9df9e,
            129 | 133 => 0x17bc6b,
            _ => 0x7c7c7c,
        };
        Some((rgb, y))
    }
    pub(crate) fn tick_documents(&mut self) {
        self.dynamics.map_requests.retain(|id, q| {
            !q.is_empty()
                && self
                    .players
                    .get(id)
                    .is_some_and(|p| matches!(p.phase, Phase::Streaming | Phase::Spawned))
        });
        self.dynamics
            .map_cooldowns
            .retain(|(id, _), _| self.players.contains_key(id));
        let mut held = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned)
            .filter_map(|(id, p)| {
                let map = p.held_item().properties.map_id;
                (map != 0).then_some((*id, map, p.position))
            })
            .collect::<Vec<_>>();
        for (id, queue) in &self.dynamics.map_requests {
            if let (Some((map, _)), Some(p)) = (queue.front(), self.players.get(id))
                && !held.iter().any(|(pid, m, _)| pid == id && m == map)
            {
                held.push((*id, *map, p.position));
            }
        }
        let active = held
            .iter()
            .map(|(_, map, _)| *map)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        if !active.is_empty() {
            let selected = active[self.dynamics.map_turn % active.len()];
            self.dynamics.map_turn = self.dynamics.map_turn.wrapping_add(1);
            if let Some(index) = self.dynamics.documents.maps.iter().position(|m| {
                m.id == selected
                    && !m.locked
                    && m.dimension
                        .is_none_or(|d| d == self.config.world.dimension.network_id())
            }) {
                let m = &self.dynamics.documents.maps[index];
                let center = m.center;
                let scale = m.scale;
                let mut cursor = usize::from(m.cursor);
                let size = 1_i32 << scale;
                let mut changed = false;
                let mut remaining = 1024usize;
                let mut visited = 0;
                let sample_cost = usize::try_from(size * size + 1).expect("bounded");
                while remaining >= sample_cost && visited < 1024 {
                    let pixel = cursor;
                    cursor = (cursor + 1) % 16384;
                    visited += 1;
                    let x = center[0] + (pixel as i32 % 128 - 64) * size;
                    let z = center[1] + (pixel as i32 / 128 - 64) * size;
                    let shown = held.iter().any(|(holder, id, p)| {
                        *id == selected
                            && (p.x - x as f32).abs() <= 128.0
                            && (p.z - z as f32).abs() <= 128.0
                            && self.players[holder]
                                .sent
                                .contains(&ChunkPos::from_block(x, z))
                    });
                    if !shown {
                        continue;
                    }
                    remaining -= sample_cost;
                    let mut colors = BTreeMap::<u32, usize>::new();
                    let mut total_height = 0u32;
                    let mut complete = true;
                    for dz in 0..size {
                        for dx in 0..size {
                            if let Some((color, y)) = self.surface_pixel(x + dx, z + dz) {
                                *colors.entry(color).or_default() += 1;
                                total_height += u32::from(y);
                            } else {
                                complete = false;
                            }
                        }
                    }
                    if !complete {
                        continue;
                    }
                    let Some((rgb, _)) = colors.into_iter().max_by_key(|(rgb, n)| (*n, *rgb))
                    else {
                        continue;
                    };
                    let north = self
                        .surface_pixel(x, z - 1)
                        .map_or(total_height / (size * size) as u32, |(_, y)| u32::from(y));
                    let average = total_height / (size * size) as u32;
                    let shade = if average > north {
                        255
                    } else if average < north {
                        180
                    } else {
                        220
                    };
                    let r = ((rgb >> 16) & 255) * shade / 255;
                    let g = ((rgb >> 8) & 255) * shade / 255;
                    let b = (rgb & 255) * shade / 255;
                    let color = (r << 24) | (g << 16) | (b << 8) | 255;
                    let m = &mut self.dynamics.documents.maps[index];
                    if m.pixels[pixel] != color {
                        m.pixels[pixel] = color;
                        changed = true;
                    }
                }
                let m = &mut self.dynamics.documents.maps[index];
                m.cursor = cursor as u16;
                if changed {
                    self.dynamics.dirty = true;
                }
            }
        }
        for (id, map, _) in &held {
            if self
                .dynamics
                .map_requests
                .get(id)
                .is_none_or(|q| !q.iter().any(|(m, _)| m == map))
                && self
                    .dynamics
                    .map_cooldowns
                    .get(&(*id, *map))
                    .is_none_or(|t| self.tick.saturating_sub(*t) >= 100)
            {
                self.request_map(*id, *map);
            }
        }
        // Quatre faixas de 4096 bytes por tick no mundo, sem rasterizar a imagem inteira na requisição.
        use std::ops::Bound::{Excluded, Included, Unbounded};
        let cursor = self.dynamics.map_send_cursor;
        let queued = if let Some(cursor) = cursor {
            self.dynamics
                .map_requests
                .range((Excluded(cursor), Unbounded))
                .chain(
                    self.dynamics
                        .map_requests
                        .range((Unbounded, Included(cursor))),
                )
                .take(4)
                .filter_map(|(id, r)| r.front().map(|r| (*id, *r)))
                .collect::<Vec<_>>()
        } else {
            self.dynamics
                .map_requests
                .iter()
                .take(4)
                .filter_map(|(id, r)| r.front().map(|r| (*id, *r)))
                .collect::<Vec<_>>()
        };
        if let Some((id, _)) = queued.last() {
            self.dynamics.map_send_cursor = Some(*id);
        }
        for (id, (map, row)) in queued {
            if !self.possesses_map(id, map) {
                self.dynamics
                    .map_requests
                    .get_mut(&id)
                    .expect("validado")
                    .pop_front();
                continue;
            }
            let m = self
                .dynamics
                .documents
                .maps
                .iter()
                .find(|m| m.id == map)
                .expect("validado");
            let p = &self.players[&id];
            let unit = (1_u32 << m.scale) as f32;
            let x = (p.position.x - m.center[0] as f32) * 2.0 / unit;
            let z = (p.position.z - m.center[1] as f32) * 2.0 / unit;
            let marker = (!m.locked
                && m.dimension
                    .is_none_or(|d| d == self.config.world.dimension.network_id())
                && x.abs() <= 127.0
                && z.abs() <= 127.0)
                .then_some(game::MapMarker {
                    icon: 0,
                    rotation: if self.world.is_nether() {
                        let n = (self.dynamics.time / 10).wrapping_mul(34187121);
                        ((n.wrapping_mul(n).wrapping_mul(121) >> 15) & 15) as u8
                    } else {
                        ((p.rotation[0].rem_euclid(360.0) / 22.5).round() as u8) & 15
                    },
                    x: x.round().clamp(-128.0, 127.0) as i8,
                    z: z.round().clamp(-128.0, 127.0) as i8,
                });
            let packet = game::map_item_data(
                map,
                m.scale,
                marker,
                [0, row * 8],
                [128, 8],
                &m.pixels[usize::from(row) * 1024..usize::from(row + 1) * 1024],
            )
            .expect("validado");
            if self.send(id, packet) {
                let queue = self.dynamics.map_requests.get_mut(&id).expect("validado");
                queue.pop_front();
                if row != 15 {
                    queue.push_back((map, row + 1));
                }
                if queue.is_empty() {
                    self.dynamics.map_requests.remove(&id);
                }
            }
        }
    }
}
