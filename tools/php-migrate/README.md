# Conversor PHP / PHAR → WASM

Ferramenta para plugins PocketMine **API 2.0.0 / MCPE 0.15.10**. Lê o projeto, analisa AST PHP e gera `plugin.toml`, WAT e WASM reais para a API pública do Aetheris. PHP e stubs PHAR nunca são executados. Somente comportamentos com lowering implementado podem gerar um plugin.

## Uso

```bash
python3 -m venv /tmp/aetheris-php
/tmp/aetheris-php/bin/python -m pip install -r tools/php-migrate/requirements.txt
/tmp/aetheris-php/bin/python tools/php-migrate/aetheris-php analyze /caminho/Plugin.phar --advanced
/tmp/aetheris-php/bin/python tools/php-migrate/aetheris-php transpile /caminho/Plugin.phar --advanced --out /tmp/PluginConvertido
```

Entrada: pasta, ZIP ou PHAR nativo/ZIP com exatamente um `plugin.yml`. O PHAR nativo aceita arquivos sem compressão, deflate ou bzip2 e envelopes gzip/bzip2 (`.phar.gz`/`.phar.bz2`). Valida comprimentos, CRC, assinatura de integridade MD5/SHA1/SHA256/SHA512 quando presente e caminhos; não desserializa metadados PHP. Assinatura de integridade não autentica o autor. PHAR OpenSSL/TAR exige outro fluxo e é recusado explicitamente.

Limites: 2.048 arquivos, 1 MiB por arquivo, 32 MiB totais, manifesto PHAR de até 4 MiB; a análise também limita AST e profundidade. Duplicações, traversal, symlinks, arquivos não regulares, arquivos cifrados e bombas/truncamentos são rejeitados. Nada é extraído no diretório do operador.

A saída precisa ser nova, fora da árvore de entrada. Preserve `LICENSE`/`NOTICE` do plugin original. O pacote gerado inclui originais e `ORIGINAL-source.zip`, hashes e relatório JSON. Não sobrescreve fonte nem uma saída existente. Código 0: convertido/convertível; 2: APIs ou construções sem equivalente; 1: entrada/saída inválida. Instale o resultado como qualquer módulo WASM:

```toml
[[plugins]]
manifest = "/caminho/PluginConvertido/plugin.toml"
module = "/caminho/PluginConvertido/plugin.wasm"
```

## Instalação inteira sem lista de plugins

Para reunir plugins, mundo, perfis e a fila de adaptações em uma entrega por cliente, use o comando `transition` do [guia de transição reutilizável](../../docs/world/CLIENT_TRANSITION.md). O procedimento para futuras sessões está salvo em [.agents/skills/aetheris-client-transition/SKILL.md](../../.agents/skills/aetheris-client-transition/SKILL.md).

```bash
python tools/php-migrate/aetheris-php batch /backup/plugins --out /tmp/plugins-convertidos
```

O modo `batch` usa o compilador avançado automaticamente. Descobre pastas com `plugin.yml`, PHARs e ZIPs no diretório de plugins, cria um snapshot consistente, analisa cada projeto e gera WASM somente para plugins integralmente aceitos pelo compilador. Não precisa fornecer nomes. Um plugin inválido/incompatível não impede analisar os demais. Códigos PHP e stubs PHAR nunca são executados.

Saídas:

- `conversion-report.json`: resultado/diagnóstico por plugin, conflitos de nomes/comandos, dependências indisponíveis/cíclicas, hashes dos originais e dos artefatos.
- `plugins/NNN/{plugin.toml,plugin.wasm,plugin.wat}`: módulos convertidos; nenhum stub para código recusado. Originais e LICENSE/NOTICE são conservados.
- `server-plugins.toml`: entradas dos módulos convertidos na ordem de dependências, para incorporar à configuração do servidor. O host repete a validação com seus módulos instalados. O limite atual é 16 módulos WASM por instância; acima disso o relatório aponta a cota e o arquivo de ativação fica vazio.
- `data/<Nome>/`: dados das pastas históricas identificadas pelo nome do manifesto, separados dos PHARs/fontes. Configurações escalares `config.yml` existentes são incorporadas sobre os defaults na compilação. Dados/configs de plugins recusados também são preservados para portabilidade posterior. `world_data_import_ready` indica se o conjunto cabe nas cotas do importador de mundos.
- `originals/`: snapshot completo da instalação, inclusive arquivos sem conversor.

Para aplicar os dados identificados ao mundo novo:

```bash
./target/release/aetheris-cli world migrate --format anvil --source /backup/world \
  --plugins-data /tmp/plugins-convertidos/data --players /backup/players \
  --identities /backup/identidades.json --destination /tmp/mundo-convertido --check --json
```

Fonte parada, destino novo e fora da árvore original. Cotas do snapshot de lote: 256 plugins, 16384 arquivos, 128 MiB; os limites de cada projeto permanecem abaixo. Código 2 também informa conversão parcial ou limite de instalação; consulte o relatório antes de instalar. Configuração incorporada exige reconversão para alterações externas posteriores; escrita de config pelo código PHP continua diagnosticada como não implementada.

`batch` automatiza a tentativa sobre todos os projetos encontrados. Não transforma APIs desconhecidas, economia/bancos de terceiros ou PHP arbitrário em comportamento equivalente. O relatório separa os módulos gerados dos bloqueados e da preservação de arquivos. A ponte `sdk::legacy::LegacyData` oferece leitura/escrita durável para plugins portados explicitamente; ela não transpila por si só chamadas PHP de filesystem/config.

## Modo básico

Sem `--advanced`, conserva o subconjunto inicial: uma classe principal, lifecycle com Logger::info literal e comandos/aliases com mensagens literais. `examples/HelloBR` continua coberto e compatível. Descrições de comandos e autoria são preservadas no relatório.

## Modo avançado: funcionalidades executáveis

`examples/GuardBR` contém três classes e configuração. O mesmo conteúdo em pasta e PHAR gera o mesmo WASM. Os testes de VM e o smoke UDP no servidor exercitam:

- Resolução de múltiplas classes, helpers estáticos/da classe e chamadas limitadas, com detecção de recursão.
- Estado inteiro/bool em memória, incrementos, variáveis locais, condições e aritmética i32 com verificação de overflow. Não equivale ao sistema dinâmico de tipos PHP completo.
- Argumentos do comando, `count`/`isset`, concatenação de textos/números e mensagens limitadas a 256 bytes.
- Comandos/aliases, `usage`, dependências por nomes exatos e permissões declarativas. Os nós são mapeados para `plugin.<Nome>.<nó-original>` e aparecem no relatório. `default: true` vira `everyone`, `op` vira `operator`, `false` vira `denied`, que exige grant explícito confiável inclusive para operadores. O console mantém a autoridade local do Aetheris.
- `dispatchCommand($sender, texto)` usa a capability pública `server_commands`, com revalidação nativa da permissão do jogador. Não cria autoridade de console.
- `resources/config.yml` escalar somente leitura, incorporado na conversão. Regere o módulo para mudar esses valores; gravação/reload de configuração PHP em execução não é simulado.
- Listeners da classe principal para chat, colocação/quebra de blocos e movimento: condições e cancelamento monotônico. Suporta prioridades LOWEST/LOW/NORMAL/HIGH/HIGHEST e `@ignoreCancelled`; prioridades diferentes do mesmo evento dentro de um único módulo são recusadas. MONITOR exige uma API somente leitura e é recusado.
- Coordenadas de eventos de blocos, ID de colocação e consulta do bloco anterior à quebra via snapshot público; nome do jogador no contexto do evento. Não há setters arbitrários de World/Player.
- PluginTask com `scheduleRepeatingTask`, `scheduleDelayedTask` e `scheduleDelayedRepeatingTask`, intervalos constantes e até 16 tarefas. Repeating sem delay executa no primeiro callback e depois pelo período, como o scheduler histórico; tarefas atrasadas usam o tick de habilitação inicial. Não faz catch-up ilimitado. Tarefas são desativadas com o módulo.

O código emitido não usa WASI. A memória, os buffers, as operações e o fuel são limitados pelo host existente. `tools/check-independent.sh --host-smoke` valida também os módulos convertidos no servidor.

## Limites de compatibilidade

**Não é um runtime PHP nem um conversor universal.** Plugins complexos que se encaixam no subconjunto acima funcionam; outros recebem diagnóstico e nenhum plugin incompleto é emitido. Banco de dados, economia de terceiros, rede/arquivos arbitrários, escrita de config, arrays gerais, loops, herança/reflexão/traits/closures/Composer completo, inventários mutáveis e APIs sem equivalente continuam exigindo implementação/migração.

Helpers recebem constantes ou contextos reconhecidos; valores dinâmicos por parâmetro, atribuições textuais condicionais, divisão de ponto flutuante e mudanças dinâmicas de tipo são recusados. Comparações textuais exigem `===`/`!==`; coerção PHP não é presumida. Handlers de comando exigem `return true`; a emissão automática de usage por `return false` no PocketMine exige migração manual. Propriedades textuais são constantes. Estado em memória não persiste após reinício. Nomes de comando seguem a gramática limitada do registro WASM; conflitos com módulos instalados são validados pelo Aetheris ao carregar.

`smoke_advanced.py` cria um PHAR de teste, converte-o e exercita alias/argumentos, estado, eventos e task por UDP assinado. Não certifica plugins de terceiros ainda não fornecidos nem interface no iPhone.
