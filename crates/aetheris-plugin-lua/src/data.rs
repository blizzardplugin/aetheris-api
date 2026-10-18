//! Serviço de dados em memória: o processo Lua nunca recebe acesso ao filesystem.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::Arc};
/// Arquivos imutáveis selecionados pelo proprietário do mundo.
pub type Files = Arc<BTreeMap<String, Arc<[u8]>>>;
/// Contexto capturado ao enfileirar um callback; não muda ao trocar o mundo ativo.
#[derive(Clone, Default)]
pub struct DataContext {
    /// Mundo proprietário; zero não permite gravações persistentes.
    pub world: u64,
    /// Arquivos históricos, por namespace de plugin.
    pub legacy: Files,
    /// NBT indexado, somente leitura.
    pub nbt: Files,
}
/// Gravação confirmada por callback e atribuída ao mundo correto.
#[derive(Clone, Debug)]
pub struct DataWrite {
    /// Mundo capturado antes de executar.
    pub world: u64,
    /// Caminho completo já validado no namespace.
    pub path: String,
    /// Conteúdo exato, inclusive arquivo vazio.
    pub bytes: Vec<u8>,
}
/// Operação do worker para o serviço do host, dentro do callback atual.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum DataCall {
    /// Consulta tamanho/trecho de arquivo ou NBT. size=None consulta tamanho.
    Read {
        /// Chave relativa ou chave histórica.
        path: String,
        /// Seleciona NBT em vez de arquivo do plugin.
        historical: bool,
        /// Offset verificado.
        offset: usize,
        /// Até 4096 bytes, ou None para tamanho.
        size: Option<usize>,
    },
    /// Monta uma substituição inteira em trechos de até 32768 bytes.
    Write {
        /// Caminho relativo ao namespace do manifesto.
        path: String,
        /// Posição do trecho; zero inicia uma nova substituição.
        offset: usize,
        /// Tamanho final, até 1 MiB.
        total: usize,
        /// Trecho binário canônico.
        #[serde(with = "aetheris_plugin_api::wire_bytes")]
        bytes: Vec<u8>,
    },
}
/// Mensagem do worker; callbacks comuns preservam o formato Response anterior.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WorkerMessage {
    /// Pedido intermediário; não encerra o callback.
    Data {
        /// Operação solicitada.
        host_call: DataCall,
    },
    /// Resultado final do callback.
    Complete(super::Response),
}
/// Resposta intermediária do serviço, sem caminhos do sistema operacional.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DataReply {
    /// Falha explícita, sem confundir com arquivo vazio/EOF.
    pub ok: bool,
    /// Tamanho total ou bytes aceitos/lidos.
    pub size: usize,
    /// Bytes exatos de uma leitura.
    #[serde(with = "aetheris_plugin_api::wire_bytes")]
    pub bytes: Vec<u8>,
}
struct Staged {
    path: String,
    total: usize,
    bytes: Vec<u8>,
}
pub(super) struct Session {
    context: DataContext,
    namespace: String,
    permissions: aetheris_plugin_api::Capabilities,
    calls: usize,
    read: usize,
    writes: usize,
    written: usize,
    staged: Vec<Staged>,
}
impl Session {
    pub fn new(context: DataContext, manifest: &aetheris_plugin_api::Manifest) -> Self {
        Self {
            context,
            namespace: manifest.name.clone(),
            permissions: manifest.permissions.clone(),
            calls: 0,
            read: 0,
            writes: 0,
            written: 0,
            staged: Vec::new(),
        }
    }
    fn path(&self, path: &str) -> Option<String> {
        if path.is_empty()
            || path.len() > 255
            || path
                .bytes()
                .any(|b| b.is_ascii_control() || b == b'\\' || b == b':')
            || path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
        {
            return None;
        }
        let full = format!("{}/{path}", self.namespace);
        (full.len() <= 256).then_some(full)
    }
    pub fn handle(&mut self, call: DataCall) -> DataReply {
        self.calls += 1;
        if self.calls > 1024 {
            return DataReply::default();
        }
        match call {
            DataCall::Read {
                path,
                historical,
                offset,
                size,
            } => {
                if size.is_some_and(|n| n > 4096)
                    || offset > if historical { 65535 } else { 1048576 }
                {
                    return DataReply::default();
                }
                let bytes = if historical {
                    if !self.permissions.historical_nbt
                        || path.is_empty()
                        || path.len() > 256
                        || path.chars().any(char::is_control)
                    {
                        return DataReply::default();
                    }
                    self.context.nbt.get(&path).map(|b| b.as_ref())
                } else {
                    if !self.permissions.legacy_data {
                        return DataReply::default();
                    }
                    let Some(full) = self.path(&path) else {
                        return DataReply::default();
                    };
                    self.staged
                        .iter()
                        .rev()
                        .find(|s| s.path == full && s.bytes.len() == s.total)
                        .map(|s| s.bytes.as_slice())
                        .or_else(|| self.context.legacy.get(&full).map(|b| b.as_ref()))
                };
                let Some(bytes) = bytes else {
                    return DataReply::default();
                };
                if let Some(size) = size {
                    let Some(tail) = bytes.get(offset..) else {
                        return DataReply::default();
                    };
                    let n = tail.len().min(size);
                    if self.read + n > 4 * 1024 * 1024 {
                        return DataReply::default();
                    }
                    self.read += n;
                    DataReply {
                        ok: true,
                        size: n,
                        bytes: tail[..n].to_vec(),
                    }
                } else {
                    DataReply {
                        ok: true,
                        size: bytes.len(),
                        bytes: Vec::new(),
                    }
                }
            }
            DataCall::Write {
                path,
                offset,
                total,
                bytes,
            } => {
                if !self.permissions.legacy_data
                    || self.context.world == 0
                    || total > 1048576
                    || bytes.len() > 32768
                    || offset > total
                    || bytes.len() > total - offset
                {
                    return DataReply::default();
                }
                let Some(path) = self.path(&path) else {
                    return DataReply::default();
                };
                if offset == 0 {
                    if self.writes >= 16 || self.written + total > 1048576 {
                        return DataReply::default();
                    }
                    self.writes += 1;
                    self.written += total;
                    self.staged.retain(|s| s.path != path);
                    self.staged.push(Staged {
                        path: path.clone(),
                        total,
                        bytes: Vec::with_capacity(total),
                    });
                }
                let Some(file) = self
                    .staged
                    .iter_mut()
                    .find(|s| s.path == path && s.total == total && s.bytes.len() == offset)
                else {
                    return DataReply::default();
                };
                file.bytes.extend(bytes);
                DataReply {
                    ok: true,
                    size: file.bytes.len(),
                    bytes: Vec::new(),
                }
            }
        }
    }
    pub fn finish(self) -> Result<Vec<DataWrite>, super::LuaError> {
        if self.staged.iter().any(|s| s.bytes.len() != s.total) {
            return Err(super::LuaError("gravação histórica incompleta"));
        }
        let mut files = (*self.context.legacy).clone();
        for s in &self.staged {
            files.insert(s.path.clone(), Arc::from(s.bytes.as_slice()));
        }
        if files.len() > 1024 || files.values().map(|b| b.len()).sum::<usize>() > 4 * 1024 * 1024 {
            return Err(super::LuaError("cota agregada de dados históricos"));
        }
        Ok(self
            .staged
            .into_iter()
            .map(|s| DataWrite {
                world: self.context.world,
                path: s.path,
                bytes: s.bytes,
            })
            .collect())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn manifest() -> aetheris_plugin_api::Manifest {
        serde_json::from_value(serde_json::json!({"name":"Dados","version":"1","author":"Brasil","description":"Cotas","api_version":1,"runtime":"lua","permissions":{"legacy_data":true},"limits":{"memory_mb":8,"execution_fuel":10000}})).unwrap()
    }
    fn write(path: &str, offset: usize, total: usize, bytes: &[u8]) -> DataCall {
        DataCall::Write {
            path: path.into(),
            offset,
            total,
            bytes: bytes.to_vec(),
        }
    }
    #[test]
    fn partial_write_is_never_committable() {
        let mut s = Session::new(
            DataContext {
                world: 1,
                ..Default::default()
            },
            &manifest(),
        );
        assert!(s.handle(write("arquivo", 0, 4, b"ab")).ok);
        assert!(!s.handle(write("arquivo", 3, 4, b"c")).ok);
        assert!(s.finish().is_err());
    }
    #[test]
    fn storage_file_quota_and_world_zero_are_enforced() {
        let legacy = Arc::new(
            (0..1024)
                .map(|n| (format!("Dados/{n}"), Arc::from(&b""[..])))
                .collect(),
        );
        let mut s = Session::new(
            DataContext {
                world: 1,
                legacy,
                ..Default::default()
            },
            &manifest(),
        );
        assert!(s.handle(write("novo", 0, 0, b"")).ok);
        assert!(s.finish().is_err());
        let mut s = Session::new(DataContext::default(), &manifest());
        assert!(!s.handle(write("novo", 0, 0, b"")).ok);
    }
    #[test]
    fn traversal_and_nonsequential_chunks_are_denied() {
        let mut s = Session::new(
            DataContext {
                world: 1,
                ..Default::default()
            },
            &manifest(),
        );
        for path in [
            "../Outro/x",
            "/tmp/x",
            "a//b",
            "a/./b",
            "C:/x",
            "a\\b",
            "a\0b",
        ] {
            assert!(!s.handle(write(path, 0, 0, b"")).ok);
        }
        assert!(!s.handle(write("arquivo", 1, 2, b"x")).ok);
        assert!(s.finish().unwrap().is_empty());
    }
}
