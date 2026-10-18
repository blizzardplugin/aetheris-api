//! NBT histórico big/little-endian limitado, com arrays e strings emprestados.
use crate::AnvilError;

const MAX_DEPTH: usize = 16;
const MAX_TAGS: usize = 8192;
const MAX_LIST: usize = 1024;
const MAX_ARRAY: usize = 65536;
const MAX_STRING: usize = 1024;

/// Valor NBT emprestado; arrays de inteiros conservam a ordem de bytes da entrada.
#[derive(Clone, Debug)]
pub enum Tag<'a> {
    /// Byte assinado.
    Byte(i8),
    /// Inteiro curto assinado.
    Short(i16),
    /// Inteiro de 32 bits.
    Int(i32),
    /// Inteiro de 64 bits.
    Long(i64),
    /// Array de bytes.
    Bytes(&'a [u8]),
    /// Array de inteiros em bytes na ordem original.
    Ints(&'a [u8]),
    /// Tipo numérico e valores de uma lista homogênea.
    List(u8, Vec<Tag<'a>>),
    /// Campos com nomes únicos.
    Compound(Vec<(&'a str, Tag<'a>)>),
    /// Ponto flutuante IEEE-754.
    Float(f32),
    /// Ponto flutuante de precisão dupla.
    Double(f64),
    /// Texto UTF-8 validado.
    String(&'a str),
    /// Historical TAG_String payload with binary data, notably Skin.Data.
    RawString(&'a [u8]),
}

struct Parser<'a> {
    input: &'a [u8],
    at: usize,
    tags: usize,
    little: bool,
}

impl<'a> Parser<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], AnvilError> {
        let end = self
            .at
            .checked_add(length)
            .ok_or(AnvilError::Nbt("overflow no comprimento NBT"))?;
        let value = self
            .input
            .get(self.at..end)
            .ok_or(AnvilError::Nbt("payload NBT truncado"))?;
        self.at = end;
        Ok(value)
    }

    fn byte(&mut self) -> Result<u8, AnvilError> {
        Ok(self.take(1)?[0])
    }

    fn short(&mut self) -> Result<i16, AnvilError> {
        let b = self.take(2)?.try_into().expect("two bytes");
        Ok(if self.little {
            i16::from_le_bytes(b)
        } else {
            i16::from_be_bytes(b)
        })
    }
    fn long(&mut self) -> Result<i64, AnvilError> {
        let b = self.take(8)?.try_into().expect("eight bytes");
        Ok(if self.little {
            i64::from_le_bytes(b)
        } else {
            i64::from_be_bytes(b)
        })
    }
    fn int(&mut self) -> Result<i32, AnvilError> {
        let b = self.take(4)?.try_into().expect("four bytes");
        Ok(if self.little {
            i32::from_le_bytes(b)
        } else {
            i32::from_be_bytes(b)
        })
    }

    fn string(&mut self) -> Result<&'a str, AnvilError> {
        let length = self.short()? as u16 as usize;
        if length > MAX_STRING {
            return Err(AnvilError::Limit("comprimento de string ou nome NBT"));
        }
        std::str::from_utf8(self.take(length)?)
            .map_err(|_| AnvilError::Nbt("string ou nome NBT deve ser UTF-8"))
    }

    fn length(&mut self, limit: usize, message: &'static str) -> Result<usize, AnvilError> {
        let signed = self.int()?;
        if signed < 0 {
            return Err(AnvilError::Nbt(
                "comprimento negativo de array ou lista NBT",
            ));
        }
        let length = signed as usize;
        if length > limit {
            return Err(AnvilError::Limit(message));
        }
        Ok(length)
    }

    fn payload(&mut self, kind: u8, depth: usize, binary: bool) -> Result<Tag<'a>, AnvilError> {
        if depth > MAX_DEPTH {
            return Err(AnvilError::Limit("profundidade NBT"));
        }
        self.tags += 1;
        if self.tags > MAX_TAGS {
            return Err(AnvilError::Limit("contagem de tags NBT"));
        }
        Ok(match kind {
            1 => Tag::Byte(self.byte()? as i8),
            2 => Tag::Short(self.short()?),
            3 => Tag::Int(self.int()?),
            4 => Tag::Long(self.long()?),
            5 => Tag::Float(f32::from_bits(self.int()? as u32)),
            6 => Tag::Double(f64::from_bits(self.long()? as u64)),
            7 => {
                let length = self.length(MAX_ARRAY, "comprimento de array de bytes NBT")?;
                Tag::Bytes(self.take(length)?)
            }
            8 => {
                let length = self.short()? as u16 as usize;
                if length > MAX_STRING && !binary {
                    return Err(AnvilError::Limit("comprimento de string NBT"));
                }
                let bytes = self.take(length)?;
                match std::str::from_utf8(bytes) {
                    Ok(text) => Tag::String(text),
                    Err(_) if binary => Tag::RawString(bytes),
                    Err(_) => return Err(AnvilError::Nbt("string NBT deve ser UTF-8")),
                }
            }
            9 => {
                let element = self.byte()?;
                let length = self.length(MAX_LIST, "comprimento de lista NBT")?;
                let minimum = match element {
                    0 if length == 0 => 0,
                    1 | 10 => 1,
                    2 | 8 => 2,
                    3 | 5 | 7 | 11 => 4,
                    9 => 5,
                    4 | 6 => 8,
                    12 => return Err(AnvilError::Unsupported("TAG_Long_Array moderno")),
                    _ => return Err(AnvilError::Nbt("tipo de elemento de lista NBT inválido")),
                };
                if length > MAX_TAGS - self.tags {
                    return Err(AnvilError::Limit("contagem de tags NBT"));
                }
                if length > 0 && depth == MAX_DEPTH {
                    return Err(AnvilError::Limit("profundidade NBT"));
                }
                if length * minimum > self.input.len() - self.at {
                    return Err(AnvilError::Nbt("lista NBT truncada"));
                }
                let mut values = Vec::with_capacity(length);
                for _ in 0..length {
                    values.push(self.payload(element, depth + 1, binary)?);
                }
                Tag::List(element, values)
            }
            10 => {
                let mut fields = Vec::new();
                loop {
                    let kind = self.byte()?;
                    if kind == 0 {
                        break;
                    }
                    let name = self.string()?;
                    if !binary
                        && matches!(
                            name,
                            "Palette"
                                | "palette"
                                | "BlockStates"
                                | "block_states"
                                | "ModernPalette"
                                | "sections"
                                | "Heightmaps"
                                | "DataVersion"
                                | "biomes"
                        )
                    {
                        return Err(AnvilError::Unsupported(
                            "terreno moderno com paleta ou heightmap",
                        ));
                    }
                    if fields.iter().any(|(existing, _)| *existing == name) {
                        return Err(AnvilError::Nbt("tag com nome duplicado no compound"));
                    }
                    fields.push((
                        name,
                        self.payload(kind, depth + 1, binary || matches!(name, "Skin" | "tag"))?,
                    ));
                }
                Tag::Compound(fields)
            }
            11 => {
                let length = self.length(MAX_ARRAY, "comprimento de array de inteiros NBT")?;
                Tag::Ints(self.take(length * 4)?)
            }
            12 => return Err(AnvilError::Unsupported("TAG_Long_Array moderno")),
            _ => return Err(AnvilError::Nbt("tipo de tag NBT inválido")),
        })
    }
}

/// Lê exatamente uma raiz Compound big-endian, recusando bytes extras.
pub fn parse(input: &[u8]) -> Result<Tag<'_>, AnvilError> {
    let mut parser = Parser {
        input,
        at: 0,
        tags: 0,
        little: false,
    };
    if parser.byte()? != 10 {
        return Err(AnvilError::Nbt("raiz NBT deve ser TAG_Compound"));
    }
    parser.string()?;
    let root = parser.payload(10, 0, false)?;
    if parser.at != input.len() {
        return Err(AnvilError::Nbt("bytes extras após a raiz NBT"));
    }
    Ok(root)
}

/// Decodifica raízes Compound concatenadas, como os registros PMMP LevelDB.
/// Os limites de profundidade/tags são compartilhados entre todas as raízes.
pub fn parse_many(input: &[u8], little: bool) -> Result<Vec<Tag<'_>>, AnvilError> {
    if input.len() > 1024 * 1024 {
        return Err(AnvilError::Limit("bytes de registros NBT históricos"));
    }
    let mut parser = Parser {
        input,
        at: 0,
        tags: 0,
        little,
    };
    let mut roots = Vec::new();
    while parser.at < input.len() {
        if roots.len() == MAX_LIST || parser.byte()? != 10 {
            return Err(AnvilError::Nbt("raiz histórica deve ser Compound limitado"));
        }
        parser.string()?;
        roots.push(parser.payload(10, 0, true)?);
    }
    Ok(roots)
}
