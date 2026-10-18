# Extensão da plataforma — Entity, Inventory, CommandSender, tarefas e Lua

Implementação baseada em `f354169`. Não modifica protocolo 84 nem acrescenta pacotes posteriores. Conserva ABI v1 e discriminantes existentes; novos imports exigem novas capacidades explicitamente declaradas. Guests antigos continuam válidos. Recompilar os exemplos que usam as novas interfaces.

## Leituras autoritativas

`entities_read`, `inventory_read` e `tasks` são capacidades independentes, negadas por padrão. `players_read`, `world_read`, `commands`, `events` e `server_commands` conservam suas funções. Não há ponteiros do host nem geração de chunks no getter. Escritas controladas com capacidades próprias estão no [contrato de escritas e recarga](CONTROLLED_WRITES_AND_RELOAD.md). Decisões usam eventos; comandos nativos delegados passam novamente pela autorização do executor.

Uma janela de callback contém no máximo 32 entidades, 32 blocos e 96 slots (36 mochila, quatro armadura, até 54 do recipiente aberto). Entidades de callbacks de jogador são residentes próximas, até 64 blocos; decisões sem jogador recebem janela limitada do mundo ativo. Ausência não significa que uma entidade/bloco inexista fora da janela. As leituras expiram ao terminar o callback. Callbacks agendados/ticks não herdam o jogador de comandos anteriores. As janelas de slots/entidades são construídas apenas quando algum consumidor habilitado solicita a capacidade.

| Import WASM (`aetheris`) | Contrato |
| --- | --- |
| `world_id() -> i64` | Mundo corrente, inclusive eventos sem jogador; zero se indisponível. |
| `entity_count() -> i32` | Quantidade na janela, -1 fora de contexto. |
| `entity_at(i32 index) -> i64` | Índice zero-based, EID/zero; não é endereço. |
| `entity_read(i64 world,i64 eid,i32 ptr,i32 capacity) -> i32` | Copia 45 bytes ou retorna -1. |
| `inventory_read(i64 player,i32 area,i32 slot,i32 ptr,i32 capacity) -> i32` | Copia ItemSnapshot completo ou retorna -1; outro jogador é recusado. |
| `sender_id() -> i64` | Jogador corrente/zero para console; usar sender_name para distinguir contexto ausente. |
| `sender_name(i32 ptr,i32 capacity) -> i32` | Nome público ou -1 fora do comando. |
| `sender_has_permission(i32 ptr,i32 len) -> i32` | 0/1/-1; consulta nós disponibilizados pelo executor, sem curingas implícitos. |
| `task_schedule(i64 delay,i64 period) -> i32` | ID/zero; delay zero executa no próximo tick, period zero é execução única. |
| `task_cancel(i32 id) -> i32` | 0/1, apenas tarefas da instância. |

Entity: `id:u64, world:u64, kind:u8, position:3*f32, velocity:3*f32, health:f32`, todos LE. ItemSnapshot: `id:u16,count:u8,data:u16,enchantments:25*u8,name:32*u8,repair_cost:u32,properties:DOCUMENT_PROPERTY_BYTES`; usar o SDK, sem reinterpretar o pacote de rede. Propriedades referenciam documentos existentes e não fabricam documentos/itens. SDK oferece `Entity`, `EntityState`, `Inventory`, `CommandSender`, `TaskScheduler` e `World::current`.

Permissões de jogador refletem os comandos autorizados pelo registro, limitadas a 128 nós. Isso não é enumeração universal de todos os nós imagináveis. Console local é autorizado pelo executor; plugins não podem delegar execução como console. Delegação permanece restrita a comandos nativos, sem encadear outros plugins.

## Eventos que antes eram somente Rust

| Kind | Evento | Corpo após world:u64 LE |
| --- | --- | --- |
| 13 | Join | Nome UTF-8, até 64 bytes. |
| 14 | Quit | Vazio. |
| 15 | Damage | entity:u64, amount:f32, cause:u8, source:u64. |
| 16 | Death | Vazio. |
| 17 | EntityInteract | entity:u64, action:u8. |
| 18 | EntityBreed | parents:2*u64 crescentes, kind:u8. |
| 19 | EntityPickup | collector:u64, item_entity:u64, count:u8. |
| 20 | SignChange | xyz:3*i32 e quatro linhas (len:u16 + UTF-8). |

Join/Quit/Death notificam fatos já confirmados; retornar veto não desfaz entrada, saída ou morte. Os demais participam da decisão antes de mutar saúde, entidades, slots ou texto. Eventos existentes 1..12 e ServerTick continuam disponíveis. Texto de placa é somente leitura para guests; listeners nativos podem ajustá-lo antes da ponte e a simulação revalida o resultado. Dano usa quantidade candidata após listeners nativos, sem setter guest. `NativeEvent::parse` do SDK valida comprimentos, mundo, domínio e UTF-8 sem alocador.

Causas de dano: 1 comando, 2 queda, 3 fome, 4 afogamento, 5 efeito (source=ID do efeito), 6 mob, 7 projétil, 8 explosão, 9 explosão de mob, 10 fogo/lava, 11 jogador, 12 Espinhos. Ações de interação: Feed=1, Milk=2, Stew=3, Ride=4, OpenVehicle=5, LeaveVehicle=6, Tame=7, Heal=8, Sit=9, Dye=10, Shear=11, Saddle=12, Mount=13, Equipment=14, Chest=15, Cure=16, FishingPull=17. Demais valores são reservados, não mecânicas novas.

Ordem de decisão: listeners Rust existentes, WASM por prioridade/nome e Lua por prioridade/nome. Prioridade não intercala runtimes; essa ordem é explícita e determinística. Veto anterior é monotônico. Trap, contrato inválido e esgotamento de cota vetam a decisão; erro não é uma autorização implícita. Proteção obrigatória deve ser regra do engine: depois de desativar um plugin, seus listeners não existem mais.

## Tarefas

Cada instância admite até 64 tarefas, oito callbacks por tick, delay/intervalo de até 1.728.000 ticks. IDs não são reutilizados. WASM exporta `on_task(i32)`; Lua define `on_task(id)`. O combustível WASM de tarefas compartilha o orçamento de eventos/comandos/tick. Quota de admissão não retira uma tarefa que ainda não pode executar. Cancelamentos feitos por uma tarefa afetam as demais imediatamente. Saltos de tick não repetem todos os intervalos perdidos. Reload rebaseia tarefas do candidato no tick corrente; falha, shutdown e destruição liberam o estado da instância.

As tarefas executam código limitado, não são threads livres nem permitem I/O bloqueante no simulador. Lua executa as tarefas no processo isolado por notificações de tick com fila finita; saturação é reportada, sem promessa de pontualidade absoluta.

## Lua e isolamento

Ver [LUA.md](LUA.md). O mesmo payload de decisão é entregue aos dois runtimes. Lua trabalha com cópias limitadas; IDs u64 usam **strings decimais** para não perder bits no LuaJIT. Arrays de posição são tabelas Lua 1..3; índices de slots, argumentos e enumeração de entidades são zero-based.

Paridade desta entrega cobre leituras Player/World/Entity/Inventory, sender/argumentos/permissões, comandos nativos delegados, eventos/decisões e tarefas. Não promete ABI binário idêntico entre linguagens. APIs históricas `legacy_data`/`historical_nbt` também estão disponíveis no Lua por serviço do host, com confirmação por callback e atribuição ao mundo capturado; ver [LUA.md](LUA.md). A extensão posterior implementa [reload público do grafo entre runtimes e escritas controladas](CONTROLLED_WRITES_AND_RELOAD.md). Não há equivalência de isolamento: Lua usa processo separado, seccomp/rlimits em Linux x86_64 e AppContainer/Job Object em Windows x86_64; WASM usa stores Wasmtime independentes. Execução nativa Windows permanece uma validação distinta da compilação cruzada.

Decisões Lua usam fila finita, prazo de 10 ms no supervisor e espera de até 20 ms no proprietário. Janelas com pelo menos 32 KiB de dados binários usam prazos limitados de 25/40 ms para incluir serialização e leitura do inventário completo. O IPC admite até 1 MiB por linha; payloads de evento conservam o teto WASM de 32768 bytes. Os campos binários usam hex canônico para evitar interpretar grandes vetores de números JSON. Um orçamento global de admissão de 128 chamadas e 10 ms acumulados por tick impede uma sequência ilimitada; a última chamada admitida pode ultrapassar esse orçamento. Não há garantia de tempo real. Uma requisição expirada na fila não executa. Timeout/erro veta antes do commit. Loops e falhas desativam o filho; falta de orçamento global recusa a chamada sem matar processo saudável.

## Evidência

Testes em `guest_tasks.rs`, `extensions.rs`, `tests/plugin_platform.rs` e `apps/aetheris-lua-worker/tests/platform.rs` exercitam processos/Wasmtime reais, vazamento de contexto, handles/mundos incorretos, quotas, cancelamento, comandos, tarefas, falha e reload. `scripts/sdk_lua_smoke.py` usa o plugin Rust compilado e Lua por UDP real. Executar `source scripts/dev-env.sh && bash scripts/check.sh`. Resultado desta revisão: suíte integral exit 0, 739 testes Rust, 18 parsers SDK e 42 testes Python, fmt/Clippy/release/guests e cenário UDP aprovados. [Relatório](../validation/plugin-platform.json) e [log integral](../validation/plugin-platform-check.txt). Esses números pertencem somente às fontes registradas. Cliente original e desempenho comercial exigem ensaios separados.

## Saúde decimal

Snapshots Entity preservam a saúde decimal do engine. O evento legado de dano conserva amount u8: campo inalterado mantém o dano fracionário calculado; alteração explícita substitui por inteiro, veto cancela. [Precisão e persistência](../gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md).
