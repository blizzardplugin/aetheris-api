# Frentes independentes da engine

Esta etapa atende à orientação de avançar em política comercial e migração PHP enquanto outra conta desenvolve gameplay/SDK no mesmo repositório remoto. Contém **somente arquivos novos**; não muda engine, inventários, mundos, SDK, CLI principal, lockfile/workspace ou scripts de distribuição existentes.

- [Política comercial](../../tools/commercial-policy/README.md): modelo confirmado de R$ 50,00 em pagamento único, sem redistribuição da API; avaliador Rust independente sobre o verificador de licença existente.
- [Conversor PHP](../../tools/php-migrate/README.md): análise AST/inventário de APIs, diagnósticos e transpilação efetiva de um subconjunto de comandos/lifecycle para WASM público v1.
- [Estado e evidências](IMPLEMENTATION_STATUS.md): verificações executadas, arquivos protegidos e limites de cada frente.

Não é preciso aplicar os patches anteriores de built-ins/permissões para usar os novos fontes: o avaliador depende somente da API de licença já publicada; o conversor gera o ABI estável de registro/log. O smoke opcional usa um binário de servidor disponível no ambiente, sem o recompilar ou modificar. Mudanças posteriores de contratos públicos na outra conta requerem validar novamente esses consumidores.

Teste isolado (dependências Python previamente instaladas):

```bash
source scripts/dev-env.sh
AETHERIS_MIGRATION_PYTHON=/caminho/do/venv/bin/python3 bash tools/check-independent.sh
# Acrescente --host-smoke para validar também no binário Aetheris existente.
```

Nenhuma ferramenta é adicionada à inicialização, à imagem oficial ou ao CI principal nesta etapa. Isso evita sobreposição em arquivos que a outra conta pode estar editando. A integração de distribuição fica como um patch posterior pequeno e explícito. Nenhum commit, push ou PR é realizado nesta sessão.
