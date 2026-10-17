//! Acesso tipado aos dados históricos; campos não reconhecidos nunca somem silenciosamente.
use crate::{Error, Result};
pub use aetheris_anvil::nbt::Tag;
pub fn fields<'t, 'a>(tag: &'t Tag<'a>) -> Result<&'t [(&'a str, Tag<'a>)]> {
    match tag {
        Tag::Compound(v) => Ok(v),
        _ => Err(Error::Data("Compound esperado".into())),
    }
}
pub fn field<'t, 'a>(tag: &'t Tag<'a>, name: &str) -> Result<Option<&'t Tag<'a>>> {
    Ok(fields(tag)?
        .iter()
        .find_map(|(n, v)| (*n == name).then_some(v)))
}
pub fn required<'t, 'a>(tag: &'t Tag<'a>, name: &str) -> Result<&'t Tag<'a>> {
    field(tag, name)?.ok_or_else(|| Error::Data(format!("campo obrigatório: {name}")))
}
pub fn integer(tag: &Tag<'_>) -> Result<i64> {
    match tag {
        Tag::Byte(v) => Ok(i64::from(*v)),
        Tag::Short(v) => Ok(i64::from(*v)),
        Tag::Int(v) => Ok(i64::from(*v)),
        Tag::Long(v) => Ok(*v),
        _ => Err(Error::Data("inteiro NBT esperado".into())),
    }
}
pub fn number(tag: &Tag<'_>) -> Result<f64> {
    let n = match tag {
        Tag::Float(v) => f64::from(*v),
        Tag::Double(v) => *v,
        _ => integer(tag)? as f64,
    };
    if !n.is_finite() {
        return Err(Error::Data("número não finito".into()));
    }
    Ok(n)
}
pub fn value(tag: &Tag<'_>, name: &str, default: i64) -> Result<i64> {
    field(tag, name)?
        .map(integer)
        .transpose()
        .map(|v| v.unwrap_or(default))
}
pub fn text<'a>(tag: &Tag<'a>) -> Result<&'a str> {
    match tag {
        Tag::String(v) => Ok(v),
        _ => Err(Error::Data("texto NBT esperado".into())),
    }
}
pub fn list<'t, 'a>(tag: &'t Tag<'a>) -> Result<&'t [Tag<'a>]> {
    match tag {
        Tag::List(_, v) => Ok(v),
        _ => Err(Error::Data("lista NBT esperada".into())),
    }
}
pub fn optional_list<'t, 'a>(tag: &'t Tag<'a>, name: &str) -> Result<&'t [Tag<'a>]> {
    field(tag, name)?
        .map(list)
        .transpose()
        .map(|v| v.unwrap_or(&[]))
}
pub fn checked<T: TryFrom<i64>>(n: i64, label: &str) -> Result<T> {
    T::try_from(n).map_err(|_| Error::Data(format!("valor fora dos limites: {label}")))
}
pub fn known(tag: &Tag<'_>, allowed: &[&str]) -> Result<()> {
    for (name, _) in fields(tag)? {
        if !allowed.contains(name) {
            return Err(Error::Unsupported(format!(
                "campo NBT sem conversão: {name}"
            )));
        }
    }
    Ok(())
}
pub fn position(tag: &Tag<'_>) -> Result<[i32; 3]> {
    let p: [i32; 3] = [
        checked(value(tag, "x", i64::MAX)?, "x")?,
        checked(value(tag, "y", i64::MAX)?, "y")?,
        checked(value(tag, "z", i64::MAX)?, "z")?,
    ];
    if !(0..128).contains(&p[1])
        || p[0].unsigned_abs() > 30_000_000
        || p[2].unsigned_abs() > 30_000_000
    {
        return Err(Error::Data("posição fora do mundo histórico".into()));
    }
    Ok(p)
}
pub fn vector(tag: &Tag<'_>, name: &str, n: usize) -> Result<Vec<f32>> {
    let values = list(required(tag, name)?)?;
    if values.len() != n {
        return Err(Error::Data(format!("vetor inválido: {name}")));
    }
    values
        .iter()
        .map(|v| {
            number(v).and_then(|x| {
                let x = x as f32;
                if x.is_finite() {
                    Ok(x)
                } else {
                    Err(Error::Data("vetor fora dos limites".into()))
                }
            })
        })
        .collect()
}

/// Canonical LE representation, retaining every historical value and binary TAG_String.
pub fn encode_from(tag: &Tag<'_>, little: bool) -> Result<Vec<u8>> {
    fn string(out: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
        let n: u16 = bytes
            .len()
            .try_into()
            .map_err(|_| Error::Data("NBT string exceeds 65535 bytes".into()))?;
        out.extend(n.to_le_bytes());
        out.extend(bytes);
        Ok(())
    }
    fn kind(t: &Tag<'_>) -> u8 {
        match t {
            Tag::Byte(_) => 1,
            Tag::Short(_) => 2,
            Tag::Int(_) => 3,
            Tag::Long(_) => 4,
            Tag::Float(_) => 5,
            Tag::Double(_) => 6,
            Tag::Bytes(_) => 7,
            Tag::String(_) | Tag::RawString(_) => 8,
            Tag::List(..) => 9,
            Tag::Compound(_) => 10,
            Tag::Ints(_) => 11,
        }
    }
    fn write(t: &Tag<'_>, le: bool, out: &mut Vec<u8>) -> Result<()> {
        match t {
            Tag::Byte(v) => out.push(*v as u8),
            Tag::Short(v) => out.extend(v.to_le_bytes()),
            Tag::Int(v) => out.extend(v.to_le_bytes()),
            Tag::Long(v) => out.extend(v.to_le_bytes()),
            Tag::Float(v) => out.extend(v.to_bits().to_le_bytes()),
            Tag::Double(v) => out.extend(v.to_bits().to_le_bytes()),
            Tag::Bytes(v) => {
                out.extend((v.len() as i32).to_le_bytes());
                out.extend(*v);
            }
            Tag::Ints(v) => {
                out.extend((v.len() as i32 / 4).to_le_bytes());
                for b in v.as_chunks::<4>().0 {
                    let a = *b;
                    out.extend(
                        if le {
                            i32::from_le_bytes(a)
                        } else {
                            i32::from_be_bytes(a)
                        }
                        .to_le_bytes(),
                    );
                }
            }
            Tag::String(v) => string(out, v.as_bytes())?,
            Tag::RawString(v) => string(out, v)?,
            Tag::List(k, v) => {
                out.push(*k);
                out.extend((v.len() as i32).to_le_bytes());
                for value in v {
                    write(value, le, out)?;
                }
            }
            Tag::Compound(v) => {
                for (name, value) in v {
                    out.push(kind(value));
                    string(out, name.as_bytes())?;
                    write(value, le, out)?;
                }
                out.push(0);
            }
        }
        if out.len() > 1024 * 1024 {
            return Err(Error::Data("NBT normalized exceeds 1 MiB".into()));
        }
        Ok(())
    }
    let mut out = vec![10, 0, 0];
    write(tag, little, &mut out)?;
    Ok(out)
}
/// Canonical writer for records already normalized to little endian.
pub fn encode(tag: &Tag<'_>) -> Result<Vec<u8>> {
    encode_from(tag, true)
}
/// Bytes of either a historical binary string or byte array.
pub fn binary<'a>(tag: &Tag<'a>) -> Result<&'a [u8]> {
    match tag {
        Tag::Bytes(v) | Tag::RawString(v) => Ok(v),
        Tag::String(v) => Ok(v.as_bytes()),
        _ => Err(Error::Data("binary NBT value expected".into())),
    }
}

/// PocketMine Entity::saveNBT wrote CustomNameVisible as StringTag ("1"/"").
pub fn historical_bool(tag: &Tag<'_>, name: &str, default: bool) -> Result<bool> {
    match field(tag, name)? {
        None => Ok(default),
        Some(Tag::String("1")) => Ok(true),
        Some(Tag::String("" | "0")) => Ok(false),
        Some(v) => match integer(v)? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Data(format!("boolean histórico inválido: {name}"))),
        },
    }
}
