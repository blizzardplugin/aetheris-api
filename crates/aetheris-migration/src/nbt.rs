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
