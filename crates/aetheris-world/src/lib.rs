//! Chunks columns MCPE 0.15, cache LRU limitado e estado de bloco autoritativo.
use std::collections::BTreeMap;
pub mod agriculture;
pub mod biomes;
pub mod blocks;
pub mod climate;
pub mod explosion;
pub mod fire;
mod fluid_index;
pub mod landscape;
pub mod lighting;
pub mod medium;
pub mod moving;
pub mod nature;
pub mod nether;
mod noise3;
pub mod portals;
pub mod rails;
pub mod redstone;
pub mod terrain;
pub mod underground;
pub mod updates;
pub mod water;
/// Altura histórica de MCPE 0.15.10.
pub const HEIGHT: usize = 128;
/// Quantidade de blocos numa coluna de chunk 16x16x128.
pub const BLOCKS: usize = 16 * 16 * HEIGHT;
/// Payload columns: ids, metadata, sky/block light, heightmap, biome colors, extra count.
pub const COLUMNS_BYTES: usize = BLOCKS + 3 * (BLOCKS / 2) + 256 + 1024 + 4;
/// Reserva payload e representação encoded, mais overhead limitado por entrada.
pub const CACHE_ENTRY_BYTES: usize = 2 * COLUMNS_BYTES + 512 + 20480 + BLOCKS / 2;
const DATA: usize = BLOCKS;
const SKY: usize = DATA + BLOCKS / 2;
const HEIGHTMAP: usize = BLOCKS + 3 * (BLOCKS / 2);
const BIOME: usize = HEIGHTMAP + 256;
/// Coordenadas inteiras de chunk, inclusive negativas.
#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq, Ord, PartialOrd)]
pub struct ChunkPos {
    /// Eixo x em chunks.
    pub x: i32,
    /// Eixo z em chunks.
    pub z: i32,
}
impl ChunkPos {
    /// Divisão euclidiana mantém blocos negativos no chunk correto.
    pub fn from_block(x: i32, z: i32) -> Self {
        Self {
            x: x.div_euclid(16),
            z: z.div_euclid(16),
        }
    }
    /// Origem de um chunk inteiramente endereçável por coordenadas de bloco i32.
    /// Geradores matemáticos aceitam domínio maior; o cache simulado não o aceita.
    pub fn block_origin(self) -> Result<[i32; 2], WorldError> {
        let x = self.x.checked_mul(16).ok_or(WorldError::Invalid)?;
        let z = self.z.checked_mul(16).ok_or(WorldError::Invalid)?;
        x.checked_add(15).ok_or(WorldError::Invalid)?;
        z.checked_add(15).ok_or(WorldError::Invalid)?;
        Ok([x, z])
    }
    /// Coordenadas locais verificáveis, também para negativos.
    pub fn local(x: i32, z: i32) -> (u8, u8) {
        (x.rem_euclid(16) as u8, z.rem_euclid(16) as u8)
    }
}
/// Bloco legado sem NBT/entity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Block {
    /// ID de oito bits.
    pub id: u8,
    /// Metadata de quatro bits.
    pub data: u8,
}
/// Erros distinguem chunk ausente, dados inválidos e cache sem espaço seguro.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum WorldError {
    /// Coordenada/data fora dos limites.
    #[error("coordenada ou bloco inválido")]
    Invalid,
    /// Chunk não residente; requer carregar fora do tick.
    #[error("chunk não carregado")]
    Missing,
    /// Não descarta dados dirty quando a cota é atingida.
    #[error("cache de chunks sem espaço; aguarde persistência")]
    Capacity,
}
fn index(x: u8, y: u8, z: u8) -> Result<usize, WorldError> {
    if x >= 16 || z >= 16 || y as usize >= HEIGHT {
        return Err(WorldError::Invalid);
    }
    Ok(((x as usize) << 11) | ((z as usize) << 7) | y as usize)
}
fn nibble(bytes: &[u8], base: usize, index: usize) -> u8 {
    (bytes[base + index / 2] >> (4 * (index % 2))) & 15
}
fn set_nibble(bytes: &mut [u8], base: usize, index: usize, value: u8) {
    let at = base + index / 2;
    let shift = 4 * (index % 2);
    bytes[at] = (bytes[at] & !(15 << shift)) | ((value & 15) << shift);
}
/// Chunk de terreno em formato de colunas histórico; sem tile entities/extra data nesta etapa.
#[derive(Clone)]
pub struct Chunk {
    pos: ChunkPos,
    bytes: Vec<u8>,
}
impl Chunk {
    /// Gerador plano determinístico: bedrock, duas camadas dirt e grass em y=3.
    pub fn flat(pos: ChunkPos) -> Self {
        let mut c = Self {
            pos,
            bytes: vec![0; COLUMNS_BYTES],
        };
        for x in 0..16u8 {
            for z in 0..16u8 {
                for (y, id) in [7, 3, 3, 2].into_iter().enumerate() {
                    c.bytes[index(x, y as u8, z).expect("posição gerada")] = id;
                }
                c.recalculate_column(x, z);
                let column = (z as usize * 16 + x as usize) * 4;
                c.bytes[BIOME + column..BIOME + column + 4]
                    .copy_from_slice(&0x0185b24au32.to_be_bytes());
            }
        }
        c
    }
    /// Valida um payload próprio de columns com extra count zero.
    pub fn from_columns(pos: ChunkPos, bytes: Vec<u8>) -> Result<Self, WorldError> {
        if bytes.len() != COLUMNS_BYTES
            || bytes[COLUMNS_BYTES - 4..] != [0; 4]
            || bytes[HEIGHTMAP..HEIGHTMAP + 256].iter().any(|v| *v >= 128)
        {
            return Err(WorldError::Invalid);
        }
        Ok(Self { pos, bytes })
    }
    /// Posição imutável usada como chave de armazenamento.
    pub fn position(&self) -> ChunkPos {
        self.pos
    }
    /// Payload de transmissão, sem alteração em disco ou cópia.
    pub fn columns(&self) -> &[u8] {
        &self.bytes
    }
    /// Remove solar light for the historical Nether before preparing network columns.
    pub fn clear_sky(&mut self) {
        self.bytes[SKY..SKY + BLOCKS / 2].fill(0);
    }
    fn clear_sky_column(&mut self, x: u8, z: u8) {
        let i = index(x, 0, z).expect("valid column");
        self.bytes[SKY + i / 2..SKY + i / 2 + 64].fill(0);
    }
    /// Bloco mais alto da coluna residente, incluindo alterações já aplicadas.
    pub fn highest_block(&self, x: u8, z: u8) -> Result<u8, WorldError> {
        index(x, 0, z)?;
        Ok(self.bytes[HEIGHTMAP + z as usize * 16 + x as usize])
    }
    /// Leitura limitada de bloco/metadata.
    pub fn block(&self, x: u8, y: u8, z: u8) -> Result<Block, WorldError> {
        let i = index(x, y, z)?;
        Ok(Block {
            id: self.bytes[i],
            data: nibble(&self.bytes, DATA, i),
        })
    }
    /// Atualiza bloco e luz vertical simplificada; não simula propagação lateral.
    pub fn set_block(&mut self, x: u8, y: u8, z: u8, block: Block) -> Result<(), WorldError> {
        if block.data > 15 {
            return Err(WorldError::Invalid);
        }
        let i = index(x, y, z)?;
        let id_changed = self.bytes[i] != block.id;
        self.bytes[i] = block.id;
        set_nibble(&mut self.bytes, DATA, i, block.data);
        if id_changed {
            self.recalculate_column(x, z);
        }
        Ok(())
    }
    fn recalculate_column(&mut self, x: u8, z: u8) {
        let top = (0..128u8)
            .rev()
            .find(|y| self.bytes[index(x, *y, z).expect("posição interna")] != 0)
            .unwrap_or(0);
        self.bytes[HEIGHTMAP + z as usize * 16 + x as usize] = top;
        let mut sky = 15u8;
        for y in (0..128u8).rev() {
            sky = sky.saturating_sub(blocks::sky_opacity(
                self.bytes[index(x, y, z).expect("posição interna")],
            ));
            set_nibble(
                &mut self.bytes,
                SKY,
                index(x, y, z).expect("posição interna"),
                sky,
            );
        }
    }
}
struct Cached {
    direct_sky: Box<[u8; BLOCKS / 2]>,
    light_scan: usize,
    light_publish: bool,
    farm: Box<[u64; 512]>,
    winter: Box<[u64; 512]>,
    redstone: Box<[u64; 512]>,
    fluids: Box<[u64; 512]>,
    portals: Box<[u64; 512]>,
    portal_count: usize,
    chunk: Chunk,
    used: u64,
    revision: u64,
    saved_revision: u64,
}
/// Cache autoritativo, sem locks internos; um único simulation owner faz mutações.
pub struct World {
    chunks: BTreeMap<ChunkPos, Cached>,
    capacity: usize,
    clock: u64,
    farm_cursor: Option<(ChunkPos, usize)>,
    portal_cursor: Option<(ChunkPos, usize)>,
    winter_cursor: Option<(ChunkPos, usize)>,
    redstone_cursor: Option<(ChunkPos, usize)>,
    wire_cursor: Option<(ChunkPos, usize)>,
    mob_cursor: Option<(ChunkPos, usize)>,
    surface_cursor: Option<(ChunkPos, u16)>,
    raining: bool,
    pub(crate) nether: bool,
    moving: moving::MotionCollisions,
    updates: updates::NeighborUpdates,
    lighting: lighting::LightQueue,
}
impl World {
    /// Cota em bytes de payload, com margem estrutural finita por entrada.
    pub fn new(memory_bytes: usize) -> Result<Self, WorldError> {
        let capacity = memory_bytes / CACHE_ENTRY_BYTES;
        if capacity == 0 {
            return Err(WorldError::Capacity);
        }
        Ok(Self {
            chunks: BTreeMap::new(),
            capacity,
            clock: 0,
            farm_cursor: None,
            portal_cursor: None,
            winter_cursor: None,
            redstone_cursor: None,
            wire_cursor: None,
            mob_cursor: None,
            surface_cursor: None,
            raining: false,
            nether: false,
            moving: Default::default(),
            updates: Default::default(),
            lighting: Default::default(),
        })
    }
    /// Aplica regras físicas antes de inserir chunks; a dimensão acompanha o mundo.
    pub fn set_nether(&mut self, enabled: bool) {
        assert!(
            self.chunks.is_empty(),
            "dimensão precisa ser fixada antes de carregar chunks"
        );
        self.nether = enabled;
    }
    /// Dimensão sem céu, chuva ou água natural.
    pub fn is_nether(&self) -> bool {
        self.nether
    }
    /// Contagem de chunks realmente residentes.
    pub fn loaded(&self) -> usize {
        self.chunks.len()
    }
    /// Verifica residência sem promover uma cópia no LRU.
    pub fn contains(&self, pos: ChunkPos) -> bool {
        self.chunks.contains_key(&pos)
    }
    /// Revisão atual, sem copiar os bytes do terreno.
    pub fn revision(&self, pos: ChunkPos) -> Result<u64, WorldError> {
        self.chunks
            .get(&pos)
            .map(|c| c.revision)
            .ok_or(WorldError::Missing)
    }
    /// Capacidade máxima do cache.
    pub fn capacity(&self) -> usize {
        self.capacity
    }
    /// Insere chunk carregado. LRU elimina somente entradas persistidas e não fixadas.
    pub fn insert(&mut self, mut chunk: Chunk, pinned: &[ChunkPos]) -> Result<(), WorldError> {
        if self.nether {
            chunk.clear_sky();
        }
        let pos = chunk.position();
        pos.block_origin()?;
        if self.chunks.contains_key(&pos) {
            return Ok(());
        }
        if self.chunks.len() >= self.capacity {
            let evict = self
                .chunks
                .iter()
                .filter(|(p, c)| c.revision == c.saved_revision && !pinned.contains(p))
                .min_by_key(|(_, c)| c.used)
                .map(|(p, _)| *p)
                .ok_or(WorldError::Capacity)?;
            self.chunks.remove(&evict);
            self.light_chunk_loaded(evict);
        }
        self.clock = self.clock.saturating_add(1);
        self.chunks.insert(
            pos,
            Cached {
                direct_sky: if self.nether {
                    Box::new([0; BLOCKS / 2])
                } else {
                    lighting::direct_sky(&chunk)
                },
                light_scan: 0,
                light_publish: false,
                farm: agriculture::index_chunk(&chunk),
                winter: climate::index_chunk(&chunk),
                redstone: redstone::index_chunk(&chunk),
                fluids: fluid_index::index_chunk(&chunk),
                portals: portals::index_chunk(&chunk),
                portal_count: chunk.bytes[..BLOCKS]
                    .iter()
                    .filter(|id| matches!(id, 90 | 51))
                    .count(),
                chunk,
                used: self.clock,
                revision: 0,
                saved_revision: 0,
            },
        );
        self.light_chunk_loaded(pos);
        Ok(())
    }
    /// Chunk sem conceder referência mutável à aplicação externa.
    pub fn chunk(&mut self, pos: ChunkPos) -> Result<&Chunk, WorldError> {
        self.clock = self.clock.saturating_add(1);
        let c = self.chunks.get_mut(&pos).ok_or(WorldError::Missing)?;
        c.used = self.clock;
        Ok(&c.chunk)
    }
    /// Acesso por coordenadas globais.
    pub fn block(&mut self, x: i32, y: u8, z: i32) -> Result<Block, WorldError> {
        let pos = ChunkPos::from_block(x, z);
        let (x, z) = ChunkPos::local(x, z);
        self.chunk(pos)?.block(x, y, z)
    }
    /// Mutação marca uma revisão; confirmação de gravação antiga nunca limpa revisão nova.
    pub fn set_block(&mut self, x: i32, y: u8, z: i32, block: Block) -> Result<u64, WorldError> {
        let global = [x, i32::from(y), z];
        let pos = ChunkPos::from_block(x, z);
        let (x, z) = ChunkPos::local(x, z);
        let c = self.chunks.get_mut(&pos).ok_or(WorldError::Missing)?;
        let revision = c.revision.checked_add(1).ok_or(WorldError::Capacity)?;
        let before = c.chunk.block(x, y, z)?;
        c.chunk.set_block(x, y, z, block)?;
        if self.nether {
            c.chunk.clear_sky_column(x, z);
        }
        let i = index(x, y, z)?;
        agriculture::mark(&mut c.farm, i, block.id);
        climate::mark(&mut c.winter, i, block.id);
        redstone::mark(&mut c.redstone, i, block.id);
        fluid_index::mark(&mut c.fluids, i, block.id);
        portals::mark(&mut c.portals, i, block.id);
        c.portal_count = c.portal_count - usize::from(matches!(before.id, 90 | 51))
            + usize::from(matches!(block.id, 90 | 51));
        c.revision = revision;
        if before.id != block.id {
            self.light_column_changed(global);
        }
        self.notify_block_change(global);
        Ok(revision)
    }
    /// Marca alterações de block entities sem recalcular o terreno imutado.
    pub fn touch(&mut self, pos: ChunkPos) -> Result<u64, WorldError> {
        let c = self.chunks.get_mut(&pos).ok_or(WorldError::Missing)?;
        c.revision = c.revision.checked_add(1).ok_or(WorldError::Capacity)?;
        Ok(c.revision)
    }
    /// Snapshot limitado a uma cópia para worker de disco.
    pub fn snapshot(&self, pos: ChunkPos) -> Result<(u64, Chunk), WorldError> {
        let c = self.chunks.get(&pos).ok_or(WorldError::Missing)?;
        Ok((c.revision, c.chunk.clone()))
    }
    /// Chunks que requerem gravação; bounded pelo tamanho do cache.
    pub fn dirty(&self) -> Vec<ChunkPos> {
        self.chunks
            .iter()
            .filter(|(_, c)| c.revision != c.saved_revision)
            .map(|(p, _)| *p)
            .collect()
    }
    /// Confirma revisão persistida sem perder mutações concorrentes no tempo.
    pub fn mark_saved(&mut self, pos: ChunkPos, revision: u64) {
        if let Some(c) = self.chunks.get_mut(&pos) {
            c.saved_revision = c.saved_revision.max(revision.min(c.revision));
        }
    }
}
/// Ordem determinística por distância ao centro, sem fila proporcional a valores do cliente.
pub fn view_chunks(center: ChunkPos, radius: u8) -> Result<Vec<ChunkPos>, WorldError> {
    if !(1..=4).contains(&radius) {
        return Err(WorldError::Invalid);
    }
    let r = radius as i32;
    let mut positions = Vec::with_capacity(((r * 2 + 1).pow(2)) as usize);
    for dx in -r..=r {
        for dz in -r..=r {
            positions.push(ChunkPos {
                x: center.x.checked_add(dx).ok_or(WorldError::Invalid)?,
                z: center.z.checked_add(dz).ok_or(WorldError::Invalid)?,
            });
        }
    }
    positions.sort_by_key(|p| ((p.x - center.x).pow(2) + (p.z - center.z).pow(2), p.x, p.z));
    Ok(positions)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_layout_nibbles_and_negative_coordinates() {
        let pos = ChunkPos::from_block(-1, -17);
        assert_eq!(pos, ChunkPos { x: -1, z: -2 });
        assert_eq!(ChunkPos::local(-1, -17), (15, 15));
        let mut c = Chunk::flat(pos);
        assert_eq!(c.columns().len(), 83204);
        assert_eq!(c.columns()[0], 7);
        assert_eq!(c.columns()[3], 2);
        assert_eq!(c.columns()[HEIGHTMAP], 3);
        assert_eq!(c.columns()[BIOME..BIOME + 4], 0x0185b24au32.to_be_bytes());
        c.set_block(15, 5, 15, Block { id: 4, data: 9 }).unwrap();
        let i = (15 << 11) | (15 << 7) | 5;
        assert_eq!(c.columns()[i], 4);
        assert_eq!(c.block(15, 5, 15).unwrap(), Block { id: 4, data: 9 });
        assert!(c.block(16, 1, 0).is_err());
    }
    #[test]
    fn dirty_eviction_and_stale_save_ack_are_safe() {
        let a = ChunkPos { x: 0, z: 0 };
        let b = ChunkPos { x: 1, z: 0 };
        let mut world = World::new(CACHE_ENTRY_BYTES).unwrap();
        world.insert(Chunk::flat(a), &[]).unwrap();
        let rev = world.set_block(0, 5, 0, Block { id: 4, data: 0 }).unwrap();
        assert!(world.insert(Chunk::flat(b), &[]).is_err());
        world.set_block(0, 6, 0, Block { id: 1, data: 0 }).unwrap();
        world.mark_saved(a, rev);
        assert_eq!(world.dirty(), vec![a]);
        world.mark_saved(a, 2);
        assert!(world.insert(Chunk::flat(b), &[a]).is_err());
        world.insert(Chunk::flat(b), &[]).unwrap();
        assert_eq!(world.loaded(), 1);
    }
    #[test]
    fn view_distance_is_bounded_and_center_first() {
        let center = ChunkPos { x: -3, z: 2 };
        let positions = view_chunks(center, 2).unwrap();
        assert_eq!(positions.len(), 25);
        assert_eq!(positions[0], center);
        assert!(view_chunks(center, 255).is_err());
    }
}

#[cfg(test)]
mod generation_tests;
