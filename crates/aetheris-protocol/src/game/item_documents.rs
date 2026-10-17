//! Expansão de referências internas antes da fila de transporte; nunca aceita tag 255 do cliente.
use super::*;

struct Cursor<'a> {
    input: &'a [u8],
    at: usize,
    tags: usize,
}
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], ProtocolError> {
        let end = self.at.checked_add(n).ok_or(DecodeError::Limit)?;
        let bytes = self.input.get(self.at..end).ok_or(DecodeError::Truncated)?;
        self.at = end;
        Ok(bytes)
    }
    fn byte(&mut self) -> Result<u8, ProtocolError> {
        Ok(self.take(1)?[0])
    }
    fn count(&mut self) -> Result<usize, ProtocolError> {
        let n = i32::from_le_bytes(self.take(4)?.try_into().unwrap());
        if !(0..=65535).contains(&n) {
            return Err(DecodeError::Limit.into());
        }
        Ok(n as usize)
    }
    fn text(&mut self) -> Result<&'a [u8], ProtocolError> {
        let start = self.at;
        let n = u16::from_le_bytes(self.take(2)?.try_into().unwrap()) as usize;
        self.take(n)?;
        Ok(&self.input[start..self.at])
    }
    fn payload<'d>(
        &mut self,
        kind: u8,
        depth: usize,
        lookup: &impl Fn(&[u8; 16]) -> Option<&'d [u8]>,
    ) -> Result<Vec<u8>, ProtocolError> {
        self.tags += 1;
        if depth > 16 || self.tags > 8192 {
            return Err(DecodeError::Limit.into());
        }
        let start = self.at;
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
                self.text()?;
            }
            9 => {
                let element = self.byte()?;
                let n = self.count()?;
                let mut out = self.input[start..self.at].to_vec();
                for _ in 0..n {
                    out.extend(self.payload(element, depth + 1, lookup)?);
                }
                return Ok(out);
            }
            10 => {
                let mut out = vec![10, 0, 0];
                loop {
                    let k = self.byte()?;
                    if k == 0 {
                        break;
                    }
                    if k == 255 {
                        let key: &[u8; 16] = self.take(16)?.try_into().unwrap();
                        let bytes = lookup(key).ok_or(DecodeError::Invalid)?;
                        if aetheris_items::nbt_key(bytes) != *key
                            || !aetheris_items::opaque_nbt::valid_extensions(bytes)
                        {
                            return Err(DecodeError::Invalid.into());
                        }
                        out.extend(&bytes[3..bytes.len() - 1]);
                    } else {
                        out.push(k);
                        out.extend(self.text()?);
                        out.extend(self.payload(k, depth + 1, lookup)?);
                    }
                }
                out.push(0);
                // Typed display.Name/Lore and additional display children share
                // one compound. All other duplicate names are rejected.
                let fields = aetheris_items::opaque_nbt::fields(&out).collect::<Vec<_>>();
                let mut merged: Vec<u8> = Vec::new();
                let mut names = std::collections::BTreeSet::new();
                for f in &fields {
                    if !names.insert(f.name) {
                        if f.name == "display" && f.kind == 10 {
                            continue;
                        }
                        return Err(DecodeError::Invalid.into());
                    }
                    if f.name == "display" && f.kind == 10 {
                        merged.extend([10, 7, 0]);
                        merged.extend(b"display");
                        for d in fields
                            .iter()
                            .filter(|d| d.name == "display" && d.kind == 10)
                        {
                            merged.extend(&d.payload[..d.payload.len() - 1]);
                        }
                        merged.push(0);
                    } else {
                        merged.extend(f.bytes);
                    }
                }
                merged.push(0);
                return Ok(merged);
            }
            _ => return Err(DecodeError::Invalid.into()),
        }
        Ok(self.input[start..self.at].to_vec())
    }
}
fn nbt<'d>(
    bytes: &[u8],
    lookup: &impl Fn(&[u8; 16]) -> Option<&'d [u8]>,
) -> Result<Vec<u8>, ProtocolError> {
    let mut r = Cursor {
        input: bytes,
        at: 0,
        tags: 0,
    };
    if r.byte()? != 10 {
        return Err(DecodeError::Invalid.into());
    }
    let mut out = vec![10];
    out.extend(r.text()?);
    out.extend(r.payload(10, 0, lookup)?);
    if r.at != bytes.len() {
        return Err(DecodeError::Invalid.into());
    }
    // Tile roots may have a name; item roots are always unnamed.
    if out.len() > 1024 * 1024 {
        return Err(DecodeError::Limit.into());
    }
    Ok(out)
}
fn item<'d>(
    r: &mut Cursor<'_>,
    out: &mut Vec<u8>,
    lookup: &impl Fn(&[u8; 16]) -> Option<&'d [u8]>,
) -> Result<(), ProtocolError> {
    let id = r.take(2)?;
    out.extend(id);
    if id == [0, 0] {
        return Ok(());
    }
    out.extend(r.take(3)?);
    let size = u16::from_le_bytes(r.take(2)?.try_into().unwrap()) as usize;
    let bytes = r.take(size)?;
    let bytes = if bytes.is_empty() {
        Vec::new()
    } else {
        nbt(bytes, lookup)?
    };
    let size: u16 = bytes.len().try_into().map_err(|_| DecodeError::Limit)?;
    out.extend(size.to_le_bytes());
    out.extend(bytes);
    Ok(())
}
/// Resolves item NBT references using the active world's library, including
/// nested frame items. Failure prevents the entire packet from being queued.
pub fn resolve_item_documents<'d>(
    packet: &[u8],
    lookup: impl Fn(&[u8; 16]) -> Option<&'d [u8]>,
) -> Result<Vec<u8>, ProtocolError> {
    let Some(&id) = packet.first() else {
        return Err(DecodeError::Truncated.into());
    };
    let (start, count) = match id {
        0x0a => {
            let size = u16::from_be_bytes(
                packet
                    .get(17..19)
                    .ok_or(DecodeError::Truncated)?
                    .try_into()
                    .unwrap(),
            ) as usize;
            (19 + size + 8 + 12 + 24, 1)
        }
        0x0d | 0x1b => (9, 1),
        0x1c => (9, 4),
        0x2c => (6, 1),
        0x2e => {
            let count = u16::from_be_bytes(
                packet
                    .get(2..4)
                    .ok_or(DecodeError::Truncated)?
                    .try_into()
                    .unwrap(),
            ) as usize;
            (4, count)
        }
        0x32 => {
            let mut out = packet.get(..13).ok_or(DecodeError::Truncated)?.to_vec();
            out.extend(nbt(&packet[13..], &lookup)?);
            return Ok(out);
        }
        _ => return Ok(packet.to_vec()),
    };
    let mut out = packet.get(..start).ok_or(DecodeError::Truncated)?.to_vec();
    let mut r = Cursor {
        input: packet,
        at: start,
        tags: 0,
    };
    for _ in 0..count {
        item(&mut r, &mut out, &lookup)?;
    }
    out.extend(&packet[r.at..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn large_item() -> (ItemStack, Vec<u8>) {
        let mut bytes = vec![10, 0, 0, 8, 6, 0];
        bytes.extend(b"Plugin");
        bytes.extend(20000u16.to_le_bytes());
        bytes.extend((0..20000).map(|i| (i % 256) as u8));
        bytes.extend([10, 7, 0]);
        bytes.extend(b"display");
        bytes.extend([3, 5, 0]);
        bytes.extend(b"Color");
        bytes.extend(0x123456i32.to_le_bytes());
        bytes.extend([0, 0]);
        let item = item_with_nbt(276, 1, 0, &bytes).unwrap();
        assert_ne!(item.properties.external_nbt, [0; 16]);
        let doc = item_nbt_extensions(&bytes).unwrap();
        (item, doc)
    }
    #[test]
    fn large_extensions_resolve_every_custody_packet_and_roundtrip_without_a_marker() {
        let (mut original, document) = large_item();
        original.name[..4].copy_from_slice(b"Test");
        original.properties.set_lore("historical");
        let key = original.properties.external_nbt;
        let lookup = |k: &[u8; 16]| {
            if *k == key {
                Some(document.as_slice())
            } else {
                None
            }
        };
        let packets = vec![
            container_slot(ContainerSlot {
                window: 0,
                slot: 0,
                hotbar_hint: 0,
                item: original,
            }),
            equipment(42, original, Some(0), 0),
            armor_equipment(42, &[original; 4]),
            inventory(&[original; 36]),
            container_content(2, &[original; 27]).unwrap(),
            add_item_entity(
                42,
                original,
                Position {
                    x: 0.,
                    y: 5.,
                    z: 0.,
                },
                [0.; 3],
            ),
        ];
        for packet in packets {
            let resolved = resolve_item_documents(&packet, lookup).unwrap();
            let (start, count) = match resolved[0] {
                0x2c => (6, 1),
                0x2e => (4, if resolved[1] == 0 { 36 } else { 27 }),
                0x1c => (9, 4),
                _ => (9, 1),
            };
            let mut r = Reader::new(&resolved[start..]);
            for _ in 0..count {
                assert_eq!(read_item(&mut r).unwrap(), original);
            }
            assert!(resolve_item_documents(&packet, |_| None).is_err());
        }
        let tile = resolve_item_documents(&item_frame([2, 4, 2], original, 7), lookup).unwrap();
        assert!(aetheris_items::opaque_nbt::valid(&tile[13..]));
        let root = aetheris_items::opaque_nbt::fields(&tile[13..])
            .find(|f| f.name == "Item")
            .unwrap();
        let mut item = vec![10, 0, 0];
        item.extend(root.payload);
        let tag = aetheris_items::opaque_nbt::fields(&item)
            .find(|f| f.name == "tag")
            .unwrap();
        let mut nbt = vec![10, 0, 0];
        nbt.extend(tag.payload);
        let recovered = item_with_nbt(276, 1, 0, &nbt).unwrap();
        assert_eq!(recovered, original);
        assert!(aetheris_items::opaque_nbt::valid_extensions(&document));
    }
    #[test]
    fn forged_missing_and_oversized_documents_cannot_reach_transport() {
        let (item, document) = large_item();
        let packet = equipment(42, item, Some(0), 0);
        assert!(resolve_item_documents(&packet, |_| Some(&[10, 0, 0, 0])).is_err());
        let mut forged = vec![10, 0, 0, 255];
        forged.extend(item.properties.external_nbt);
        forged.push(0);
        assert!(item_with_nbt(276, 1, 0, &forged).is_err());
        let mut truncated = packet.clone();
        truncated.truncate(14);
        assert!(resolve_item_documents(&truncated, |_| Some(document.as_slice())).is_err());
    }
}
