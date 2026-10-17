//! NBT LE tipado e limitado: ench, display.Name e RepairCost preservado na identidade e recalculado pelo host.
use super::*;
pub(super) fn encode(levels: [u8; 25], name: [u8; 32], repair_cost: u32) -> Vec<u8> {
    let entries = levels.iter().filter(|level| **level > 0).count();
    let size = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    if entries == 0 && size == 0 && repair_cost == 0 {
        return Vec::new();
    }
    let mut out = vec![10, 0, 0];
    if entries > 0 {
        out.extend([9, 4, 0, b'e', b'n', b'c', b'h', 10]);
        out.extend((entries as u32).to_le_bytes());
        for (id, level) in levels.into_iter().enumerate() {
            if level == 0 {
                continue;
            }
            out.extend([2, 2, 0, b'i', b'd']);
            out.extend((id as u16).to_le_bytes());
            out.extend([2, 3, 0, b'l', b'v', b'l']);
            out.extend(u16::from(level).to_le_bytes());
            out.push(0);
        }
    }
    if size > 0 {
        out.extend([10, 7, 0]);
        out.extend(b"display");
        out.extend([8, 4, 0]);
        out.extend(b"Name");
        out.extend((size as u16).to_le_bytes());
        out.extend(&name[..size]);
        out.push(0);
    }
    if repair_cost > 0 {
        out.extend([3, 10, 0]);
        out.extend(b"RepairCost");
        out.extend(repair_cost.to_le_bytes());
    }
    out.push(0);
    out
}
struct Nbt<'a> {
    bytes: &'a [u8],
    at: usize,
}
impl<'a> Nbt<'a> {
    fn take(&mut self, len: usize) -> Result<&'a [u8], ProtocolError> {
        let bytes = self
            .bytes
            .get(self.at..self.at + len)
            .ok_or(DecodeError::Truncated)?;
        self.at += len;
        Ok(bytes)
    }
    fn byte(&mut self) -> Result<u8, ProtocolError> {
        Ok(self.take(1)?[0])
    }
    fn short(&mut self) -> Result<u16, ProtocolError> {
        Ok(u16::from_le_bytes(self.take(2)?.try_into().expect("short")))
    }
    fn string(&mut self, max: usize) -> Result<&'a [u8], ProtocolError> {
        let n = self.short()? as usize;
        if n > max {
            return Err(DecodeError::Limit.into());
        }
        self.take(n)
    }
}
pub(super) fn decode(
    bytes: &[u8],
) -> Result<([u8; 25], [u8; 32], u32, aetheris_items::ItemProperties), ProtocolError> {
    use aetheris_items::opaque_nbt::valid;
    if bytes.is_empty() {
        return decode_typed(bytes);
    }
    if bytes.len() > aetheris_items::MAX_ITEM_NBT || !valid(bytes) {
        return Err(DecodeError::Invalid.into());
    }
    let (typed, extra) = partition(bytes);
    let (levels, name, cost, mut p) = decode_typed(&typed)?;
    if extra.len() > aetheris_items::MAX_OPAQUE_NBT {
        p.external_nbt = aetheris_items::nbt_key(&extra);
    } else if extra.len() > 4 && !p.set_opaque(&extra) {
        return Err(DecodeError::Limit.into());
    }
    Ok((levels, name, cost, p))
}
pub(super) fn partition(bytes: &[u8]) -> (Vec<u8>, Vec<u8>) {
    use aetheris_items::opaque_nbt::fields;
    let mut typed = vec![10, 0, 0];
    let mut extra = vec![10, 0, 0];
    let mut extra_display = Vec::new();
    for f in fields(bytes) {
        if f.name == "display" && f.kind == 10 {
            let mut display = vec![10, 0, 0];
            display.extend(f.payload);
            let mut typed_fields: Vec<u8> = Vec::new();
            let mut extra_fields: Vec<u8> = Vec::new();
            for child in fields(&display) {
                if matches!(child.name, "Name" | "Lore") {
                    typed_fields.extend(child.bytes);
                } else {
                    extra_fields.extend(child.bytes);
                }
            }
            for (out, children) in [
                (&mut typed, typed_fields),
                (&mut extra_display, extra_fields),
            ] {
                if !children.is_empty() {
                    out.extend([10, 7, 0]);
                    out.extend(b"display");
                    out.extend(children);
                    out.push(0);
                }
            }
        } else if matches!(
            f.name,
            "ench"
                | "display"
                | "RepairCost"
                | "customColor"
                | "Unbreakable"
                | "map_uuid"
                | "aetherisBook"
                | "aetherisBookRevision"
                | "CanDestroy"
                | "CanPlaceOn"
        ) {
            typed.extend(f.bytes);
        } else {
            extra.extend(f.bytes);
        }
    }
    typed.push(0);
    extra.extend(extra_display);
    extra.push(0);
    (typed, extra)
}
fn decode_typed(
    bytes: &[u8],
) -> Result<([u8; 25], [u8; 32], u32, aetheris_items::ItemProperties), ProtocolError> {
    let mut levels = [0; 25];
    let mut name = [0; 32];
    let mut repair_cost = 0;
    if bytes.is_empty() {
        return Ok((levels, name, repair_cost, Default::default()));
    }
    let mut r = Nbt { bytes, at: 0 };
    if r.take(3)? != [10, 0, 0] {
        return Err(DecodeError::Invalid.into());
    }
    let mut seen = [false; 10];
    let mut properties = aetheris_items::ItemProperties::default();
    loop {
        let kind = r.byte()?;
        if kind == 0 {
            break;
        }
        let key = r.string(32)?;
        let index = match (kind, key) {
            (9, b"ench") => 0,
            (10, b"display") => 1,
            (3, b"RepairCost") => 2,
            (3, b"customColor") => 3,
            (1, b"Unbreakable") => 4,
            (8, b"map_uuid") => 5,
            (4, b"aetherisBook") => 6,
            (9, b"CanDestroy") => 7,
            (9, b"CanPlaceOn") => 8,
            (3, b"aetherisBookRevision") => 9,
            _ => return Err(DecodeError::Invalid.into()),
        };
        if std::mem::replace(&mut seen[index], true) {
            return Err(DecodeError::Invalid.into());
        }
        match index {
            0 => {
                if r.byte()? != 10 {
                    return Err(DecodeError::Invalid.into());
                }
                let count = u32::from_le_bytes(r.take(4)?.try_into().expect("count"));
                if count > 25 {
                    return Err(DecodeError::Limit.into());
                }
                for _ in 0..count {
                    let mut id = None;
                    let mut level = None;
                    for _ in 0..2 {
                        if r.byte()? != 2 {
                            return Err(DecodeError::Invalid.into());
                        }
                        let key = r.string(3)?;
                        let value = r.short()?;
                        match key {
                            b"id" if id.is_none() => id = Some(value),
                            b"lvl" if level.is_none() => level = Some(value),
                            _ => return Err(DecodeError::Invalid.into()),
                        }
                    }
                    let id = id.ok_or(DecodeError::Invalid)? as usize;
                    let level = level.ok_or(DecodeError::Invalid)?;
                    if id >= 25 || !(1..=5).contains(&level) || levels[id] != 0 || r.byte()? != 0 {
                        return Err(DecodeError::Invalid.into());
                    }
                    levels[id] = level as u8;
                }
            }
            1 => {
                let mut display_seen = [false; 2];
                loop {
                    let kind = r.byte()?;
                    if kind == 0 {
                        break;
                    }
                    let key = r.string(8)?;
                    match (kind, key) {
                        (8, b"Name") if !std::mem::replace(&mut display_seen[0], true) => {
                            let value = r.string(32)?;
                            let text =
                                std::str::from_utf8(value).map_err(|_| DecodeError::Invalid)?;
                            if text.chars().any(char::is_control) {
                                return Err(DecodeError::Invalid.into());
                            }
                            name[..value.len()].copy_from_slice(value);
                        }
                        (9, b"Lore") if !std::mem::replace(&mut display_seen[1], true) => {
                            if r.byte()? != 8 {
                                return Err(DecodeError::Invalid.into());
                            }
                            let count = u32::from_le_bytes(r.take(4)?.try_into().expect("count"));
                            if count > 16 {
                                return Err(DecodeError::Limit.into());
                            }
                            let mut text = String::new();
                            for i in 0..count {
                                let line = std::str::from_utf8(r.string(256)?)
                                    .map_err(|_| DecodeError::Invalid)?;
                                if line.chars().any(char::is_control) {
                                    return Err(DecodeError::Invalid.into());
                                }
                                if i > 0 {
                                    text.push('\n');
                                }
                                text.push_str(line);
                                if text.len() > 256 {
                                    return Err(DecodeError::Limit.into());
                                }
                            }
                            if !properties.set_lore(&text) {
                                return Err(DecodeError::Invalid.into());
                            }
                        }
                        _ => return Err(DecodeError::Invalid.into()),
                    }
                }
            }
            3 => {
                properties.color = Some(u32::from_le_bytes(r.take(4)?.try_into().expect("color")));
            }
            4 => {
                let value = r.byte()?;
                if value > 1 {
                    return Err(DecodeError::Invalid.into());
                }
                properties.unbreakable = value == 1;
            }
            5 => {
                let text = std::str::from_utf8(r.string(19)?).map_err(|_| DecodeError::Invalid)?;
                let value = text.parse::<u64>().map_err(|_| DecodeError::Invalid)?;
                if value == 0 || value.to_string() != text {
                    return Err(DecodeError::Invalid.into());
                }
                properties.map_id = value;
            }
            6 => {
                properties.book_id = u64::from_le_bytes(r.take(8)?.try_into().expect("book"));
                if properties.book_id == 0 {
                    return Err(DecodeError::Invalid.into());
                }
            }
            9 => {
                properties.book_revision =
                    u32::from_le_bytes(r.take(4)?.try_into().expect("revision"));
            }
            7 | 8 => {
                if r.byte()? != 8 {
                    return Err(DecodeError::Invalid.into());
                }
                let count = u32::from_le_bytes(r.take(4)?.try_into().expect("count")) as usize;
                if count > 8 {
                    return Err(DecodeError::Limit.into());
                }
                let mut ids = [0; 8];
                for slot in &mut ids[..count] {
                    let name =
                        std::str::from_utf8(r.string(64)?).map_err(|_| DecodeError::Invalid)?;
                    *slot = aetheris_items::block_id(name).ok_or(DecodeError::Invalid)?;
                }
                ids[..count].sort_unstable();
                if index == 7 {
                    properties.can_destroy = ids;
                } else {
                    properties.can_place_on = ids;
                }
            }
            _ => {
                // Nunca usamos este custo para cobrar XP ou autorizar uma operação.
                let cost = i32::from_le_bytes(r.take(4)?.try_into().expect("cost"));
                if cost < 0 {
                    return Err(DecodeError::Invalid.into());
                }
                repair_cost = cost as u32;
            }
        }
    }
    if r.at != bytes.len() || !properties.valid() {
        return Err(DecodeError::Invalid.into());
    }
    Ok((levels, name, repair_cost, properties))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nbt_is_bounded_exact_and_rejects_opaque_tags() {
        let mut levels = [0; 25];
        levels[9] = 3;
        levels[17] = 2;
        let bytes = encode(levels, [0; 32], 0);
        assert_eq!(
            decode(&bytes).unwrap(),
            (levels, [0; 32], 0, Default::default())
        );
        for n in 1..bytes.len() {
            assert!(decode(&bytes[..n]).is_err());
        }
        let mut bad = bytes.clone();
        bad[4] = 3;
        assert!(decode(&bad).is_err());
        let mut bad = bytes;
        bad.push(0);
        assert!(decode(&bad).is_err());
    }
    #[test]
    fn names_are_utf8_bounded_and_preserve_enchantments_but_client_cost_is_not_authority() {
        let mut name = [0; 32];
        let value = "Espada brasileira".as_bytes();
        name[..value.len()].copy_from_slice(value);
        let mut levels = [0; 25];
        levels[9] = 2;
        let mut bytes = encode(levels, name, 0);
        assert_eq!(
            decode(&bytes).unwrap(),
            (levels, name, 0, Default::default())
        );
        bytes.pop();
        bytes.extend([3, 10, 0]);
        bytes.extend(b"RepairCost");
        bytes.extend(0i32.to_le_bytes());
        bytes.push(0);
        assert_eq!(
            decode(&bytes).unwrap(),
            (levels, name, 0, Default::default())
        );
        let mut duplicate = bytes.clone();
        duplicate.pop();
        duplicate.extend([3, 10, 0]);
        duplicate.extend(b"RepairCost");
        duplicate.extend(0i32.to_le_bytes());
        duplicate.push(0);
        assert!(decode(&duplicate).is_err());
        let mut invalid = name;
        invalid[0] = 0xff;
        assert!(decode(&encode(levels, invalid, 0)).is_err());
        invalid = name;
        invalid[0] = b'\n';
        assert!(decode(&encode(levels, invalid, 0)).is_err());
    }
}

#[cfg(test)]
mod work_tests {
    use super::*;
    #[test]
    fn prior_work_is_typed_bounded_and_never_discarded() {
        for work in [0, 1, 3, 7, 31, i32::MAX as u32] {
            let mut levels = [0; 25];
            levels[9] = 5;
            levels[17] = 3;
            let bytes = encode(levels, [0; 32], work);
            assert_eq!(
                decode(&bytes).unwrap(),
                (levels, [0; 32], work, Default::default())
            );
        }
        let mut negative = encode([0; 25], [0; 32], 1);
        let n = negative.len();
        negative[n - 5..n - 1].copy_from_slice(&(-1i32).to_le_bytes());
        assert!(decode(&negative).is_err());
    }
}

/// NBT de um item com propriedades tipadas. Os itens antigos conservam os mesmos bytes.
pub(super) fn encode_item(item: ItemStack) -> Vec<u8> {
    let p = item.properties;
    let mut out = encode(item.enchantments, item.name, item.repair_cost);
    if p == Default::default() {
        return out;
    }
    if out.is_empty() {
        out.extend([10, 0, 0, 0]);
    }
    out.pop();
    fn key(out: &mut Vec<u8>, kind: u8, key: &str) {
        out.push(kind);
        out.extend((key.len() as u16).to_le_bytes());
        out.extend(key.as_bytes());
    }
    fn text(out: &mut Vec<u8>, value: &str) {
        out.extend((value.len() as u16).to_le_bytes());
        out.extend(value.as_bytes());
    }
    // Lore pertence ao mesmo compound display; nunca produzimos display duplicado.
    if p.lore != [0; 256] {
        let display_at = out
            .windows(10)
            .position(|w| w == [10, 7, 0, b'd', b'i', b's', b'p', b'l', b'a', b'y']);
        let mut lore = Vec::new();
        key(&mut lore, 9, "Lore");
        lore.push(8);
        let lines = p.lore_text().unwrap_or("").split('\n').collect::<Vec<_>>();
        lore.extend((lines.len() as u32).to_le_bytes());
        for line in lines {
            text(&mut lore, line);
        }
        if let Some(at) = display_at {
            let name_len = item.name.iter().position(|b| *b == 0).unwrap_or(32);
            // Compound header 10 + string tag 7 + name bytes; insert before its TAG_End.
            let end = at + 10 + 9 + name_len;
            out.splice(end..end, lore);
        } else {
            key(&mut out, 10, "display");
            out.extend(lore);
            out.push(0);
        }
    }
    if let Some(color) = p.color {
        key(&mut out, 3, "customColor");
        out.extend(color.to_le_bytes());
    }
    if p.unbreakable {
        key(&mut out, 1, "Unbreakable");
        out.push(1);
    }
    if p.map_id != 0 {
        key(&mut out, 8, "map_uuid");
        text(&mut out, &p.map_id.to_string());
    }
    if p.book_id != 0 {
        key(&mut out, 4, "aetherisBook");
        out.extend(p.book_id.to_le_bytes());
        key(&mut out, 3, "aetherisBookRevision");
        out.extend(p.book_revision.to_le_bytes());
    }
    for (name, ids) in [
        ("CanDestroy", p.can_destroy),
        ("CanPlaceOn", p.can_place_on),
    ] {
        let count = ids.iter().filter(|id| **id != 0).count();
        if count > 0 {
            key(&mut out, 9, name);
            out.push(8);
            out.extend((count as u32).to_le_bytes());
            for id in &ids[..count] {
                text(&mut out, aetheris_items::block_name(*id).unwrap_or("air"));
            }
        }
    }
    if p.external_nbt != [0; 16] {
        // Internal-only deferred field. Type 255 is invalid in input NBT and
        // must be resolved against this world's document library before enqueue.
        out.push(255);
        out.extend(p.external_nbt);
    }
    out.push(0);
    if p.opaque_len > 0 {
        use aetheris_items::opaque_nbt::fields;
        let extra_display = fields(p.opaque_bytes()).find(|f| f.name == "display");
        let mut merged = vec![10, 0, 0];
        let mut had_display = false;
        for f in fields(&out) {
            if f.name == "display"
                && let Some(extra) = extra_display
            {
                had_display = true;
                merged.extend(&f.bytes[..f.bytes.len() - 1]);
                merged.extend(&extra.payload[..extra.payload.len() - 1]);
                merged.push(0);
            } else {
                merged.extend(f.bytes);
            }
        }
        for f in fields(p.opaque_bytes()) {
            if f.name != "display" || !had_display {
                merged.extend(f.bytes);
            }
        }
        merged.push(0);
        return merged;
    }
    out
}
#[cfg(test)]
mod property_tests {
    use super::*;
    #[test]
    fn lore_color_and_restrictions_share_one_display_compound_and_roundtrip_exactly() {
        let mut item = ItemStack {
            id: 299,
            count: 1,
            repair_cost: 7,
            ..Default::default()
        };
        item.enchantments[0] = 4;
        item.name[..6].copy_from_slice(b"Brasil");
        assert!(item.properties.set_lore("Primeira linha\nEngenharia 🇧🇷"));
        item.properties.color = Some(0x123456);
        item.properties.unbreakable = true;
        item.properties.can_destroy = [1, 2, 3, 0, 0, 0, 0, 0];
        item.properties.can_place_on = [1, 20, 0, 0, 0, 0, 0, 0];
        let slot = ContainerSlot {
            window: 0,
            slot: 1,
            hotbar_hint: 65535,
            item,
        };
        let bytes = container_slot(slot);
        assert_eq!(decode_item(&bytes), item);
        assert_eq!(bytes.windows(7).filter(|s| *s == b"display").count(), 1);
        for n in 1..bytes.len() {
            assert!(super::super::decode(&bytes[..n]).is_err());
        }
        for lines in 0..=16 {
            let mut boundary = ItemStack {
                id: 299,
                count: 1,
                ..Default::default()
            };
            let accepted = boundary.properties.set_lore(&"\n".repeat(lines));
            assert_eq!(accepted, lines < 16);
            if accepted {
                assert_eq!(
                    decode_item(&container_slot(ContainerSlot {
                        item: boundary,
                        ..slot
                    })),
                    boundary
                );
            }
        }
        let mut bad = bytes.clone();
        let at = bad.windows(11).position(|s| s == b"Unbreakable").unwrap() + 11;
        bad[at] = 2;
        assert!(super::super::decode(&bad).is_err());
    }
    fn decode_item(bytes: &[u8]) -> ItemStack {
        match super::super::decode(bytes).unwrap() {
            ClientPacket::ContainerSlot(slot) => slot.item,
            _ => panic!("slot esperado"),
        }
    }
    #[test]
    fn map_uuid_is_a_decimal_string_and_book_revisions_are_preserved() {
        for (id, map, book, revision) in [(358, 42, 0, 0), (340, 0, 99, 13)] {
            let mut item = ItemStack {
                id,
                count: 1,
                ..Default::default()
            };
            item.properties.map_id = map;
            item.properties.book_id = book;
            item.properties.book_revision = revision;
            let wire = container_slot(ContainerSlot {
                window: 0,
                slot: 0,
                hotbar_hint: 65535,
                item,
            });
            assert_eq!(decode_item(&wire), item);
            if map > 0 {
                assert!(wire.windows(15).any(|w| w
                    == [
                        8, 8, 0, b'm', b'a', b'p', b'_', b'u', b'u', b'i', b'd', 2, 0, b'4', b'2'
                    ]));
            }
            let mut invalid = item;
            invalid.count = 2;
            assert!(
                super::super::decode(&container_slot(ContainerSlot {
                    window: 0,
                    slot: 0,
                    hotbar_hint: 0,
                    item: invalid
                }))
                .is_err()
            );
        }
    }
}

#[cfg(test)]
mod opaque_tests {
    use super::*;
    #[test]
    fn opaque_binary_values_and_nested_display_survive_typed_changes() {
        let mut item = ItemStack {
            id: 267,
            count: 1,
            ..Default::default()
        };
        item.name[..3].copy_from_slice(b"old");
        item.enchantments[9] = 2;
        let raw = [
            10, 0, 0, 8, 6, 0, b'p', b'l', b'u', b'g', b'i', b'n', 3, 0, 0, 255, 128, 10, 7, 0,
            b'd', b'i', b's', b'p', b'l', b'a', b'y', 3, 1, 0, b'X', 7, 0, 0, 0, 0, 0,
        ];
        assert!(item.properties.set_opaque(&raw));
        let encoded = encode_item(item);
        let (ench, name, cost, p) = decode(&encoded).unwrap();
        assert_eq!(
            (ench, name, cost, p),
            (item.enchantments, item.name, 0, item.properties)
        );
        item.name[..3].copy_from_slice(b"new");
        item.repair_cost = 7;
        let (_, name, cost, p) = decode(&encode_item(item)).unwrap();
        assert_eq!(&name[..3], b"new");
        assert_eq!(cost, 7);
        assert_eq!(p.opaque_bytes(), raw);
        let mut invalid = raw.to_vec();
        invalid.push(0);
        assert!(!item.properties.set_opaque(&invalid));
    }
}
