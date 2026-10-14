//! MCA/NBT fixtures are built here independently of the reader under test.
use std::io::Write;

use aetheris_anvil::Region;
use aetheris_world::{BLOCKS, Block, ChunkPos};
use flate2::{Compression, write::GzEncoder, write::ZlibEncoder};
use tempfile::NamedTempFile;

const SECTOR: usize = 4096;
const HEADER: usize = 2 * SECTOR;
const DATA: usize = BLOCKS;
const SKY: usize = DATA + BLOCKS / 2;
const BLOCK_LIGHT: usize = SKY + BLOCKS / 2;
const HEIGHT_MAP: usize = BLOCK_LIGHT + BLOCKS / 2;
const BIOME_COLORS: usize = HEIGHT_MAP + 256;
const POS: ChunkPos = ChunkPos { x: -33, z: -1 };
const REGION: (i32, i32) = (-2, -1);

#[derive(Clone)]
enum Tag {
    Byte(i8),
    Int(i32),
    Long(i64),
    String(String),
    ByteArray(Vec<u8>),
    List(u8, Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    fn id(&self) -> u8 {
        match self {
            Self::Byte(_) => 1,
            Self::Int(_) => 3,
            Self::Long(_) => 4,
            Self::ByteArray(_) => 7,
            Self::String(_) => 8,
            Self::List(_, _) => 9,
            Self::Compound(_) => 10,
            Self::IntArray(_) => 11,
            Self::LongArray(_) => 12,
        }
    }

    fn write_payload(&self, bytes: &mut Vec<u8>) {
        match self {
            Self::Byte(value) => bytes.push(*value as u8),
            Self::Int(value) => bytes.extend(value.to_be_bytes()),
            Self::Long(value) => bytes.extend(value.to_be_bytes()),
            Self::String(value) => write_string(bytes, value),
            Self::ByteArray(values) => {
                bytes.extend((values.len() as i32).to_be_bytes());
                bytes.extend(values);
            }
            Self::List(element_type, values) => {
                bytes.push(*element_type);
                bytes.extend((values.len() as i32).to_be_bytes());
                for value in values {
                    assert_eq!(value.id(), *element_type);
                    value.write_payload(bytes);
                }
            }
            Self::Compound(fields) => {
                for (name, value) in fields {
                    bytes.push(value.id());
                    write_string(bytes, name);
                    value.write_payload(bytes);
                }
                bytes.push(0);
            }
            Self::IntArray(values) => {
                bytes.extend((values.len() as i32).to_be_bytes());
                for value in values {
                    bytes.extend(value.to_be_bytes());
                }
            }
            Self::LongArray(values) => {
                bytes.extend((values.len() as i32).to_be_bytes());
                for value in values {
                    bytes.extend(value.to_be_bytes());
                }
            }
        }
    }
}

fn write_string(bytes: &mut Vec<u8>, value: &str) {
    bytes.extend(u16::try_from(value.len()).unwrap().to_be_bytes());
    bytes.extend(value.as_bytes());
}

fn compound(fields: Vec<(&str, Tag)>) -> Tag {
    Tag::Compound(
        fields
            .into_iter()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    )
}

fn fields_mut(tag: &mut Tag) -> &mut Vec<(String, Tag)> {
    match tag {
        Tag::Compound(fields) => fields,
        _ => panic!("fixture must be a compound"),
    }
}

fn field_mut<'a>(tag: &'a mut Tag, name: &str) -> &'a mut Tag {
    &mut fields_mut(tag)
        .iter_mut()
        .find(|(key, _)| key == name)
        .unwrap()
        .1
}

fn remove_field(tag: &mut Tag, name: &str) {
    fields_mut(tag).retain(|(key, _)| key != name);
}

fn nbt(level: Tag) -> Vec<u8> {
    let root = compound(vec![("Level", level)]);
    let mut bytes = vec![root.id()];
    write_string(&mut bytes, "");
    root.write_payload(&mut bytes);
    bytes
}

fn section(y: i8) -> Tag {
    compound(vec![
        ("Y", Tag::Byte(y)),
        ("Blocks", Tag::ByteArray(vec![0; 4096])),
        ("Data", Tag::ByteArray(vec![0; 2048])),
        ("SkyLight", Tag::ByteArray(vec![255; 2048])),
        ("BlockLight", Tag::ByteArray(vec![0; 2048])),
    ])
}

fn level(sections: Vec<Tag>) -> Tag {
    compound(vec![
        ("xPos", Tag::Int(POS.x)),
        ("zPos", Tag::Int(POS.z)),
        ("Sections", Tag::List(10, sections)),
        ("HeightMap", Tag::IntArray(vec![0; 256])),
        ("BiomeColors", Tag::IntArray(vec![0; 256])),
        ("LastUpdate", Tag::Long(0x1_0203_0405)),
        ("InhabitedTime", Tag::Long(123_456)),
        ("TerrainPopulated", Tag::Byte(1)),
        ("TerrainGenerated", Tag::Byte(0)),
        ("LightPopulated", Tag::Byte(1)),
        ("Entities", Tag::List(10, vec![])),
        ("TileEntities", Tag::List(10, vec![])),
        ("TileTicks", Tag::List(10, vec![])),
        ("ExtraData", Tag::ByteArray(vec![0; 4])),
    ])
}

fn set_nibble(bytes: &mut [u8], index: usize, value: u8) {
    let shift = 4 * (index % 2);
    bytes[index / 2] = (bytes[index / 2] & !(15 << shift)) | (value << shift);
}

fn nibble(bytes: &[u8], base: usize, index: usize) -> u8 {
    (bytes[base + index / 2] >> (4 * (index % 2))) & 15
}

fn voxel(x: usize, y: usize, z: usize) -> (u8, u8, u8, u8) {
    (
        (1 + (17 * x + 3 * y + 9 * z) % 250) as u8,
        ((x + 3 * y + 2 * z) % 16) as u8,
        (15 - (x + y + z) % 16) as u8,
        ((2 * x + 7 * y + 3 * z) % 16) as u8,
    )
}

fn patterned_section(section_y: i8) -> Tag {
    let mut blocks = vec![0; 4096];
    let mut data = vec![0; 2048];
    let mut sky = vec![0; 2048];
    let mut light = vec![0; 2048];
    for y in 0..16 {
        for z in 0..16 {
            for x in 0..16 {
                let source = (y << 8) | (z << 4) | x;
                let (id, metadata, sky_light, block_light) =
                    voxel(x, section_y as usize * 16 + y, z);
                blocks[source] = id;
                set_nibble(&mut data, source, metadata);
                set_nibble(&mut sky, source, sky_light);
                set_nibble(&mut light, source, block_light);
            }
        }
    }
    compound(vec![
        ("Y", Tag::Byte(section_y)),
        ("Blocks", Tag::ByteArray(blocks)),
        ("Data", Tag::ByteArray(data)),
        ("SkyLight", Tag::ByteArray(sky)),
        ("BlockLight", Tag::ByteArray(light)),
        ("Add", Tag::ByteArray(vec![0; 2048])),
    ])
}

fn compressed(kind: u8, bytes: &[u8]) -> Vec<u8> {
    match kind {
        1 => {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        2 => {
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(bytes).unwrap();
            encoder.finish().unwrap()
        }
        _ => panic!("unsupported fixture compression"),
    }
}

fn location_index(pos: ChunkPos) -> usize {
    pos.z.rem_euclid(32) as usize * 32 + pos.x.rem_euclid(32) as usize
}

fn set_location(bytes: &mut [u8], pos: ChunkPos, sector: u32, count: u8) {
    let index = location_index(pos) * 4;
    bytes[index..index + 3].copy_from_slice(&sector.to_be_bytes()[1..]);
    bytes[index + 3] = count;
}

fn region_bytes(kind: u8, payload: &[u8]) -> Vec<u8> {
    let sectors = (payload.len() + 5).div_ceil(SECTOR);
    let mut bytes = vec![0; HEADER + sectors * SECTOR];
    set_location(&mut bytes, POS, 2, u8::try_from(sectors).unwrap());
    let timestamp = SECTOR + location_index(POS) * 4;
    bytes[timestamp..timestamp + 4].copy_from_slice(&0x89ab_cdefu32.to_be_bytes());
    bytes[HEADER..HEADER + 4].copy_from_slice(&(payload.len() as u32 + 1).to_be_bytes());
    bytes[HEADER + 4] = kind;
    bytes[HEADER + 5..HEADER + 5 + payload.len()].copy_from_slice(payload);
    bytes
}

fn fixture(bytes: &[u8]) -> NamedTempFile {
    let mut file = NamedTempFile::new().unwrap();
    file.write_all(bytes).unwrap();
    file.flush().unwrap();
    file
}

fn reject_region(bytes: &[u8]) {
    let file = fixture(bytes);
    if let Ok(mut region) = Region::open(file.path(), REGION.0, REGION.1) {
        assert!(region.read_chunk(POS).is_err(), "invalid MCA was accepted");
    }
}

fn reject_nbt(level: Tag) {
    reject_raw_nbt(&nbt(level));
}

fn reject_raw_nbt(bytes: &[u8]) {
    reject_region(&region_bytes(2, &compressed(2, bytes)));
}

#[test]
fn gzip_and_zlib_preserve_negative_coordinates_voxels_lights_and_metadata() {
    let heights: Vec<i32> = (0..256).map(|i| (i * 7 + (i / 16) * 19) % 128).collect();
    let colors: Vec<i32> = (0..256)
        .map(|i| (0x8100_0000u32 | (i as u32 * 0x0001_0203)) as i32)
        .collect();
    let mut source = level(vec![patterned_section(7), patterned_section(2)]);
    *field_mut(&mut source, "HeightMap") = Tag::IntArray(heights.clone());
    *field_mut(&mut source, "BiomeColors") = Tag::IntArray(colors.clone());
    for kind in [1, 2] {
        let mut source = source.clone();
        if kind == 1 {
            for name in ["Entities", "TileEntities", "TileTicks"] {
                *field_mut(&mut source, name) = Tag::List(0, vec![]);
            }
        }
        let original_mca = region_bytes(kind, &compressed(kind, &nbt(source)));
        let file = fixture(&original_mca);
        let mut region = Region::open(file.path(), REGION.0, REGION.1).unwrap();
        let imported = region.read_chunk(POS).unwrap().unwrap();
        assert_eq!(imported.chunk.position(), POS);
        assert_eq!(imported.metadata.timestamp, 0x89ab_cdef);
        assert_eq!(imported.metadata.last_update, Some(0x1_0203_0405));
        assert_eq!(imported.metadata.inhabited_time, Some(123_456));
        assert_eq!(imported.metadata.terrain_populated, Some(true));
        assert_eq!(imported.metadata.terrain_generated, Some(false));
        assert_eq!(imported.metadata.light_populated, Some(true));
        let columns = imported.chunk.columns();
        for x in 0..16 {
            for z in 0..16 {
                for y in 0..128 {
                    let index = (x << 11) | (z << 7) | y;
                    let (id, data, sky, light) = if y / 16 == 2 || y / 16 == 7 {
                        voxel(x, y, z)
                    } else {
                        (0, 0, 15, 0)
                    };
                    assert_eq!(
                        imported.chunk.block(x as u8, y as u8, z as u8).unwrap(),
                        Block { id, data },
                        "compression={kind}, voxel=({x},{y},{z})"
                    );
                    assert_eq!(nibble(columns, SKY, index), sky);
                    assert_eq!(nibble(columns, BLOCK_LIGHT, index), light);
                }
            }
        }
        for column in 0..256 {
            assert_eq!(columns[HEIGHT_MAP + column], heights[column] as u8);
            let offset = BIOME_COLORS + column * 4;
            assert_eq!(&columns[offset..offset + 4], &colors[column].to_be_bytes());
        }
        assert_eq!(&columns[columns.len() - 4..], &[0; 4]);
        assert!(
            region
                .read_chunk(ChunkPos { x: -34, z: -1 })
                .unwrap()
                .is_none()
        );
        assert_eq!(std::fs::read(file.path()).unwrap(), original_mca);
    }
}

#[test]
fn absent_optional_fields_and_empty_sections_are_accepted() {
    let mut source = level(vec![]);
    for name in [
        "LastUpdate",
        "InhabitedTime",
        "TerrainPopulated",
        "TerrainGenerated",
        "LightPopulated",
        "Entities",
        "TileEntities",
        "TileTicks",
        "ExtraData",
    ] {
        remove_field(&mut source, name);
    }
    *field_mut(&mut source, "Sections") = Tag::List(0, vec![]);
    let file = fixture(&region_bytes(2, &compressed(2, &nbt(source))));
    let mut region = Region::open(file.path(), REGION.0, REGION.1).unwrap();
    let imported = region.read_chunk(POS).unwrap().unwrap();
    assert_eq!(imported.metadata.last_update, None);
    assert_eq!(imported.metadata.inhabited_time, None);
    assert_eq!(imported.metadata.terrain_populated, None);
    assert_eq!(imported.metadata.terrain_generated, None);
    assert_eq!(imported.metadata.light_populated, None);
    let columns = imported.chunk.columns();
    assert!(columns[..SKY].iter().all(|&value| value == 0));
    assert!(columns[SKY..BLOCK_LIGHT].iter().all(|&value| value == 255));
    assert!(columns[BLOCK_LIGHT..].iter().all(|&value| value == 0));
}

#[test]
fn empty_region_and_wrong_region_coordinates_are_distinct() {
    let file = fixture(&vec![0; HEADER]);
    let mut region = Region::open(file.path(), REGION.0, REGION.1).unwrap();
    assert!(region.read_chunk(POS).unwrap().is_none());
    for pos in [ChunkPos { x: -65, z: -1 }, ChunkPos { x: -33, z: 0 }] {
        assert!(region.read_chunk(pos).is_err());
    }
}

#[test]
fn invalid_header_sector_ranges_and_overlaps_are_rejected() {
    for size in [0, SECTOR, HEADER - 1] {
        reject_region(&vec![0; size]);
    }
    for (sector, count) in [(0, 1), (2, 0), (1, 1), (3, 1), (2, 2), (0xff_ffff, 255)] {
        let mut bytes = vec![0; HEADER + SECTOR];
        set_location(&mut bytes, POS, sector, count);
        reject_region(&bytes);
    }
    let mut bytes = region_bytes(2, &compressed(2, &nbt(level(vec![]))));
    set_location(&mut bytes, ChunkPos { x: -34, z: -1 }, 2, 1);
    reject_region(&bytes);
    let directory = tempfile::tempdir().unwrap();
    assert!(Region::open(directory.path(), REGION.0, REGION.1).is_err());
    let oversized = NamedTempFile::new().unwrap();
    oversized
        .as_file()
        .set_len(aetheris_anvil::MAX_REGION_BYTES + SECTOR as u64)
        .unwrap();
    assert!(Region::open(oversized.path(), REGION.0, REGION.1).is_err());
}

#[test]
fn invalid_record_lengths_and_compression_are_rejected() {
    let valid = region_bytes(2, &compressed(2, &nbt(level(vec![]))));
    for length in [0u32, 1, SECTOR as u32, u32::MAX] {
        let mut bytes = valid.clone();
        bytes[HEADER..HEADER + 4].copy_from_slice(&length.to_be_bytes());
        reject_region(&bytes);
    }
    for kind in [0, 3, 127, 255] {
        let mut bytes = valid.clone();
        bytes[HEADER + 4] = kind;
        reject_region(&bytes);
    }
    for kind in [1, 2] {
        let encoded = compressed(kind, &nbt(level(vec![])));
        reject_region(&region_bytes(kind, &[0x12, 0x34, 0x56]));
        reject_region(&region_bytes(kind, &encoded[..encoded.len() - 1]));
        let mut corrupt_checksum = encoded.clone();
        let checksum = corrupt_checksum.len() - if kind == 1 { 8 } else { 4 };
        corrupt_checksum[checksum] ^= 0x80;
        reject_region(&region_bytes(kind, &corrupt_checksum));
        let mut trailing = encoded.clone();
        trailing.extend([0, 1, 2, 3]);
        reject_region(&region_bytes(kind, &trailing));
        let mut concatenated = encoded.clone();
        concatenated.extend(encoded);
        reject_region(&region_bytes(kind, &concatenated));
    }
}

#[test]
fn nbt_requires_legacy_coordinates_heightmap_colors_and_sections() {
    for name in ["xPos", "zPos", "Sections", "HeightMap", "BiomeColors"] {
        let mut source = level(vec![]);
        remove_field(&mut source, name);
        reject_nbt(source);
    }
    for (name, value) in [
        ("xPos", Tag::Int(POS.x + 1)),
        ("zPos", Tag::Int(POS.z + 1)),
        ("xPos", Tag::Long(i64::from(POS.x))),
        ("Sections", Tag::List(1, vec![])),
        ("HeightMap", Tag::ByteArray(vec![0; 256])),
        ("HeightMap", Tag::IntArray(vec![0; 255])),
        ("HeightMap", Tag::IntArray(vec![128; 256])),
        ("HeightMap", Tag::IntArray(vec![-1; 256])),
        ("BiomeColors", Tag::IntArray(vec![0; 257])),
    ] {
        let mut source = level(vec![]);
        *field_mut(&mut source, name) = value;
        reject_nbt(source);
    }
    reject_raw_nbt(&[10, 0, 0, 0]);
    let mut trailing = nbt(level(vec![]));
    trailing.push(0);
    reject_raw_nbt(&trailing);
    let mut duplicate = level(vec![]);
    fields_mut(&mut duplicate).push(("xPos".into(), Tag::Int(POS.x)));
    reject_nbt(duplicate);
}

#[test]
fn invalid_section_coordinates_shapes_and_extended_ids_are_rejected() {
    for y in [-1, 8, 127] {
        reject_nbt(level(vec![section(y)]));
    }
    reject_nbt(level(vec![section(0), section(0)]));
    reject_nbt(level((0..9).map(section).collect()));
    for name in ["Y", "Blocks", "Data", "SkyLight", "BlockLight"] {
        let mut source = section(0);
        remove_field(&mut source, name);
        reject_nbt(level(vec![source]));
    }
    for (name, value) in [
        ("Y", Tag::Int(0)),
        ("Blocks", Tag::ByteArray(vec![0; 4095])),
        ("Data", Tag::ByteArray(vec![0; 2049])),
        ("SkyLight", Tag::ByteArray(vec![0; 2047])),
        ("BlockLight", Tag::ByteArray(vec![0; 2049])),
    ] {
        let mut source = section(0);
        *field_mut(&mut source, name) = value;
        reject_nbt(level(vec![source]));
    }
    for add in [vec![0; 2047], vec![1; 2048]] {
        let mut source = section(0);
        fields_mut(&mut source).push(("Add".into(), Tag::ByteArray(add)));
        reject_nbt(level(vec![source]));
    }
}

#[test]
fn unsupported_entities_ticks_extra_data_and_palettes_are_rejected() {
    for name in ["Entities", "TileEntities", "TileTicks"] {
        let mut source = level(vec![]);
        *field_mut(&mut source, name) = Tag::List(10, vec![compound(vec![])]);
        reject_nbt(source);
    }
    for extra in [vec![], vec![0; 3], vec![0, 0, 0, 1], vec![0; 8]] {
        let mut source = level(vec![]);
        *field_mut(&mut source, "ExtraData") = Tag::ByteArray(extra);
        reject_nbt(source);
    }
    for (name, value) in [
        ("Palette", Tag::List(10, vec![])),
        ("BlockStates", Tag::LongArray(vec![])),
    ] {
        let mut source = section(0);
        fields_mut(&mut source).push((name.into(), value));
        reject_nbt(level(vec![source]));
    }
    for name in ["TerrainPopulated", "TerrainGenerated", "LightPopulated"] {
        let mut source = level(vec![]);
        *field_mut(&mut source, name) = Tag::Byte(2);
        reject_nbt(source);
    }
}

#[test]
fn nbt_and_decompression_budgets_reject_oversized_inputs() {
    for value in [
        Tag::String("x".repeat(1025)),
        Tag::ByteArray(vec![0; 65_537]),
        Tag::IntArray(vec![0; 65_537]),
        Tag::LongArray(vec![0; 65_537]),
        Tag::List(1, vec![Tag::Byte(0); 1025]),
        Tag::ByteArray(vec![0; 1024 * 1024 + 1]),
    ] {
        let mut source = level(vec![]);
        fields_mut(&mut source).push(("Unknown".into(), value));
        reject_nbt(source);
    }
    let mut nested = Tag::Byte(0);
    for _ in 0..20 {
        nested = compound(vec![("Nested", nested)]);
    }
    let mut source = level(vec![]);
    fields_mut(&mut source).push(("Unknown".into(), nested));
    reject_nbt(source);
    let mut source = level(vec![]);
    fields_mut(&mut source).extend((0..8193).map(|i| (format!("Unknown{i}"), Tag::Byte(0))));
    reject_nbt(source);
}

#[test]
fn malformed_nbt_lengths_types_and_truncations_are_rejected() {
    let bytes = nbt(level(vec![section(0)]));
    for end in [0, 1, 2, 5, bytes.len() / 2, bytes.len() - 1] {
        reject_raw_nbt(&bytes[..end]);
    }
    let mut negative_array = bytes.clone();
    let at = negative_array
        .windows(6)
        .position(|v| v == b"Blocks")
        .unwrap()
        + 6;
    negative_array[at..at + 4].copy_from_slice(&(-1i32).to_be_bytes());
    reject_raw_nbt(&negative_array);
    let mut negative_list = bytes.clone();
    let at = negative_list
        .windows(8)
        .position(|v| v == b"Sections")
        .unwrap()
        + 9;
    negative_list[at..at + 4].copy_from_slice(&(-1i32).to_be_bytes());
    reject_raw_nbt(&negative_list);
    let mut invalid_type = bytes.clone();
    invalid_type[3] = 99;
    reject_raw_nbt(&invalid_type);
    let mut invalid_utf8 = bytes;
    invalid_utf8[6] = 255;
    reject_raw_nbt(&invalid_utf8);
}

#[test]
fn missing_region_is_not_created_and_deterministic_mutations_stay_bounded() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing.mca");
    assert!(Region::open(&missing, REGION.0, REGION.1).is_err());
    assert!(!missing.exists());

    // Vary NBT bytes before recompressing so mutations also reach the parser,
    // rather than all being rejected by the stream checksum.
    let source = nbt(level(vec![patterned_section(0)]));
    let mut state = 0x5a17_0badu32;
    for _ in 0..128 {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        let mut mutated = source.clone();
        let index = state as usize % mutated.len();
        mutated[index] ^= 1 << ((state >> 24) % 8);
        let original = region_bytes(2, &compressed(2, &mutated));
        let file = fixture(&original);
        let mut region = Region::open(file.path(), REGION.0, REGION.1).unwrap();
        if let Ok(Some(imported)) = region.read_chunk(POS) {
            assert_eq!(imported.chunk.position(), POS);
            assert_eq!(
                imported.chunk.columns().len(),
                aetheris_world::COLUMNS_BYTES
            );
            assert_eq!(
                &imported.chunk.columns()[aetheris_world::COLUMNS_BYTES - 4..],
                &[0; 4]
            );
        }
        assert_eq!(std::fs::read(file.path()).unwrap(), original);
    }
}
