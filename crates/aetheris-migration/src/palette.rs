//! Vanilla map-color IDs are data, distinct from block palettes in Java chunks.
use crate::{Error, Result};

// Fixed vanilla map base colors (IDs 0..61, through 1.17's deepslate/raw iron/lichen).
// Later releases preserve these IDs; 62/63 are unallocated, never guessed.
const BASE: [u32; 62] = [
    0, 0x7fb238, 0xf7e9a3, 0xc7c7c7, 0xff0000, 0xa0a0ff, 0xa7a7a7, 0x007c00, 0xffffff, 0xa4a8b8,
    0x976d4d, 0x707070, 0x4040ff, 0x8f7748, 0xfffcf5, 0xd87f33, 0xb24cd8, 0x6699d8, 0xe5e533,
    0x7fcc19, 0xf27fa5, 0x4c4c4c, 0x999999, 0x4c7f99, 0x7f3fb2, 0x334cb2, 0x664c33, 0x667f33,
    0x993333, 0x191919, 0xfaee4d, 0x5cdbd5, 0x4a80ff, 0x00d93a, 0x815631, 0x700200, 0xd1b1a1,
    0x9f5224, 0x95576c, 0x706c8a, 0xba8524, 0x677535, 0xa04d4e, 0x392923, 0x876b62, 0x575c5c,
    0x7a4958, 0x4c3e5c, 0x4c3223, 0x4c522a, 0x8e3c2e, 0x251610, 0xbd3031, 0x943f61, 0x5c191d,
    0x167e86, 0x3a8e8c, 0x562c3e, 0x14b485, 0x646464, 0xd8af93, 0x7fa796,
];

pub(crate) fn pixels(bytes: &[u8]) -> Result<Vec<u32>> {
    if bytes.len() != 128 * 128 {
        return Err(Error::Data(
            "Java map must contain exactly 128x128 palette indices".into(),
        ));
    }
    bytes
        .iter()
        .map(|index| {
            let base = usize::from(index >> 2);
            let rgb = *BASE
                .get(base)
                .ok_or_else(|| Error::Unsupported(format!("unallocated Java map color {base}")))?;
            if base == 0 {
                return Ok(0);
            }
            let shade = [180, 220, 255, 135][usize::from(index & 3)];
            let r = ((rgb >> 16) & 255) * shade / 255;
            let g = ((rgb >> 8) & 255) * shade / 255;
            let b = (rgb & 255) * shade / 255;
            Ok((r << 24) | (g << 16) | (b << 8) | 255)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_shades_transparency_unsigned_high_indices_and_unknown_colors() {
        let mut bytes = vec![0; 16384];
        bytes[..8].copy_from_slice(&[0, 3, 4, 5, 6, 7, 143, 246]);
        let result = pixels(&bytes).unwrap();
        assert_eq!(&result[..2], &[0, 0]);
        assert_eq!(result[2], 0x597d27ff);
        assert_eq!(result[3], 0x6d9930ff);
        assert_eq!(result[4], 0x7fb238ff);
        assert_eq!(result[5], 0x435e1dff);
        assert_eq!(result[6], 0x3b0100ff);
        assert_eq!(result[7], 0x7fa796ff);
        bytes[0] = 248;
        assert!(pixels(&bytes).is_err());
        assert!(pixels(&bytes[..16383]).is_err());
    }
}
