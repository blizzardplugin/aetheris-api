//! Snapshot dinâmico limitado, incluído no mesmo redo journal dos inventários/chunks.
use super::*;
/// Limite global de entidades persistentes por mundo.
pub const MAX_ENTITIES: usize = 1024;
pub(super) const MAX_BYTES: usize = 32 * 1024 * 1024;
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
    /// Server-owned table seed; old snapshots initialize it on first login.
    #[serde(default, skip_serializing_if = "zero_seed")]
    pub enchanting_seed: u64,
    /// Saúde temporária de absorção.
    pub absorption: u8,
    /// Fração subtraída da absorção inteira.
    #[serde(default, skip_serializing_if = "zero_u16")]
    pub absorption_debt: u16,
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
    /// Espécies históricas com estado de crescimento/criação; mulas são estéreis.
    pub fn supports(kind: u8) -> bool {
        matches!(kind, 10..=14 | 16 | 18 | 22..=25)
    }
    fn valid(self, kind: u8) -> bool {
        Self::supports(kind)
            && self.growth_ticks <= 24000
            && self.love_ticks <= 600
            && self.breed_ticks <= 6000
            && self.egg_ticks <= 12000
            && (kind != 25 || (self.love_ticks == 0 && self.breed_ticks == 0))
            && (kind == 10 || self.egg_ticks == 0)
            && (self.love_ticks == 0 || (self.growth_ticks == 0 && self.breed_ticks == 0))
    }
}
/// Estado de veículo independente de qualquer conexão de jogador.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VehicleState {
    /// Inventário real: baú 27, funil 5; veículos sem inventário usam lista vazia.
    pub items: Vec<StoredItem>,
    /// Orientação autoritativa em graus.
    pub yaw: f32,
    /// Dano acumulado, com decaimento enquanto não há novos impactos.
    pub damage: u16,
    /// Distância de queda do barco; persiste junto do movimento e não avança offline.
    #[serde(default, skip_serializing_if = "zero_float")]
    pub fall_distance: f32,
    /// Passageiro mob persistente; jogadores usam vínculo de sessão, nunca EID reutilizável.
    pub passenger: Option<u64>,
}
fn zero_seed(value: &u64) -> bool {
    *value == 0
}
fn zero_float(value: &f32) -> bool {
    *value == 0.0
}
impl VehicleState {
    /// Layout histórico por ID de entidade.
    pub fn new(kind: u8) -> Option<Self> {
        let slots = match kind {
            98 => 27,
            96 => 5,
            84 | 90 | 97 => 0,
            _ => return None,
        };
        Some(Self {
            items: vec![StoredItem::default(); slots],
            yaw: 0.0,
            damage: 0,
            fall_distance: 0.0,
            passenger: None,
        })
    }
    fn valid(&self, kind: u8) -> bool {
        Self::new(kind).is_some_and(|v| v.items.len() == self.items.len())
            && self.items.iter().all(|i| i.valid())
            && self.yaw.is_finite()
            && (0.0..360.0).contains(&self.yaw)
            && self.damage <= 400
            && self.fall_distance.is_finite()
            && (0.0..=144.0).contains(&self.fall_distance)
            && self.passenger.is_none_or(|id| id >= 1u64 << 63)
    }
}
/// Temporizador relativo de fluido/fogo no mesmo journal do terreno.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredFluidTick {
    /// 0=água, 1=lava, 2=fogo.
    pub kind: u8,
    /// Coordenada global residente ou aguardando carregamento.
    pub position: [i32; 3],
    /// Tempo de simulação restante; offline não avança.
    pub ticks: u8,
}
/// Um bloco que acompanha um curso de pistão de dois ticks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredMovingBlock {
    /// Origem.
    pub from: [i32; 3],
    /// Destino final.
    pub to: [i32; 3],
    /// ID/metadata do bloco movido.
    pub block: [u8; 2],
}
/// Animação/movimento transitório recuperável, sem NBT fornecido pelo cliente.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredPistonMotion {
    /// Base.
    pub base: [i32; 3],
    /// Frente histórica 0..5.
    pub facing: u8,
    /// Extensão ou retração.
    pub extending: bool,
    /// Meio-passos já concluídos, zero ou um.
    pub progress: u8,
    /// Até doze blocos aderidos e uma cabeça.
    pub blocks: Vec<StoredMovingBlock>,
}
fn valid_cell(p: [i32; 3]) -> bool {
    (0..128).contains(&p[1])
        && p[0].unsigned_abs() <= 30_000_000
        && p[2].unsigned_abs() <= 30_000_000
}
/// Entidade serializável; EID usa o domínio alto, separado das conexões.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredEntity {
    /// Ticks de bloqueio do portal; reinício não provoca retorno imediato.
    #[serde(default, skip_serializing_if = "zero_u16")]
    pub portal_cooldown: u16,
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
    /// Fração subtraída da saúde inteira; ausente nos saves anteriores.
    #[serde(default, skip_serializing_if = "zero_u16")]
    pub health_debt: u16,
    /// Explicit XP carried by historical orbs; absent keeps the old health-based value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub experience: Option<u32>,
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
    /// Bit 0: flecha criativa/infinity ou pavio de vagão TNT; bit 1: flecha presa.
    #[serde(default)]
    pub flags: u8,
    /// Ausência preserva snapshots antigos como adultos sem progresso de criação.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animal: Option<AnimalState>,
    /// Armadura equipada por automação em mobs humanoides.
    #[serde(default, skip_serializing_if = "armor_empty")]
    pub armor: [StoredItem; 4],
    /// Ausência em AESM0004 permite migrar veículos antigos sem perder sua variante.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<VehicleState>,
    /// Estado de espécie; leituras antigas são migradas, escrita usa AESM0007, ou AESM0010 quando há estado de ecologia.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mob: Option<MobState>,
}
fn armor_empty(armor: &[StoredItem; 4]) -> bool {
    armor.iter().all(|i| *i == StoredItem::default())
}
impl StoredEntity {
    /// Saúde fracionária autoritativa; o inteiro é apenas a parte codificada antiga.
    pub fn precise_health(&self) -> f32 {
        aetheris_items::health::value(self.health, self.health_debt)
    }
    /// Define saúde limitada e finita.
    pub fn set_health(&mut self, value: f32) -> bool {
        let Some(n) = aetheris_items::health::quantize(value) else {
            return false;
        };
        (self.health, self.health_debt) = aetheris_items::health::split(n);
        true
    }

    /// Validação estrutural antes de aceitar disco ou journal.
    pub fn valid(&self) -> bool {
        self.portal_cooldown <= 300
            && self
                .experience
                .is_none_or(|xp| self.kind == 69 && (1..=1_000_000).contains(&xp))
            && (self.kind != 66
                || (self.item.id > 0
                    && self.item.id <= 255
                    && self.item.count == 1
                    && self.item.data < 16))
            && self.vehicle.as_ref().is_none_or(|v| v.valid(self.kind))
            && self.armor.iter().enumerate().all(|(slot, i)| {
                *i == StoredItem::default()
                    || (matches!(self.kind, 32 | 34 | 36 | 44 | 46 | 47 | 48)
                        && ((matches!(i.id, 86 | 397) && slot == 0)
                            || ((298..=317).contains(&i.id)
                                && usize::from((i.id - 298) % 4) == slot))
                        && i.count == 1
                        && i.valid())
            })
            && self.mob.as_ref().is_none_or(|state| state.valid(self.kind))
            && self.animal.is_none_or(|state| state.valid(self.kind))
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
            && self.flags <= if self.kind == 80 { 11 } else { 3 }
            && (self.flags & 2 == 0 || self.kind == 80)
            && self.hurt_ticks <= 20
            && self.owner_key.is_none_or(|key| key[0] <= 1)
            && self.id >= (1u64 << 63)
            && matches!(self.kind, 0 | 10..=27 | 32..=48 | 65 | 66 | 68 | 69 | 77 | 80..=82 | 84 | 85 | 86 | 90 | 94 | 96..=98)
            && self
                .position
                .iter()
                .all(|p| p.is_finite() && p.abs() <= 30_000_000.0)
            && (-16.0..=144.0).contains(&self.position[1])
            && self.motion.iter().all(|p| p.is_finite() && p.abs() <= 4.0)
            && self.health <= 200
            && aetheris_items::health::valid(self.health, self.health_debt)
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
/// Cota de componentes com temporizadores/saída analógica por mundo.
pub const MAX_CIRCUITS: usize = 8192;
/// Estado finito de componente; coordenadas pertencem ao mesmo journal do terreno.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredCircuit {
    /// Coordenadas globais.
    pub position: [i32; 3],
    /// Família do bloco (estados ligado/desligado compartilham família).
    pub family: u8,
    /// Saída analógica atual.
    pub output: u8,
    /// Saída agendada.
    pub pending: u8,
    /// Atraso restante em ticks carregados.
    pub ticks: u16,
    /// Borda de entrada/estado auxiliar.
    pub input: u8,
    /// Idades das últimas comutações; janela móvel de 60 ticks, até oito eventos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub switch_ages: Vec<u8>,
    /// Pausa por burnout da tocha.
    pub burnout: u16,
}
impl StoredCircuit {
    fn valid(&self) -> bool {
        (1..128).contains(&self.position[1])
            && self.position[0].unsigned_abs() <= 30_000_000
            && self.position[2].unsigned_abs() <= 30_000_000
            && matches!(self.family,25|64|69|71|75|77|93|96|107|123|131|143|149|151|167|178|183..=187|193..=197)
            && self.output <= 15
            && self.pending <= 15
            && self.input <= if self.family == 25 { 24 } else { 15 }
            && self.ticks <= 160
            && self.switch_ages.len() <= 8
            && self.switch_ages.iter().all(|age| *age <= 60)
            && self.burnout <= 160
    }
}
/// Snapshot inteiro para troca atômica, sem consultas de disco no tick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SimulationSnapshot {
    /// Historical NPCs, machines and plugin data, protected by AESM0011.
    #[serde(default, skip_serializing_if = "crate::LegacyState::is_empty")]
    pub legacy: crate::LegacyState,
    /// Placas migradas; AESM0010 preserva seu texto ao reiniciar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub signs: Vec<StoredSign>,
    /// Prazos históricos; AESM0010 impede leitores antigos de descartá-los.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scheduled_ticks: Vec<ScheduledBlockTick>,
    /// Fechamento de portas por IA, preservado no mesmo journal; máximo 256.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mob_doors: Vec<MobDoorClose>,
    /// Livros e mapas do mundo, ausentes nos formatos anteriores.
    #[serde(default, skip_serializing_if = "crate::Documents::is_empty")]
    pub documents: crate::Documents,
    /// Ordered normal block callbacks not yet completed at the checkpoint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub block_updates: Vec<[i32; 3]>,
    /// Random stream for fire decisions and 30..40 tick delays; absent in older snapshots.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fluid_random: Option<u64>,
    /// Decisões de fluido/fogo aguardando seu prazo.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fluid_ticks: Vec<StoredFluidTick>,
    /// Cursos de pistão que ainda precisam de meio-passos.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pistons: Vec<StoredPistonMotion>,
    /// Temporizadores/saídas; snapshots antigos iniciam vazios.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub circuits: Vec<StoredCircuit>,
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
            legacy: Default::default(),
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            mob_doors: Vec::new(),
            documents: Default::default(),
            block_updates: Vec::new(),
            fluid_random: None,
            fluid_ticks: Vec::new(),
            pistons: Vec::new(),
            circuits: Vec::new(),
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
        let mut circuits = std::collections::BTreeSet::new();
        let mut fluids = std::collections::BTreeSet::new();
        let mut piston_bases = std::collections::BTreeSet::new();
        let mut moving_targets = std::collections::BTreeSet::new();
        let mut passengers = std::collections::BTreeSet::new();
        self.legacy.valid()
            && self
                .legacy
                .map_ids
                .values()
                .all(|id| self.documents.maps.iter().any(|m| m.id == *id))
            && self
                .legacy
                .npcs
                .iter()
                .flat_map(|n| n.equipment.iter().chain(&n.inventory))
                .all(|i| self.documents.contains(i.properties))
            && self
                .legacy
                .npcs
                .iter()
                .all(|n| !self.entities.iter().any(|e| e.id == n.id))
            && self.signs.len() <= 4096
            && self.signs.iter().all(StoredSign::valid)
            && self
                .signs
                .iter()
                .map(|s| s.position)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.signs.len()
            && self.scheduled_ticks.len() <= 8192
            && self.scheduled_ticks.iter().all(|t| t.valid())
            && self
                .scheduled_ticks
                .iter()
                .map(|t| t.position)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.scheduled_ticks.len()
            && self.mob_doors.len() <= 256
            && self.mob_doors.iter().all(MobDoorClose::valid)
            && self
                .mob_doors
                .iter()
                .map(|d| d.position)
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.mob_doors.len()
            && self.documents.valid()
            && self
                .players
                .iter()
                .filter_map(|p| p.station.as_ref())
                .flat_map(|s| &s.items)
                .all(|i| self.documents.contains(i.properties))
            && self.entities.iter().all(|e| {
                self.documents.contains(e.item.properties)
                    && e.armor
                        .iter()
                        .all(|i| self.documents.contains(i.properties))
                    && e.vehicle.as_ref().is_none_or(|v| {
                        v.items
                            .iter()
                            .all(|i| self.documents.contains(i.properties))
                    })
                    && e.mob
                        .as_ref()
                        .and_then(|m| m.equipment.as_ref())
                        .is_none_or(|eq| {
                            eq.items()
                                .iter()
                                .all(|i| self.documents.contains(i.properties))
                                && eq
                                    .chest
                                    .is_none_or(|i| self.documents.contains(i.properties))
                        })
            })
            && self.block_updates.len() <= 65536
            && self.block_updates.iter().all(|p| valid_cell(*p))
            && self
                .block_updates
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.block_updates.len()
            && self.fluid_random.is_none_or(|v| v != 0)
            && self.fluid_ticks.len() <= 8192
            && self.fluid_ticks.iter().all(|f| {
                f.kind <= 2
                    && f.ticks <= if f.kind == 2 { 40 } else { 30 }
                    && valid_cell(f.position)
                    && fluids.insert((f.kind, f.position))
            })
            && self.pistons.len() <= 64
            && self.pistons.iter().all(|m| {
                let mut positions = std::collections::BTreeSet::new();
                let mut origins = std::collections::BTreeSet::new();
                let direction = match m.facing {
                    0 => [0, -1, 0],
                    1 => [0, 1, 0],
                    2 => [0, 0, -1],
                    3 => [0, 0, 1],
                    4 => [-1, 0, 0],
                    _ => [1, 0, 0],
                };
                valid_cell(m.base)
                    && m.facing <= 5
                    && m.progress <= 1
                    && piston_bases.insert(m.base)
                    && m.blocks.len() <= 13
                    && m.blocks.iter().all(|b| {
                        valid_cell(b.from)
                            && valid_cell(b.to)
                            && b.block[0] != 0
                            && b.block[1] <= 15
                            && positions.insert(b.to)
                            && origins.insert(b.from)
                            && moving_targets.insert(b.to)
                            && (0..3).all(|i| {
                                b.to[i] - b.from[i]
                                    == direction[i] * if m.extending { 1 } else { -1 }
                            })
                            && (0..3)
                                .map(|i| (i64::from(b.from[i]) - i64::from(b.to[i])).abs())
                                .sum::<i64>()
                                == 1
                    })
            })
            && self.circuits.len() <= MAX_CIRCUITS
            && self
                .circuits
                .iter()
                .all(|c| c.valid() && circuits.insert(c.position))
            && self.weather.is_none_or(StoredWeather::valid)
            && self.time < 24000
            && self.entities.len() <= MAX_ENTITIES
            && self.players.len() <= 8192
            && self.entities.iter().all(|e| e.valid() && ids.insert(e.id))
            && self.historical_links_valid()
            && self.legacy.entities.iter().all(|e| {
                e.variant.is_none_or(|v| {
                    self.entities.iter().any(|entity| {
                        entity.id == e.id
                            && match entity.kind {
                                15 => v <= 4,
                                18 => v <= 5,
                                _ => false,
                            }
                    })
                })
            })
            && self.entities.iter().all(|e| {
                e.vehicle.as_ref().is_none_or(|v| {
                    v.passenger.is_none_or(|id| {
                        matches!(e.kind, 84 | 90)
                            && id != e.id
                            && passengers.insert(id)
                            && self
                                .entities
                                .iter()
                                .any(|m| m.id == id && matches!(m.kind, 10..=27 | 32..=48))
                    })
                })
            })
            && self.players.iter().all(|p| {
                let mut effects = std::collections::BTreeSet::new();
                p.key[0] <= 1
                    && p.station.as_ref().is_none_or(StationInventory::valid)
                    && keys.insert(p.key)
                    && p.experience <= 1_000_000
                    && p.absorption <= 20
                    && aetheris_items::health::valid(p.absorption, p.absorption_debt)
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
    fn requires_v5(&self) -> bool {
        !self.block_updates.is_empty()
            || self.fluid_random.is_some()
            || !self.fluid_ticks.is_empty()
            || !self.pistons.is_empty()
            || self.entities.iter().any(|e| e.vehicle.is_some())
    }
    fn requires_v4(&self) -> bool {
        !self.circuits.is_empty()
            || self.entities.iter().any(|e| e.flags & 2 != 0)
            || self.entities.iter().any(|e| {
                e.armor.iter().any(|i| i.id != 0)
                    || matches!(e.kind, 65 | 68 | 84 | 90 | 94 | 96..=98)
            })
    }
    // As duas frentes antigas usaram 4/5 com extensões distintas. O leitor
    // identifica requisitos pelo payload; combinações novas são exclusivas de 7.
    fn mob_version(&self) -> u8 {
        if !self.mob_doors.is_empty()
            || self.entities.iter().any(|e| {
                e.mob.as_ref().is_some_and(|m| {
                    m.carried.is_some() || m.villager.is_some() || m.door_break.is_some()
                })
            })
        {
            return 8;
        }
        if self
            .entities
            .iter()
            .any(|e| e.mob.as_ref().is_some_and(|m| m.equipment.is_some()))
        {
            6
        } else if self.entities.iter().any(|e| {
            e.kind == 85
                || e.mob
                    .as_ref()
                    .is_some_and(|m| m.saddled.is_some() || m.attack.is_some() || m.temper > 0)
        }) {
            5
        } else if self.entities.iter().any(|e| e.mob.is_some()) {
            4
        } else {
            0
        }
    }
    fn historical_links_valid(&self) -> bool {
        let mut carriers = std::collections::BTreeSet::new();
        let vehicle_passengers: std::collections::BTreeSet<_> = self
            .entities
            .iter()
            .filter_map(|e| e.vehicle.as_ref()?.passenger)
            .collect();
        for link in &self.legacy.entities {
            if let Some(carrier) = link.riding {
                if !carriers.insert(carrier)
                    || vehicle_passengers.contains(&link.id)
                    || !self
                        .entities
                        .iter()
                        .any(|e| e.id == link.id && matches!(e.kind,10..=27|32..=48))
                    || !self
                        .entities
                        .iter()
                        .any(|e| e.id == carrier && matches!(e.kind,10..=27|32..=48))
                {
                    return false;
                }
                let mut seen = std::collections::BTreeSet::from([link.id]);
                let mut at = Some(carrier);
                let mut depth = 0;
                while let Some(id) = at {
                    depth += 1;
                    if depth > 16 || !seen.insert(id) {
                        return false;
                    }
                    at = self
                        .legacy
                        .entities
                        .iter()
                        .find(|e| e.id == id)
                        .and_then(|e| e.riding);
                }
            }
        }
        true
    }
    fn requires_v14(&self) -> bool {
        self.documents.maps.iter().any(|m| m.dimension.is_some())
            || self.entities.iter().any(|e| e.portal_cooldown > 0)
    }
    fn requires_v13(&self) -> bool {
        self.entities
            .iter()
            .any(|e| e.owner == 0 && e.owner_key.is_some())
            || self.documents.maps.iter().any(|m| m.locked)
            || self
                .legacy
                .entities
                .iter()
                .any(|e| e.variant.is_some() || e.riding.is_some())
            || self.entities.iter().any(|e| {
                e.mob.as_ref().is_some_and(|m| {
                    m.cure_ticks > 0
                        || m.fishing_pull_ticks > 0
                        || (e.kind == 44 && m.villager.is_some())
                })
            })
    }
    fn requires_v12(&self) -> bool {
        !self.legacy.nbt_records.is_empty()
            || !self.documents.item_nbt.is_empty()
            || !self.legacy.tiles.is_empty()
            || self
                .entities
                .iter()
                .any(|e| e.kind == 66 || e.experience.is_some())
    }
    fn requires_v11(&self) -> bool {
        !self.legacy.is_empty()
            || self.entities.iter().any(|e| {
                e.item.properties.opaque_len > 0
                    || e.armor.iter().any(|i| i.properties.opaque_len > 0)
                    || e.vehicle
                        .as_ref()
                        .is_some_and(|v| v.items.iter().any(|i| i.properties.opaque_len > 0))
                    || e.mob
                        .as_ref()
                        .and_then(|m| m.equipment.as_ref())
                        .is_some_and(|eq| {
                            eq.items().iter().any(|i| i.properties.opaque_len > 0)
                                || eq.chest.is_some_and(|i| i.properties.opaque_len > 0)
                        })
            })
            || self
                .players
                .iter()
                .filter_map(|p| p.station.as_ref())
                .any(|s| s.items.iter().any(|i| i.properties.opaque_len > 0))
    }
    fn mixed_extensions(&self) -> bool {
        // SmallFireball 94 existia nas duas frentes: sua presença sozinha não
        // identifica redstone nem pode invalidar um mundo local antigo com blaze.
        self.mob_version() > 0
            && (self.requires_v5()
                || !self.circuits.is_empty()
                || self.entities.iter().any(|e| {
                    e.flags & 2 != 0
                        || !armor_empty(&e.armor)
                        || matches!(e.kind, 65 | 68 | 84 | 90 | 96..=98)
                }))
    }
    fn requires_v2(&self) -> bool {
        self.entities.iter().any(|e| e.item.name != [0; 32])
            || self.players.iter().any(|p| p.station.is_some())
    }
    fn requires_v10(&self) -> bool {
        self.mob_version() == 8 || !self.signs.is_empty() || !self.scheduled_ticks.is_empty()
    }
    fn requires_v8(&self) -> bool {
        self.players.iter().any(|p| {
            p.enchanting_seed != 0
                || p.station
                    .as_ref()
                    .is_some_and(|s| s.items.iter().any(|i| i.repair_cost > 0))
        }) || self.entities.iter().any(|e| {
            e.kind == 77
                || (e.kind == 80 && e.flags > 3)
                || e.item.repair_cost > 0
                || e.armor.iter().any(|i| i.repair_cost > 0)
                || e.vehicle
                    .as_ref()
                    .is_some_and(|v| v.items.iter().any(|i| i.repair_cost > 0))
                || e.mob
                    .as_ref()
                    .and_then(|m| m.equipment.as_ref())
                    .is_some_and(|eq| {
                        eq.items().iter().any(|i| i.repair_cost > 0)
                            || eq.chest.is_some_and(|i| i.repair_cost > 0)
                    })
        })
    }
    fn requires_v9(&self) -> bool {
        !self.documents.is_empty()
            || self.players.iter().any(|p| {
                p.station
                    .as_ref()
                    .is_some_and(|s| s.items.iter().any(|i| i.properties != Default::default()))
            })
            || self.entities.iter().any(|e| {
                e.item.properties != Default::default()
                    || e.armor.iter().any(|i| i.properties != Default::default())
                    || e.vehicle
                        .as_ref()
                        .is_some_and(|v| v.items.iter().any(|i| i.properties != Default::default()))
                    || e.mob
                        .as_ref()
                        .and_then(|m| m.equipment.as_ref())
                        .is_some_and(|eq| {
                            eq.items()
                                .iter()
                                .any(|i| i.properties != Default::default())
                                || eq.chest.is_some_and(|i| i.properties != Default::default())
                        })
            })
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
        let mut bytes = if self
            .entities
            .iter()
            .any(|e| e.health_debt != 0 || e.mob.as_ref().is_some_and(|m| m.resting))
            || self.players.iter().any(|p| p.absorption_debt != 0)
        {
            b"AESM0015".to_vec()
        } else if self.requires_v14() {
            b"AESM0014".to_vec()
        } else if self.requires_v13() {
            b"AESM0013".to_vec()
        } else if self.requires_v12() {
            b"AESM0012".to_vec()
        } else if self.requires_v11() {
            b"AESM0011".to_vec()
        } else if self.requires_v10() {
            b"AESM0010".to_vec()
        } else if self.requires_v9() {
            b"AESM0009".to_vec()
        } else if self.requires_v8() {
            b"AESM0008".to_vec()
        } else if self.mob_version() > 0 {
            b"AESM0007".to_vec()
        } else if self.requires_v5() {
            b"AESM0005".to_vec()
        } else if self.requires_v4() {
            b"AESM0004".to_vec()
        } else if self.weather.is_some() {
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
                && &bytes[..8] != b"AESM0003"
                && &bytes[..8] != b"AESM0004"
                && &bytes[..8] != b"AESM0005"
                && &bytes[..8] != b"AESM0006"
                && &bytes[..8] != b"AESM0007"
                && &bytes[..8] != b"AESM0008"
                && &bytes[..8] != b"AESM0009"
                && &bytes[..8] != b"AESM0010"
                && &bytes[..8] != b"AESM0011"
                && &bytes[..8] != b"AESM0012"
                && &bytes[..8] != b"AESM0013"
                && &bytes[..8] != b"AESM0014"
                && &bytes[..8] != b"AESM0015")
            || u32::from_be_bytes(bytes[8..12].try_into().expect("tamanho")) as usize
                != bytes.len() - 16
            || crc32fast::hash(&bytes[..bytes.len() - 4])
                != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("crc"))
        {
            return Err(StorageError::Simulation);
        }
        let state: Self = serde_json::from_slice(&bytes[12..bytes.len() - 4])
            .map_err(|_| StorageError::Simulation)?;
        let version = (bytes[6] - b'0') * 10 + (bytes[7] - b'0');
        let minimum = state
            .mob_version()
            .max(
                if state.scheduled_ticks.is_empty() && state.signs.is_empty() {
                    0
                } else {
                    9
                },
            )
            .max(if state.requires_v9() { 9 } else { 0 })
            .max(if state.requires_v8() { 8 } else { 0 })
            .max(if state.requires_v5() { 5 } else { 0 })
            .max(if state.requires_v4() { 4 } else { 0 })
            .max(if state.weather.is_some() { 3 } else { 0 })
            .max(if state.requires_v2() { 2 } else { 1 });
        // Formatos privados 8/9 eram ecologia/placas. Formatos publicados 8/9
        // são encantamentos/documentos. Somente 10 representa ambos sem ambiguidade.
        let mixed_v10 = state.requires_v10() && (state.requires_v8() || state.requires_v9());
        if !state.valid()
            || ((state
                .entities
                .iter()
                .any(|e| e.health_debt != 0 || e.mob.as_ref().is_some_and(|m| m.resting))
                || state.players.iter().any(|p| p.absorption_debt != 0))
                && version < 15)
            || (state.requires_v14() && version < 14)
            || version < minimum
            || (state.requires_v13() && version < 13)
            || (state.requires_v12() && version < 12)
            || (state.requires_v11() && version < 11)
            || (state.mixed_extensions() && version < 7)
            || (mixed_v10 && version < 10)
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
    fn dimensional_map_origin_cannot_be_downgraded_or_forged() {
        let mut state = SimulationSnapshot::default();
        state.documents.maps.push(crate::MapDocument {
            dimension: Some(1),
            locked: false,
            id: 42,
            center: [0, 0],
            scale: 0,
            pixels: vec![0; 16384],
            cursor: 0,
        });
        let bytes = state.encode().unwrap();
        assert_eq!(&bytes[..8], b"AESM0014");
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        let mut downgraded = bytes;
        downgraded[..8].copy_from_slice(b"AESM0013");
        let n = downgraded.len() - 4;
        let crc = crc32fast::hash(&downgraded[..n]);
        downgraded[n..].copy_from_slice(&crc.to_be_bytes());
        assert!(SimulationSnapshot::decode(&downgraded).is_err());
        state.documents.maps[0].dimension = Some(2);
        assert!(state.encode().is_err());
    }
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
            enchanting_seed: 0,
            key: [0; 17],
            effects: Vec::new(),
            experience: 0,
            absorption: 0,
            absorption_debt: 0,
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
            health_debt: 0,
            id: 1 << 63,
            kind: 0,
            position: [0.5, 4.0, 0.5],
            motion: [0.0; 3],
            health: 0,
            age: 0,
            item: StoredItem {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 264,
                count: 1,
                data: 0,
            },
            experience: None,
            owner: 0,
            portal_cooldown: 0,
            owner_key: None,
            delay: 10,
            hurt_ticks: 0,
            effects: Vec::new(),
            fire_ticks: 0,
            flags: 0,
            animal: None,
            armor: Default::default(),
            vehicle: None,
            mob: None,
        };
        let mut state = SimulationSnapshot {
            legacy: Default::default(),
            signs: Vec::new(),
            scheduled_ticks: Vec::new(),
            mob_doors: Vec::new(),
            documents: Default::default(),
            block_updates: Vec::new(),
            fluid_random: None,
            fluid_ticks: Vec::new(),
            pistons: Vec::new(),
            circuits: vec![],
            weather: None,
            time: 6000,
            entities: vec![entity.clone()],
            players: vec![],
        };
        let bytes = state.encode().unwrap();
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        assert!(!String::from_utf8_lossy(&bytes).contains("\"animal\""));
        let mut cure = state.clone();
        cure.entities[0].kind = 44;
        cure.entities[0].item = StoredItem::default();
        cure.entities[0].mob = Some(MobState {
            cure_ticks: 6000,
            ..Default::default()
        });
        let current = cure.encode().unwrap();
        assert_eq!(&current[..8], b"AESM0013");
        assert_eq!(SimulationSnapshot::decode(&current).unwrap(), cure);
        for old in [b"AESM0010", b"AESM0011", b"AESM0012"] {
            let mut bytes = current.clone();
            bytes[..8].copy_from_slice(old);
            let n = bytes.len() - 4;
            let crc = crc32fast::hash(&bytes[..n]);
            bytes[n..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&bytes).is_err());
        }
        cure.entities[0].kind = 15;
        assert!(!cure.valid());
        let mob = cure.entities[0].mob.as_mut().unwrap();
        mob.cure_ticks = 0;
        mob.fishing_pull_ticks = 8;
        let pulled = cure.encode().unwrap();
        assert_eq!(&pulled[..8], b"AESM0013");
        assert_eq!(SimulationSnapshot::decode(&pulled).unwrap(), cure);
        cure.entities[0].mob.as_mut().unwrap().fishing_pull_ticks = 9;
        assert!(!cure.valid());
        let mut with_mob = state.clone();
        with_mob.entities[0].kind = 14;
        with_mob.entities[0].mob = Some(MobState {
            companion: Some(CompanionState {
                owner: [0; 17],
                sitting: true,
                collar: 14,
                cat_type: 0,
            }),
            ..Default::default()
        });
        with_mob.weather = Some(StoredWeather {
            kind: 0,
            remaining_ticks: 100,
        });
        let mob_bytes = with_mob.encode().unwrap();
        assert_eq!(&mob_bytes[..8], b"AESM0007");
        assert_eq!(SimulationSnapshot::decode(&mob_bytes).unwrap(), with_mob);
        for version in [b"AESM0001", b"AESM0002", b"AESM0003"] {
            let mut bad = mob_bytes.clone();
            bad[..8].copy_from_slice(version);
            let len = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..len]);
            bad[len..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&bad).is_err());
        }
        for kind in [12, 43, 85, 94] {
            let mut v5 = state.clone();
            v5.entities[0].kind = kind;
            v5.entities[0].item = StoredItem::default();
            if kind == 12 {
                v5.entities[0].mob = Some(MobState {
                    saddled: Some(true),
                    ..Default::default()
                });
            }
            if kind == 43 {
                v5.entities[0].mob = Some(MobState {
                    attack: Some(MobAttackState { phase: 3, drink: 0 }),
                    ..Default::default()
                });
            }
            let bytes = v5.encode().unwrap();
            assert_eq!(
                &bytes[..8],
                if kind == 94 { b"AESM0004" } else { b"AESM0007" }
            );
            assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), v5);
            for version in [b"AESM0001", b"AESM0002", b"AESM0003", b"AESM0004"] {
                let mut downgraded = bytes.clone();
                downgraded[..8].copy_from_slice(version);
                let end = downgraded.len() - 4;
                let crc = crc32fast::hash(&downgraded[..end]);
                downgraded[end..].copy_from_slice(&crc.to_be_bytes());
                if kind == 94 && version == b"AESM0004" {
                    // Fire-charge sem MobState já existia em 462b5e7/v4.
                    assert_eq!(SimulationSnapshot::decode(&downgraded).unwrap(), v5);
                } else {
                    assert!(SimulationSnapshot::decode(&downgraded).is_err());
                }
            }
        }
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
            enchanting_seed: 0,
            key: [0; 17],
            effects: vec![StoredEffect {
                id: 19,
                amplifier: 0,
                ticks: 100,
            }],
            experience: 0,
            absorption: 0,
            absorption_debt: 0,
            fire_ticks: 0,
            station: None,
        });
        assert!(state.valid());
        let duplicate = state.players[0].effects[0];
        state.players[0].effects.push(duplicate);
        assert!(!state.valid());
    }
}
#[cfg(test)]
mod redstone_tests {
    use super::*;
    #[test]
    fn redstone_snapshot_requires_v4_and_rejects_downgrade_even_with_valid_crc() {
        let state = SimulationSnapshot {
            circuits: vec![StoredCircuit {
                position: [2, 4, 3],
                family: 93,
                output: 15,
                pending: 0,
                ticks: 7,
                ..Default::default()
            }],
            ..Default::default()
        };
        let bytes = state.encode().unwrap();
        assert_eq!(&bytes[..8], b"AESM0004");
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        for header in [b"AESM0001", b"AESM0002", b"AESM0003"] {
            let mut bad = bytes.clone();
            bad[..8].copy_from_slice(header);
            let n = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..n]);
            bad[n..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&bad).is_err());
        }
    }
    #[test]
    fn circuit_duplicates_invalid_power_timers_and_unknown_families_are_refused() {
        let good = StoredCircuit {
            position: [2, 4, 3],
            family: 149,
            output: 7,
            pending: 13,
            ticks: 2,
            ..Default::default()
        };
        let mut state = SimulationSnapshot {
            circuits: vec![good.clone()],
            ..Default::default()
        };
        assert!(state.valid());
        state.circuits.push(good.clone());
        assert!(!state.valid());
        state.circuits = vec![StoredCircuit {
            ticks: 161,
            ..good.clone()
        }];
        assert!(!state.valid());
        state.circuits = vec![StoredCircuit {
            output: 16,
            ..good.clone()
        }];
        assert!(!state.valid());
        state.circuits = vec![StoredCircuit {
            family: 250,
            ..good
        }];
        assert!(!state.valid());
        assert!(
            SimulationSnapshot::default()
                .encode()
                .unwrap()
                .starts_with(b"AESM0001")
        );
    }
}

#[cfg(test)]
mod v5_tests {
    use super::*;
    fn state() -> SimulationSnapshot {
        SimulationSnapshot {
            fluid_ticks: vec![StoredFluidTick {
                kind: 1,
                position: [2, 4, 3],
                ticks: 29,
            }],
            pistons: vec![StoredPistonMotion {
                base: [2, 4, 4],
                facing: 5,
                extending: true,
                progress: 1,
                blocks: vec![StoredMovingBlock {
                    from: [3, 4, 4],
                    to: [4, 4, 4],
                    block: [1, 0],
                }],
            }],
            ..Default::default()
        }
    }
    #[test]
    fn v5_relative_fluid_and_motion_state_roundtrip_rejects_crc_valid_downgrades() {
        let state = state();
        let bytes = state.encode().unwrap();
        assert_eq!(&bytes[..8], b"AESM0005");
        assert_eq!(SimulationSnapshot::decode(&bytes).unwrap(), state);
        for header in [b"AESM0001", b"AESM0002", b"AESM0003", b"AESM0004"] {
            let mut bad = bytes.clone();
            bad[..8].copy_from_slice(header);
            let n = bad.len() - 4;
            let crc = crc32fast::hash(&bad[..n]);
            bad[n..].copy_from_slice(&crc.to_be_bytes());
            assert!(SimulationSnapshot::decode(&bad).is_err());
        }
        for i in [12, bytes.len() - 1] {
            let mut bad = bytes.clone();
            bad[i] ^= 1;
            assert!(SimulationSnapshot::decode(&bad).is_err());
        }
    }
    #[test]
    fn v5_rejects_duplicate_timers_impossible_motion_and_unknown_passengers() {
        let mut s = state();
        s.fluid_ticks.push(s.fluid_ticks[0]);
        assert!(!s.valid());
        let mut s = state();
        s.pistons[0].blocks[0].to = [3, 5, 4];
        assert!(!s.valid());
        let mut s = state();
        s.pistons[0].progress = 2;
        assert!(!s.valid());
        let mut s = state();
        s.fluid_ticks[0].ticks = 31;
        assert!(!s.valid());
        for kind in [84, 90, 96, 97, 98] {
            let mut v = VehicleState::new(kind).unwrap();
            assert!(v.valid(kind));
            v.items.push(StoredItem::default());
            assert!(!v.valid(kind));
        }
    }
}

#[cfg(test)]
mod parity_persistence_tests {
    use super::*;
    #[test]
    fn normal_order_fire_jitter_and_random_stream_share_the_validated_journal() {
        let mut state = SimulationSnapshot {
            block_updates: vec![[5, 5, 5], [5, 4, 5], [5, 6, 5]],
            fluid_random: Some(12345),
            fluid_ticks: vec![StoredFluidTick {
                kind: 2,
                position: [5, 5, 5],
                ticks: 40,
            }],
            ..Default::default()
        };
        assert_eq!(
            SimulationSnapshot::decode(&state.encode().unwrap()).unwrap(),
            state
        );
        state.block_updates.push([5, 5, 5]);
        assert!(!state.valid());
        state.block_updates.pop();
        state.fluid_random = Some(0);
        assert!(!state.valid());
        state.fluid_random = Some(12345);
        state.fluid_ticks[0].ticks = 41;
        assert!(!state.valid());
        state.fluid_ticks[0].ticks = 40;
        state.fluid_ticks[0].kind = 1;
        assert!(!state.valid());
        let mut boat = VehicleState::new(90).unwrap();
        boat.fall_distance = 12.5;
        assert!(boat.valid(90));
        boat.fall_distance = f32::NAN;
        assert!(!boat.valid(90));
        let old = r#"{"items":[],"yaw":0.0,"damage":0,"passenger":null}"#;
        assert_eq!(
            serde_json::from_str::<VehicleState>(old)
                .unwrap()
                .fall_distance,
            0.0
        );
    }
}

fn zero_u16(value: &u16) -> bool {
    *value == 0
}
