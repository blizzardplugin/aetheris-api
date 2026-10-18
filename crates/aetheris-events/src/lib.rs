//! Eventos tipados síncronos, ordenados e com propriedade explícita.
use aetheris_plugin_api::PluginId;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    time::{Duration, Instant},
};
/// Proposta climática somente leitura; somente cancelamento altera a decisão.
#[derive(Debug)]
pub struct WeatherChangeEvent {
    proposal: aetheris_plugin_api::GameplayEvent<'static>,
    /// Impede mudança e sincronização do estado proposto.
    pub cancelled: bool,
}
impl WeatherChangeEvent {
    /// Recebe uma proposta climática validada pelo proprietário.
    pub fn new(proposal: aetheris_plugin_api::GameplayEvent<'static>) -> Option<Self> {
        if !matches!(
            proposal,
            aetheris_plugin_api::GameplayEvent::WeatherChange { .. }
        ) || proposal.payload().is_err()
        {
            return None;
        }
        Some(Self {
            proposal,
            cancelled: false,
        })
    }
    /// Snapshot sem setters para clima/duração.
    pub fn proposal(&self) -> aetheris_plugin_api::GameplayEvent<'static> {
        self.proposal
    }
}
impl Event for WeatherChangeEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Tipo de interação com animal decidido pelo host, sem confiar em item do pacote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityInteraction {
    /// Alimento para crescimento/reprodução.
    Feed,
    /// Balde de leite de vaca ou coguvaca adulta.
    Milk,
    /// Ensopado coletado com tigela em coguvaca adulta.
    Stew,
    /// Embarque em veículo.
    Ride,
    /// Abertura de inventário embarcado.
    OpenVehicle,
    /// Desembarque voluntário.
    LeaveVehicle,
    /// Tentativa de domesticação; só o host escolhe o resultado.
    Tame,
    /// Recuperação de vida por alimento.
    Heal,
    /// Alternância entre sentado e seguindo o proprietário.
    Sit,
    /// Coloração de lã ou coleira.
    Dye,
    /// Tosa de ovelha/coguvaca adulta.
    Shear,
    /// Equipar sela com custódia persistente.
    Saddle,
    /// Montar animal adulto disponível.
    Mount,
    /// Abrir interface ou alterar equipamento de equino.
    Equipment,
    /// Fixar baú de carga em burro/mula adulto.
    Chest,
    /// Início da conversão de zumbi-aldeão por maçã dourada.
    Cure,
    /// Recolhimento de anzol preso a uma entidade.
    FishingPull,
}
/// Nome legado preservado para plugins nativos existentes.
pub type AnimalInteraction = EntityInteraction;
/// Texto de placa proposto pelo cliente e revalidado após os listeners.
#[derive(Debug)]
pub struct SignChangeEvent {
    /// Conexão que colocou a placa.
    pub player: u64,
    /// Posição autoritativa da placa.
    pub position: [i32; 3],
    /// Quatro linhas limitadas; plugins nativos podem substituir o texto.
    pub lines: [String; 4],
    /// Veto preserva o texto anterior.
    pub cancelled: bool,
}
impl Event for SignChangeEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Interação antes de alterar animal/inventário; só o cancelamento modifica a decisão.
#[derive(Debug)]
pub struct EntityInteractEvent {
    /// Conexão corrente.
    pub player: u64,
    /// EID do animal.
    pub entity: u64,
    /// Operação validada pelo host.
    pub interaction: AnimalInteraction,
    /// Veto síncrono.
    pub cancelled: bool,
}
impl Event for EntityInteractEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Coleta física por criatura; não inventa um jogador para autorizar a ação.
#[derive(Debug)]
pub struct EntityItemPickupEvent {
    /// EID do coletor.
    pub collector: u64,
    /// EID da pilha física.
    pub item_entity: u64,
    /// Quantidade a transferir; imutável para a decisão do host.
    pub count: u8,
    /// Cancela sem consumir a pilha.
    pub cancelled: bool,
}
impl Event for EntityItemPickupEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Nascimento antes de criar EID ou alterar os pais; não é um evento de jogador fictício.
#[derive(Debug)]
pub struct EntityBreedEvent {
    /// EIDs dos dois pais em ordem crescente.
    pub parents: [u64; 2],
    /// Tipo histórico do filhote, decidido pelo host.
    pub kind: u8,
    /// Veto síncrono.
    pub cancelled: bool,
}
impl Event for EntityBreedEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Inventário embarcado antes de qualquer alteração de slots.
#[derive(Debug)]
pub struct VehicleInventoryEvent {
    /// Handle opaco do mundo corrente.
    pub world: u64,
    /// Jogador, ausente em mecanismos automáticos.
    pub player: Option<u64>,
    /// EID real do veículo.
    pub entity: u64,
    /// Diferenças verificadas, sem setters guest.
    pub changes: Vec<aetheris_plugin_api::InventoryChange>,
    /// Impede toda a transferência.
    pub cancelled: bool,
}
impl Event for VehicleInventoryEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Decisão síncrona de um lote de inventário. Só cancelamento altera a decisão do owner.
#[derive(Debug)]
pub struct InventoryTransactionEvent {
    /// Handle da conexão corrente.
    pub player: u64,
    /// Origem da operação.
    pub action: aetheris_plugin_api::InventoryAction,
    /// Diferenças imutáveis pelo contrato de acesso.
    changes: Vec<aetheris_plugin_api::InventoryChange>,
    /// Impede o commit inteiro.
    pub cancelled: bool,
}
impl InventoryTransactionEvent {
    /// O proprietário fornece diferenças verificadas antes de consultar listeners.
    pub fn new(
        player: u64,
        action: aetheris_plugin_api::InventoryAction,
        changes: Vec<aetheris_plugin_api::InventoryChange>,
    ) -> Self {
        Self {
            player,
            action,
            changes,
            cancelled: false,
        }
    }
    /// Snapshots não concedem referências mutáveis aos slots reais.
    pub fn changes(&self) -> &[aetheris_plugin_api::InventoryChange] {
        &self.changes
    }
}
impl Event for InventoryTransactionEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Evento com cancelamento consultado por cada listener.
pub trait Event {
    /// Estado atual de cancelamento.
    fn cancelled(&self) -> bool {
        false
    }
}

/// Causas ambientais e ataques melee já simulados pelo servidor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageCause {
    /// Reflexo mágico de Espinhos; não inicia uma cadeia recursiva.
    Thorns {
        /// Entity that wore the reflecting armor.
        attacker: u64,
    },
    /// Comando administrativo autorizado.
    Command,
    /// Queda confirmada contra colisores residentes.
    Fall,
    /// Fome no nível normal, preservando ao menos um ponto de saúde.
    Starvation,
    /// Cabeça submersa após esgotar o oxigênio.
    Drowning,
    /// Efeito de veneno, wither ou dano instantâneo.
    Effect {
        /// ID histórico do efeito.
        effect: u8,
    },
    /// Ataque por mob persistente.
    MobAttack {
        /// EID do mob.
        attacker: u64,
    },
    /// Impacto de projétil validado pelo servidor.
    Projectile {
        /// EID do lançador, zero para ambiente.
        attacker: u64,
    },
    /// Explosão autoritativa de TNT/mecanismo.
    Explosion,
    /// Explosão de criatura/projétil, distinta de impacto direto para encantamentos.
    MobExplosion {
        /// EID da criatura/lançador; zero representa origem ambiental.
        attacker: u64,
    },
    /// Contato com fogo ou lava.
    Fire,
    /// Ataque melee validado; o handle identifica o agressor na conexão corrente.
    PlayerAttack {
        /// Handle da conexão do agressor, nunca uma referência de memória.
        attacker: u64,
    },
}
/// Dano antes de alterar saúde; falha de listener impede o dano.
#[derive(Debug)]
pub struct EntityDamageEvent {
    /// Handle da entidade, atualmente jogador.
    pub entity: u64,
    /// Dano solicitado; o simulador aplica o limite da causa antes da confirmação.
    pub amount: u8,
    /// Causa implementada.
    pub cause: DamageCause,
    /// Cancela o dano inteiro.
    pub cancelled: bool,
}
impl Event for EntityDamageEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Notificação síncrona de morte já confirmada; inventário é mantido nesta política.
#[derive(Debug)]
pub struct PlayerDeathEvent {
    /// Handle do jogador.
    pub player: u64,
}
impl Event for PlayerDeathEvent {}

/// Evento emitido uma vez por passo de simulação concluído.
#[derive(Debug)]
pub struct ServerTickEvent {
    /// Índice monotônico do tick.
    pub tick: u64,
}
impl Event for ServerTickEvent {}

/// Jogador entrou após a sequência de chunks/spawn ser enfileirada.
#[derive(Debug)]
pub struct PlayerJoinEvent {
    /// Handle interno escopado à instância, nunca ponteiro.
    pub player: u64,
    /// Nome validado pela política de login.
    pub name: String,
}
impl Event for PlayerJoinEvent {}
/// Cleanup de um jogador que havia entrado.
#[derive(Debug)]
pub struct PlayerQuitEvent {
    /// Handle interno escopado à instância.
    pub player: u64,
}
impl Event for PlayerQuitEvent {}
/// Chat síncrono; listener pode modificar mensagem ou cancelar envio.
#[derive(Debug)]
pub struct PlayerChatEvent {
    /// Handle interno.
    pub player: u64,
    /// Texto UTF-8 limitado.
    pub message: String,
    /// Impede broadcast.
    pub cancelled: bool,
}
impl Event for PlayerChatEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Movimento validado, antes de publicar a nova posição.
#[derive(Debug)]
pub struct PlayerMoveEvent {
    /// Handle interno.
    pub player: u64,
    /// Posição anterior de pés.
    pub from: aetheris_protocol::game::Position,
    /// Posição candidata, novamente validada após listeners.
    pub to: aetheris_protocol::game::Position,
    /// Mantém posição anterior e envia correção.
    pub cancelled: bool,
}
impl Event for PlayerMoveEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Pedido de quebra após verificação de alcance e estado do jogador.
#[derive(Debug)]
pub struct BlockBreakEvent {
    /// Handle interno.
    pub player: u64,
    /// Coordenadas globais.
    pub position: [i32; 3],
    /// Preserva bloco.
    pub cancelled: bool,
}
impl Event for BlockBreakEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Pedido de colocação antes da mutação autoritativa.
#[derive(Debug)]
pub struct BlockPlaceEvent {
    /// Handle interno.
    pub player: u64,
    /// Coordenadas globais.
    pub position: [i32; 3],
    /// ID legado validado.
    pub block: u8,
    /// Preserva estado anterior.
    pub cancelled: bool,
}
impl Event for BlockPlaceEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
/// Comando de jogador/console antes de executar callback.
#[derive(Debug)]
pub struct PlayerCommandEvent {
    /// Handle de jogador, zero para console de operador.
    pub player: u64,
    /// Linha de comando limitada.
    pub command: String,
    /// Impede execução.
    pub cancelled: bool,
}
impl Event for PlayerCommandEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Identificador de assinatura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListenerId(u64);
type Callback<E> = Box<dyn FnMut(&mut E) -> Result<(), String> + Send>;
struct Listener<E> {
    id: ListenerId,
    owner: PluginId,
    priority: i16,
    ignore_cancelled: bool,
    callback: Callback<E>,
}

/// Resultado por despacho, com erros contidos e tempo real medido.
#[derive(Debug, Default)]
pub struct DispatchReport {
    /// Listeners chamados.
    pub executed: usize,
    /// Falhas retornadas ou panics recuperáveis.
    pub failures: Vec<(PluginId, String)>,
    /// Duração do despacho síncrono.
    pub duration: Duration,
}

/// Gerenciador para um tipo de evento; não permite misturar payloads.
pub struct EventManager<E: Event> {
    listeners: Vec<Listener<E>>,
    next_id: u64,
    capacity: usize,
    per_owner: usize,
}

/// Cota de assinaturas atingida.
#[derive(Debug, thiserror::Error)]
#[error("limite de listeners atingido")]
pub struct ListenerLimit;

impl<E: Event> EventManager<E> {
    /// Define cotas globais e por proprietário.
    pub fn new(capacity: usize, per_owner: usize) -> Self {
        Self {
            listeners: Vec::new(),
            next_id: 0,
            capacity,
            per_owner,
        }
    }
    /// Registra callback. Prioridade menor executa antes; empates preservam registro.
    pub fn register(
        &mut self,
        owner: PluginId,
        priority: i16,
        ignore_cancelled: bool,
        callback: impl FnMut(&mut E) -> Result<(), String> + Send + 'static,
    ) -> Result<ListenerId, ListenerLimit> {
        if self.listeners.len() >= self.capacity
            || self.listeners.iter().filter(|l| l.owner == owner).count() >= self.per_owner
        {
            return Err(ListenerLimit);
        }
        let id = ListenerId(self.next_id);
        self.next_id = self.next_id.checked_add(1).ok_or(ListenerLimit)?;
        self.listeners.push(Listener {
            id,
            owner,
            priority,
            ignore_cancelled,
            callback: Box::new(callback),
        });
        self.listeners.sort_by_key(|l| (l.priority, l.id.0));
        Ok(id)
    }
    /// Remove uma assinatura específica.
    pub fn remove(&mut self, id: ListenerId) {
        self.listeners.retain(|l| l.id != id);
    }
    /// Remove todas as assinaturas de um plugin.
    pub fn remove_owner(&mut self, owner: PluginId) {
        self.listeners.retain(|l| l.owner != owner);
    }
    /// Despacha no thread autoritativo e remove listeners que falharem.
    pub fn dispatch(&mut self, event: &mut E) -> DispatchReport {
        let start = Instant::now();
        let mut report = DispatchReport::default();
        let mut failed = Vec::new();
        for l in &mut self.listeners {
            if event.cancelled() && l.ignore_cancelled {
                continue;
            }
            report.executed += 1;
            let error = match catch_unwind(AssertUnwindSafe(|| (l.callback)(event))) {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(e.chars().take(512).collect()),
                Err(_) => Some("panic no listener; assinatura removida".into()),
            };
            if let Some(e) = error {
                report.failures.push((l.owner, e));
                failed.push(l.id);
            }
        }
        self.listeners.retain(|l| !failed.contains(&l.id));
        report.duration = start.elapsed();
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Cancel {
        cancelled: bool,
        order: Vec<u8>,
    }
    impl Event for Cancel {
        fn cancelled(&self) -> bool {
            self.cancelled
        }
    }
    #[test]
    fn ordering_cancellation_failure_and_cleanup() {
        let mut bus = EventManager::new(4, 2);
        bus.register(PluginId(1), 2, false, |e: &mut Cancel| {
            e.order.push(2);
            Ok(())
        })
        .unwrap();
        bus.register(PluginId(2), 1, false, |e| {
            e.cancelled = true;
            e.order.push(1);
            Ok(())
        })
        .unwrap();
        bus.register(PluginId(2), 3, true, |_| panic!("must be skipped"))
            .unwrap();
        bus.register(PluginId(3), 4, false, |_| panic!("contained"))
            .unwrap();
        assert!(bus.register(PluginId(3), 5, false, |_| Ok(())).is_err());
        let mut event = Cancel {
            cancelled: false,
            order: vec![],
        };
        let result = bus.dispatch(&mut event);
        assert_eq!(event.order, vec![1, 2]);
        assert_eq!(result.failures.len(), 1);
        bus.remove_owner(PluginId(2));
        assert_eq!(bus.dispatch(&mut event).executed, 1);
    }
}

/// Lote de automação antes de alterar qualquer recipiente; falhas impedem o lote inteiro.
#[derive(Debug)]
pub struct WorldInventoryEvent {
    /// Diferenças imutáveis de slots.
    pub changes: Vec<aetheris_plugin_api::WorldInventoryChange>,
    /// Cancelamento monotônico.
    pub cancelled: bool,
}
impl Event for WorldInventoryEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Decisão agrícola antes da mutação conjunta; só cancelamento modifica a decisão.
#[derive(Debug)]
pub struct BlockUpdateEvent {
    /// Conexão causadora ou ausência no crescimento natural.
    pub player: Option<u64>,
    /// Origem decidida pelo host.
    pub cause: aetheris_plugin_api::block_updates::BlockUpdateCause,
    changes: Vec<aetheris_plugin_api::block_updates::BlockChange>,
    /// Veto de todo o lote.
    pub cancelled: bool,
}
impl BlockUpdateEvent {
    /// Constrói um snapshot validado pelo owner.
    pub fn new(
        player: Option<u64>,
        cause: aetheris_plugin_api::block_updates::BlockUpdateCause,
        changes: Vec<aetheris_plugin_api::block_updates::BlockChange>,
    ) -> Self {
        Self {
            player,
            cause,
            changes,
            cancelled: false,
        }
    }
    /// Diferenças somente leitura.
    pub fn changes(&self) -> &[aetheris_plugin_api::block_updates::BlockChange] {
        &self.changes
    }
}
impl Event for BlockUpdateEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Explosão global antes de qualquer efeito, inclusive quando só existe ar.
#[derive(Debug)]
pub struct ExplosionEvent {
    /// Handle opaco do mundo corrente.
    pub world: u64,
    /// Centro autoritativo.
    pub center: [f32; 3],
    /// Intensidade autoritativa; alterações de listeners não ampliam a explosão.
    pub strength: f32,
    /// Cancela terreno, itens, dano e impulso conjuntamente.
    pub cancelled: bool,
}
impl Event for ExplosionEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}

/// Viagem dimensional antes de confirmar custódia e alterar mundo.
#[derive(Debug)]
pub struct DimensionTravelEvent {
    /// Snapshot público idêntico ao recebido pelo WASM/Lua.
    pub proposal: aetheris_plugin_api::GameplayEvent<'static>,
    /// Impede a viagem; não autoriza substituição de destino.
    pub cancelled: bool,
}
impl Event for DimensionTravelEvent {
    fn cancelled(&self) -> bool {
        self.cancelled
    }
}
