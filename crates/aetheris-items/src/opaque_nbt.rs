//! Bounded allocation-free reader for historical little-endian NBT extensions.
//! Typed root properties remain authoritative; opaque fields cannot shadow them.
/// A validated named tag borrowed from a historical compound.
#[derive(Clone, Copy)]
pub struct Field<'a> {
    /// Tag name.
    pub name: &'a str,
    /// Numeric historical NBT type.
    pub kind: u8,
    /// Complete named tag, without enclosing compound.
    pub bytes: &'a [u8],
    /// Tag payload.
    pub payload: &'a [u8],
}
impl Field<'_> {
    /// Finite numeric payload, without coercing text or reading outside a validated field.
    pub fn number(&self) -> Option<f64> {
        let n = match self.kind {
            1 => f64::from(*self.payload.first()? as i8),
            2 => f64::from(i16::from_le_bytes(self.payload.try_into().ok()?)),
            3 => f64::from(i32::from_le_bytes(self.payload.try_into().ok()?)),
            4 => i64::from_le_bytes(self.payload.try_into().ok()?) as f64,
            5 => f64::from(f32::from_le_bytes(self.payload.try_into().ok()?)),
            6 => f64::from_le_bytes(self.payload.try_into().ok()?),
            _ => return None,
        };
        n.is_finite().then_some(n)
    }
}
struct Reader<'a> {
    input: &'a [u8],
    at: usize,
    tags: usize,
}
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let b = self.input.get(self.at..end)?;
        self.at = end;
        Some(b)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn string(&mut self) -> Option<&'a str> {
        let n = u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize;
        core::str::from_utf8(self.take(n)?).ok()
    }
    fn count(&mut self) -> Option<usize> {
        let n = i32::from_le_bytes(self.take(4)?.try_into().ok()?);
        (0..=65535).contains(&n).then_some(n as usize)
    }
    fn payload(&mut self, kind: u8, depth: usize) -> Option<()> {
        self.tags += 1;
        if depth > 16 || self.tags > 8192 {
            return None;
        }
        match kind {
            1 => {
                self.take(1)?;
            }
            2 => {
                self.take(2)?;
            }
            3 | 5 => {
                self.take(4)?;
            }
            4 | 6 => {
                self.take(8)?;
            }
            7 | 11 => {
                let n = self.count()?;
                self.take(n * if kind == 11 { 4 } else { 1 })?;
            }
            8 => {
                let n = u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize;
                self.take(n)?;
            }
            9 => {
                let element = self.byte()?;
                let n = self.count()?;
                if (element == 0 && n > 0) || element > 11 {
                    return None;
                }
                for _ in 0..n {
                    self.payload(element, depth + 1)?;
                }
            }
            10 => {
                let mut names = [""; 64];
                let mut count = 0;
                loop {
                    let k = self.byte()?;
                    if k == 0 {
                        break;
                    }
                    let name = self.string()?;
                    if count == 64 || names[..count].contains(&name) {
                        return None;
                    }
                    names[count] = name;
                    count += 1;
                    self.payload(k, depth + 1)?;
                }
            }
            _ => return None,
        }
        Some(())
    }
}
/// Validates a complete named compound and exact consumption, including nested duplicates.
pub fn valid(bytes: &[u8]) -> bool {
    let mut r = Reader {
        input: bytes,
        at: 0,
        tags: 0,
    };
    r.byte() == Some(10)
        && r.string() == Some("")
        && r.payload(10, 0).is_some()
        && r.at == bytes.len()
}
/// Borrowed named fields of a previously validated root compound.
pub fn fields(bytes: &[u8]) -> impl Iterator<Item = Field<'_>> {
    let mut r = Reader {
        input: bytes,
        at: 3,
        tags: 0,
    };
    core::iter::from_fn(move || {
        let start = r.at;
        let kind = r.byte()?;
        if kind == 0 {
            return None;
        }
        let name = r.string()?;
        let payload = r.at;
        r.payload(kind, 1)?;
        Some(Field {
            name,
            kind,
            bytes: &r.input[start..r.at],
            payload: &r.input[payload..r.at],
        })
    })
}
/// Only unmodeled tags are permitted; display may contain unmodeled children.
pub fn valid_extensions(bytes: &[u8]) -> bool {
    if !valid(bytes) {
        return false;
    }
    fields(bytes).all(|f| {
        if f.name == "display" {
            if f.kind != 10 {
                return false;
            }
            let mut r = Reader {
                input: f.payload,
                at: 0,
                tags: 0,
            };
            loop {
                let Some(kind) = r.byte() else {
                    return false;
                };
                if kind == 0 {
                    return true;
                }
                let Some(name) = r.string() else {
                    return false;
                };
                if matches!(name, "Name" | "Lore") || r.payload(kind, 1).is_none() {
                    return false;
                }
            }
        }
        !matches!(
            f.name,
            "ench"
                | "RepairCost"
                | "customColor"
                | "Unbreakable"
                | "map_uuid"
                | "aetherisBook"
                | "aetherisBookRevision"
                | "CanDestroy"
                | "CanPlaceOn"
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_duplicates_truncation_and_typed_shadow_are_rejected() {
        let bytes = [10, 0, 0, 3, 1, 0, b'x', 42, 0, 0, 0, 0];
        assert!(valid_extensions(&bytes));
        for end in 0..bytes.len() {
            assert!(!valid_extensions(&bytes[..end]));
        }
        let shadow = [
            10, 0, 0, 1, 11, 0, b'U', b'n', b'b', b'r', b'e', b'a', b'k', b'a', b'b', b'l', b'e',
            1, 0,
        ];
        assert!(!valid_extensions(&shadow));
        let duplicate = [10, 0, 0, 1, 1, 0, b'x', 1, 1, 1, 0, b'x', 2, 0];
        assert!(!valid(&duplicate));
    }
}
