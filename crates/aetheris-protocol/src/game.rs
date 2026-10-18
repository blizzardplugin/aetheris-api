//! Formatos fixos MCPE 84. Nenhum varint, subchunk ou resource-pack moderno.
/// Catálogo numérico legado comum ao gameplay e à migração.
pub mod catalog;
mod maps;
mod signs;
pub use maps::{MapMarker, item_frame, map_item_data};
mod enchantments;
mod item_documents;
pub use item_documents::resolve_item_documents;
/// Canonical additional item fields, validated exactly as incoming inventory proposals.
pub fn item_nbt_extensions(bytes: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    enchantments::decode(bytes)?;
    Ok(enchantments::partition(bytes).1)
}
mod entities;
use crate::ProtocolError;
use aetheris_raknet::{DecodeError, Reader};
pub use entities::*;
mod containers;
mod crafting;
pub use containers::{
    block_entity, block_entity_named, block_entity_sign, block_entity_spawner, block_event,
    chest_lid, container_content, container_data, container_open, entity_container_open,
    entity_event, equine_open, food, health, moving_block, piston_arm, piston_arm_motion, respawn,
};
pub use crafting::{
    CraftingEvent, CraftingRecipe, FurnaceRecipe, MAX_CRAFTING_RECIPES, crafting_data,
    crafting_data_with_furnaces,
};

/// Posição em coordenadas de mundo; finite validação obrigatória na fronteira.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    /// Eixo x.
    pub x: f32,
    /// Altura y (posição de pés do modelo autoritativo).
    pub y: f32,
    /// Eixo z.
    pub z: f32,
}
impl Position {
    /// Evita NaN/Inf e coordenadas que não cabem no mundo inicial.
    pub fn valid(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.z.is_finite()
            && self.x.abs() <= 1_000_000.0
            && self.z.abs() <= 1_000_000.0
            && (-64.0..=256.0).contains(&self.y)
    }
    /// Distância euclidiana ao quadrado, sem raiz quadrada no hot path.
    pub fn distance_squared(self, other: Self) -> f32 {
        (self.x - other.x).powi(2) + (self.y - other.y).powi(2) + (self.z - other.z).powi(2)
    }
}
/// Item histórico com tags tipadas; validade do catálogo pertence à simulação.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemStack {
    /// Propriedades de apresentação, restrições e referências persistentes.
    pub properties: aetheris_items::ItemProperties,
    /// Penalidade de trabalhos anteriores, autoritativa; zero em itens sem trabalho.
    pub repair_cost: u32,
    /// Nome UTF-8 de até 32 bytes, preenchido com zeros; vazio usa o nome padrão.
    pub name: [u8; 32],
    /// Níveis dos encantamentos legados 0..24; zero indica ausência.
    pub enchantments: [u8; 25],
    /// ID de item legado.
    pub id: u16,
    /// Quantidade (0 para air).
    pub count: u8,
    /// Metadata/damage legado.
    pub data: u16,
}
impl ItemStack {
    /// Identidade completa da pilha; quantidade não participa da comparação.
    pub fn identity(
        self,
    ) -> (
        u16,
        u16,
        [u8; 25],
        [u8; 32],
        u32,
        aetheris_items::ItemProperties,
    ) {
        (
            self.id,
            self.data,
            self.enchantments,
            self.name,
            self.repair_cost,
            self.properties,
        )
    }
}
fn i32(r: &mut Reader<'_>) -> Result<i32, ProtocolError> {
    Ok(r.be32()? as i32)
}
fn float(r: &mut Reader<'_>) -> Result<f32, ProtocolError> {
    let v = f32::from_be_bytes(r.take(4)?.try_into().expect("4 bytes"));
    if !v.is_finite() {
        return Err(DecodeError::Invalid.into());
    }
    Ok(v)
}
fn string(r: &mut Reader<'_>, maximum: usize) -> Result<String, ProtocolError> {
    let len = r.be16()? as usize;
    if len > maximum {
        return Err(DecodeError::Limit.into());
    }
    Ok(std::str::from_utf8(r.take(len)?)
        .map_err(|_| ProtocolError::Text)?
        .to_owned())
}
fn put_string(out: &mut Vec<u8>, text: &str) -> Result<(), ProtocolError> {
    if text.len() > 65535 {
        return Err(DecodeError::Limit.into());
    }
    out.extend((text.len() as u16).to_be_bytes());
    out.extend(text.as_bytes());
    Ok(())
}
fn put_position(out: &mut Vec<u8>, p: Position) {
    for v in [p.x, p.y, p.z] {
        out.extend(v.to_be_bytes());
    }
}
fn read_item(r: &mut Reader<'_>) -> Result<ItemStack, ProtocolError> {
    let id = r.be16()?;
    if id == 0 {
        return Ok(ItemStack::default());
    }
    if id > 511 {
        return Err(DecodeError::Invalid.into());
    }
    let count = r.u8()?;
    let data = r.be16()?;
    let nbt = r.take(2)?;
    let length = u16::from_le_bytes(nbt.try_into().expect("2 bytes"));
    let (enchantments, name, repair_cost, properties) =
        enchantments::decode(r.take(usize::from(length))?)?;
    if count == 0 || count > 64 || !properties.valid_for(id, count) {
        return Err(DecodeError::Invalid.into());
    }
    Ok(ItemStack {
        properties,
        repair_cost,
        id,
        count,
        data,
        enchantments,
        name,
    })
}
fn put_item(out: &mut Vec<u8>, item: ItemStack) {
    out.extend(item.id.to_be_bytes());
    if item.id != 0 {
        out.push(item.count);
        out.extend(item.data.to_be_bytes());
        let tags = enchantments::encode_item(item);
        out.extend((tags.len() as u16).to_le_bytes());
        out.extend(tags);
    }
}

/// Input suportado. Variantes desconhecidas nunca são silenciosamente consumidas.
// Variante de armadura limitada a 1,5 KiB: decodificação local evita heap por pacote.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ClientPacket {
    /// Quatro linhas da interface histórica; não concede escrita genérica de NBT.
    SignEdit {
        /// Cabeçalho de coordenadas BE32, conferido também contra o NBT.
        position: [i32; 3],
        /// Texto UTF-8 validado, sem controles e até 256 bytes por linha.
        lines: [String; 4],
    },
    /// Solicitação de mapa 0x3c; UUID signed long BE não negativo, zero é mapa vazio.
    MapInfo(u64),
    /// Retirada de item de moldura, pacote 0x3f.
    FrameDrop {
        /// Posição da moldura.
        position: [i32; 3],
        /// Espelho do item, nunca autoridade para criá-lo.
        item: ItemStack,
    },
    /// Envelope de login ainda não verificado.
    Login(Vec<u8>),
    /// Raio desejado de chunks.
    ChunkRadius(i32),
    /// Movimento na representação de rede (y eye height).
    Move(Movement),
    /// MoveEntity legado de veículo; a simulação valida ocupação e só utiliza intenção.
    VehicleMove {
        /// Entidade montada, nunca EID concedido pelo cliente.
        entity: u64,
        /// Posição desejada, sem autoridade de teleporte.
        position: Position,
        /// Rotação histórica quantizada em um octeto.
        yaw: f32,
    },
    /// RiderJump 0x11 da referência histórica: sem coordenadas ou força concedida.
    RiderJump,
    /// Texto chat; source do cliente não é confiável e não é utilizado.
    Chat(String),
    /// Pedido de remover bloco, validado novamente pela simulação.
    Break {
        /// Entity ID local informado.
        entity: u64,
        /// Coordenada x.
        x: i32,
        /// Coordenada y.
        y: u8,
        /// Coordenada z.
        z: i32,
    },
    /// Interação histórica 0x21: ação u8 e alvo BE64, sem dano fornecido pelo cliente.
    Interact {
        /// 1=interagir, 2=atacar, 3=sair de veículo.
        action: u8,
        /// EID de rede do alvo.
        target: u64,
    },
    /// Pedido de descarte; o servidor deriva a pilha do slot selecionado.
    DropItem(ItemStack),
    /// Uso de item/bloco numa face.
    UseItem(BlockUse),
    /// Seleção de slot, sem alterar inventário de sobrevivência.
    Equipment {
        /// ID local.
        entity: u64,
        /// Stack informado, a conferir no inventário.
        item: ItemStack,
        /// Slot de rede.
        slot: u8,
        /// Hotbar selecionada.
        selected: u8,
    },
    /// Proposta criativa de alteração de um slot, validada pelo proprietário.
    ContainerSlot(ContainerSlot),
    /// Pedido de crafting; receita, materiais e espaço ainda precisam de autorização.
    Craft(CraftingEvent),
    /// Fecha a interface de crafting, sem descartar itens autoritativos.
    ContainerClose(u8),
    /// Aviso de conclusão de consumo; autoridade e tempo são verificados no servidor.
    EntityEvent {
        /// EID local, deve ser zero.
        entity: u64,
        /// Código de animação, somente 9 é pedido de consumo suportado.
        event: u8,
    },
    /// Pedido de respawn; coordenadas informadas não concedem teleporte.
    Respawn(Position),
    /// Sincronização visual de armadura; não concede equipamento na simulação.
    ArmorEquipment {
        /// ID local do remetente.
        entity: u64,
        /// Quatro peças sem NBT arbitrário.
        slots: [ItemStack; 4],
    },
    /// Ação histórica do jogador, inclusive códigos ainda não suportados.
    PlayerAction(PlayerAction),
    /// Controles auxiliares; não substituem movimento autoritativo.
    PlayerInput(PlayerInput),
    /// Animação solicitada, a validar na simulação antes de retransmitir.
    Animate(Animation),
    /// Disconnect da aplicação.
    Disconnect,
    /// Aceno/ação que pode ser validado e rejeitado explicitamente.
    Unsupported(u8),
}
/// Layout histórico de ContainerSetSlot 0x2c.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerSlot {
    /// Janela 0 para inventário, 0x78 para armadura.
    pub window: u8,
    /// Índice BE16 da janela.
    pub slot: u16,
    /// Hint legado; mapeamento só pode mudar por MobEquipment.
    pub hotbar_hint: u16,
    /// Stack proposto pelo cliente, não autoritativo.
    pub item: ItemStack,
}
/// Movimento recebido com floats finitos, modo e on-ground bem formados.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Movement {
    /// Entity ID visto pelo remetente (zero para si mesmo).
    pub entity: u64,
    /// Coordenadas de rede.
    pub position: Position,
    /// Rotação yaw.
    pub yaw: f32,
    /// Rotação body yaw.
    pub body_yaw: f32,
    /// Rotação pitch.
    pub pitch: f32,
    /// Modo normal/reset/rotation.
    pub mode: u8,
    /// Indicador do cliente; não substitui validação de colisão.
    pub on_ground: bool,
}
/// Conteúdo limitado de UseItem 0x1f, sem NBT arbitrário.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlockUse {
    /// Posição local do clique (fx/fy/fz do protocolo 84), validada em 0..1.
    pub hit: [f32; 3],
    /// Bloco selecionado.
    pub x: i32,
    /// Altura BE32 no request histórico.
    pub y: i32,
    /// Bloco selecionado.
    pub z: i32,
    /// Face 0..5 ou 255 para uso no ar.
    pub face: u8,
    /// Stack informado pelo cliente, não uma concessão de inventário.
    pub item: ItemStack,
    /// Slot de inventário.
    pub slot: i32,
}

/// Códigos de PlayerAction documentados na referência de protocolo 84.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerActionKind {
    /// Início da interação de quebra, sem confirmar destruição do bloco.
    StartBreak,
    /// Cancelamento da interação de quebra.
    AbortBreak,
    /// Término da interação de quebra.
    StopBreak,
    /// Soltar item em uso.
    ReleaseItem,
    /// Sair da cama.
    StopSleeping,
    /// Pedido de respawn na dimensão atual.
    SpawnSameDimension,
    /// Aviso de salto; não concede posição ou velocidade ao cliente.
    Jump,
    /// Início da corrida.
    StartSprint,
    /// Fim da corrida.
    StopSprint,
    /// Início do agachamento.
    StartSneak,
    /// Fim do agachamento.
    StopSneak,
    /// Pedido de respawn no overworld.
    SpawnOverworld,
    /// Pedido de respawn no nether.
    SpawnNether,
    /// Código ausente da referência, preservado para rejeição explícita.
    Unknown(i32),
}
impl PlayerActionKind {
    /// Converte o inteiro histórico sem reinterpretar códigos desconhecidos.
    pub fn from_code(code: i32) -> Self {
        match code {
            0 => Self::StartBreak,
            1 => Self::AbortBreak,
            2 => Self::StopBreak,
            5 => Self::ReleaseItem,
            6 => Self::StopSleeping,
            7 => Self::SpawnSameDimension,
            8 => Self::Jump,
            9 => Self::StartSprint,
            10 => Self::StopSprint,
            11 => Self::StartSneak,
            12 => Self::StopSneak,
            13 => Self::SpawnOverworld,
            14 => Self::SpawnNether,
            unknown => Self::Unknown(unknown),
        }
    }
    /// Inteiro BE32 histórico correspondente.
    pub fn code(self) -> i32 {
        match self {
            Self::StartBreak => 0,
            Self::AbortBreak => 1,
            Self::StopBreak => 2,
            Self::ReleaseItem => 5,
            Self::StopSleeping => 6,
            Self::SpawnSameDimension => 7,
            Self::Jump => 8,
            Self::StartSprint => 9,
            Self::StopSprint => 10,
            Self::StartSneak => 11,
            Self::StopSneak => 12,
            Self::SpawnOverworld => 13,
            Self::SpawnNether => 14,
            Self::Unknown(code) => code,
        }
    }
}
/// PlayerAction 0x20 contém cinco inteiros BE32 após o EID BE64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerAction {
    /// Entity ID informado pelo cliente, sem conceder controle sobre terceiros.
    pub entity: u64,
    /// Ação conhecida ou código desconhecido explícito.
    pub action: PlayerActionKind,
    /// Coordenada histórica assinada; pode ser auxiliar em ações sem bloco.
    pub x: i32,
    /// Altura BE32, diferentemente de RemoveBlock.
    pub y: i32,
    /// Coordenada histórica assinada.
    pub z: i32,
    /// Face BE32; validada semanticamente somente em ações com bloco.
    pub face: i32,
}
/// Limite defensivo de controles auxiliares; não é um requisito MCPE comprovado.
pub const MAX_PLAYER_INPUT_COMPONENT: f32 = 32.0;
/// PlayerInput 0x33 utiliza dois floats BE32 e um único octeto de flags.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerInput {
    /// Componente auxiliar motX; não concede velocidade ao jogador.
    pub motion_x: f32,
    /// Componente auxiliar motY da referência, não uma coordenada de altura.
    pub motion_y: f32,
    /// Flag 0x80.
    pub jumping: bool,
    /// Flag 0x40.
    pub sneaking: bool,
    /// Bits inferiores sem semântica comprovada, retidos para rejeição explícita.
    pub reserved_flags: u8,
}
impl PlayerInput {
    /// Validação numérica defensiva sem assumir normalização no cliente original.
    pub fn valid(self) -> bool {
        self.motion_x.is_finite()
            && self.motion_y.is_finite()
            && self.motion_x.abs() <= MAX_PLAYER_INPUT_COMPONENT
            && self.motion_y.abs() <= MAX_PLAYER_INPUT_COMPONENT
            && self.reserved_flags & 0xc0 == 0
    }
}
/// Animate 0x27 contém o octeto de ação seguido do EID BE64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Animation {
    /// Código bruto; apenas ações autorizadas devem ser retransmitidas.
    pub action: u8,
    /// Entity ID do remetente ou ID autoritativo no broadcast.
    pub entity: u64,
}
impl Animation {
    /// Balançar o braço, documentado em PlayerAnimationEvent histórico.
    pub const ARM_SWING: u8 = 1;
    /// Acordar, documentado em PlayerAnimationEvent histórico.
    pub const WAKE_UP: u8 = 3;
}
/// Parsing de inputs MCPE 84 com consumo completo e limites antes de alocação.
pub fn decode(bytes: &[u8]) -> Result<ClientPacket, ProtocolError> {
    if bytes.is_empty() || bytes.len() > 1024 * 1024 {
        return Err(DecodeError::Limit.into());
    }
    let mut r = Reader::new(bytes);
    let id = r.u8()?;
    let packet = match id {
        0x32 => {
            let position = [r.be32()? as i32, r.be32()? as i32, r.be32()? as i32];
            return signs::decode(position, &bytes[13..]);
        }
        1 => return Ok(ClientPacket::Login(bytes.to_vec())),
        5 => {
            string(&mut r, 512)?;
            ClientPacket::Disconnect
        }
        0x3d => ClientPacket::ChunkRadius(i32(&mut r)?),
        0x11 => ClientPacket::RiderJump,
        0x0f => {
            let entity = r.be64()?;
            let position = Position {
                x: float(&mut r)?,
                y: float(&mut r)?,
                z: float(&mut r)?,
            };
            let _pitch = r.u8()?;
            let yaw = f32::from(r.u8()?) * 360.0 / 256.0;
            let _head = r.u8()?;
            if !position.valid() {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::VehicleMove {
                entity,
                position,
                yaw,
            }
        }
        0x10 => {
            let entity = r.be64()?;
            let position = Position {
                x: float(&mut r)?,
                y: float(&mut r)?,
                z: float(&mut r)?,
            };
            let yaw = float(&mut r)?;
            let body_yaw = float(&mut r)?;
            let pitch = float(&mut r)?;
            let mode = r.u8()?;
            let ground = r.u8()?;
            if !position.valid()
                || yaw.abs() > 360000.0
                || body_yaw.abs() > 360000.0
                || pitch.abs() > 360000.0
                || mode > 2
                || ground > 1
            {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::Move(Movement {
                entity,
                position,
                yaw,
                body_yaw,
                pitch,
                mode,
                on_ground: ground == 1,
            })
        }
        7 => {
            let kind = r.u8()?;
            if kind != 1 {
                return Err(DecodeError::Unsupported(kind).into());
            }
            string(&mut r, 64)?;
            let text = string(&mut r, 256)?;
            if text.is_empty() || text.chars().any(char::is_control) {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::Chat(text)
        }
        0x12 => {
            let entity = r.be64()?;
            let x = i32(&mut r)?;
            let z = i32(&mut r)?;
            let y = r.u8()?;
            ClientPacket::Break { entity, x, y, z }
        }
        0x1f => {
            let x = i32(&mut r)?;
            let y = i32(&mut r)?;
            let z = i32(&mut r)?;
            let face = r.u8()?;
            let hit = [float(&mut r)?, float(&mut r)?, float(&mut r)?];
            if face <= 5 && hit.iter().any(|n| !(-0.001..=1.001).contains(n)) {
                return Err(DecodeError::Invalid.into());
            }
            let hit = hit.map(|n| n.clamp(0.0, 1.0));
            for _ in 0..3 {
                float(&mut r)?;
            }
            let slot = i32(&mut r)?;
            let item = read_item(&mut r)?;
            if face > 5 && face != 255 {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::UseItem(BlockUse {
                hit,
                x,
                y,
                z,
                face,
                item,
                slot,
            })
        }
        0x1b => {
            let entity = r.be64()?;
            let item = read_item(&mut r)?;
            let slot = r.u8()?;
            let selected = r.u8()?;
            ClientPacket::Equipment {
                entity,
                item,
                slot,
                selected,
            }
        }
        0x1c => ClientPacket::ArmorEquipment {
            entity: r.be64()?,
            slots: [
                read_item(&mut r)?,
                read_item(&mut r)?,
                read_item(&mut r)?,
                read_item(&mut r)?,
            ],
        },
        0x3f => {
            let position = [i32(&mut r)?, i32(&mut r)?, i32(&mut r)?];
            if !(1..128).contains(&position[1])
                || position[0].unsigned_abs() > 1_000_000
                || position[2].unsigned_abs() > 1_000_000
            {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::FrameDrop {
                position,
                item: read_item(&mut r)?,
            }
        }
        0x3c => {
            let id = r.be64()?;
            if id > i64::MAX as u64 {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::MapInfo(id)
        }
        0x2c => ClientPacket::ContainerSlot(ContainerSlot {
            window: r.u8()?,
            slot: r.be16()?,
            hotbar_hint: r.be16()?,
            item: read_item(&mut r)?,
        }),
        0x2b => ClientPacket::ContainerClose(r.u8()?),
        0x18 => ClientPacket::EntityEvent {
            entity: r.be64()?,
            event: r.u8()?,
        },
        0x28 => ClientPacket::Respawn(Position {
            x: float(&mut r)?,
            y: float(&mut r)?,
            z: float(&mut r)?,
        }),
        0x30 => ClientPacket::Craft(crafting::read_event(&mut r)?),
        0x20 => ClientPacket::PlayerAction(PlayerAction {
            entity: r.be64()?,
            action: PlayerActionKind::from_code(i32(&mut r)?),
            x: i32(&mut r)?,
            y: i32(&mut r)?,
            z: i32(&mut r)?,
            face: i32(&mut r)?,
        }),
        0x33 => {
            let motion_x = float(&mut r)?;
            let motion_y = float(&mut r)?;
            let flags = r.u8()?;
            let input = PlayerInput {
                motion_x,
                motion_y,
                jumping: flags & 0x80 != 0,
                sneaking: flags & 0x40 != 0,
                reserved_flags: flags & 0x3f,
            };
            if !input.valid() {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::PlayerInput(input)
        }
        0x21 => {
            let action = r.u8()?;
            if !(1..=3).contains(&action) {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::Interact {
                action,
                target: r.be64()?,
            }
        }
        0x29 => {
            if r.u8()? != 0 {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::DropItem(read_item(&mut r)?)
        }
        0x27 => ClientPacket::Animate(Animation {
            action: r.u8()?,
            entity: r.be64()?,
        }),
        id => return Ok(ClientPacket::Unsupported(id)),
    };
    r.finish()?;
    Ok(packet)
}
/// Emite PlayerAction fixo sem conceder validade à semântica das coordenadas.
pub fn player_action(action: PlayerAction) -> Vec<u8> {
    let mut out = Vec::with_capacity(29);
    out.push(0x20);
    out.extend(action.entity.to_be_bytes());
    for value in [
        action.action.code(),
        action.x,
        action.y,
        action.z,
        action.face,
    ] {
        out.extend(value.to_be_bytes());
    }
    out
}
/// Emite PlayerInput com as duas flags históricas e os bits auxiliares explícitos.
pub fn player_input(input: PlayerInput) -> Result<Vec<u8>, ProtocolError> {
    if !input.valid() {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = Vec::with_capacity(10);
    out.push(0x33);
    out.extend(input.motion_x.to_be_bytes());
    out.extend(input.motion_y.to_be_bytes());
    out.push(
        (u8::from(input.jumping) << 7) | (u8::from(input.sneaking) << 6) | input.reserved_flags,
    );
    Ok(out)
}
/// Emite animação; o chamador deve fornecer código permitido e EID autoritativo.
pub fn animation(value: Animation) -> Vec<u8> {
    let mut out = Vec::with_capacity(10);
    out.extend([0x27, value.action]);
    out.extend(value.entity.to_be_bytes());
    out
}
/// Máscara histórica de agachamento em DATA_FLAGS, índice 0 de tipo byte.
pub const ENTITY_FLAG_SNEAKING: u8 = 1 << 1;
/// Passageiro montado no índice zero, bit 2, conforme Entity.php histórico.
pub const ENTITY_FLAG_RIDING: u8 = 1 << 2;
/// Máscara histórica de corrida em DATA_FLAGS, índice 0 de tipo byte.
pub const ENTITY_FLAG_SPRINTING: u8 = 1 << 3;
/// Atualiza somente DATA_FLAGS usando metadata legada, sem varint moderno.
pub fn entity_flags(entity: u64, flags: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(12);
    out.push(0x22);
    out.extend(entity.to_be_bytes());
    out.extend([0x00, flags, 0x7f]);
    out
}
/// DATA_AIR short at index one, with historical little-endian metadata encoding.
pub fn entity_air(entity: u64, air: u16) -> Vec<u8> {
    let mut out = vec![0x22];
    out.extend(entity.to_be_bytes());
    out.push(0x21);
    out.extend(air.min(300).to_le_bytes());
    out.push(0x7f);
    out
}
/// PlayStatus 0/1/2/3 em BE32.
pub fn play_status(status: i32) -> Vec<u8> {
    let mut out = vec![2];
    out.extend(status.to_be_bytes());
    out
}
/// Estado inicial, EntityID local sempre zero conforme referência histórica.
pub fn start_game(seed: i32, position: Position, game_mode: i32) -> Result<Vec<u8>, ProtocolError> {
    start_game_dimension(seed, position, game_mode, 0)
}
/// StartGame histórico com dimensão 0/1; preserva o wrapper Overworld público.
pub fn start_game_dimension(
    seed: i32,
    position: Position,
    game_mode: i32,
    dimension: u8,
) -> Result<Vec<u8>, ProtocolError> {
    if !position.valid() || ![0, 1].contains(&game_mode) || dimension > 1 {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![9];
    out.extend(seed.to_be_bytes());
    out.push(dimension);
    out.extend(1i32.to_be_bytes());
    out.extend(game_mode.to_be_bytes());
    out.extend(0u64.to_be_bytes());
    for c in [
        position.x.floor() as i32,
        position.y.floor() as i32,
        position.z.floor() as i32,
    ] {
        out.extend(c.to_be_bytes());
    }
    put_position(&mut out, position);
    out.extend([1, 1, 0]);
    put_string(&mut out, "")?;
    Ok(out)
}
/// Correção de posição ou representação de outro jogador.
pub fn movement(m: Movement) -> Vec<u8> {
    let mut out = vec![0x10];
    out.extend(m.entity.to_be_bytes());
    put_position(&mut out, m.position);
    for f in [m.yaw, m.body_yaw, m.pitch] {
        out.extend(f.to_be_bytes());
    }
    out.extend([m.mode, u8::from(m.on_ground)]);
    out
}
/// Texto do servidor sem source fornecido pelo cliente.
pub fn text(message: &str) -> Result<Vec<u8>, ProtocolError> {
    let mut out = vec![7, 0];
    put_string(&mut out, message)?;
    Ok(out)
}
/// Disconnect de aplicação com mensagem localizada pelo motor.
pub fn disconnect(message: &str) -> Result<Vec<u8>, ProtocolError> {
    let mut out = vec![5];
    put_string(&mut out, message)?;
    Ok(out)
}
/// Atualização do raio efetivamente concedido.
pub fn chunk_radius(radius: i32) -> Vec<u8> {
    let mut out = vec![0x3e];
    out.extend(radius.to_be_bytes());
    out
}
/// Chunk histórico columns, sem subchunks modernos; data máximo de 256 KiB.
pub fn full_chunk(x: i32, z: i32, data: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    if data.len() > 256 * 1024 {
        return Err(DecodeError::Limit.into());
    }
    let mut out = vec![0x34];
    out.extend(x.to_be_bytes());
    out.extend(z.to_be_bytes());
    out.push(0);
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(data);
    Ok(out)
}
/// Atualização de um bloco, flags de vizinhança/rede e metadata de quatro bits.
pub fn update_block(x: i32, y: u8, z: i32, id: u8, data: u8) -> Vec<u8> {
    let mut out = vec![0x13];
    out.extend(x.to_be_bytes());
    out.extend(z.to_be_bytes());
    out.extend([y, id, 0x30 | (data & 15)]);
    out
}
/// Evento histórico que reproduz partículas e som da destruição de um bloco.
/// O material pertence ao bloco anterior à mutação, com metadata em bits 12..15.
pub fn block_break_effect(x: i32, y: u8, z: i32, id: u8, data: u8) -> Vec<u8> {
    const PARTICLE_DESTROY: u16 = 2001;
    let mut out = Vec::with_capacity(19);
    out.push(0x16);
    out.extend(PARTICLE_DESTROY.to_be_bytes());
    put_position(
        &mut out,
        Position {
            x: x as f32 + 0.5,
            y: y as f32 + 0.5,
            z: z as f32 + 0.5,
        },
    );
    out.extend((i32::from(id) | (i32::from(data & 15) << 12)).to_be_bytes());
    out
}
/// Estado auxiliar inicial: tempo, spawn, saúde, dificuldade e modo criativo.
pub fn initial_state(position: Position) -> Vec<Vec<u8>> {
    initial_state_mode(position, true)
}
/// Estado auxiliar de criativo ou survival, sem conceder voo no survival.
pub fn initial_state_mode(position: Position, creative: bool) -> Vec<Vec<u8>> {
    let mut time = vec![8];
    time.extend(6000i32.to_be_bytes());
    time.push(0);
    let mut spawn = vec![0x26];
    for v in [
        position.x.floor() as i32,
        position.y.floor() as i32,
        position.z.floor() as i32,
    ] {
        spawn.extend(v.to_be_bytes());
    }
    let mut health = vec![0x25];
    health.extend(20i32.to_be_bytes());
    let mut difficulty = vec![0x35];
    difficulty.extend(if creative { 0i32 } else { 2 }.to_be_bytes());
    let mut settings = vec![0x31];
    // Os campos de permissão são valores de protocolo; não concedem comandos no motor.
    // Protocolo 84: 0x80 é allow_fly; 0x40 é auto_jump (bits modernos são diferentes).
    for v in [if creative { 0xeei32 } else { 0x6e }, 2, 2] {
        settings.extend(v.to_be_bytes());
    }
    vec![time, spawn, health, difficulty, settings]
}
/// Inventário criativo inicial limitado: nove blocos, slots restantes vazios.
pub fn inventory(slots: &[ItemStack; 36]) -> Vec<u8> {
    inventory_with_hotbar(slots, &std::array::from_fn(|index| Some(index as u8)))
}
/// Slots reais, nove auxiliares vazios e mapeamento histórico +9; -1 indica hotbar vazia.
pub fn inventory_with_hotbar(slots: &[ItemStack; 36], hotbar: &[Option<u8>; 9]) -> Vec<u8> {
    let mut out = vec![0x2e, 0];
    out.extend(45u16.to_be_bytes());
    for item in slots {
        put_item(&mut out, *item);
    }
    for _ in 0..9 {
        put_item(&mut out, ItemStack::default());
    }
    out.extend(9u16.to_be_bytes());
    for slot in hotbar {
        out.extend(
            slot.filter(|index| *index < 36)
                .map_or(-1, |index| i32::from(index) + 9)
                .to_be_bytes(),
        );
    }
    out
}
/// Correção autoritativa de slot no formato legado.
pub fn container_slot(slot: ContainerSlot) -> Vec<u8> {
    let mut out = vec![0x2c, slot.window];
    out.extend(slot.slot.to_be_bytes());
    out.extend(slot.hotbar_hint.to_be_bytes());
    put_item(&mut out, slot.item);
    out
}
/// MobArmorEquipment sem NBT arbitrário.
pub fn armor_equipment(entity: u64, slots: &[ItemStack; 4]) -> Vec<u8> {
    let mut out = vec![0x1c];
    out.extend(entity.to_be_bytes());
    for item in slots {
        put_item(&mut out, *item);
    }
    out
}
/// Seleção autoritativa; slot de saída é índice real, como na referência histórica.
pub fn equipment(entity: u64, item: ItemStack, slot: Option<u8>, selected: u8) -> Vec<u8> {
    let mut out = vec![0x1b];
    out.extend(entity.to_be_bytes());
    put_item(&mut out, item);
    out.extend([slot.unwrap_or(255), selected]);
    out
}
/// Catálogo criativo limitado, separado do inventário.
pub fn creative_items(items: &[ItemStack]) -> Result<Vec<u8>, ProtocolError> {
    if items.len() > 1024 {
        return Err(DecodeError::Limit.into());
    }
    let mut out = vec![0x2e, 0x79];
    out.extend((items.len() as u16).to_be_bytes());
    for item in items {
        put_item(&mut out, *item);
    }
    out.extend([0, 0]);
    Ok(out)
}
/// PlayerList add de um jogador, incluindo skin assinada validada pelo auth worker.
pub fn player_list(
    uuid: &[u8; 16],
    entity: u64,
    name: &str,
    skin_id: &str,
    skin: &[u8],
) -> Result<Vec<u8>, ProtocolError> {
    let mut out = vec![0x38, 0];
    out.extend(1i32.to_be_bytes());
    out.extend(uuid);
    out.extend(entity.to_be_bytes());
    put_string(&mut out, name)?;
    put_string(&mut out, skin_id)?;
    if skin.len() > 65535 {
        return Err(DecodeError::Limit.into());
    }
    out.extend((skin.len() as u16).to_be_bytes());
    out.extend(skin);
    Ok(out)
}
/// Remove jogador da lista.
pub fn remove_player(uuid: &[u8; 16]) -> Vec<u8> {
    let mut out = vec![0x38, 1];
    out.extend(1i32.to_be_bytes());
    out.extend(uuid);
    out
}
/// Entity player sem metadata arbitrária; terminador histórico 0x7f.
pub fn add_player(
    uuid: &[u8; 16],
    entity: u64,
    name: &str,
    position: Position,
) -> Result<Vec<u8>, ProtocolError> {
    let mut out = vec![0x0a];
    out.extend(uuid);
    put_string(&mut out, name)?;
    out.extend(entity.to_be_bytes());
    put_position(&mut out, position);
    for _ in 0..6 {
        out.extend(0f32.to_be_bytes());
    }
    put_item(&mut out, ItemStack::default());
    out.push(0x7f);
    Ok(out)
}
/// Remove entidade pelo ID de rede.
pub fn remove_entity(entity: u64) -> Vec<u8> {
    let mut out = vec![0x0c];
    out.extend(entity.to_be_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destroy_block_event_uses_historical_big_endian_layout_and_material() {
        assert_eq!(
            block_break_effect(-2, 127, 2, 5, 3),
            vec![
                0x16, 0x07, 0xd1, 0xbf, 0xc0, 0, 0, 0x42, 0xff, 0, 0, 0x40, 0x20, 0, 0, 0, 0, 0x30,
                5,
            ]
        );
        // Metadata usa somente o nibble histórico, sem contaminar o identificador.
        assert_eq!(
            block_break_effect(0, 0, 0, 255, 255)[15..],
            [0, 0, 0xf0, 255]
        );
    }
    #[test]
    fn hotbar_window_122_uses_existing_13_byte_container_slot_layout() {
        let packet = [0x2c, 122, 0, 10, 0, 1, 0, 3, 64, 0, 0, 0, 0];
        let slot = ContainerSlot {
            window: 122,
            slot: 10,
            hotbar_hint: 1,
            item: ItemStack {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 3,
                count: 64,
                data: 0,
            },
        };
        assert_eq!(decode(&packet).unwrap(), ClientPacket::ContainerSlot(slot));
        assert_eq!(container_slot(slot), packet);
    }
    #[test]
    fn captured_inventory_packet_lengths_and_strict_boundaries() {
        let slot = [0x2c, 0, 0, 7, 0xff, 0xff, 0, 0];
        let expected = ContainerSlot {
            window: 0,
            slot: 7,
            hotbar_hint: 65535,
            item: ItemStack::default(),
        };
        assert_eq!(
            decode(&slot).unwrap(),
            ClientPacket::ContainerSlot(expected)
        );
        assert_eq!(container_slot(expected), slot);
        let mut armor = vec![0x1c];
        armor.extend([0; 16]);
        assert_eq!(
            decode(&armor).unwrap(),
            ClientPacket::ArmorEquipment {
                entity: 0,
                slots: [ItemStack::default(); 4]
            }
        );
        assert_eq!(armor_equipment(0, &[ItemStack::default(); 4]), armor);
        for packet in [&slot[..], &armor[..]] {
            for end in 0..packet.len() {
                assert!(decode(&packet[..end]).is_err());
            }
            let mut trailing = packet.to_vec();
            trailing.push(0);
            assert!(decode(&trailing).is_err());
        }
        let nbt = [0x2c, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 1, 0];
        assert!(decode(&nbt).is_err());
    }
    #[test]
    fn legacy_inventory_has_45_slots_and_offset_hotbar_mapping() {
        let slots = [ItemStack::default(); 36];
        let packet = inventory(&slots);
        assert_eq!(&packet[..4], &[0x2e, 0, 0, 45]);
        let mut reader = Reader::new(&packet[4..]);
        for _ in 0..45 {
            assert_eq!(read_item(&mut reader).unwrap(), ItemStack::default());
        }
        assert_eq!(reader.be16().unwrap(), 9);
        for expected in 9..18 {
            assert_eq!(reader.be32().unwrap(), expected);
        }
        reader.finish().unwrap();
        let packet = inventory_with_hotbar(&slots, &[None; 9]);
        assert_eq!(&packet[packet.len() - 36..], &[255; 36]);
    }
    #[test]
    fn independent_movement_golden_and_nonfinite_rejection() {
        let mut bytes = vec![0x10];
        bytes.extend([0; 8]);
        for v in [0x3f800000u32, 0x40800000, 0x40000000, 0, 0, 0] {
            bytes.extend(v.to_be_bytes());
        }
        bytes.extend([0, 1]);
        assert!(matches!(
            decode(&bytes),
            Ok(ClientPacket::Move(Movement {
                position: Position {
                    x: 1.0,
                    y: 4.0,
                    z: 2.0
                },
                ..
            }))
        ));
        for i in 0..bytes.len() {
            assert!(decode(&bytes[..i]).is_err());
        }
        bytes[9..13].copy_from_slice(&f32::NAN.to_be_bytes());
        assert!(decode(&bytes).is_err());
    }
    #[test]
    fn start_game_uses_be_fixed_integers_and_floats() {
        let bytes = start_game(
            -1,
            Position {
                x: 0.5,
                y: 4.0,
                z: 0.5,
            },
            1,
        )
        .unwrap();
        assert_eq!(bytes.len(), 51);
        assert_eq!(
            &bytes[..14],
            &[9, 255, 255, 255, 255, 0, 0, 0, 0, 1, 0, 0, 0, 1]
        );
        assert_eq!(&bytes[34..38], &0.5f32.to_be_bytes());
        assert_eq!(&bytes[46..], &[1, 1, 0, 0, 0][..]);
    }
    #[test]
    fn historical_chunk_header_and_nbt_slot_rejected() {
        let bytes = full_chunk(-1, 2, &[7, 3, 3, 2]).unwrap();
        assert_eq!(
            &bytes[..14],
            &[0x34, 255, 255, 255, 255, 0, 0, 0, 2, 0, 0, 0, 0, 4]
        );
        let mut r = Reader::new(&[0, 1, 1, 0, 0, 1, 0, 0]);
        assert!(read_item(&mut r).is_err());
    }
    #[test]
    fn bounded_chat_and_full_consumption() {
        assert_eq!(
            decode(&[7, 1, 0, 0, 0, 2, b'o', b'i']).unwrap(),
            ClientPacket::Chat("oi".into())
        );
        assert!(decode(&[7, 1, 0, 0, 0, 2, b'o', b'i', 0]).is_err());
        assert_eq!(play_status(3), [2, 0, 0, 0, 3]);
        assert_eq!(chunk_radius(2), [0x3e, 0, 0, 0, 2]);
    }
    #[test]
    fn independent_player_action_golden_and_unknown_codes_preserved() {
        // PlayerActionPacket/Info de MCPE84: EID BE64 e cinco inteiros BE32.
        let golden = [
            0x20, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0, 0, 0, 9, 0xff, 0xff, 0xff,
            0xfe, 0, 0, 0, 4, 0, 0, 0, 3, 0xff, 0xff, 0xff, 0xff,
        ];
        let expected = PlayerAction {
            entity: 0x1122334455667788,
            action: PlayerActionKind::StartSprint,
            x: -2,
            y: 4,
            z: 3,
            face: -1,
        };
        assert_eq!(
            decode(&golden).unwrap(),
            ClientPacket::PlayerAction(expected)
        );
        assert_eq!(player_action(expected), golden);
        for (code, kind) in [
            (0i32, PlayerActionKind::StartBreak),
            (1, PlayerActionKind::AbortBreak),
            (2, PlayerActionKind::StopBreak),
            (5, PlayerActionKind::ReleaseItem),
            (6, PlayerActionKind::StopSleeping),
            (7, PlayerActionKind::SpawnSameDimension),
            (8, PlayerActionKind::Jump),
            (9, PlayerActionKind::StartSprint),
            (10, PlayerActionKind::StopSprint),
            (11, PlayerActionKind::StartSneak),
            (12, PlayerActionKind::StopSneak),
            (13, PlayerActionKind::SpawnOverworld),
            (14, PlayerActionKind::SpawnNether),
            (3, PlayerActionKind::Unknown(3)),
            (4, PlayerActionKind::Unknown(4)),
            (-1, PlayerActionKind::Unknown(-1)),
            (i32::MAX, PlayerActionKind::Unknown(i32::MAX)),
        ] {
            let mut bytes = golden;
            bytes[9..13].copy_from_slice(&code.to_be_bytes());
            assert_eq!(
                decode(&bytes).unwrap(),
                ClientPacket::PlayerAction(PlayerAction {
                    action: kind,
                    ..expected
                })
            );
            assert_eq!(kind.code(), code);
        }
    }
    #[test]
    fn independent_player_input_golden_has_one_flag_byte() {
        let mut golden = [0x33, 0x3f, 0x80, 0, 0, 0xbf, 0, 0, 0, 0xc0];
        let expected = PlayerInput {
            motion_x: 1.0,
            motion_y: -0.5,
            jumping: true,
            sneaking: true,
            reserved_flags: 0,
        };
        assert_eq!(
            decode(&golden).unwrap(),
            ClientPacket::PlayerInput(expected)
        );
        assert_eq!(player_input(expected).unwrap(), golden);
        for flags in [0u8, 0x40, 0x80, 0xc0, 0x3f, 0xff] {
            golden[9] = flags;
            let Ok(ClientPacket::PlayerInput(input)) = decode(&golden) else {
                panic!("flags estruturais devem ser preservadas");
            };
            assert_eq!(input.jumping, flags & 0x80 != 0);
            assert_eq!(input.sneaking, flags & 0x40 != 0);
            assert_eq!(input.reserved_flags, flags & 0x3f);
            assert_eq!(player_input(input).unwrap(), golden);
        }
    }
    #[test]
    fn player_input_rejects_nonfinite_and_defensive_numeric_limit() {
        let golden = [0x33, 0x3f, 0x80, 0, 0, 0xbf, 0, 0, 0, 0xc0];
        for offset in [1, 5] {
            for value in [
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
                MAX_PLAYER_INPUT_COMPONENT + 1.0,
                -MAX_PLAYER_INPUT_COMPONENT - 1.0,
            ] {
                let mut bytes = golden;
                bytes[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
                assert!(decode(&bytes).is_err());
            }
        }
        for input in [
            PlayerInput {
                motion_x: f32::NAN,
                motion_y: 0.0,
                jumping: false,
                sneaking: false,
                reserved_flags: 0,
            },
            PlayerInput {
                motion_x: 0.0,
                motion_y: MAX_PLAYER_INPUT_COMPONENT + 1.0,
                jumping: false,
                sneaking: false,
                reserved_flags: 0,
            },
            PlayerInput {
                motion_x: 0.0,
                motion_y: 0.0,
                jumping: false,
                sneaking: false,
                reserved_flags: 0x80,
            },
        ] {
            assert!(player_input(input).is_err());
        }
        let boundary = PlayerInput {
            motion_x: MAX_PLAYER_INPUT_COMPONENT,
            motion_y: -MAX_PLAYER_INPUT_COMPONENT,
            jumping: false,
            sneaking: false,
            reserved_flags: 0,
        };
        assert_eq!(
            decode(&player_input(boundary).unwrap()).unwrap(),
            ClientPacket::PlayerInput(boundary)
        );
    }
    #[test]
    fn independent_animate_golden_and_unknown_action_is_explicit() {
        let golden = [0x27, 1, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let expected = Animation {
            action: Animation::ARM_SWING,
            entity: 0x1122334455667788,
        };
        assert_eq!(decode(&golden).unwrap(), ClientPacket::Animate(expected));
        assert_eq!(animation(expected), golden);
        let mut wake = golden;
        wake[1] = 3;
        assert_eq!(
            decode(&wake).unwrap(),
            ClientPacket::Animate(Animation {
                action: Animation::WAKE_UP,
                ..expected
            })
        );
        let mut unknown = golden;
        unknown[1] = 255;
        assert_eq!(
            decode(&unknown).unwrap(),
            ClientPacket::Animate(Animation {
                action: 255,
                ..expected
            })
        );
    }
    #[test]
    fn action_input_and_animation_require_exact_historical_lengths() {
        let action = [
            0x20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0,
        ];
        let input = [0x33, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let animate = [0x27, 1, 0, 0, 0, 0, 0, 0, 0, 0];
        for golden in [&action[..], &input[..], &animate[..]] {
            assert!(decode(golden).is_ok());
            for length in 0..golden.len() {
                assert!(decode(&golden[..length]).is_err());
            }
            let mut extra = golden.to_vec();
            extra.push(0);
            assert!(decode(&extra).is_err());
        }
    }
    #[test]
    fn entity_flags_metadata_golden_uses_byte_index_zero_and_terminator() {
        assert_eq!(
            entity_flags(
                0x1122334455667788,
                ENTITY_FLAG_SNEAKING | ENTITY_FLAG_SPRINTING,
            ),
            [
                0x22, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x00, 0x0a, 0x7f,
            ]
        );
        assert_eq!(
            entity_flags(0, 0),
            [0x22, 0, 0, 0, 0, 0, 0, 0, 0, 0x00, 0, 0x7f]
        );
    }
    #[test]
    fn adventure_settings_permissions_match_historical_fixed_integer_fields() {
        let packets = initial_state(Position {
            x: 0.5,
            y: 4.0,
            z: 0.5,
        });
        assert_eq!(
            packets.last().unwrap(),
            &[0x31, 0, 0, 0, 0xee, 0, 0, 0, 2, 0, 0, 0, 2]
        );
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;
    #[test]
    fn historical_interact_uses_fixed_be64_and_consumes_all_bytes() {
        let fixture = [0x21, 2, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        assert_eq!(
            decode(&fixture).unwrap(),
            ClientPacket::Interact {
                action: 2,
                target: 0x1122334455667788
            }
        );
        for size in 0..fixture.len() {
            assert!(decode(&fixture[..size]).is_err());
        }
        let mut extra = fixture.to_vec();
        extra.push(0);
        assert!(decode(&extra).is_err());
        for action in [0, 4, 255] {
            let mut invalid = fixture;
            invalid[1] = action;
            assert!(decode(&invalid).is_err());
        }
    }
}

#[cfg(test)]
mod air_metadata_tests {
    #[test]
    fn air_is_a_little_endian_short_at_legacy_index_one() {
        assert_eq!(
            super::entity_air(0, 300),
            [0x22, 0, 0, 0, 0, 0, 0, 0, 0, 0x21, 0x2c, 1, 0x7f]
        );
        assert_eq!(super::entity_air(0, 0)[10..12], [0, 0]);
    }
}

/// Decodes historical LE item NBT without changing item ID/count/metadata.
/// Unknown fields remain bounded opaque identity data; this does not authorize a client mutation.
pub fn item_with_nbt(
    id: u16,
    count: u8,
    data: u16,
    nbt: &[u8],
) -> Result<ItemStack, ProtocolError> {
    let (enchantments, name, repair_cost, properties) = enchantments::decode(nbt)?;
    let item = ItemStack {
        id,
        count,
        data,
        enchantments,
        name,
        repair_cost,
        properties,
    };
    if !catalog::allowed(item) {
        return Err(DecodeError::Invalid.into());
    }
    Ok(item)
}

/// ChangeDimension 0x36: byte de dimensão, três floats BE e byte final zero.
/// Layout conferido contra PocketMine API 2.0.0, não o protocolo Bedrock moderno.
pub fn change_dimension(dimension: u8, position: Position) -> Result<Vec<u8>, ProtocolError> {
    if dimension > 1 || !position.valid() {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![0x36, dimension];
    put_position(&mut out, position);
    out.push(0);
    Ok(out)
}
#[cfg(test)]
mod dimension_tests {
    use super::*;
    #[test]
    fn dimension_84_is_one_byte_then_fixed_big_endian_position_and_trailing_zero() {
        let p = Position {
            x: 1.5,
            y: 64.0,
            z: -2.5,
        };
        let b = change_dimension(1, p).unwrap();
        assert_eq!(&b[..2], &[0x36, 1]);
        assert_eq!(b.len(), 15);
        assert_eq!(&b[2..6], &1.5f32.to_be_bytes());
        assert_eq!(&b[6..10], &64f32.to_be_bytes());
        assert_eq!(&b[10..14], &(-2.5f32).to_be_bytes());
        assert_eq!(b[14], 0);
        assert_eq!(start_game_dimension(123, p, 0, 1).unwrap()[5], 1);
        assert_eq!(start_game(123, p, 0).unwrap()[5], 0);
        assert!(change_dimension(2, p).is_err());
        assert!(start_game_dimension(123, p, 0, 2).is_err());
        assert!(change_dimension(1, Position { x: f32::NAN, ..p }).is_err());
    }
}
#[cfg(test)]
mod hit_position_tests {
    use super::*;
    fn packet(hit: [f32; 3]) -> Vec<u8> {
        let mut p = vec![0x1f];
        for value in [1i32, 4, 2] {
            p.extend(value.to_be_bytes());
        }
        p.push(4);
        for value in hit.into_iter().chain([100.0, 64.0, -100.0]) {
            p.extend(value.to_be_bytes());
        }
        p.extend(0i32.to_be_bytes());
        p.extend(0i16.to_be_bytes());
        p
    }
    #[test]
    fn local_click_is_preserved_without_accepting_client_position_as_authority() {
        let ClientPacket::UseItem(use_item) = decode(&packet([0.25, 0.75, 0.5])).unwrap() else {
            panic!()
        };
        assert_eq!(use_item.hit, [0.25, 0.75, 0.5]);
        assert_eq!((use_item.x, use_item.y, use_item.z), (1, 4, 2));
        for value in [f32::NAN, f32::INFINITY, -0.2, 1.5] {
            assert!(decode(&packet([0.5, value, 0.5])).is_err());
        }
    }
}
