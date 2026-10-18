//! Clima por mundo: estado no journal existente, propostas canceláveis e protocolo 84.
use super::*;
use aetheris_plugin_api::weather::{MAX_WEATHER_TICKS, WeatherCause, WeatherKind};
use aetheris_storage::StoredWeather;
mod snow;

/// Um único raio visual por mundo, nunca persistido como mob nem usado para dano.
pub(super) struct Flash {
    id: u64,
    until: u64,
    recipients: Vec<ConnectionId>,
}
fn kind(state: StoredWeather) -> WeatherKind {
    WeatherKind::from_id(state.kind).expect("clima validado antes de entrar na simulação")
}
fn label(value: WeatherKind) -> &'static str {
    match value {
        WeatherKind::Clear => "clear",
        WeatherKind::Rain => "rain",
        WeatherKind::Storm => "storm",
        WeatherKind::Thunder => "thunder",
    }
}
impl Game {
    /// Identificador opaco estável durante a vida do mundo nesta instância.
    pub fn active_world_handle(&self) -> WorldHandle {
        WorldHandle(
            std::num::NonZeroU64::new(
                self.active_realm
                    .bytes()
                    .fold(1u64, |n, b| n.wrapping_mul(131).wrapping_add(u64::from(b)))
                    | 1,
            )
            .expect("não zero"),
        )
    }
    /// Precipitação real no bloco do mundo ativo; não interpreta chuva global como neve/chuva universal.
    pub fn precipitation_at(&self, at: Position) -> Option<aetheris_world::climate::Precipitation> {
        if !at.valid() {
            return None;
        }
        self.world.precipitation_at([
            at.x.floor() as i32,
            at.y.floor() as i32,
            at.z.floor() as i32,
        ])
    }
    /// Snapshot do mundo ativo; nenhuma referência mutável é concedida.
    pub fn weather_snapshot(&self) -> StoredWeather {
        self.dynamics.weather
    }
    /// Altera clima após consulta aos mesmos hooks nativos/WASM utilizados pelo ciclo.
    /// A duração usa ticks, 1..=1728000. Comandos usam segundos, convertidos na fronteira.
    pub fn set_weather(&mut self, value: WeatherKind, ticks: u32) -> Result<(), String> {
        self.change_weather(value, ticks, WeatherCause::Api)
    }
    pub(super) fn weather_duration(&self) -> u32 {
        let c = &self.config.gameplay.weather;
        let lo = c.min_duration_seconds * 20;
        let hi = c.max_duration_seconds * 20;
        lo + (random::next() % u64::from(hi - lo + 1)) as u32
    }
    pub(super) fn sync_weather_rain(&mut self) {
        self.world
            .set_raining(!self.world.is_nether() && kind(self.dynamics.weather).raining());
    }
    fn change_weather(
        &mut self,
        value: WeatherKind,
        ticks: u32,
        cause: WeatherCause,
    ) -> Result<(), String> {
        if self.world.is_nether() && value != WeatherKind::Clear {
            return Err("Nether não possui precipitação".into());
        }
        if !(1..=MAX_WEATHER_TICKS).contains(&ticks) {
            return Err("duração climática fora de 1..=1728000 ticks".into());
        }
        let proposal = GameplayEvent::WeatherChange {
            world: self.active_world_handle(),
            before: kind(self.dynamics.weather),
            after: value,
            duration_ticks: ticks,
            cause,
        };
        let mut native = WeatherChangeEvent::new(proposal).expect("proposta validada");
        let report = self.events.weather.dispatch(&mut native);
        native.cancelled |= !report.failures.is_empty();
        self.report(report);
        if self.wasm_cancelled(&proposal, native.cancelled) {
            return Err("mudança climática cancelada por plugin".into());
        }
        self.dynamics.weather = StoredWeather {
            kind: value as u8,
            remaining_ticks: ticks,
        };
        self.dynamics.dirty = true;
        self.sync_weather_rain();
        for packet in game::weather_state(value.raining(), value.thundering()) {
            self.broadcast(packet);
        }
        if !value.thundering() {
            self.clear_weather_flash();
        }
        Ok(())
    }
    /// Envia ambos os estados, inclusive os STOPs: evita carregar chuva do mundo anterior.
    pub(super) fn sync_weather(&mut self, id: ConnectionId) {
        let value = if self.world.is_nether() {
            WeatherKind::Clear
        } else {
            kind(self.dynamics.weather)
        };
        for packet in game::weather_state(value.raining(), value.thundering()) {
            if !self.send_checked(id, packet) {
                self.pending_kicks.insert(id);
            }
        }
    }
    pub(super) fn clear_weather_for_player(&mut self, id: ConnectionId) {
        if let Some(flash) = self.dynamics.weather_flash.as_mut() {
            if !flash.recipients.contains(&id) {
                return;
            }
            let entity = flash.id;
            flash.recipients.retain(|other| *other != id);
            if !self.send_checked(id, game::remove_entity(entity)) {
                self.pending_kicks.insert(id);
            }
        }
    }
    fn clear_weather_flash(&mut self) {
        if let Some(flash) = self.dynamics.weather_flash.take() {
            for id in flash.recipients {
                if self.players.contains_key(&id)
                    && !self.send_checked(id, game::remove_entity(flash.id))
                {
                    self.pending_kicks.insert(id);
                }
            }
        }
    }
    fn weather_lightning(&mut self) {
        if self.dynamics.weather_flash.is_some() {
            return;
        }
        // Examina no máximo um jogador/coluna; nenhuma geração ou leitura de disco.
        let players: Vec<_> = self
            .players
            .iter()
            .filter(|(_, p)| p.phase == Phase::Spawned)
            .map(|(id, _)| *id)
            .collect();
        if players.is_empty() {
            return;
        }
        let selected = players[random::next() as usize % players.len()];
        let p = self.players[&selected].position;
        let x = p.x.floor() as i32 + (random::next() % 33) as i32 - 16;
        let z = p.z.floor() as i32 + (random::next() % 33) as i32 - 16;
        let pos = ChunkPos::from_block(x, z);
        let (lx, lz) = ChunkPos::local(x, z);
        let Ok(chunk) = self.world.chunk(pos) else {
            return;
        };
        let Ok(top) = chunk.highest_block(lx, lz) else {
            return;
        };
        let at = Position {
            x: x as f32 + 0.5,
            y: f32::from(top) + 1.0,
            z: z as f32 + 0.5,
        };
        if kind(self.dynamics.weather).raining()
            && self
                .world
                .climate_at([x, i32::from(top) + 1, z])
                .is_none_or(|c| {
                    c.precipitation(i32::from(top) + 1)
                        != aetheris_world::climate::Precipitation::Rain
                })
        {
            return;
        }
        let recipients: Vec<_> = players
            .into_iter()
            .filter(|id| self.players[id].sent.contains(&pos))
            .collect();
        if recipients.is_empty() {
            return;
        }
        let id = self.dynamics.next_id;
        let Some(next) = id.checked_add(1) else {
            return;
        };
        self.dynamics.next_id = next;
        for client in &recipients {
            // ID 93 e Explode sem registros são os contratos históricos de Lightning::spawnTo.
            // O pacote é somente audiovisual; nunca altera terreno, vida ou inventário.
            if !self.send_checked(*client, game::add_entity(id, 93, at, [0.0; 3]))
                || !self.send_checked(*client, game::lightning_sound(at))
            {
                self.pending_kicks.insert(*client);
            }
        }
        self.dynamics.weather_flash = Some(Flash {
            id,
            until: self.tick.saturating_add(20),
            recipients,
        });
    }
    pub(super) fn tick_weather(&mut self) {
        if self.world.is_nether() {
            if self.dynamics.weather.kind != 0 {
                self.dynamics.weather.kind = 0;
                self.dynamics.dirty = true;
                self.sync_weather_rain();
            }
            self.tick_precipitation();
            return;
        }
        self.sync_weather_rain();
        if self.dynamics.weather_last_tick == Some(self.tick) {
            return;
        }
        self.dynamics.weather_last_tick = Some(self.tick);
        if self
            .dynamics
            .weather_flash
            .as_ref()
            .is_some_and(|f| self.tick >= f.until)
        {
            self.clear_weather_flash();
        }
        let occupied = self.players.values().any(|p| p.phase == Phase::Spawned);
        if !occupied {
            return;
        }
        if self.config.gameplay.weather.cycle {
            if self.dynamics.weather.remaining_ticks > 1 {
                self.dynamics.weather.remaining_ticks -= 1;
                self.dynamics.dirty = true;
            } else {
                let next = if kind(self.dynamics.weather) != WeatherKind::Clear {
                    WeatherKind::Clear
                } else if random::next() % 100
                    < u64::from(self.config.gameplay.weather.storm_chance_percent)
                {
                    WeatherKind::Storm
                } else {
                    WeatherKind::Rain
                };
                let duration = self.weather_duration();
                if self
                    .change_weather(next, duration, WeatherCause::Cycle)
                    .is_err()
                {
                    // Veto não causa callback a cada tick. Tenta novamente após um minuto ativo.
                    self.dynamics.weather.remaining_ticks = 1200;
                    self.dynamics.dirty = true;
                }
            }
        }
        self.tick_precipitation();
        let interval = u64::from(self.config.gameplay.weather.lightning_interval_seconds) * 20;
        if interval != 0
            && kind(self.dynamics.weather).thundering()
            && self.tick.is_multiple_of(interval)
        {
            self.weather_lightning();
        }
    }
    pub(super) fn weather_command(&mut self, args: &[String]) -> Result<String, String> {
        let operation = args
            .first()
            .ok_or("weather <clear|rain|storm|thunder|query> [segundos] [mundo]")?
            .to_ascii_lowercase();
        let query = operation == "query";
        if query && args.len() > 2 {
            return Err("weather query [mundo]".into());
        }
        let value = if query {
            WeatherKind::Clear
        } else {
            match operation.as_str() {
                "0" | "clear" | "sunny" | "fine" => WeatherKind::Clear,
                "1" | "rain" | "rainy" => WeatherKind::Rain,
                "2" | "storm" | "rain_thunder" | "rainy_thunder" => WeatherKind::Storm,
                "3" | "thunder" => WeatherKind::Thunder,
                _ => return Err("clima inválido: clear, rain, storm ou thunder".into()),
            }
        };
        let duration = if query {
            None
        } else {
            args.get(1)
                .map(|s| {
                    s.parse::<u32>()
                        .ok()
                        .filter(|s| (1..=86400).contains(s))
                        .map(|s| s * 20)
                        .ok_or("duração em segundos deve estar em 1..=86400")
                })
                .transpose()?
        };
        let previous = self.active_realm.clone();
        let target = args
            .get(if query { 1 } else { 2 })
            .cloned()
            .unwrap_or_else(|| previous.clone());
        if self.realm_errors.contains_key(&target) || !self.activate_realm(&target) {
            return Err("mundo não carregado ou isolado após falha".into());
        }
        let result = if query {
            let state = self.weather_snapshot();
            Ok(format!(
                "Clima {target}: {}; {} ticks; cycle={}",
                label(kind(state)),
                state.remaining_ticks,
                self.config.gameplay.weather.cycle
            ))
        } else {
            let ticks = duration.unwrap_or_else(|| self.weather_duration());
            self.change_weather(value, ticks, WeatherCause::Command)
                .map(|()| {
                    format!(
                        "Clima atualizado: {target} = {}; {ticks} ticks",
                        label(value)
                    )
                })
        };
        self.activate_realm(&previous);
        result
    }
}
#[cfg(test)]
mod tests;
