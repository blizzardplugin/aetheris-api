//! Documentos de mundo persistidos na mesma transação de inventários e entidades.
use crate::InventoryKey;
use serde::{Deserialize, Serialize};
/// Máximo de livros por mundo; documentos não são removidos enquanto itens podem referenciá-los.
pub const MAX_BOOKS: usize = 256;
/// Máximo de mapas de 128 por 128 pixels por mundo.
pub const MAX_MAPS: usize = 64;
/// Documento escrito pelo servidor para o cliente histórico sem BookEdit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookDocument {
    /// Identificador positivo e permanente no mundo.
    pub id: u64,
    /// Domínio e UUID do autor autenticado/local; nomes não autorizam edição.
    pub owner: InventoryKey,
    /// Nome do autor fixado ao criar o livro.
    pub author: String,
    /// Título vazio antes da assinatura; máximo 32 bytes UTF-8.
    pub title: String,
    /// Até 50 páginas, 1024 bytes cada e 32768 bytes no total.
    pub pages: Vec<String>,
    /// Livro assinado não admite mais alterações.
    pub signed: bool,
    /// Zero original; cópias de primeira e segunda geração são legíveis, só a primeira pode ser copiada.
    pub generation: u8,
    /// Versão otimista; a pilha contém a mesma revisão.
    pub revision: u32,
}
fn plain(s: &str, max: usize) -> bool {
    s.len() <= max && !s.chars().any(char::is_control)
}
impl BookDocument {
    /// Estrutura fechada e limitada; nunca executa JSON, URLs ou código PHP.
    pub fn valid(&self) -> bool {
        (1..=i64::MAX as u64).contains(&self.id)
            && self.owner[0] <= 1
            && !self.author.is_empty()
            && plain(&self.author, 32)
            && plain(&self.title, 32)
            && (self.signed == !self.title.is_empty())
            && self.generation <= 2
            && (self.signed || self.generation == 0)
            && self.revision > 0
            && self.revision <= i32::MAX as u32
            && (1..=50).contains(&self.pages.len())
            && self.pages.iter().map(String::len).sum::<usize>() <= 32768
            && self
                .pages
                .iter()
                .all(|p| p.len() <= 1024 && !p.chars().any(|c| c.is_control() && c != '\n'))
    }
}
/// Mapa explorado; pixels RGBA em ordem de linhas, zero transparente significa desconhecido.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapDocument {
    /// Rede histórica da origem; None nos saves anteriores à viagem dimensional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dimension: Option<u8>,
    /// Frozen raster (e.g. an imported map belonging to another dimension).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub locked: bool,
    /// UUID positivo no NBT map_uuid, independente de damage/metadata.
    pub id: u64,
    /// Centro inteiro do quadrado de 128 blocos.
    pub center: [i32; 2],
    /// Escala 0..4: cada pixel cobre 1, 2, 4, 8 ou 16 blocos.
    pub scale: u8,
    /// Conteúdo real preservado em reinício, cópias e unload de chunks.
    pub pixels: Vec<u32>,
    /// Próximo pixel do percurso incremental limitado.
    pub cursor: u16,
}
impl MapDocument {
    /// Geometria e memória válidas, sem coordenadas fora do mundo suportado.
    pub fn valid(&self) -> bool {
        (1..=i64::MAX as u64).contains(&self.id)
            && self.dimension.is_none_or(|d| d <= 1)
            && self.scale <= 4
            && self.center.iter().all(|c| c.abs_diff(0) <= 1_000_000)
            && self.pixels.len() == 128 * 128
            && self.cursor < 16384
            && self.pixels.iter().all(|p| *p == 0 || p & 255 == 255)
    }
}
/// Conteúdo NBT adicional de um item, compartilhado por hash sem aumentar cada slot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NbtDocument {
    /// Primeiros 128 bits de SHA-256 do compound canônico little-endian.
    pub key: [u8; 16],
    /// Compound completo, sem propriedades tipadas que possam sobrescrever o host.
    pub bytes: Vec<u8>,
}
impl NbtDocument {
    /// Verifica comprimento, integridade e estrutura antes da ativação.
    pub fn valid(&self) -> bool {
        self.bytes.len() <= aetheris_items::MAX_ITEM_NBT
            && self.key != [0; 16]
            && aetheris_items::nbt_key(&self.bytes) == self.key
            && aetheris_items::opaque_nbt::valid_extensions(&self.bytes)
    }
}
/// Biblioteca consistente, com cotas globais e IDs nunca reutilizados.
#[derive(Clone, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Documents {
    /// NBT histórico sem equivalente tipado; persistido na transação das custódias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_nbt: Vec<NbtDocument>,
    /// Livros escritos, inclusive aqueles guardados em baús ou itens no chão.
    pub books: Vec<BookDocument>,
    /// Mapas compartilhados por suas cópias.
    pub maps: Vec<MapDocument>,
}
impl Documents {
    /// Valida limites agregados antes de ativar um mundo.
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        self.item_nbt.len() <= 8192
            && self.item_nbt.iter().map(|d| d.bytes.len()).sum::<usize>() <= 8 * 1024 * 1024
            && {
                let mut keys = std::collections::BTreeSet::new();
                self.item_nbt
                    .iter()
                    .all(|d| d.valid() && keys.insert(d.key))
            }
            && self.books.len() <= MAX_BOOKS
            && self.maps.len() <= MAX_MAPS
            && self.books.iter().all(|b| b.valid() && ids.insert(b.id))
            && self.maps.iter().all(|m| m.valid() && ids.insert(m.id))
            && self
                .books
                .iter()
                .flat_map(|b| &b.pages)
                .map(String::len)
                .sum::<usize>()
                <= 4 * 1024 * 1024
    }
    /// Biblioteca vazia mantém os formatos anteriores byte a byte.
    pub fn is_empty(&self) -> bool {
        self.books.is_empty() && self.maps.is_empty() && self.item_nbt.is_empty()
    }
}

impl Documents {
    /// Referências de itens nunca apontam silenciosamente para texto ou mapas ausentes.
    pub fn contains(&self, properties: aetheris_items::ItemProperties) -> bool {
        (properties.external_nbt == [0; 16]
            || self
                .item_nbt
                .iter()
                .any(|d| d.key == properties.external_nbt))
            && (properties.book_id == 0
                || self
                    .books
                    .iter()
                    .any(|b| b.id == properties.book_id && b.revision == properties.book_revision))
            && (properties.map_id == 0 || self.maps.iter().any(|m| m.id == properties.map_id))
    }
}
