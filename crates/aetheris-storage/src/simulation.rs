//! Snapshot dinâmico limitado, incluído no mesmo redo journal dos inventários/chunks.
use super::*;
/// Limite global de entidades persistentes por mundo.
pub const MAX_ENTITIES: usize = 1024;
const MAX_BYTES: usize = 16 * 1024 * 1024;
/// Efeito legado com duração em ticks de simulação (tempo offline não avança).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredEffect {
    /// ID histórico 1..23.
    pub id: u8,
    /// Amplificador zero-based, limitado a quatro.
    pub amplifier: u8,
    /// Ticks restantes, até uma hora.
    pub ticks: u32,
}
/// Estado que acompanha o UUID/domínio e não altera o formato AEIN0002.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayerExtras {
    /// Chave autenticada ou local, igual à de inventário.
    pub key: InventoryKey,
    /// Lista única de efeitos ativos.
    pub effects: Vec<StoredEffect>,
    /// Experiência acumulada, limitada pelo servidor.
    pub experience: u32,
    /// Saúde temporária de absorção.
    pub absorption: u8,
    /// Fogo restante em ticks.
    #[serde(default)]
    pub fire_ticks: u16,
    /// Itens temporários ainda sob custódia do jogador, inclusive após desconexão.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station: Option<StationInventory>,
}
/// Custódia privada de estação, preservada no mesmo journal do inventário do dono.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StationInventory {
    /// Discriminante persistente: 6 = bigorna, 7 = encantamento.
    pub kind: u8,
    /// Somente itens reais; o preview da bigorna nunca é armazenado aqui.
    pub items: Vec<StoredItem>,
}
impl StationInventory {
    /// Layout limitado, sem resultado virtual persistido ou itens não canônicos.
    pub fn valid(&self) -> bool {
        let slots = match self.kind {
            6 => 3,
            7 => 2,
            _ => return false,
        };
        self.items.len() == slots
            && self.items.iter().all(|item| item.valid())
            && (self.kind != 6 || self.items[2] == StoredItem::default())
    }
}
/// Progresso de criação; somente ticks em chunks residentes fazem o tempo avançar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimalState {
    /// Crescimento restante: até 20 minutos de ticks carregados.
    pub growth_ticks: u32,
    /// Janela de reprodução, até 30 segundos.
    pub love_ticks: u16,
    /// Intervalo entre reproduções, até cinco minutos.
    pub breed_ticks: u16,
    /// Espera de postura da galinha, até dez minutos.
    pub egg_ticks: u16,
}
impl AnimalState {
    /// Espécies históricas com criação implementada nesta revisão.
    pub fn supports(kind: u8) -> bool {
        matches!(kind, 10..=13 | 16 | 18)
    }
    fn valid(self, kind: u8) -> bool {
        Self::supports(kind)
            && self.growth_ticks <= 24000
            && self.love_ticks <= 600
            && self.breed_ticks <= 6000
            && self.egg_ticks <= 12000
            && (kind == 10 || self.egg_ticks == 0)
            && (self.love_ticks == 0 || (self.growth_ticks == 0 && self.breed_ticks == 0))
    }
}
/// Entidade serializável; EID usa o domínio alto, separado das conexões.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredEntity {
    /// EID persistente.
    pub id: u64,
    /// 0=item; tipos vivos/projéteis usam o ID numérico legado.
    pub kind: u8,
    /// Posição dos pés/centro do item.
    pub position: [f32; 3],
    /// Velocidade por tick, limitada.
    pub motion: [f32; 3],
    /// Vida atual para mobs.
    pub health: u8,
    /// Tempo de vida em ticks.
    pub age: u32,
    /// Pilha de item, ou item do projétil/ovos.
    pub item: StoredItem,
    /// EID do lançador; zero se ausente.
    pub owner: u64,
    /// Identidade do lançador jogador; impede reutilizar um EID após restart.
    #[serde(default)]
    pub owner_key: Option<InventoryKey>,
    /// Espera antes de coleta/ataque.
    pub delay: u16,
    /// Invulnerabilidade de dano de mob, separada do cooldown de ataque.
    #[serde(default)]
    pub hurt_ticks: u8,
    /// Efeitos ativos do mob, sem acesso mutável do cliente.
    #[serde(default)]
    pub effects: Vec<StoredEffect>,
    /// Fogo restante em ticks.
    #[serde(default)]
    pub fire_ticks: u16,
    /// Bit zero impede recuperar flechas de criativo/infinity.
    #[serde(default)]
    pub flags: u8,
    /// Ausência preserva snapshots antigos como adultos sem progresso de criação.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animal: Option<AnimalState>,
}
impl StoredEntity {
    /// Validação estrutural antes de aceitar disco ou journal.
    pub fn valid(&self) -> bool {
        self.animal.is_none_or(|state| state.valid(self.kind))
            && self.effects.len() <= 23
            && {
                let mut seen = std::collections::BTreeSet::new();
                self.effects.iter().all(|e| {
                    (1..=23).contains(&e.id)
                        && e.amplifier <= 4
                        && (1..=72000).contains(&e.ticks)
                        && seen.insert(e.id)
                })
            }
            && self.fire_ticks <= 7200
            && self.flags <= 1
            && self.hurt_ticks <= 20
            && self.owner_key.is_none_or(|key| key[0] <= 1)
            && self.id >= (1u64 << 63)
            && matches!(self.kind, 0 | 10..=27 | 32..=48 | 65 | 69 | 80..=82 | 86)
            && self
                .position
                .iter()
                .all(|p| p.is_finite() && p.abs() <= 30_000_000.0)
            && (-16.0..=144.0).contains(&self.position[1])
            && self.motion.iter().all(|p| p.is_finite() && p.abs() <= 4.0)
            && self.health <= 200
            && self.age <= 100_000_000
            && self.item.valid()
            && (self.kind != 0 || self.item.id != 0)
    }
}
/// Clima autoritativo incluído no mesmo journal dos inventários/mundo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredWeather {
    /// 0=limpo, 1=chuva, 2=chuva+trovões, 3=trovões sem chuva.
    pub kind: u8,
    /// Ticks de simulação restantes; offline e mundo vazio não avançam.
    pub remaining_ticks: u32,
}
impl StoredWeather {
    /// Limites fixos independentes de configuração/cliente.
    pub fn valid(self) -> bool {
        self.kind <= 3 && (1..=1_728_000).contains(&self.remaining_ticks)
    }
}
/// Snapshot inteiro para troca atômica, sem consultas de disco no tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationSnapshot {
    /// Ausência em snapshots antigos inicia um período limpo no primeiro boot novo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weather: Option<StoredWeather>,
    /// Tempo de mundo em ticks, módulo 24000.
    #[serde(default = "default_time")]
    pub time: u32,
    /// Entidades, inclusive em chunks descarregados (congeladas).
    pub entities: Vec<StoredEntity>,
    /// Necessidades adicionais de jogadores vistos neste mundo.
    pub players: Vec<PlayerExtras>,
}
fn default_time() -> u32 {
    6000
}
impl Default for SimulationSnapshot {
    fn default() -> Self {
        Self {
            weather: None,
            time: 6000,
            entities: Vec::new(),
            players: Vec::new(),
        }
    }
}
impl SimulationSnapshot {
    /// Limites, unicidade e integridade independentes do catálogo.
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        let mut keys = std::collections::BTreeSet::new();
        self.weather.is_none_or(StoredWeather::valid)
            && self.time < 24000
            && self.entities.len() <= MAX_ENTITIES
            && self.players.len() <= 8192
            && self.entities.iter().all(|e| e.valid() && ids.insert(e.id))
            && self.players.iter().all(|p| {
                let mut effects = std::collections::BTreeSet::new();
                p.key[0] <= 1
                    && p.station.as_ref().is_none_or(StationInventory::valid)
                    && keys.insert(p.key)
                    && p.experience <= 1_000_000
                    && p.absorption <= 20
                    && p.fire_ticks <= 7200
                    && p.effects.len() <= 23
                    && p.effects.iter().all(|e| {
                        (1..=23).contains(&e.id)
                            && e.amplifier <= 4
                            && (1..=72000).contains(&e.ticks)
                            && effects.insert(e.id)
                    })
            })
    }
    fn requires_v2(&self) -> bool {
        self.entities.iter().any(|e| e.item.name != [0; 32])
            || self.players.iter().any(|p| p.station.is_some())
    }
    pub(super) fn encode(&self) -> Result<Vec<u8>, StorageError> {
        if !self.valid() {
            return Err(StorageError::Simulation);
        }
        let payload = serde_json::to_vec(self).map_err(|_| StorageError::Simulation)?;
        if payload.len() > MAX_BYTES {
            return Err(StorageError::Simulation);
        }
        // Leitores anteriores ignorariam name dentro de StoredItem: a versão nova impede perda silenciosa.
        let mut bytes = if self.weather.is_some() {
            b"AESM0003".to_vec()
        } else if self.requires_v2() {
            b"AESM0002".to_vec()
        } else {
            b"AESM0001".to_vec()
        };
        bytes.extend((payload.len() as u32).to_be_bytes());
        bytes.extend(payload);
        bytes.extend(crc32fast::hash(&bytes).to_be_bytes());
        Ok(bytes)
    }
    pub(super) fn decode(bytes: &[u8]) -> Result<Self, StorageError> {
        if bytes.len() < 16
            || bytes.len() > MAX_BYTES + 16
            || (&bytes[..8] != b"AESM0001"
                && &bytes[..8] != b"AESM0002"
                && &bytes[..8] != b"AESM0003")
            || u32::from_be_bytes(bytes[8..12].try_into().expect("tamanho")) as usize
                != bytes.len() - 16
            || crc32fast::hash(&bytes[..bytes.len() - 4])
                != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("crc"))
        {
            return Err(StorageError::Simulation);
        }
        let state: Self = serde_json::from_slice(&bytes[12..bytes.len() - 4])
            .map_err(|_| StorageError::Simulation)?;
        if !state.valid()
            || (state.requires_v2() && &bytes[..8] == b"AESM0001")
            || (state.weather.is_some() && &bytes[..8] != b"AESM0003")
        {
            return Err(StorageError::Simulation);
        }
        Ok(state)
    }
}
impl ChunkStore {
    /// Ausência cria estado vazio; corrupção preserva arquivo e impede startup.
    pub fn load_simulation(&self) -> Result<SimulationSnapshot, StorageError> {
        let file = match File::open(self.root.join("simulation.aesm")) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(SimulationSnapshot::default());
            }
            Err(e) => return Err(e.into()),
        };
        let mut bytes = Vec::new();
        file.take((MAX_BYTES + 17) as u64).read_to_end(&mut bytes)?;
        SimulationSnapshot::decode(&bytes)
    }
    pub(super) fn save_simulation(&self, state: &SimulationSnapshot) -> Result<(), StorageError> {
        atomic_write(
            &self.root,
            &self.root.join("simulation.aesm"),
            &state.encode()?,
        )
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weather_snapshot_requires_v3_and_preserves_historical_snapshots() {
        let old = SimulationSnapshot::default();
        let old_bytes = old.encode().unwrap();
        assert_eq!(&old_bytes[..8], b"AESM0001");
        assert!(
            SimulationSnapshot::decode(&old_bytes)
                .unwrap()
                .weather
                .is_none()
        );
        let mut state = old.clone();
        state.weather = Some(StoredWeather {
            kind: 2,
            remaining_ticks: 12345,
        });
        let bytes = state.encode().unwrap();
        assert_eq!(&bytes[..8], b"AESM0003");
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        let mut downgrade = bytes.clone();
        downgrade[..8].copy_from_slice(b"AESM0001");
        let n = downgrade.len() - 4;
        let crc = crc32fast::hash(&downgrade[..n]);
        downgrade[n..].copy_from_slice(&crc.to_be_bytes());
        assert!(SimulationSnapshot::decode(&downgrade).is_err());
        for weather in [
            StoredWeather {
                kind: 4,
                remaining_ticks: 1,
            },
            StoredWeather {
                kind: 1,
                remaining_ticks: 0,
            },
            StoredWeather {
                kind: 1,
                remaining_ticks: 1_728_001,
            },
        ] {
            state.weather = Some(weather);
            assert!(state.encode().is_err());
        }
    }

    #[test]
    fn animal_state_rejects_incompatible_species_and_impossible_timers() {
        let mut a = AnimalState::default();
        assert!(a.valid(11));
        assert!(!a.valid(32));
        a.growth_ticks = 24001;
        assert!(!a.valid(11));
        a.growth_ticks = 10;
        a.love_ticks = 1;
        assert!(!a.valid(11));
        a = AnimalState {
            egg_ticks: 12000,
            ..Default::default()
        };
        assert!(a.valid(10));
        assert!(!a.valid(11));
        assert!(
            serde_json::from_str::<AnimalState>(
                r#"{"growth_ticks":0,"love_ticks":0,"breed_ticks":0,"egg_ticks":0,"unknown":0}"#
            )
            .is_err()
        );
    }
    #[test]
    fn private_station_layout_is_bounded_and_old_snapshots_omit_empty_custody() {
        let mut station = StationInventory {
            kind: 7,
            items: vec![StoredItem::default(); 2],
        };
        assert!(station.valid());
        station.kind = 6;
        assert!(!station.valid());
        station.items.push(StoredItem::default());
        assert!(station.valid());
        station.items[2] = StoredItem {
            id: 267,
            count: 1,
            ..Default::default()
        };
        assert!(!station.valid());
        station.kind = 9;
        assert!(!station.valid());
        let player = PlayerExtras {
            key: [0; 17],
            effects: Vec::new(),
            experience: 0,
            absorption: 0,
            fire_ticks: 0,
            station: None,
        };
        let old = serde_json::to_string(&player).unwrap();
        assert!(!old.contains("station"));
        assert_eq!(serde_json::from_str::<PlayerExtras>(&old).unwrap(), player);
    }
    #[test]
    fn dynamic_state_bounds_crc_uniqueness_and_effect_limits() {
        let entity = StoredEntity {
            id: 1 << 63,
            kind: 0,
            position: [0.5, 4.0, 0.5],
            motion: [0.0; 3],
            health: 0,
            age: 0,
            item: StoredItem {
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 1,
                data: 0,
            },
            owner: 0,
            owner_key: None,
            delay: 10,
            hurt_ticks: 0,
            effects: Vec::new(),
            fire_ticks: 0,
            flags: 0,
            animal: None,
        };
        let mut state = SimulationSnapshot {
            weather: None,
            time: 6000,
            entities: vec![entity.clone()],
            players: vec![],
        };
        let bytes = state.encode().unwrap();
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        assert!(!String::from_utf8_lossy(&bytes).contains("\"animal\""));
        let mut with_animal = state.clone();
        with_animal.entities[0].kind = 11;
        with_animal.entities[0].health = 10;
        with_animal.entities[0].item = StoredItem::default();
        with_animal.entities[0].animal = Some(AnimalState {
            growth_ticks: 1000,
            ..Default::default()
        });
        assert_eq!(
            SimulationSnapshot::decode(&with_animal.encode().unwrap()).unwrap(),
            with_animal
        );
        let mut bad = bytes.clone();
        bad[14] ^= 1;
        assert!(SimulationSnapshot::decode(&bad).is_err());
        assert!(SimulationSnapshot::decode(&bytes[..bytes.len() - 1]).is_err());
        state.entities.push(entity);
        assert!(state.encode().is_err());
        state.entities.pop();
        state.entities[0].position[0] = f32::NAN;
        assert!(state.encode().is_err());
        state.entities.clear();
        state.players.push(PlayerExtras {
            key: [0; 17],
            effects: vec![StoredEffect {
                id: 19,
                amplifier: 0,
                ticks: 100,
            }],
            experience: 0,
            absorption: 0,
            fire_ticks: 0,
            station: None,
        });
        assert!(state.valid());
        let duplicate = state.players[0].effects[0];
        state.players[0].effects.push(duplicate);
        assert!(!state.valid());
    }
}
