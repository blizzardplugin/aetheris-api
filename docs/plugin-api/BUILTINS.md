# Comandos nativos e módulos integrados

A distribuição incorpora os sete módulos oficiais ao binário `aetheris-server`. Não há download, DLL, runtime nativo adicional ou instalação individual. O núcleo não é contado como plugin e seus comandos não dependem dos módulos opcionais. A implementação permanece uma API de servidor; não acrescenta minigames nem declara survival completo.

## Arquitetura

`aetheris-plugin-api::commands` publica `Invocation`, `CommandSpec`, `CommandRegistry`, `PermissionDefault`, `PluginInfo`, `Origin`, `dependency_order` e `ServerCommands`. O proprietário `Game` implementa a mesma interface pública usada pelos comandos oficiais. O registro reserva nomes e aliases atomicamente, rejeitando colisões entre núcleo, módulos oficiais, WASM e Lua. Plugins desabilitados por erro continuam inspecionáveis; seus nomes permanecem reservados até reinício.

A inicialização constrói os serviços essenciais e o registro nativo, registra os módulos habilitados, inicializa os runtimes externos, valida dependências e conflitos e só então inicia os sockets. Dependências dos manifestos são declaradas com `dependencies = ["nome-exato"]`; nomes ausentes, desabilitados ou ciclos impedem aceitar tráfego. Os callbacks externos são inicializados na ordem topológica resolvida, inclusive quando dependências cruzam WASM e Lua. Não há uma API de comunicação entre plugins durante `on_enable`.

Os módulos oficiais são implementações nativas confiáveis que utilizam serviços do proprietário e workers existentes. WASM continua sem WASI e com memória/combustível limitados; Lua continua em processos isolados Linux/Windows x86_64 (seccomp ou AppContainer/Job Object). Plugins PHP/PHAR do PocketMine podem ser convertidos offline para WASM no subconjunto documentado em [php-migrate](../../tools/php-migrate/README.md). Não há execução de PHP em produção nem carregamento de bibliotecas Rust arbitrárias do disco.

O núcleo também inclui `/weather <clear|rain|storm|thunder> [segundos] [mundo]` e `/weather query [mundo]`, com `aetheris.command.weather` (operador/console). O ciclo climático por mundo é independente dos módulos opcionais. Regras, persistência AESM0003 e limites em [WEATHER.md](../gameplay/WEATHER.md).

## Configuração e distribuição

O TOML principal permanece compatível. Opcionalmente, coloque `aetheris.yml` **ao lado do TOML passado em `--config`**:

```yaml
built-in-plugins:
  worldtp: true
  world-manager: true
  profiler: true
  doctor: true
  backup: true
  plugin-tools: true
  security-tools: true
worlds: {}
```

Ausência do arquivo/chave usa `true`; chaves desconhecidas são rejeitadas. Desligar um módulo remove seus comandos e não registra tarefas/listeners dele. Serviços essenciais, persistência e comandos nativos permanecem ativos. WorldTP usa o serviço de mundos do núcleo, sem depender do módulo opcional de gerenciamento. `/plugins` lista os habilitados com origem; `/pluginstatus Nome` e demais ferramentas incluem desabilitados.

`cargo build --locked --release` já inclui os módulos. Docker copia `config/` e `plugins/`, incluindo o YAML e o exemplo opcional. Pterodactyl e execução Linux utilizam o mesmo binário; volumes devem preservar mundo e o diretório administrativo. O smoke executa o launcher Pterodactyl oficial com caminhos redirecionados a uma instalação temporária, verifica startup e preservação dos arquivos do operador. A integração atual testa a imagem Docker e o launcher Pterodactyl; o painel Wings externo ainda não foi validado.

## Permissões e persistência

Console é a autoridade local. `/op`, `/deop` e `/reload` são exclusivos do console. Jogadores comuns têm `/help`, `/list`, `/tell`, `/me`, `/version` e `/status`; outros comandos nativos exigem operador ou concessão explícita do nó `aetheris.command.<nome-canônico>`.

Privilégios de jogador exigem **identidade com autoridade Trusted**. `self_signed` e `legacy_local` não autenticam nome/UUID; nesses modos, registrar um nome em operadores não concede privilégios ao jogador. Use o console para administrar. Não há promoção automática do primeiro jogador.

Estado em `<caminho-do-mundo-principal>.administration/access.json`:

- `operators`, `bans`, `ips`, `whitelist` e `whitelist_enabled`;
- `grants`: mapa de nome em minúsculas para lista de nós explícitos, editável pelo operador e recarregável pelo console;
- gravação atômica, `fsync`, fila limitada e lock entre instâncias; falhas aparecem em `/doctor` e impedem afirmar durabilidade no shutdown.

Alterações de acesso são aplicadas em memória e enfileiradas para persistência; o retorno distingue isso de uma gravação já concluída. `audit.jsonl` registra autor, comando e instante das alterações de acesso, sem argumentos/tokens, com rotação de 1 MiB; `/audit` mostra as últimas 128 entradas da execução, dez por consulta. Ainda não é uma trilha completa de todos os comandos/eventos.

`/reload` valida TOML/YAML/manifestos em worker e recarrega o controle de acesso. `reload plugins` prepara e troca o grafo WASM/Lua, com rollback da preparação e novo registro de comandos; ver [contrato](CONTROLLED_WRITES_AND_RELOAD.md). Mundos, engine e módulos nativos exigem reinício ordenado. `/configcheck` valida os arquivos sem recarregar o estado. Os comandos dos plugins externos antigos conservam acesso público; os novos podem declarar aliases, nós e políticas no manifesto, com autorização anterior ao callback. O host sempre revalida permissões ao delegarem comandos nativos. Veja [permissões declarativas](COMMAND_PERMISSIONS.md).

## Núcleo

| Comando | Sintaxe/efeito |
| --- | --- |
| `op`, `deop` | `<jogador>`; altera operadores persistentes pelo console |
| `gamemode` (`gm`) | `<0\|1\|survival\|creative> [jogador]`; estado e pacote histórico 0x37; mecânicas de survival permanecem incompletas |
| `give` | `<jogador> <ID[:data]> [quantidade] [data]`; valida catálogo e limite da pilha antes de alterar inventário |
| `clear` | `[jogador] [ID] [data] [quantidade]`; limpa e sincroniza inventário/armadura |
| `tp` (`teleport`) | `[jogador] <x y z\|destino>`; `~` relativo; exige espaço livre e chunks residentes |
| `kick`, `ban` | `<jogador> [motivo]`; disconnect; banimento persiste |
| `pardon` | `<jogador>`; remove banimento |
| `ban-ip`, `pardon-ip` | `<IP>`; política de login baseada no IP observado pelo socket |
| `banlist` | `[players\|ips]` |
| `whitelist` | `<on\|off\|add\|remove\|list> [jogador]` |
| `list` | lista jogadores de todos os mundos carregados |
| `say`, `me` | mensagem/ação nos mundos carregados |
| `tell` (`w`, `msg`) | `<jogador> <mensagem>` entre mundos carregados |
| `kill` | `[jogador]`; saúde zero, bloqueio de inputs e respawn autoritativo |
| `help` (`?`) | `[página\|comando]`; filtra por permissão |
| `time` | `<set\|add\|start\|stop\|query> [valor]`; relógio e pacote de tempo por mundo |
| `difficulty` | `<0..3>`; estado/pacote real, escala dano de mobs e controla hostis em peaceful; paridade vanilla parcial |
| `spawnpoint` | `[jogador] [x y z]`; spawn individual usado no respawn |
| `setworldspawn` | `[x y z]`; atualiza spawn seguro do mundo |
| `seed` | seed efetiva do mundo |
| `save-all` | solicita persistência integral em workers; conclusão registrada no log |
| `save-on`, `save-off` | controla autosave de alterações; shutdown ainda salva; geração de novos chunks ainda cria arquivos |
| `stop` | encerramento ordenado |
| `reload [plugins]` | recarga de acesso ou troca segura do grafo WASM/Lua pelo console |
| `plugins` (`pl`) | instâncias habilitadas com origem e versão |
| `version` (`ver`, `about`) | versão da API e protocolo 84 |
| `status` | estado efetivo, jogadores, chunks e mundos |

Inventários e necessidades são persistidos pelo journal de cada mundo. O relógio persiste em simulation.aesm; sua pausa, a dificuldade e spawns administrativos permanecem regras da execução, sem persistência completa dessas regras por comando. Não há modos adventure/spectator implementados nesta entrega. IDs dos itens são históricos numéricos; não há resolução completa dos nomes Bukkit/PocketMine.

## Módulos oficiais

| Módulo | Comandos | Operação real |
| --- | --- | --- |
| AetherisWorldTP | `worldtp`, `wtp`, `worldspawn` | valida spawn, transfere estado e reinicia streaming de chunks entre mundos carregados |
| AetherisWorldManager | `worlds`, `worldinfo`, `worldload`, `worldunload` | catálogo permitido no YAML, abertura/validação em worker, caches e workers isolados; recusa unload ocupado/sujo e protege mundo principal |
| AetherisProfiler | `tps`, `mspt`, `performance`, `pluginimpact`, `tickprofile` | métricas reais do tick e tempo monotônico acumulado de callbacks WASM/comandos nativos; não estima CPU do worker Lua ou da máquina |
| AetherisDoctor | `doctor`, `health`, `configcheck`, `diagnostics` | readiness, workers, erros e pendências de persistência; `/doctor` enfileira verificação real dos metadados/checksums do overlay no worker, além da validação de configuração |
| AetherisBackup | `backup create`, `backup list`, `backup verify ID` | barreira de salvamento, snapshot pelo único escritor, publicação atômica e verificação CRC32 |
| AetherisPluginTools | `plugininfo`, `plugincheck`, `plugindependencies`, `pluginpermissions`, `pluginstatus` | consulta metadados/capacidades, registro e estado observado dos supervisores; não executa código arbitrário para inspecionar |
| AetherisSecurityTools | `permissioncheck`, `oplist`, `securitystatus`, `audit` | decisão real de permissão, política de autenticação, listas e auditoria de acesso |

Para mundos adicionais:

```yaml
worlds:
  terrain:
    config: terrain.toml
```

O caminho é relativo ao YAML. O TOML deve usar diretório de mundo próprio, seed/gerador compatíveis e spawn válido. `/worldload terrain`, depois `/worldinfo terrain` e `/worldtp terrain [jogador]`. Até oito mundos adicionais. O carregamento é explícito, não varre diretórios arbitrários. Falhas de um mundo adicional são isoladas, com dados pendentes preservados; o mundo principal continua essencial. O console parte do mundo principal a cada comando; alvos nominais são resolvidos entre os mundos carregados.

Backups ficam no diretório irmão calculado com extensão `.backups` (`world` → `world.backups`), com staging e manifesto. A extensão final é substituída: mundos com nomes como `world.um` e `world.dois` compartilham esse destino; use nomes sem extensão e destinos distintos. Copiam **metadados, chunks do overlay e snapshots de inventário persistidos no diretório daquele mundo** após a barreira de chunks e inventários, sem concorrência do escritor. Cada mundo contém seus próprios perfis, contêineres e simulation.aesm, também incluídos. Manifestos novos usam versão 3; a verificação continua aceitando versões 1 e 2. Não incluem fontes Anvil/LevelDB externas, plugins, credenciais nem o arquivo administrativo. Limites: 1 GiB e 65.536 arquivos por operação. CRC32 detecta corrupção acidental, não autentica conteúdo contra um atacante. `verify` é leitura, sem restauração destrutiva. Armazenamento externo e retenção automática ainda não foram implementados.

## API WASM e exemplo

As importações aditivas `command_arg_count`, `command_arg_read` e `dispatch_command` preservam `on_command(i32)` do ABI v1. O SDK Rust oferece `CommandContext`. Para delegação, declare `permissions.server_commands = true` junto a `commands = true`.

O exemplo **opcional** `plugins/admin-bridge` registra `/adminhealth` e solicita `/doctor`. O host repete a autorização como o jogador corrente. Não delega o console, nega escalada de permissões e impede delegação a outros comandos WASM/Lua. A fila é limitada a quatro solicitações por plugin/callback drenado. A capability não concede filesystem, rede ou ponteiros de `Game`. O exemplo não é carregado por padrão.

## Referência e verificação

Referência lida: [yToqst/PMMP-API-2.0.0-MCPE-0.15.10-](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`. O repositório contém ZIP com PHAR Genisys/API 2.0.0 para protocolo 84. O PHP foi extraído somente para leitura de comandos, aliases e formatos de pacotes. Não foi executado nem incorporado ao Rust.

Testes: `cargo test --locked --workspace`, Clippy estrito, SDK WASM, `scripts/check.sh` e `python3 scripts/builtin_plugins_smoke.py`. O novo smoke usa um cliente sintético com login assinado, comandos com argumentos, permissões reais, delegação WASM, teleporte entre mundos, morte/respawn, gamemode, backup/verify e todos os opcionais desligados no mesmo binário. Testes Rust cobrem isolamento de mundos, persistência, conflitos e dependências ausentes/circulares/desabilitadas.

Compatibilidade visual no cliente MCPE original, especialmente o ciclo de mundo por StartGame e morte/respawn, **ainda exige reteste no iPhone**. Manter protocolo 84 e testes sintéticos passando não prova compatibilidade integral com o aplicativo.

Integração com inventário publicado: `/give` e `/clear` usam cópias autoritativas, eventos canceláveis nativos/WASM (origem Administrative), correção da hotbar/armadura e checkpoints existentes. `/save-all` aguarda inventários além dos chunks; `/save-off` pausa apenas autosave de chunks, preservando os checkpoints de jogadores. Teleporte no mesmo mundo conserva slots/armadura/seleção; entre mundos carrega o perfil do destino. Reenvia receitas e remove o contexto de bancada de origem. Filas de água e o journal conjunto de survival são isolados por mundo.

## Integração com survival e perfis por mundo

A entrega de 16/10/2026 integra os módulos ao journal atual. Inventário, armadura, hotbar, necessidades, XP e efeitos são **perfis por mundo**: WorldTP confirma/checkpointa a origem, fecha janelas, remove entidades visíveis e carrega o perfil do destino pelo worker. Retornar restaura o perfil da origem. Itens não são transportados entre journals independentes. É uma alteração em relação à proposta local antiga de inventário global, que ainda não havia sido publicada. Cada Realm possui seus contêineres, entidades, relógio, checkpoints e estado de commit; nenhum deles é trocado parcialmente.

`give`/`clear` usam Administrative=11, preservando Transfer=4 e as demais ações 1..10 do survival. Identidade de pilhas inclui encantamentos. Os SDKs/exemplos foram atualizados. `/gamemode` altera o modo autoritativo, `/kill` passa pelo evento nativo de dano e pela morte/respawn atuais, `/time` controla o relógio real e `/difficulty` controla dano de mobs e geração/remoção de hostis em peaceful. As regras completas de todas as dificuldades permanecem limitadas às mecânicas existentes.

Backup v3 inclui chunks, perfis, contêineres e simulation.aesm. A criação espera a barreira do journal, e a cópia acontece no worker exclusivo; verify continua aceitando v1/v2. Não inclui fontes externas históricas, configurações, credenciais, plugins ou access.json. `/save-off` pausa autosave avulso; transações conjuntas, save-all, backup e shutdown preservam a fronteira atômica. `/save-all` confirma seu snapshot depois do ACK, incluindo estado dinâmico sem chunks alterados.

Entidades e snapshots públicos de Game são relativos ao mundo ativo. WorldHandle é opaco; não suponha valor fixo nem use EID sem o contexto do mundo. Não há transporte durável de recursos entre mundos nesta política. Aceitação no iPhone e paridade survival completa continuam pendentes; veja SURVIVAL_SYSTEMS.md e a evidência de integração atual.
