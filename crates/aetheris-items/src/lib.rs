//! Propriedades compactas de itens, compartilhadas com o SDK e sem alocação.
#![no_std]
pub mod health;
/// Tamanho estável do registro de propriedades em disco e no ABI.
pub const PROPERTY_BYTES: usize = 297;
/// Bounded historical NBT fields, independent of interpreted properties.
pub const MAX_OPAQUE_NBT: usize = 512;
/// Largest NBT payload representable by a protocol-84 slot.
pub const MAX_ITEM_NBT: usize = u16::MAX as usize;
/// Property envelope with a content-addressed external NBT document.
pub const DOCUMENT_PROPERTY_BYTES: usize = EXTENDED_PROPERTY_BYTES + 16;
/// New property record; old 297-byte records remain readable and unchanged.
pub const EXTENDED_PROPERTY_BYTES: usize = PROPERTY_BYTES + 2 + MAX_OPAQUE_NBT;
#[path = "opaque_nbt.rs"]
pub mod opaque_nbt;
/// Propriedades tipadas; livros e mapas referenciam documentos persistentes do mundo.
/// Arrays de texto são UTF-8 preenchido com zeros; filtros são IDs legados únicos.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ItemProperties {
    /// SHA-256/128 identity of large opaque NBT, resolved in the owning world.
    pub external_nbt: [u8; 16],
    /// Little-endian NBT compound containing only unmodeled fields; zero filled tail.
    pub opaque: [u8; MAX_OPAQUE_NBT],
    /// Number of meaningful NBT bytes; zero means no opaque extension.
    pub opaque_len: u16,
    /// Lore UTF-8, até 256 bytes; linhas separadas por newline.
    pub lore: [u8; 256],
    /// Cor RGB do couro; None conserva a cor padrão.
    pub color: Option<u32>,
    /// UUID positivo do mapa; zero significa ausência.
    pub map_id: u64,
    /// Documento do servidor; zero significa ausência. Não simula o BookEdit moderno.
    pub book_id: u64,
    /// Revisão autoritativa do documento, zero quando não há livro.
    pub book_revision: u32,
    /// Impede desgaste autoritativo; não concede poderes ou invulnerabilidade.
    pub unbreakable: bool,
    /// Blocos permitidos para quebrar em modo aventura, zero encerra a lista.
    pub can_destroy: [u8; 8],
    /// Blocos permitidos para colocação em modo aventura, zero encerra a lista.
    pub can_place_on: [u8; 8],
}
impl Default for ItemProperties {
    fn default() -> Self {
        Self {
            external_nbt: [0; 16],
            opaque: [0; MAX_OPAQUE_NBT],
            opaque_len: 0,
            lore: [0; 256],
            color: None,
            map_id: 0,
            book_id: 0,
            book_revision: 0,
            unbreakable: false,
            can_destroy: [0; 8],
            can_place_on: [0; 8],
        }
    }
}
impl ItemProperties {
    /// Valida UTF-8, preenchimento canônico e limites de propriedades.
    pub fn valid(self) -> bool {
        let end = self.lore.iter().position(|b| *b == 0).unwrap_or(256);
        (self.external_nbt == [0; 16] || self.opaque_len == 0)
            && self.opaque_len as usize <= MAX_OPAQUE_NBT
            && self.opaque[usize::from(self.opaque_len)..]
                .iter()
                .all(|b| *b == 0)
            && (self.opaque_len == 0 || opaque_nbt::valid_extensions(self.opaque_bytes()))
            && self.lore[end..].iter().all(|b| *b == 0)
            && core::str::from_utf8(&self.lore[..end]).is_ok_and(|s| {
                s.split('\n').count() <= 16 && !s.chars().any(|c| c.is_control() && c != '\n')
            })
            && self.color.is_none_or(|c| c <= 0xffffff)
            && self.book_revision <= i32::MAX as u32
            && self.map_id <= i64::MAX as u64
            && self.book_id <= i64::MAX as u64
            && [self.can_destroy, self.can_place_on].iter().all(|list| {
                let end = list.iter().position(|id| *id == 0).unwrap_or(8);
                list[..end].iter().all(|id| block_name(*id).is_some())
                    && list[end..].iter().all(|id| *id == 0)
                    && list[..end].windows(2).all(|pair| pair[0] < pair[1])
            })
    }
    /// Compatibilidade estrutural com o item; não resolve referências a documentos.
    pub fn valid_for(self, id: u16, count: u8) -> bool {
        self.valid()
            && (self.map_id == 0 || (id == 358 && count == 1))
            && (self.book_id == 0 || (id == 340 && count == 1))
            && (self.color.is_none() || matches!(id, 298..=301 | 416))
            && ((self.book_id == 0) == (self.book_revision == 0))
            && !(self.map_id != 0 && self.book_id != 0)
            && (id != 0 || self == Self::default())
    }
    /// Lore sem preenchimento; None indica UTF-8 inválido.
    pub fn lore_text(&self) -> Option<&str> {
        let end = self.lore.iter().position(|b| *b == 0).unwrap_or(256);
        core::str::from_utf8(&self.lore[..end]).ok()
    }
    /// Atualiza lore atomicamente, recusando truncamento ou controles invisíveis.
    pub fn set_lore(&mut self, text: &str) -> bool {
        if text.len() > 256 || text.chars().any(|c| c.is_control() && c != '\n') {
            return false;
        }
        let mut next = *self;
        next.lore = [0; 256];
        next.lore[..text.len()].copy_from_slice(text.as_bytes());
        if !next.valid() {
            return false;
        }
        *self = next;
        true
    }
    /// Validated unmodeled fields, excluding padding.
    pub fn opaque_bytes(&self) -> &[u8] {
        self.opaque
            .get(..usize::from(self.opaque_len))
            .unwrap_or(&[])
    }
    /// Atomically sets opaque fields, rejecting malformed data and typed-property shadows.
    pub fn set_opaque(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() > MAX_OPAQUE_NBT
            || (!bytes.is_empty() && !opaque_nbt::valid_extensions(bytes))
        {
            return false;
        }
        self.external_nbt = [0; 16];
        self.opaque = [0; MAX_OPAQUE_NBT];
        if bytes.len() <= 4 {
            self.opaque_len = 0;
            return true;
        }
        self.opaque[..3].copy_from_slice(&[10, 0, 0]);
        let mut at = 3;
        // display is merged with typed fields on the wire, so keep its opaque tail last.
        for display in [false, true] {
            for field in opaque_nbt::fields(bytes).filter(|f| (f.name == "display") == display) {
                self.opaque[at..at + field.bytes.len()].copy_from_slice(field.bytes);
                at += field.bytes.len();
            }
        }
        self.opaque[at] = 0;
        self.opaque_len = (at + 1) as u16;
        true
    }
    /// Full new record, used only with explicitly versioned opaque item extensions.
    pub fn to_extended_bytes(self) -> [u8; EXTENDED_PROPERTY_BYTES] {
        let mut out = [0; EXTENDED_PROPERTY_BYTES];
        out[..PROPERTY_BYTES].copy_from_slice(&self.to_bytes());
        out[PROPERTY_BYTES..PROPERTY_BYTES + 2].copy_from_slice(&self.opaque_len.to_le_bytes());
        out[PROPERTY_BYTES + 2..].copy_from_slice(&self.opaque);
        out
    }
    /// Complete envelope; external bytes live once in the owning world library.
    pub fn to_document_bytes(self) -> [u8; DOCUMENT_PROPERTY_BYTES] {
        let mut out = [0; DOCUMENT_PROPERTY_BYTES];
        out[..EXTENDED_PROPERTY_BYTES].copy_from_slice(&self.to_extended_bytes());
        out[EXTENDED_PROPERTY_BYTES..].copy_from_slice(&self.external_nbt);
        out
    }
    /// Legacy typed record. Opaque fields require to_extended_bytes and the new envelope.
    pub fn to_bytes(self) -> [u8; PROPERTY_BYTES] {
        let mut out = [0; PROPERTY_BYTES];
        out[..256].copy_from_slice(&self.lore);
        out[256..260].copy_from_slice(&self.color.map_or(0, |c| c.saturating_add(1)).to_le_bytes());
        out[260..268].copy_from_slice(&self.map_id.to_le_bytes());
        out[268..276].copy_from_slice(&self.book_id.to_le_bytes());
        out[276] = u8::from(self.unbreakable);
        out[277..285].copy_from_slice(&self.can_destroy);
        out[285..293].copy_from_slice(&self.can_place_on);
        out[293..297].copy_from_slice(&self.book_revision.to_le_bytes());
        out
    }
    /// Recusa registros inválidos, inclusive tamanhos extras e booleanos não canônicos.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        if ![
            PROPERTY_BYTES,
            EXTENDED_PROPERTY_BYTES,
            DOCUMENT_PROPERTY_BYTES,
        ]
        .contains(&bytes.len())
            || bytes[276] > 1
        {
            return None;
        }
        let color = u32::from_le_bytes(bytes[256..260].try_into().ok()?);
        let value = Self {
            external_nbt: if bytes.len() == DOCUMENT_PROPERTY_BYTES {
                bytes[EXTENDED_PROPERTY_BYTES..].try_into().ok()?
            } else {
                [0; 16]
            },
            opaque: if bytes.len() >= EXTENDED_PROPERTY_BYTES {
                bytes[PROPERTY_BYTES + 2..EXTENDED_PROPERTY_BYTES]
                    .try_into()
                    .ok()?
            } else {
                [0; MAX_OPAQUE_NBT]
            },
            opaque_len: if bytes.len() >= EXTENDED_PROPERTY_BYTES {
                u16::from_le_bytes(bytes[PROPERTY_BYTES..PROPERTY_BYTES + 2].try_into().ok()?)
            } else {
                0
            },
            lore: bytes[..256].try_into().ok()?,
            color: color.checked_sub(1),
            map_id: u64::from_le_bytes(bytes[260..268].try_into().ok()?),
            book_id: u64::from_le_bytes(bytes[268..276].try_into().ok()?),
            unbreakable: bytes[276] == 1,
            can_destroy: bytes[277..285].try_into().ok()?,
            can_place_on: bytes[285..293].try_into().ok()?,
            book_revision: u32::from_le_bytes(bytes[293..297].try_into().ok()?),
        };
        value.valid().then_some(value)
    }
}

#[path = "block_names.rs"]
mod block_names;
/// Nome histórico de bloco aceito pelos filtros de aventura.
pub fn block_name(id: u8) -> Option<&'static str> {
    let name = block_names::NAMES[id as usize];
    (!name.is_empty()).then_some(name)
}
/// Resolve nomes canônicos, com prefixo minecraft opcional.
pub fn block_id(name: &str) -> Option<u8> {
    let name = name.strip_prefix("minecraft:").unwrap_or(name);
    block_names::NAMES
        .iter()
        .position(|s| !s.is_empty() && *s == name)
        .map(|i| i as u8)
}
/// Content address of canonical large NBT; never grants an item or access rights.
#[cfg(feature = "nbt-hash")]
pub fn nbt_key(bytes: &[u8]) -> [u8; 16] {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)[..16].try_into().expect("128 bits")
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    #[test]
    fn compact_properties_preserve_utf8_and_reject_noncanonical_filters_or_overflow() {
        let mut external = ItemProperties {
            external_nbt: [7; 16],
            ..Default::default()
        };
        assert!(!external.set_opaque(b"invalid"));
        assert_eq!(external.external_nbt, [7; 16]);
        assert!(external.set_opaque(&[10, 0, 0, 3, 1, 0, b'x', 42, 0, 0, 0, 0]));
        assert_eq!(external.external_nbt, [0; 16]);
        assert!(external.valid());
        let mut p = ItemProperties::default();
        assert!(p.set_lore("Brasil 🇧🇷\nServidor"));
        p.color = Some(0xffffff);
        p.can_destroy = [1, 20, 0, 0, 0, 0, 0, 0];
        assert_eq!(ItemProperties::from_bytes(&p.to_bytes()), Some(p));
        let before = p;
        assert!(!p.set_lore("\0"));
        assert!(!p.set_lore(&"\n".repeat(16)));
        assert_eq!(p, before);
        assert!(!p.set_lore(&"a".repeat(257)));
        assert_eq!(p, before);
        p.can_destroy = [1, 1, 0, 0, 0, 0, 0, 0];
        assert!(!p.valid());
        p = before;
        p.color = Some(0x1000000);
        assert!(!p.valid());
        p = before;
        p.lore[0] = 0;
        assert!(!p.valid());
        assert!(ItemProperties::from_bytes(&before.to_bytes()[..PROPERTY_BYTES - 1]).is_none());
        let mut b = before.to_bytes();
        b[276] = 2;
        assert!(ItemProperties::from_bytes(&b).is_none());
    }
}
