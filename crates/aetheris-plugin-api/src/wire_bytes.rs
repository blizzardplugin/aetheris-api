//! Codificação hexadecimal do IPC: evita interpretar centenas de milhares de números JSON.
use serde::{Deserializer, Serializer, de::Error};
/// Codifica bytes como uma única string ASCII; o formato não atravessa a rede MCPE.
pub fn serialize<S: Serializer>(bytes: &[u8], serializer: S) -> Result<S::Ok, S::Error> {
    if bytes.len() > 32768 {
        return Err(<S::Error as serde::ser::Error>::custom(
            "bytes IPC fora da cota",
        ));
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len() * 2);
    for &byte in bytes {
        text.push(HEX[(byte >> 4) as usize] as char);
        text.push(HEX[(byte & 15) as usize] as char);
    }
    serializer.serialize_str(&text)
}
/// Decodifica apenas hex canônico limitado a 32 KiB; a linha IPC tem cota independente.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    let text = String::deserialize(deserializer)?;
    if text.len() > 65536 || !text.len().is_multiple_of(2) {
        return Err(D::Error::custom("bytes IPC fora da cota"));
    }
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let a = nibble(pair[0]).ok_or_else(|| D::Error::custom("hex inválido"))?;
            let b = nibble(pair[1]).ok_or_else(|| D::Error::custom("hex inválido"))?;
            Ok(a * 16 + b)
        })
        .collect()
}
use serde::Deserialize;
