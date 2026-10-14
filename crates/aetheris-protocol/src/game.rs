//! Formatos fixos MCPE 84. Nenhum varint, subchunk ou resource-pack moderno.
use crate::ProtocolError;
use aetheris_raknet::{DecodeError, Reader};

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
/// Item histórico sem NBT aceito para o conjunto inicial de blocos.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemStack {
    /// ID de item legado.
    pub id: u16,
    /// Quantidade (0 para air).
    pub count: u8,
    /// Metadata/damage legado.
    pub data: u16,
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
    if length != 0 {
        return Err(DecodeError::Unsupported(0x1f).into());
    }
    if count == 0 || count > 64 {
        return Err(DecodeError::Invalid.into());
    }
    Ok(ItemStack { id, count, data })
}
fn put_item(out: &mut Vec<u8>, item: ItemStack) {
    out.extend(item.id.to_be_bytes());
    if item.id != 0 {
        out.push(item.count);
        out.extend(item.data.to_be_bytes());
        out.extend([0, 0]);
    }
}

/// Input suportado. Variantes desconhecidas nunca são silenciosamente consumidas.
#[derive(Debug, Clone, PartialEq)]
pub enum ClientPacket {
    /// Envelope de login ainda não verificado.
    Login(Vec<u8>),
    /// Raio desejado de chunks.
    ChunkRadius(i32),
    /// Movimento na representação de rede (y eye height).
    Move(Movement),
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
    /// Disconnect da aplicação.
    Disconnect,
    /// Aceno/ação que pode ser validado e rejeitado explicitamente.
    Unsupported(u8),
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
/// Parsing de inputs MCPE 84 com consumo completo e limites antes de alocação.
pub fn decode(bytes: &[u8]) -> Result<ClientPacket, ProtocolError> {
    if bytes.is_empty() || bytes.len() > 1024 * 1024 {
        return Err(DecodeError::Limit.into());
    }
    let mut r = Reader::new(bytes);
    let id = r.u8()?;
    let packet = match id {
        1 => return Ok(ClientPacket::Login(bytes.to_vec())),
        5 => {
            string(&mut r, 512)?;
            ClientPacket::Disconnect
        }
        0x3d => ClientPacket::ChunkRadius(i32(&mut r)?),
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
            for _ in 0..6 {
                float(&mut r)?;
            }
            let slot = i32(&mut r)?;
            let item = read_item(&mut r)?;
            if face > 5 && face != 255 {
                return Err(DecodeError::Invalid.into());
            }
            ClientPacket::UseItem(BlockUse {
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
        id => return Ok(ClientPacket::Unsupported(id)),
    };
    r.finish()?;
    Ok(packet)
}
/// PlayStatus 0/1/2/3 em BE32.
pub fn play_status(status: i32) -> Vec<u8> {
    let mut out = vec![2];
    out.extend(status.to_be_bytes());
    out
}
/// Estado inicial, EntityID local sempre zero conforme referência histórica.
pub fn start_game(seed: i32, position: Position, game_mode: i32) -> Result<Vec<u8>, ProtocolError> {
    if !position.valid() || ![0, 1].contains(&game_mode) {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![9];
    out.extend(seed.to_be_bytes());
    out.push(0);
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
/// Estado auxiliar inicial: tempo, spawn, saúde, dificuldade e modo criativo.
pub fn initial_state(position: Position) -> Vec<Vec<u8>> {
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
    difficulty.extend(0i32.to_be_bytes());
    let mut settings = vec![0x31];
    for v in [0xeei32, 0, 0] {
        settings.extend(v.to_be_bytes());
    }
    vec![time, spawn, health, difficulty, settings]
}
/// Inventário criativo inicial limitado: nove blocos, slots restantes vazios.
pub fn inventory(slots: &[ItemStack; 36]) -> Vec<u8> {
    let mut out = vec![0x2e, 0];
    out.extend(36u16.to_be_bytes());
    for item in slots {
        put_item(&mut out, *item);
    }
    out.extend(9u16.to_be_bytes());
    for i in 0..9i32 {
        out.extend(i.to_be_bytes());
    }
    out
}
/// Catálogo criativo limitado, separado do inventário.
pub fn creative_items(items: &[ItemStack]) -> Result<Vec<u8>, ProtocolError> {
    if items.len() > 256 {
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
}
