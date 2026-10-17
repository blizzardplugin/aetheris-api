# Transição reutilizável por cliente

A função fica disponível no checkout para preparar cada cliente, sem listar os plugins individualmente. O procedimento de adaptação também está salvo em [aetheris-client-transition](../../.agents/skills/aetheris-client-transition/SKILL.md). Em uma sessão futura, peça: **“Faça a transição do cliente X seguindo a skill aetheris-client-transition; o backup está em …”**.

```bash
source scripts/dev-env.sh
cargo build --locked --release
python3 tools/php-migrate/aetheris-php transition /backup/worlds/world \
  --client cliente-001 --format anvil \
  --plugins /backup/plugins --players /backup/players \
  --identities /backup/identities.json --out /entregas/cliente-001-tentativa-01
```

Usar backup parado, pasta de um mundo e destino novo fora das entradas; criar previamente o pai do destino. Trocar `anvil` por `leveldb` conforme o formato real. Não apontar para a raiz inteira do servidor como se fosse um mundo. Omissão de `--plugins`/`--players` permite um mundo sem esses dados; quando existirem, forneça os snapshots completos. Identidades são associações reais explícitas, no [formato de migração](MIGRATION.md); a ferramenta não fabrica UUIDs. Para binários em outro local, usar `--cli` e `--server`; devem ser da mesma revisão. `--timeout-seconds` define o prazo de cada etapa nativa (padrão 600 s, até 86400).

O comando executa a conversão PHP em lote, incorpora configurações escalares identificadas, exporta os dados, valida o mundo em temporário, converte para uma cópia independente e verifica a configuração candidata com o binário nativo. Fontes, licenças e dados sem conversor continuam preservados. Projetos recusados, dependências/conflitos, arquivos sem associação ou falha de migração impedem a geração da configuração de ativação da raiz. Nenhum PHP é executado e nenhuma instância em produção é iniciada, parada ou substituída.

| Saída | Uso |
| --- | --- |
| `transition-report.json` | Resultado por cliente e bloqueios reais. |
| `adaptation-tasks.json` | Fila por plugin: fonte preservada, diagnóstico e critérios de aceitação. |
| `NEXT-STEPS.md` | Roteiro para adaptar e homologar a entrega. |
| `plugins/originals/` | Snapshot íntegro dos plugins e arquivos originais. |
| `plugins/plugins/` e `plugins/data/` | WASM dos projetos aceitos e dados identificados. |
| `migration/world/`, `migration/archive/` | Mundo próprio e arquivo histórico dos dados importados. |
| `server-candidate.toml` | Candidata completa para teste, com caminhos relativos ao pacote e rede loopback. |
| `server-fragment.toml` | Seções de mundo/plugins para incorporar à configuração de destino. |
| `INCOMPLETE` | Preparação interrompida: não instalar esta tentativa. |

Código **0** significa pacote preparado para homologação; **2**, adaptação necessária; **1**, erro operacional. Uma tentativa parcial pode conter um mundo convertido e módulos independentes válidos, mas não autoriza instalar só essa parte como substituto da instalação inteira. Refazer em outro destino após adaptar os projetos. Não há `--force` ou sobrescrita.

A candidata da raiz pode acompanhar o pacote ao movê-lo; caminhos são resolvidos relativamente ao arquivo TOML pelo servidor. Os relatórios/fragmentos auxiliares dos conversores podem registrar o caminho original da preparação. Use `server-candidate.toml` da raiz para o teste/entrega, conferindo autenticação, rede, permissões, gerenciamento, dificuldade e modo de jogo. Configurações operacionais do servidor PHP não são importadas automaticamente. Um pacote atende a um mundo por execução; avaliar realms e custódia compartilhada antes de preparar uma instalação com vários mundos.

`configuration_checked` indica validação da configuração. O comando mantém `plugin_runtime_checked = false`, `customer_acceptance = "PENDING"` e `production_ready = false`: não sabe sozinho quais comandos, regras, bancos ou serviços externos cada cliente precisa homologar. A skill orienta implementar as adaptações quando as fontes reais estiverem disponíveis e testar efeitos, permissões, persistência e reinício. APIs desconhecidas não são transformadas em implementações fictícias. Ver [subconjunto PHP](../../tools/php-migrate/README.md) e [contratos dos dados históricos](MIGRATION.md).

Não foram fornecidos projetos de clientes nesta sessão. A validação do mecanismo usa fixtures independentes Anvil/LevelDB, perfis PHP e plugins de exemplo, incluindo movimentação do pacote, login/execução WASM/reinício reais, recusa de plugin e identidade ausente. Executar `bash tools/check-independent.sh --host-smoke` para reproduzir. Isso não certifica a interface do cliente MCPE original nem todos os plugins futuros.
