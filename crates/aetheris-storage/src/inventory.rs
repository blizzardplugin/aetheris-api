//! Registro fixo e versionado, separado de chunks e sem tokens, skins ou nomes em caminhos.
use super::{ChunkStore, StorageError, atomic_write};
use std::{fs::File, io::Read};

/// Domínio de confiança (0 local, 1 autenticado) e UUID binário.
pub type InventoryKey = [u8; 17];
const MAGIC: &[u8; 8] = b"AEIN0001";
const SIZE: usize = 8 + 17 + 40 * 5 + 9 + 1 + 4;

/// Item persistente com tags tipadas; a simulação verifica o catálogo ao carregar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredItem {
    /// Propriedades de apresentação, restrições e referências persistentes.
    #[serde(
        default,
        with = "property_serde",
        skip_serializing_if = "properties_empty"
    )]
    pub properties: aetheris_items::ItemProperties,
    /// Penalidade de trabalhos anteriores, autoritativa; zero em itens sem trabalho.
    #[serde(default, skip_serializing_if = "zero_work")]
    pub repair_cost: u32,
    /// Nome UTF-8 de até 32 bytes, preenchido com zeros; vazio usa o nome padrão.
    #[serde(default, skip_serializing_if = "empty_name")]
    pub name: [u8; 32],
    /// Níveis dos encantamentos legados 0..24; zero indica ausência.
    #[serde(default)]
    pub enchantments: [u8; 25],
    /// ID legado.
    pub id: u16,
    /// Quantidade, zero exclusivamente para air.
    pub count: u8,
    /// Metadata/damage.
    pub data: u16,
}
fn zero_work(value: &u32) -> bool {
    *value == 0
}
fn empty_name(name: &[u8; 32]) -> bool {
    *name == [0; 32]
}
impl StoredItem {
    /// Forma canônica independente do catálogo, para limites de persistência.
    pub fn valid(self) -> bool {
        if self.id == 0 {
            self == Self::default()
        } else {
            self.properties.valid_for(self.id, self.count)
                && self.id <= 511
                && self.repair_cost <= i32::MAX as u32
                && valid_name(&self.name)
                && (1..=64).contains(&self.count)
                && self.enchantments.iter().all(|level| *level <= 5)
        }
    }
}
/// Necessidades básicas do survival; valores fracionários usam centésimos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vitals {
    /// Resto subtraído da saúde inteira, em 1/10000 de ponto.
    pub health_debt: u16,
    /// Teto da saúde (até 40 com efeito); subtrair health_debt ou usar precise_health().
    pub health: u8,
    /// Fome de 0 a 20.
    pub food: u8,
    /// Saturação, em centésimos, limitada a 20 pontos.
    pub saturation: u16,
    /// Exaustão acumulada, em centésimos, menor que quatro pontos.
    pub exhaustion: u16,
}
impl Default for Vitals {
    fn default() -> Self {
        Self {
            health: 20,
            health_debt: 0,
            food: 20,
            saturation: 500,
            exhaustion: 0,
        }
    }
}
impl Vitals {
    /// Saúde autoritativa fracionária.
    pub fn precise_health(self) -> f32 {
        aetheris_items::health::value(self.health, self.health_debt)
    }
    /// Define saúde validada sem perder a fração na persistência.
    pub fn set_health(&mut self, value: f32) -> bool {
        let Some(n) = aetheris_items::health::quantize(value) else {
            return false;
        };
        if n > 40 * aetheris_items::health::SCALE {
            return false;
        }
        (self.health, self.health_debt) = aetheris_items::health::split(n);
        true
    }

    /// Contrato binário independente da simulação.
    pub fn valid(self) -> bool {
        aetheris_items::health::valid(self.health, self.health_debt)
            && self.health <= 40
            && self.food <= 20
            && self.saturation <= 2000
            && self.exhaustion < 400
    }
    pub(super) fn bytes(self) -> [u8; 6] {
        let s = self.saturation.to_be_bytes();
        let e = self.exhaustion.to_be_bytes();
        [self.health, self.food, s[0], s[1], e[0], e[1]]
    }
    pub(super) fn read(b: &[u8]) -> Self {
        Self {
            health: b[0],
            health_debt: if b.len() == 8 {
                u16::from_be_bytes([b[6], b[7]])
            } else {
                0
            },
            food: b[1],
            saturation: u16::from_be_bytes([b[2], b[3]]),
            exhaustion: u16::from_be_bytes([b[4], b[5]]),
        }
    }
}
/// Estado inteiro confirmado em uma única substituição atômica de arquivo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InventorySnapshot {
    /// Slots reais, sem os nove slots auxiliares de rede.
    pub slots: [StoredItem; 36],
    /// Capacete, peitoral, calças e botas.
    pub armor: [StoredItem; 4],
    /// Ligações exclusivas da hotbar para slots reais.
    pub hotbar: [Option<u8>; 9],
    /// Seleção atual.
    pub selected: u8,
    /// Ausente no formato v1/criativo; v2 preserva saúde e fome.
    pub vitals: Option<Vitals>,
}
impl InventorySnapshot {
    /// Valida limites estruturais independentemente do catálogo do jogo.
    pub fn valid(&self) -> bool {
        let mut seen = [false; 36];
        self.vitals.is_none_or(Vitals::valid)
            && self.selected < 9
            && self
                .slots
                .iter()
                .chain(&self.armor)
                .all(|item| item.valid())
            && self.hotbar.iter().all(|entry| match entry {
                None => true,
                Some(index) => {
                    let index = usize::from(*index);
                    if index >= seen.len() || seen[index] {
                        false
                    } else {
                        seen[index] = true;
                        true
                    }
                }
            })
    }
}
fn filename(key: InventoryKey) -> String {
    use std::fmt::Write;
    let mut name = String::with_capacity(39);
    for byte in key {
        write!(&mut name, "{byte:02x}").expect("String aceita escrita");
    }
    name.push_str(".aein");
    name
}
pub(super) fn key_from_filename(name: &str) -> Option<InventoryKey> {
    let encoded = name.strip_suffix(".aein")?;
    if encoded.len() != 34
        || !encoded
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut key = [0; 17];
    for (i, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&encoded[i * 2..i * 2 + 2], 16).ok()?;
    }
    (key[0] <= 1).then_some(key)
}
impl ChunkStore {
    /// Ausência inicia inventário novo; corrupção nunca é tratada como ausência.
    pub fn load_inventory(
        &self,
        key: InventoryKey,
    ) -> Result<Option<InventorySnapshot>, StorageError> {
        let path = self.root.join("players").join(filename(key));
        let file = match File::open(path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let mut bytes = Vec::new();
        file.take(65536).read_to_end(&mut bytes)?;
        if bytes.len() < SIZE || key[0] > 1 {
            return Err(StorageError::Inventory);
        }
        let precise = &bytes[..8] == b"AEIN0009";
        let document = precise || &bytes[..8] == b"AEIN0008";
        let opaque = document || &bytes[..8] == b"AEIN0007";
        let properties = opaque || &bytes[..8] == b"AEIN0006";
        let worked = properties || &bytes[..8] == b"AEIN0005";
        let named = worked || &bytes[..8] == b"AEIN0004";
        let extended = named || &bytes[..8] == b"AEIN0003";
        let stride = if document {
            66 + aetheris_items::DOCUMENT_PROPERTY_BYTES
        } else if opaque {
            66 + aetheris_items::EXTENDED_PROPERTY_BYTES
        } else if properties {
            66 + aetheris_items::PROPERTY_BYTES
        } else if worked {
            66
        } else if named {
            62
        } else if extended {
            30
        } else {
            5
        };
        let item_end = 25 + 40 * stride;
        let has_vitals = if extended {
            bytes
                .get(item_end + 10)
                .copied()
                .ok_or(StorageError::Inventory)?
                != 0
        } else {
            &bytes[..8] == b"AEIN0002"
        };
        if extended && bytes[item_end + 10] > 1 {
            return Err(StorageError::Inventory);
        }
        let size = if extended {
            SIZE + 40 * (stride - 5) + 1 + usize::from(has_vitals) * if precise { 8 } else { 6 }
        } else {
            SIZE + usize::from(has_vitals) * if precise { 8 } else { 6 }
        };
        if bytes.len() != size
            || (!extended && &bytes[..8] != MAGIC && &bytes[..8] != b"AEIN0002")
            || bytes[8..25] != key
            || crc32fast::hash(&bytes[..bytes.len() - 4])
                != u32::from_be_bytes(bytes[bytes.len() - 4..].try_into().expect("CRC"))
        {
            return Err(StorageError::Inventory);
        }
        let items: Vec<_> = bytes[25..item_end]
            .chunks_exact(stride)
            .map(|item| {
                Ok(StoredItem {
                    properties: if properties {
                        aetheris_items::ItemProperties::from_bytes(&item[66..])
                            .ok_or(StorageError::Inventory)?
                    } else {
                        Default::default()
                    },
                    repair_cost: if worked {
                        u32::from_be_bytes(item[62..66].try_into().expect("work"))
                    } else {
                        0
                    },
                    name: if named {
                        item[30..62].try_into().expect("nome")
                    } else {
                        [0; 32]
                    },
                    id: u16::from_be_bytes([item[0], item[1]]),
                    count: item[2],
                    data: u16::from_be_bytes([item[3], item[4]]),
                    enchantments: if extended {
                        item[5..30].try_into().expect("25 níveis")
                    } else {
                        [0; 25]
                    },
                })
            })
            .collect::<Result<Vec<_>, StorageError>>()?;
        let vitals_at = item_end + 10 + usize::from(extended);
        let snapshot = InventorySnapshot {
            slots: items[..36].try_into().expect("slots"),
            armor: items[36..].try_into().expect("armadura"),
            hotbar: std::array::from_fn(|i| match bytes[item_end + i] {
                255 => None,
                value => Some(value),
            }),
            selected: bytes[item_end + 9],
            vitals: has_vitals
                .then(|| Vitals::read(&bytes[vitals_at..vitals_at + if precise { 8 } else { 6 }])),
        };
        if !snapshot.valid() || (!extended && snapshot.vitals.is_some_and(|v| v.health > 20)) {
            return Err(StorageError::Inventory);
        }
        Ok(Some(snapshot))
    }
    /// Executar no worker escritor que já possui o lock exclusivo do mundo.
    pub fn save_inventory(
        &self,
        key: InventoryKey,
        snapshot: &InventorySnapshot,
    ) -> Result<(), StorageError> {
        if key[0] > 1 || !snapshot.valid() {
            return Err(StorageError::Inventory);
        }
        let root = self.root.join("players");
        std::fs::create_dir_all(&root)?;
        // Persiste a entrada do subdiretório antes de confirmar arquivos contidos nele.
        #[cfg(unix)]
        File::open(&self.root)?.sync_all()?;
        let mut bytes = Vec::with_capacity(SIZE);
        let precise = snapshot.vitals.is_some_and(|v| v.health_debt != 0);
        let properties = precise
            || snapshot
                .slots
                .iter()
                .chain(&snapshot.armor)
                .any(|i| i.properties != Default::default());
        let worked = properties
            || snapshot
                .slots
                .iter()
                .chain(&snapshot.armor)
                .any(|i| i.repair_cost > 0);
        let named = worked
            || snapshot
                .slots
                .iter()
                .chain(&snapshot.armor)
                .any(|i| i.name != [0; 32]);
        let extended = named
            || snapshot.vitals.is_some_and(|v| v.health > 20)
            || snapshot
                .slots
                .iter()
                .chain(&snapshot.armor)
                .any(|i| i.enchantments != [0; 25]);
        let opaque = snapshot
            .slots
            .iter()
            .chain(&snapshot.armor)
            .any(|i| i.properties.opaque_len > 0);
        let document = precise
            || snapshot
                .slots
                .iter()
                .chain(&snapshot.armor)
                .any(|i| i.properties.external_nbt != [0; 16]);
        bytes.extend(if precise {
            b"AEIN0009"
        } else if document {
            b"AEIN0008"
        } else if opaque {
            b"AEIN0007"
        } else if properties {
            b"AEIN0006"
        } else if worked {
            b"AEIN0005"
        } else if named {
            b"AEIN0004"
        } else if extended {
            b"AEIN0003"
        } else if snapshot.vitals.is_some() {
            b"AEIN0002"
        } else {
            MAGIC
        });
        bytes.extend(key);
        for item in snapshot.slots.iter().chain(&snapshot.armor) {
            bytes.extend(item.id.to_be_bytes());
            bytes.push(item.count);
            bytes.extend(item.data.to_be_bytes());
            if extended {
                bytes.extend(item.enchantments);
            }
            if named {
                bytes.extend(item.name);
            }
            if worked {
                bytes.extend(item.repair_cost.to_be_bytes());
            }
            if properties {
                if document {
                    bytes.extend(item.properties.to_document_bytes());
                } else if opaque {
                    bytes.extend(item.properties.to_extended_bytes());
                } else {
                    bytes.extend(item.properties.to_bytes());
                }
            }
        }
        bytes.extend(snapshot.hotbar.map(|entry| entry.unwrap_or(255)));
        bytes.push(snapshot.selected);
        if extended {
            bytes.push(u8::from(snapshot.vitals.is_some()));
        }
        if let Some(vitals) = snapshot.vitals {
            bytes.extend(vitals.bytes());
            if precise {
                bytes.extend(vitals.health_debt.to_be_bytes());
            }
        }
        bytes.extend(crc32fast::hash(&bytes).to_be_bytes());
        atomic_write(&root, &root.join(filename(key)), &bytes)
    }
}

fn valid_name(name: &[u8; 32]) -> bool {
    let end = name.iter().position(|b| *b == 0).unwrap_or(name.len());
    name[end..].iter().all(|b| *b == 0)
        && core::str::from_utf8(&name[..end]).is_ok_and(|s| !s.chars().any(char::is_control))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn snapshot() -> InventorySnapshot {
        InventorySnapshot {
            slots: [StoredItem {
                properties: Default::default(),
                repair_cost: 0,
                name: [0; 32],
                enchantments: [0; 25],
                id: 1,
                count: 64,
                data: 0,
            }; 36],
            armor: [StoredItem::default(); 4],
            hotbar: std::array::from_fn(|i| Some(i as u8)),
            selected: 3,
            vitals: None,
        }
    }
    #[test]
    fn roundtrip_replace_restart_and_authority_separation() {
        let dir = tempfile::tempdir().unwrap();
        let key = [0; 17];
        let mut trusted = key;
        trusted[0] = 1;
        let mut state = snapshot();
        {
            let store = ChunkStore::open(dir.path(), 1).unwrap();
            assert_eq!(store.load_inventory(key).unwrap(), None);
            store.save_inventory(key, &state).unwrap();
            state.slots[20].data = 3;
            state.hotbar[0] = None;
            store.save_inventory(key, &state).unwrap();
            assert_eq!(store.load_inventory(trusted).unwrap(), None);
        }
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        assert_eq!(store.load_inventory(key).unwrap(), Some(state));
    }
    #[test]
    fn corruption_truncation_oversize_and_invalid_links_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let store = ChunkStore::open(dir.path(), 1).unwrap();
        let key = [0; 17];
        let state = snapshot();
        store.save_inventory(key, &state).unwrap();
        let path = dir.path().join("players").join(filename(key));
        let bytes = std::fs::read(&path).unwrap();
        for corrupted in [bytes[..100].to_vec(), vec![0; SIZE + 1], {
            let mut b = bytes.clone();
            b[30] ^= 1;
            b
        }] {
            std::fs::write(&path, corrupted).unwrap();
            assert!(matches!(
                store.load_inventory(key),
                Err(StorageError::Inventory)
            ));
        }
        let mut invalid = state;
        invalid.hotbar[1] = invalid.hotbar[0];
        assert!(matches!(
            store.save_inventory(key, &invalid),
            Err(StorageError::Inventory)
        ));
        invalid.hotbar[1] = Some(36);
        assert!(!invalid.valid());
        invalid.hotbar[1] = Some(1);
        invalid.slots[0].count = 65;
        assert!(!invalid.valid());
    }
}

fn properties_empty(p: &aetheris_items::ItemProperties) -> bool {
    *p == Default::default()
}
mod property_serde {
    use aetheris_items::{ItemProperties, PROPERTY_BYTES};
    use serde::{Deserialize, Deserializer, Serializer};
    pub fn serialize<S: Serializer>(value: &ItemProperties, s: S) -> Result<S::Ok, S::Error> {
        let bytes = if value.external_nbt != [0; 16] {
            value.to_document_bytes().to_vec()
        } else if value.opaque_len > 0 {
            value.to_extended_bytes().to_vec()
        } else {
            value.to_bytes().to_vec()
        };
        use core::fmt::Write;
        let mut text = String::with_capacity(PROPERTY_BYTES * 2);
        for b in bytes {
            write!(&mut text, "{b:02x}").expect("String");
        }
        s.serialize_str(&text)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<ItemProperties, D::Error> {
        let text = String::deserialize(d)?;
        if ![
            PROPERTY_BYTES * 2,
            aetheris_items::EXTENDED_PROPERTY_BYTES * 2,
            aetheris_items::DOCUMENT_PROPERTY_BYTES * 2,
        ]
        .contains(&text.len())
            || !text
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(serde::de::Error::custom("propriedades inválidas"));
        }
        let mut bytes = vec![0; text.len() / 2];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)
                .map_err(serde::de::Error::custom)?;
        }
        ItemProperties::from_bytes(&bytes)
            .ok_or_else(|| serde::de::Error::custom("propriedades inválidas"))
    }
}
