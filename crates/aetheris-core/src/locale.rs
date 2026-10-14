//! Catálogos externos ao código para mensagens operacionais.
use std::collections::BTreeMap;
/// Idioma selecionado e fallback estático, validados na compilação/testes.
pub struct Catalog {
    values: BTreeMap<String, String>,
}
impl Catalog {
    /// Seleciona somente idiomas suportados; configuração valida antes.
    pub fn new(language: &str) -> Self {
        let source = if language == "en-US" {
            include_str!("../../../locales/en-US.toml")
        } else {
            include_str!("../../../locales/pt-BR.toml")
        };
        Self {
            values: toml::from_str(source).expect("catálogo incluído deve ser válido"),
        }
    }
    /// Retorna texto localizado; uma chave desconhecida fica visível no diagnóstico.
    pub fn get<'a>(&'a self, key: &'a str) -> &'a str {
        self.values.get(key).map(String::as_str).unwrap_or(key)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogs_have_the_same_keys() {
        let br = Catalog::new("pt-BR");
        let en = Catalog::new("en-US");
        assert_eq!(
            br.values.keys().collect::<Vec<_>>(),
            en.values.keys().collect::<Vec<_>>()
        );
        assert_ne!(br.get("starting"), en.get("starting"));
    }
}
