# Continuação de 17/10/2026

O conversor agora processa uma instalação inteira com `batch`, identifica PHARs/ZIPs/pastas, incorpora configurações escalares existentes e exporta dados por namespace. Relata conflitos/dependências/recusas por plugin e gera módulos compatíveis sem executar PHP. O runtime/SDK ganhou leitura e escrita de dados históricos com journal e leitura de NBT indexado. Uso e cotas em [README do conversor](../../tools/php-migrate/README.md); evidência atual em [historical-completion.json](../validation/historical-completion.json). Os registros abaixo são históricos; não descrevem o subconjunto atual nem restringem a publicação autorizada nesta continuação.

# Integração de 16/10/2026

As ferramentas abaixo foram conciliadas com a revisão atual de main e os módulos oficiais. O conversor agora aceita PHAR e possui modo modular avançado com classe/helper, estado, argumentos, configuração escalar, eventos/prioridades e tasks executáveis. Os registros seguintes descrevem a entrega inicial; os limites atualizados estão em tools/php-migrate/README.md e docs/validation/all-features-integration.json. As condições básicas de R$ 50/pagamento único/não compartilhamento foram consolidadas em LICENSE; emissão, faturamento e controle central continuam pendentes.

# Etapas independentes — 15/10/2026

**ENTREGA LOCAL, SEM COMMIT/PUSH/PR.** Criada após a orientação de deixar inventário, mundos, SDK e integração de plugins para a outra conta. O registro principal `docs/IMPLEMENTATION_STATUS.md` foi mantido intacto; este adendo evita disputa nesse arquivo compartilhado.

## Política comercial

**IMPLEMENTADO:** modelo confirmado pelo operador de **R$ 50,00 em pagamento único, sem redistribuir/compartilhar a API com terceiros**. Avaliador Rust/CLI separado, workspace e lockfile próprios. Usa `aetheris-licensing` existente para assinatura ES384, identidade de instância, validade, tolerância offline, cache, revogação, replay e relógio; não altera esses contratos. Vínculo local controlado pelo operador associa license_id assinada a plano. Exemplo sem limites de jogadores/instâncias não solicitados. Configurações que mudam preço/moeda para outro modelo, mensalidade ou permissão de redistribuição são recusadas. JSON separa decisões de início/admissão/recurso, manutenção de sessões e próximos prazos.

**LIMITES:** pagamento não é verificado; não há emissor próprio, fluxo bancário, lista de compradores, controle central de concessões/concorrência, renovação automática ou aplicação na engine. `payment_verified=false`, `server_policy_applied=false`. A finalidade declarada de redistribuição é recusada pelo avaliador, mas um administrador com acesso aos arquivos pode copiá-los; proteção prática contra compartilhamento exige integração do emissor/orquestrador. Pagamento único não implica certificado técnico infinito no contrato existente; renovação técnica não deve gerar mensalidade. Consolidação dos termos com titular/contrato `LICENSE` principal permanece pendente antes de distribuição comercial.

## Conversor/transpilador PHP

**IMPLEMENTADO / PARTIAL para compatibilidade geral:** leitura de pastas/ZIP limitada, YAML estrito, AST PHP tree-sitter, inventário de classes/imports/chamadas e referências que exigem migração manual. Transpilação real de comandos/aliases com mensagens literais e lifecycle Logger::info de PocketMine API 2.0.0 para WAT/WASM/manifesto do ABI público v1. Geração valida todos os membros/instruções do subconjunto e compila/valida WASM antes de escrever. Originais, autoria, LICENSE/NOTICE e cópia completa em ZIP são preservados. Fontes permanecem intactos; saída exige diretório novo. Código PHP nunca é executado. Nomes de comandos respeitam a gramática/reservas do host publicado em 3874a2c, sem depender de expansões do SDK em andamento.

**LIMITES:** não é conversor universal, emulador PHP ou equivalência PocketMine completa. Permissões/dependências de plugins, estados/variáveis/argumentos dinâmicos, arquivos adicionais de código, eventos/tasks/configs/economia/mundo/inventário/containers não são transpilados; diagnóstico impede gerar plugin incompleto. PHAR direto é recusado e precisa ser exportado para pasta/ZIP. Descrições de comandos ficam no relatório, sem equivalência de help no ABI base. Recursos e interfaces em evolução da outra conta continuam fora do escopo. iPhone original não foi testado.

## Validação

- **7 testes Rust PASS**, fmt, Clippy estrito e build release do avaliador independente. CLI real verifica assinatura, revogação persistida/replay e erro de envelope, além do modelo de preço/redistribuição/regras.
- **17 testes Python PASS**: execução do WASM gerado (comandos, alias, lifecycle e UTF-8), determinismo, análise de projetos bloqueados, sintaxe, efeitos/recursos desconhecidos recusados, ausência de execução PHP, limites de leitura/YAML, caminhos/symlinks/duplicações, preservação de fontes/licenças e saídas exclusivas.
- **Smoke Aetheris PASS:** artefato convertido carregado no binário existente, login MCPE assinado, comandos ola/regras e alias oi respondendo corretamente, lifecycle on_enable, zero erros de plugin e shutdown limpo.
- **Base publicada independente:** patches de arquivos novos aplicados sobre cópia limpa de `3874a2c`; os sete testes comerciais também passaram nesse checkout, sem aplicar built-ins/permissões da etapa anterior.
- **Isolamento:** hashes dos **254 arquivos preexistentes** conferidos antes/depois, sem alterações. Inclui engine, plugins/SDK, licenciamento/CLI originais, Cargo.lock, scripts de distribuição e documentação principal. HEAD/índice preservados; nenhum commit, push ou PR.

Comando independente: `source scripts/dev-env.sh` e `AETHERIS_MIGRATION_PYTHON=/caminho/venv/bin/python3 bash tools/check-independent.sh --host-smoke`. Evidência detalhada em [validation.json](validation.json). Esta suíte não substitui validação da outra conta nem atesta mudanças dela que não foram recebidas. Nenhum hook foi incluído no CI ou distribuição principais; esses pontos de integração ficam para uma alteração posterior coordenada.
