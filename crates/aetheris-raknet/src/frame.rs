//! Codecs de datagrama e ACK/NACK. Não substituem uma sessão reliable completa.
use crate::{DecodeError, Reader, write_le24};
/// Fragmento validado, sem reassembly nesta etapa.
#[derive(Debug, PartialEq, Eq)]
pub struct Split {
    /// Número de fragmentos (máximo 128).
    pub count: u32,
    /// Identificador do conjunto.
    pub id: u16,
    /// Índice dentro do conjunto.
    pub index: u32,
}
/// Frame histórico; índices seguem o layout da RakLib 0.8.0.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame<'a> {
    /// Modo 0..4 implementado pelo codec; receipt modes rejeitados.
    pub reliability: u8,
    /// Índice de mensagem reliable.
    pub message: Option<u32>,
    /// Ordem e canal de ordenação.
    pub order: Option<(u32, u8)>,
    /// Metadados de fragmentação.
    pub split: Option<Split>,
    /// Conteúdo do frame.
    pub payload: &'a [u8],
}
/// Datagramas conectados limitados a 128 frames por pacote.
#[derive(Debug)]
pub struct Datagram<'a> {
    /// Sequência uint24 LE.
    pub sequence: u32,
    /// Frames validados sem copiar payload.
    pub frames: Vec<Frame<'a>>,
}
impl<'a> Datagram<'a> {
    /// Valida integralmente antes de permitir efeitos de sessão.
    pub fn decode(bytes: &'a [u8]) -> Result<Self, DecodeError> {
        if bytes.len() > 1492 {
            return Err(DecodeError::Limit);
        }
        let mut r = Reader::new(bytes);
        let id = r.u8()?;
        if !(0x80..=0x8f).contains(&id) {
            return Err(DecodeError::Invalid);
        }
        let sequence = r.le24()?;
        let mut frames = Vec::new();
        while r.remaining() > 0 {
            if frames.len() >= 128 {
                return Err(DecodeError::Limit);
            }
            let flags = r.u8()?;
            let reliability = flags >> 5;
            if reliability > 4 {
                return Err(DecodeError::Unsupported(reliability));
            }
            if flags & 15 != 0 {
                return Err(DecodeError::Invalid);
            }
            let bits = r.be16()?;
            if bits == 0 || bits % 8 != 0 {
                return Err(DecodeError::Invalid);
            }
            let message = if reliability >= 2 {
                Some(r.le24()?)
            } else {
                None
            };
            let order = if [1, 3, 4].contains(&reliability) {
                let index = r.le24()?;
                let channel = r.u8()?;
                if channel >= 32 {
                    return Err(DecodeError::Limit);
                }
                Some((index, channel))
            } else {
                None
            };
            let split = if flags & 16 != 0 {
                let count = r.be32()?;
                let id = r.be16()?;
                let index = r.be32()?;
                if count == 0 || count > 128 || index >= count {
                    return Err(DecodeError::Limit);
                }
                Some(Split { count, id, index })
            } else {
                None
            };
            frames.push(Frame {
                reliability,
                message,
                order,
                split,
                payload: r.take(bits as usize / 8)?,
            });
        }
        if frames.is_empty() {
            return Err(DecodeError::Invalid);
        }
        Ok(Self { sequence, frames })
    }
}
/// Intervalo uint24 confirmado/requisitado; não expandido em milhares de IDs.
#[derive(Debug, PartialEq, Eq)]
pub struct AckRange {
    /// Primeiro ID, inclusivo.
    pub start: u32,
    /// Último ID, inclusivo.
    pub end: u32,
}
/// ACK ou NACK com no máximo 512 registros e intervalo limitado à janela.
pub fn decode_ack(bytes: &[u8]) -> Result<(bool, Vec<AckRange>), DecodeError> {
    if bytes.len() > 1492 {
        return Err(DecodeError::Limit);
    }
    let mut r = Reader::new(bytes);
    let id = r.u8()?;
    if ![0xc0, 0xa0].contains(&id) {
        return Err(DecodeError::Invalid);
    }
    let count = r.be16()?;
    if count > 512 {
        return Err(DecodeError::Limit);
    }
    let mut ranges = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let kind = r.u8()?;
        if kind > 1 {
            return Err(DecodeError::Invalid);
        }
        let start = r.le24()?;
        let end = if kind == 1 { start } else { r.le24()? };
        if end < start || end - start > 4096 {
            return Err(DecodeError::Limit);
        }
        ranges.push(AckRange { start, end });
    }
    r.finish()?;
    Ok((id == 0xc0, ranges))
}
/// ACK singleton; chamador garante sequência uint24.
pub fn single_ack(sequence: u32) -> Result<Vec<u8>, DecodeError> {
    if sequence > 0xffffff {
        return Err(DecodeError::Limit);
    }
    let mut out = vec![0xc0, 0, 1, 1];
    write_le24(&mut out, sequence);
    Ok(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn historical_reliable_ordered_golden() {
        let b = [0x84, 2, 0, 0, 0x60, 0, 16, 5, 0, 0, 8, 0, 0, 0, 0xfe, 1];
        let d = Datagram::decode(&b).unwrap();
        assert_eq!(d.sequence, 2);
        assert_eq!(d.frames[0].message, Some(5));
        assert_eq!(d.frames[0].order, Some((8, 0)));
        assert_eq!(d.frames[0].payload, &[0xfe, 1]);
        for n in 0..b.len() {
            assert!(Datagram::decode(&b[..n]).is_err());
        }
    }
    #[test]
    fn ack_ranges_not_expanded_and_invalid_ranges_rejected() {
        assert_eq!(
            single_ack(0x123456).unwrap(),
            [0xc0, 0, 1, 1, 0x56, 0x34, 0x12]
        );
        let (_, ranges) = decode_ack(&[0xa0, 0, 1, 0, 1, 0, 0, 10, 0, 0]).unwrap();
        assert_eq!(ranges, vec![AckRange { start: 1, end: 10 }]);
        assert!(decode_ack(&[0xa0, 0, 1, 0, 0, 0, 0, 255, 255, 255]).is_err());
    }
    #[test]
    fn fragmented_invalid_count_rejected() {
        assert!(
            Datagram::decode(&[
                0x84, 0, 0, 0, 0x10, 0, 8, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0, 1
            ])
            .is_err()
        );
    }
}
