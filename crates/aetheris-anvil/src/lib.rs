//! Leitor limitado de terreno Anvil histórico do PocketMine, somente leitura.
//!
//! Decodifica terreno histórico; o servidor o integra por worker com overlay separado.
use aetheris_world::{BLOCKS, COLUMNS_BYTES, Chunk, ChunkPos};
use std::{
    fs::File,
    io::{self, Cursor, Read, Seek, SeekFrom},
    path::Path,
};

pub mod nbt;
use nbt::Tag;

const SECTOR: u64 = 4096;
const HEADER: u64 = 2 * SECTOR;
/// Maior arquivo endereçável por offset de setor de 24 bits e contagem de 8 bits.
pub const MAX_REGION_BYTES: u64 = (0xff_ffff + 255) * SECTOR;
/// Máximo de bytes comprimidos por chunk, excluindo o byte de compressão.
pub const MAX_COMPRESSED_BYTES: usize = 1024 * 1024;
/// Máximo de bytes NBT expandidos aceitos por chunk.
pub const MAX_DECOMPRESSED_BYTES: usize = 1024 * 1024;

/// Erros explícitos de leitura, validação e representação do terreno.
#[derive(Debug, thiserror::Error)]
pub enum AnvilError {
    /// Falha de abertura, posicionamento, leitura ou descompressão.
    #[error("E/S Anvil: {0}")]
    Io(#[from] io::Error),
    /// Cabeçalho MCA ou registro de chunk inválido.
    #[error("região Anvil inválida: {0}")]
    Region(&'static str),
    /// Estrutura ou valor NBT inválido.
    #[error("NBT Anvil inválido: {0}")]
    Nbt(&'static str),
    /// Entrada ou representação expandida excedeu um limite.
    #[error("limite Anvil excedido: {0}")]
    Limit(&'static str),
    /// Representação reconhecida exige suporte adicional para preservar os dados.
    #[error("dados Anvil não suportados: {0}")]
    Unsupported(&'static str),
    /// Coordenada solicitada pertence a outra região.
    #[error("coordenada do chunk fora da região")]
    Coordinate,
}

/// Metadados históricos preservados separadamente do payload columns.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChunkMetadata {
    /// Timestamp Unix sem sinal armazenado no cabeçalho MCA.
    pub timestamp: u32,
    /// NBT `LastUpdate`, quando presente.
    pub last_update: Option<i64>,
    /// NBT `InhabitedTime`, quando presente.
    pub inhabited_time: Option<i64>,
    /// NBT `TerrainPopulated`, quando presente.
    pub terrain_populated: Option<bool>,
    /// NBT `TerrainGenerated`, quando presente.
    pub terrain_generated: Option<bool>,
    /// NBT `LightPopulated`, quando presente.
    pub light_populated: Option<bool>,
}

/// Terreno e metadados validados, sem efeitos no servidor.
pub struct ImportedChunk {
    /// Chunk convertido para a representação histórica columns.
    pub chunk: Chunk,
    /// Valores preservados do cabeçalho da região e do NBT.
    pub metadata: ChunkMetadata,
}

#[derive(Clone, Copy, Default)]
struct Location {
    offset: u32,
    sectors: u8,
    timestamp: u32,
}

/// Arquivo de região aberto somente para leitura, com cabeçalho de 8 KiB validado.
pub struct Region {
    file: File,
    region_x: i32,
    region_z: i32,
    locations: [Location; 1024],
}

impl Region {
    /// Abre e valida localizações, limites de setores e sobreposições do cabeçalho.
    ///
    /// Coordenadas de região são explícitas e independem do nome do arquivo.
    pub fn open(path: impl AsRef<Path>, region_x: i32, region_z: i32) -> Result<Self, AnvilError> {
        let path = path.as_ref();
        if !std::fs::metadata(path)?.is_file() {
            return Err(AnvilError::Region("origem deve ser arquivo regular"));
        }
        if region_x.unsigned_abs() > 58593 || region_z.unsigned_abs() > 58593 {
            return Err(AnvilError::Coordinate);
        }
        let mut file = File::open(path)?;
        let metadata = file.metadata()?;
        if !metadata.is_file() {
            return Err(AnvilError::Region("origem aberta deve ser arquivo regular"));
        }
        let size = metadata.len();
        validate_region_size(size)?;
        let mut header = [0; HEADER as usize];
        file.read_exact(&mut header)?;
        let mut locations = [Location::default(); 1024];
        let mut ranges = Vec::with_capacity(1024);
        for (i, location) in locations.iter_mut().enumerate() {
            let at = i * 4;
            let packed = u32::from_be_bytes(
                header[at..at + 4]
                    .try_into()
                    .expect("four-byte header entry"),
            );
            let offset = packed >> 8;
            let sectors = packed as u8;
            let timestamp_at = SECTOR as usize + at;
            let timestamp = u32::from_be_bytes(
                header[timestamp_at..timestamp_at + 4]
                    .try_into()
                    .expect("four-byte timestamp"),
            );
            if offset == 0 && sectors == 0 {
                *location = Location {
                    timestamp,
                    ..Location::default()
                };
                continue;
            }
            if offset < 2 || sectors == 0 {
                return Err(AnvilError::Region(
                    "offset ou contagem de setores inválidos",
                ));
            }
            let start = u64::from(offset) * SECTOR;
            let end = start + u64::from(sectors) * SECTOR;
            if end > size {
                return Err(AnvilError::Region(
                    "reserva de setores do chunk ultrapassa o arquivo",
                ));
            }
            ranges.push((start, end));
            *location = Location {
                offset,
                sectors,
                timestamp,
            };
        }
        ranges.sort_unstable();
        if ranges.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return Err(AnvilError::Region(
                "reservas de setores de chunks sobrepostas",
            ));
        }
        Ok(Self {
            file,
            region_x,
            region_z,
            locations,
        })
    }

    /// Decodifica um chunk; uma entrada de localização zero resulta em `None`.
    ///
    /// Terreno ou entidades sem suporte e bytes inválidos resultam em erro.
    pub fn read_chunk(&mut self, pos: ChunkPos) -> Result<Option<ImportedChunk>, AnvilError> {
        self.read_chunk_data(pos, false)
            .map(|value| value.map(|v| v.0))
    }

    /// Lê terreno e NBT original para migração sem descartar entidades/tiles/ticks.
    /// O chamador deve converter e validar todos os registros antes de publicar.
    pub fn read_chunk_with_history(
        &mut self,
        pos: ChunkPos,
    ) -> Result<Option<(ImportedChunk, Vec<u8>)>, AnvilError> {
        self.read_chunk_data(pos, true)
    }

    /// Coordenadas ocupadas no cabeçalho, sem gerar chunks ausentes.
    pub fn chunk_positions(&self) -> Vec<ChunkPos> {
        self.locations
            .iter()
            .enumerate()
            .filter(|(_, l)| l.sectors != 0)
            .map(|(n, _)| ChunkPos {
                x: self.region_x * 32 + (n % 32) as i32,
                z: self.region_z * 32 + (n / 32) as i32,
            })
            .collect()
    }
    fn read_chunk_data(
        &mut self,
        pos: ChunkPos,
        history: bool,
    ) -> Result<Option<(ImportedChunk, Vec<u8>)>, AnvilError> {
        if pos.x.div_euclid(32) != self.region_x || pos.z.div_euclid(32) != self.region_z {
            return Err(AnvilError::Coordinate);
        }
        let index = pos.x.rem_euclid(32) as usize + 32 * pos.z.rem_euclid(32) as usize;
        let location = self.locations[index];
        if location.sectors == 0 {
            return Ok(None);
        }
        self.file
            .seek(SeekFrom::Start(u64::from(location.offset) * SECTOR))?;
        let mut prefix = [0; 5];
        self.file.read_exact(&mut prefix)?;
        let length =
            u32::from_be_bytes(prefix[..4].try_into().expect("four-byte record length")) as usize;
        if length < 2 || length as u64 > u64::from(location.sectors) * SECTOR - 4 {
            return Err(AnvilError::Region(
                "tamanho do registro do chunk incompatível com seus setores",
            ));
        }
        let compressed_length = length - 1;
        if compressed_length > MAX_COMPRESSED_BYTES {
            return Err(AnvilError::Limit("bytes comprimidos do chunk"));
        }
        if !matches!(prefix[4], 1 | 2) {
            return Err(AnvilError::Unsupported(
                "compressão deve ser gzip (1) ou zlib (2)",
            ));
        }
        let mut compressed = vec![0; compressed_length];
        self.file.read_exact(&mut compressed)?;
        let expanded = expand(&compressed, prefix[4])?;
        let root = nbt::parse(&expanded)?;
        Ok(Some((
            convert(&root, pos, location.timestamp, history)?,
            expanded,
        )))
    }
}

fn validate_region_size(size: u64) -> Result<(), AnvilError> {
    if size > MAX_REGION_BYTES {
        return Err(AnvilError::Limit("tamanho endereçável do arquivo MCA"));
    }
    if size < HEADER || !size.is_multiple_of(SECTOR) {
        return Err(AnvilError::Region(
            "arquivo deve conter setores completos de 4 KiB e cabeçalho de 8 KiB",
        ));
    }
    Ok(())
}

fn read_bounded(reader: &mut impl Read) -> Result<Vec<u8>, AnvilError> {
    let mut output = Vec::with_capacity(64 * 1024);
    let mut scratch = [0; 8192];
    loop {
        let count = reader.read(&mut scratch)?;
        if count == 0 {
            break;
        }
        if output.len() + count > MAX_DECOMPRESSED_BYTES {
            return Err(AnvilError::Limit("bytes expandidos do chunk"));
        }
        output.extend_from_slice(&scratch[..count]);
    }
    Ok(output)
}

fn expand(input: &[u8], compression: u8) -> Result<Vec<u8>, AnvilError> {
    if compression == 1 {
        let mut decoder = flate2::bufread::GzDecoder::new(Cursor::new(input));
        let expanded = read_bounded(&mut decoder)?;
        if decoder.get_ref().position() != input.len() as u64 {
            return Err(AnvilError::Region("bytes extras após o stream comprimido"));
        }
        return Ok(expanded);
    }
    // StreamEnd confirma o término do stream e do trailer zlib.
    // O inflater também valida o checksum Adler.
    let mut decoder = flate2::Decompress::new(true);
    let mut expanded = Vec::with_capacity(64 * 1024);
    let mut scratch = [0; 8192];
    loop {
        let before_in = decoder.total_in();
        let before_out = decoder.total_out();
        let status = decoder
            .decompress(
                &input[before_in as usize..],
                &mut scratch,
                flate2::FlushDecompress::None,
            )
            .map_err(|_| AnvilError::Region("stream zlib ou checksum inválido"))?;
        let written = (decoder.total_out() - before_out) as usize;
        if expanded.len() + written > MAX_DECOMPRESSED_BYTES {
            return Err(AnvilError::Limit("bytes expandidos do chunk"));
        }
        expanded.extend_from_slice(&scratch[..written]);
        if status == flate2::Status::StreamEnd {
            if decoder.total_in() != input.len() as u64 {
                return Err(AnvilError::Region("bytes extras após o stream comprimido"));
            }
            return Ok(expanded);
        }
        if decoder.total_in() == before_in && written == 0 {
            return Err(AnvilError::Region("stream zlib incompleto"));
        }
    }
}

fn field<'t, 'a>(compound: &'t Tag<'a>, key: &str) -> Result<Option<&'t Tag<'a>>, AnvilError> {
    let Tag::Compound(fields) = compound else {
        return Err(AnvilError::Nbt("esperado TAG_Compound"));
    };
    Ok(fields
        .iter()
        .find_map(|(name, value)| (*name == key).then_some(value)))
}

fn required<'t, 'a>(compound: &'t Tag<'a>, key: &str) -> Result<&'t Tag<'a>, AnvilError> {
    field(compound, key)?.ok_or(AnvilError::Nbt("campo obrigatório de terreno ausente"))
}

fn int(tag: &Tag<'_>) -> Result<i32, AnvilError> {
    if let Tag::Int(value) = tag {
        Ok(*value)
    } else {
        Err(AnvilError::Nbt("esperado TAG_Int"))
    }
}

fn bytes<'a>(tag: &Tag<'a>, length: usize) -> Result<&'a [u8], AnvilError> {
    match tag {
        Tag::Bytes(value) if value.len() == length => Ok(value),
        _ => Err(AnvilError::Nbt(
            "tipo ou comprimento incorreto de array de bytes",
        )),
    }
}

fn ints<'a>(tag: &Tag<'a>, length: usize) -> Result<&'a [u8], AnvilError> {
    match tag {
        Tag::Ints(value) if value.len() == length * 4 => Ok(value),
        _ => Err(AnvilError::Nbt(
            "tipo ou comprimento incorreto de array de inteiros",
        )),
    }
}

fn optional_long(level: &Tag<'_>, key: &str) -> Result<Option<i64>, AnvilError> {
    match field(level, key)? {
        None => Ok(None),
        Some(Tag::Long(value)) => Ok(Some(*value)),
        _ => Err(AnvilError::Nbt("tempo nos metadados deve ser TAG_Long")),
    }
}

fn optional_bool(level: &Tag<'_>, key: &str) -> Result<Option<bool>, AnvilError> {
    match field(level, key)? {
        None => Ok(None),
        Some(Tag::Byte(0)) => Ok(Some(false)),
        Some(Tag::Byte(1)) => Ok(Some(true)),
        _ => Err(AnvilError::Nbt(
            "flag nos metadados deve ser TAG_Byte zero ou um",
        )),
    }
}

fn convert(
    root: &Tag<'_>,
    pos: ChunkPos,
    timestamp: u32,
    history: bool,
) -> Result<ImportedChunk, AnvilError> {
    let level = required(root, "Level")?;
    if int(required(level, "xPos")?)? != pos.x || int(required(level, "zPos")?)? != pos.z {
        return Err(AnvilError::Nbt(
            "coordenadas NBT divergem do chunk solicitado",
        ));
    }
    if field(level, "Biomes")?.is_some() {
        return Err(AnvilError::Unsupported(
            "Biomes Java ou legado exige política explícita de conversão de biomes",
        ));
    }
    for key in ["Entities", "TileEntities", "TileTicks"] {
        if let Some(tag) = field(level, key)? {
            match tag {
                Tag::List(kind, values) if matches!(kind, 0 | 10) && values.is_empty() => (),
                Tag::List(10, _) if history => (),
                Tag::List(_, values) if !values.is_empty() => {
                    return Err(AnvilError::Unsupported(
                        "entidades, tile entities ou ticks agendados não vazios",
                    ));
                }
                _ => {
                    return Err(AnvilError::Nbt(
                        "campos de entidades ou ticks devem ser listas vazias de compounds",
                    ));
                }
            }
        }
    }
    if let Some(extra) = field(level, "ExtraData")?
        && bytes(extra, 4)? != [0; 4]
    {
        return Err(AnvilError::Unsupported("ExtraData diferente de zero"));
    }
    let heights = ints(required(level, "HeightMap")?, 256)?;
    let colors = ints(required(level, "BiomeColors")?, 256)?;
    let Tag::List(kind, sections) = required(level, "Sections")? else {
        return Err(AnvilError::Nbt("Sections deve ser lista de compounds"));
    };
    if (*kind != 10 && !(*kind == 0 && sections.is_empty())) || sections.len() > 8 {
        return Err(AnvilError::Unsupported(
            "Sections deve conter até oito compounds históricos",
        ));
    }
    let metadata = ChunkMetadata {
        timestamp,
        last_update: optional_long(level, "LastUpdate")?,
        inhabited_time: optional_long(level, "InhabitedTime")?,
        terrain_populated: optional_bool(level, "TerrainPopulated")?,
        terrain_generated: optional_bool(level, "TerrainGenerated")?,
        light_populated: optional_bool(level, "LightPopulated")?,
    };
    let mut columns = vec![0; COLUMNS_BYTES];
    const DATA: usize = BLOCKS;
    const SKY: usize = DATA + BLOCKS / 2;
    const LIGHT: usize = SKY + BLOCKS / 2;
    const HEIGHT: usize = LIGHT + BLOCKS / 2;
    const COLOR: usize = HEIGHT + 256;
    // EmptyChunkSection histórico fornece skylight completo e demais valores zero.
    columns[SKY..LIGHT].fill(0xff);
    for (index, height) in heights.as_chunks::<4>().0.iter().enumerate() {
        let height = i32::from_be_bytes(*height);
        if !(0..128).contains(&height) {
            return Err(AnvilError::Unsupported(
                "heightmap excede a altura MCPE de 128 blocos",
            ));
        }
        columns[HEIGHT + index] = height as u8;
    }
    columns[COLOR..COLOR + 1024].copy_from_slice(colors);
    let mut seen = [false; 8];
    for section in sections {
        let Tag::Byte(y) = required(section, "Y")? else {
            return Err(AnvilError::Nbt("Y da seção deve ser TAG_Byte"));
        };
        if !(0..8).contains(y) {
            return Err(AnvilError::Unsupported(
                "Y da seção fora da faixa MCPE de 0 a 7",
            ));
        }
        let y = *y as usize;
        if std::mem::replace(&mut seen[y], true) {
            return Err(AnvilError::Nbt("Y de seção duplicado"));
        }
        if let Some(add) = field(section, "Add")?
            && bytes(add, 2048)?.iter().any(|value| *value != 0)
        {
            return Err(AnvilError::Unsupported(
                "Add contém IDs de bloco acima de oito bits",
            ));
        }
        let blocks = bytes(required(section, "Blocks")?, 4096)?;
        let data = bytes(required(section, "Data")?, 2048)?;
        let sky = bytes(required(section, "SkyLight")?, 2048)?;
        let light = bytes(required(section, "BlockLight")?, 2048)?;
        for local_y in 0..16 {
            for z in 0..16 {
                for x in 0..16 {
                    let source = (local_y << 8) | (z << 4) | x;
                    let destination = (x << 11) | (z << 7) | (y << 4) | local_y;
                    columns[destination] = blocks[source];
                    for (base, source_bytes) in [(DATA, data), (SKY, sky), (LIGHT, light)] {
                        let nibble = (source_bytes[source / 2] >> (4 * (source % 2))) & 15;
                        let at = base + destination / 2;
                        let shift = 4 * (destination % 2);
                        columns[at] = (columns[at] & !(15 << shift)) | (nibble << shift);
                    }
                }
            }
        }
    }
    let chunk = Chunk::from_columns(pos, columns)
        .map_err(|_| AnvilError::Nbt("columns convertidas inválidas"))?;
    Ok(ImportedChunk { chunk, metadata })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn region_size_boundaries_are_checked_without_allocating_files() {
        for size in [
            HEADER,
            HEADER + SECTOR,
            MAX_REGION_BYTES - SECTOR,
            MAX_REGION_BYTES,
        ] {
            assert!(validate_region_size(size).is_ok(), "size={size}");
        }
        for size in [0, SECTOR, HEADER - 1, HEADER + 1, MAX_REGION_BYTES - 1] {
            assert!(
                matches!(validate_region_size(size), Err(AnvilError::Region(_))),
                "size={size}"
            );
        }
        // Exercise the real size limit without relying on filesystem sparse-file support.
        for size in [MAX_REGION_BYTES + 1, MAX_REGION_BYTES + SECTOR, u64::MAX] {
            assert!(
                matches!(validate_region_size(size), Err(AnvilError::Limit(_))),
                "size={size}"
            );
        }
    }
}
