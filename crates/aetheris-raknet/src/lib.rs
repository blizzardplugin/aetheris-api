//! RakNet histórico: codecs limitados e estado offline independente do socket.
pub mod frame;
pub mod offline;
pub mod session;
use std::net::{Ipv4Addr, SocketAddrV4};
/// Magic de discovery/negociação RakNet, não da aplicação MCPE.
pub const MAGIC: [u8; 16] = [
    0, 255, 255, 0, 254, 254, 254, 254, 253, 253, 253, 253, 18, 52, 86, 120,
];
/// Versão enviada pelo cliente iOS observado durante a negociação inicial.
pub const RAKNET_PROTOCOL: u8 = 8;
/// Versões aceitas: 6 da referência histórica e 8 da captura do cliente iOS.
pub const SUPPORTED_RAKNET_PROTOCOLS: [u8; 2] = [6, RAKNET_PROTOCOL];
/// Falhas de fronteira sem alocação proporcional a entradas não validadas.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DecodeError {
    /// Campo incompleto.
    #[error("pacote truncado")]
    Truncated,
    /// Magic ou tamanho não permitido.
    #[error("formato inválido")]
    Invalid,
    /// Campo ou fila excede cota.
    #[error("limite de protocolo excedido")]
    Limit,
    /// Estado de sessão inválido.
    #[error("transição de sessão inválida")]
    State,
    /// Variante ainda não suportada, explicitamente rejeitada.
    #[error("pacote/recurso não implementado: {0}")]
    Unsupported(u8),
}
/// Cursor com leituras verificadas uma vez na fronteira.
pub struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}
impl<'a> Reader<'a> {
    /// Começa no primeiro byte.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }
    /// Quantidade disponível.
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.offset
    }
    /// Slice sem cópia, somente depois de verificar os limites.
    pub fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        let end = self.offset.checked_add(n).ok_or(DecodeError::Limit)?;
        let data = self
            .bytes
            .get(self.offset..end)
            .ok_or(DecodeError::Truncated)?;
        self.offset = end;
        Ok(data)
    }
    /// Octeto.
    pub fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    /// Inteiro BE16.
    pub fn be16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_be_bytes(
            self.take(2)?.try_into().expect("2 bytes"),
        ))
    }
    /// Inteiro BE32.
    pub fn be32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    /// Inteiro LE32 histórico de login.
    pub fn le32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(
            self.take(4)?.try_into().expect("4 bytes"),
        ))
    }
    /// Inteiro BE64.
    pub fn be64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().expect("8 bytes"),
        ))
    }
    /// Número de sequência LE24.
    pub fn le24(&mut self) -> Result<u32, DecodeError> {
        let b = self.take(3)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], 0]))
    }
    /// Rejeita bytes extras em mensagens de tamanho fixo.
    pub fn finish(self) -> Result<(), DecodeError> {
        if self.remaining() == 0 {
            Ok(())
        } else {
            Err(DecodeError::Invalid)
        }
    }
    /// Confere magic offline.
    pub fn magic(&mut self) -> Result<(), DecodeError> {
        if self.take(16)? == MAGIC {
            Ok(())
        } else {
            Err(DecodeError::Invalid)
        }
    }
    /// IPv4 invertido e porta BE16; IPv6 não é implementado.
    pub fn address(&mut self) -> Result<SocketAddrV4, DecodeError> {
        let version = self.u8()?;
        if version != 4 {
            return Err(DecodeError::Unsupported(version));
        }
        let b = self.take(4)?;
        let ip = Ipv4Addr::new(!b[0], !b[1], !b[2], !b[3]);
        Ok(SocketAddrV4::new(ip, self.be16()?))
    }
}
/// Emite endereço histórico IPv4.
pub fn write_address(out: &mut Vec<u8>, address: SocketAddrV4) {
    out.push(4);
    out.extend(address.ip().octets().map(|b| !b));
    out.extend(address.port().to_be_bytes());
}
/// Emite uint24, truncando somente após validação pelo codec chamador.
pub fn write_le24(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes()[..3]);
}
