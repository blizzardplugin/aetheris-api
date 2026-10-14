//! Fronteiras MCPE 84 históricas, com decompression bomb defense e rejeição explícita.
use aetheris_raknet::{DecodeError, Reader};
use flate2::{Compression, Decompress, FlushDecompress, Status, write::ZlibEncoder};
use std::io::Write;
pub mod game;
/// Protocolo de aplicação observado na distribuição 0.15.10.
pub const PROTOCOL_VERSION: u32 = 84;
/// Cota deliberadamente menor que a do servidor legado.
pub const MAX_DECOMPRESSED: usize = 1024 * 1024;
/// Limite de mensagens dentro de batch.
pub const MAX_BATCH_PACKETS: usize = 512;
/// Falhas explícitas, sem tratar uma falha como payload vazio válido.
#[derive(Debug, thiserror::Error)]
pub enum ProtocolError {
    /// Envelope de bytes inválido.
    #[error(transparent)]
    Decode(#[from] DecodeError),
    /// Zlib incompleto, excessivo ou com lixo após o stream.
    #[error("stream zlib inválido ou limite de descompressão excedido")]
    Compression,
    /// Aplicação de versão diferente do alvo.
    #[error("protocolo incompatível: recebido {0}, esperado 84")]
    Version(u32),
    /// String com encoding inválido.
    #[error("texto UTF-8 inválido")]
    Text,
}
fn inflate(bytes: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    if bytes.is_empty() || bytes.len() > MAX_DECOMPRESSED {
        return Err(ProtocolError::Compression);
    }
    let mut out = vec![0; MAX_DECOMPRESSED + 1];
    let mut decoder = Decompress::new(true);
    let state = decoder
        .decompress(bytes, &mut out, FlushDecompress::Finish)
        .map_err(|_| ProtocolError::Compression)?;
    if state != Status::StreamEnd
        || decoder.total_out() > MAX_DECOMPRESSED as u64
        || decoder.total_in() != bytes.len() as u64
    {
        return Err(ProtocolError::Compression);
    }
    out.truncate(decoder.total_out() as usize);
    Ok(out)
}
/// Decodifica `06 + BE32 compressed_length + zlib(BE32 packet_length + packet...)`.
pub fn decode_batch(bytes: &[u8]) -> Result<Vec<Vec<u8>>, ProtocolError> {
    let mut r = Reader::new(bytes);
    if r.u8()? != 6 {
        return Err(DecodeError::Invalid.into());
    }
    let n = r.be32()? as usize;
    let unpacked = inflate(r.take(n)?)?;
    r.finish()?;
    let mut r = Reader::new(&unpacked);
    let mut packets = Vec::new();
    while r.remaining() > 0 {
        if packets.len() >= MAX_BATCH_PACKETS {
            return Err(DecodeError::Limit.into());
        }
        let n = r.be32()? as usize;
        if n == 0 {
            return Err(DecodeError::Invalid.into());
        }
        let packet = r.take(n)?;
        if packet[0] == 6 {
            return Err(DecodeError::Invalid.into());
        }
        packets.push(packet.to_vec());
    }
    if packets.is_empty() {
        return Err(DecodeError::Invalid.into());
    }
    Ok(packets)
}
/// Serializa batch histórico, nunca varints de Bedrock moderno.
pub fn encode_batch(packets: &[&[u8]]) -> Result<Vec<u8>, ProtocolError> {
    if packets.is_empty() || packets.len() > MAX_BATCH_PACKETS {
        return Err(DecodeError::Limit.into());
    }
    let mut raw = Vec::new();
    for packet in packets {
        if packet.is_empty() || packet[0] == 6 {
            return Err(DecodeError::Invalid.into());
        }
        if packet.len() > MAX_DECOMPRESSED || raw.len() + 4 + packet.len() > MAX_DECOMPRESSED {
            return Err(DecodeError::Limit.into());
        }
        raw.extend((packet.len() as u32).to_be_bytes());
        raw.extend(*packet);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder
        .write_all(&raw)
        .map_err(|_| ProtocolError::Compression)?;
    let compressed = encoder.finish().map_err(|_| ProtocolError::Compression)?;
    if compressed.len() > MAX_DECOMPRESSED {
        return Err(DecodeError::Limit.into());
    }
    let mut out = vec![6];
    out.extend((compressed.len() as u32).to_be_bytes());
    out.extend(compressed);
    Ok(out)
}
/// Dados de login NÃO AUTENTICADOS; não podem criar um jogador ou conceder permissões.
#[derive(Debug, PartialEq, Eq)]
pub struct UnverifiedLogin {
    /// JSON da cadeia JWT, a verificar em implementação posterior.
    pub chain_json: String,
    /// JWT skin; assinatura ainda não verificada.
    pub skin_jwt: String,
}
/// Lê envelope histórico. Autenticação ES384 e validação de claims ainda não existem.
pub fn decode_login(bytes: &[u8]) -> Result<UnverifiedLogin, ProtocolError> {
    let mut r = Reader::new(bytes);
    if r.u8()? != 1 {
        return Err(DecodeError::Invalid.into());
    }
    let version = r.be32()?;
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::Version(version));
    }
    let n = r.be32()? as usize;
    let unpacked = inflate(r.take(n)?)?;
    r.finish()?;
    let mut r = Reader::new(&unpacked);
    let chain_len = r.le32()? as usize;
    if chain_len == 0 || chain_len > 65536 {
        return Err(DecodeError::Limit.into());
    }
    let chain_json = std::str::from_utf8(r.take(chain_len)?)
        .map_err(|_| ProtocolError::Text)?
        .to_owned();
    let skin_len = r.le32()? as usize;
    if skin_len == 0 || skin_len > MAX_DECOMPRESSED - 65536 {
        return Err(DecodeError::Limit.into());
    }
    let skin_jwt = std::str::from_utf8(r.take(skin_len)?)
        .map_err(|_| ProtocolError::Text)?
        .to_owned();
    r.finish()?;
    Ok(UnverifiedLogin {
        chain_json,
        skin_jwt,
    })
}
/// Cria envelope histórico de login, útil para clientes e fixtures independentes.
pub fn encode_login(login: &UnverifiedLogin) -> Result<Vec<u8>, ProtocolError> {
    if login.chain_json.is_empty()
        || login.chain_json.len() > 65536
        || login.skin_jwt.is_empty()
        || login.skin_jwt.len() > 65536
    {
        return Err(DecodeError::Limit.into());
    }
    let mut raw = Vec::new();
    raw.extend((login.chain_json.len() as u32).to_le_bytes());
    raw.extend(login.chain_json.as_bytes());
    raw.extend((login.skin_jwt.len() as u32).to_le_bytes());
    raw.extend(login.skin_jwt.as_bytes());
    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
    z.write_all(&raw).map_err(|_| ProtocolError::Compression)?;
    let compressed = z.finish().map_err(|_| ProtocolError::Compression)?;
    let mut out = vec![1];
    out.extend(PROTOCOL_VERSION.to_be_bytes());
    out.extend((compressed.len() as u32).to_be_bytes());
    out.extend(compressed);
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_zlib_fixture_uses_be32_lengths() {
        // Gerado por zlib Python a partir de 00 00 00 05 02 00 00 00 00.
        let wire = [
            6, 0, 0, 0, 15, 120, 156, 99, 96, 96, 96, 101, 98, 0, 2, 0, 0, 49, 0, 8,
        ];
        assert_eq!(decode_batch(&wire).unwrap(), vec![vec![2, 0, 0, 0, 0]]);
    }
    #[test]
    fn batch_roundtrip_and_truncation() {
        let wire = encode_batch(&[&[2, 0, 0, 0, 0], &[5, 0, 0]]).unwrap();
        assert_eq!(
            decode_batch(&wire).unwrap(),
            vec![vec![2, 0, 0, 0, 0], vec![5, 0, 0]]
        );
        for i in 0..wire.len() {
            assert!(decode_batch(&wire[..i]).is_err());
        }
        assert!(encode_batch(&[&[6]]).is_err());
    }
    #[test]
    fn decompression_bomb_and_trailing_bytes_rejected() {
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(&vec![0; MAX_DECOMPRESSED + 1]).unwrap();
        let bomb = z.finish().unwrap();
        assert!(inflate(&bomb).is_err());
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(b"abc").unwrap();
        let mut b = z.finish().unwrap();
        b.push(0);
        assert!(inflate(&b).is_err());
    }
    #[test]
    fn unsupported_login_version_rejected_before_decompression() {
        assert!(matches!(
            decode_login(&[1, 0, 0, 0, 85]),
            Err(ProtocolError::Version(85))
        ));
    }
}
