# LuaJIT em processo isolado

Runtime opcional para Linux e Windows x86_64. Cada plugin tem processo separado, memória/instruções limitadas e bibliotecas perigosas removidas. Linux utiliza allowlist seccomp e rlimits; Windows utiliza AppContainer sem capabilities e Job Object. Não é a mesma fronteira de segurança do WASM. Falha ao configurar isolamento impede carregar o plugin; não há fallback permissivo. A execução nativa Windows depende da validação no runner Windows, separada da compilação cruzada Linux.

```toml
[[lua_plugins]]
manifest = "../plugins/lua-hello-world/plugin.toml"
module = "../plugins/lua-hello-world/plugin.lua"
```

O exemplo implementa lifecycle `on_load/on_enable/on_disable/on_unload/on_error`, `on_tick(tick)`, `on_command(name)`, `on_event(kind, player, cancelled)` e `on_task(id)`. Eventos retornam **booleano**, sem conversão implícita de número/nil. `on_event` é obrigatório quando há assinaturas; `on_task` quando a capacidade tasks é declarada.

| API `aetheris` | Uso |
| --- | --- |
| `log(text)`, `register_command(name)` | Texto limitado e registro durante inicialização. |
| `subscribe_event(kind,priority)`, `event_read()`, `event_cancelled()` | Assinatura 1..20 e payload binário compartilhado com WASM; prioridade -1000..1000. |
| `player_name(handle)`, `player_position(handle)`, `player_world(handle)` | Apenas jogador corrente; requer players_read. |
| `world_id()`, `world_block(world,x,y,z)` | Mundo corrente e blocos da janela; requer world_read. Bloco ausente retorna -1. |
| `entity_count()`, `entity_at(index)`, `entity_read(world,eid)` | Cópias limitadas; requer entities_read. Entity inexistente/fora da janela é recusada. |
| `inventory_read(player,area,slot)` | id/count/data e bytes completos do item; requer inventory_read. |
| `sender_id()`, `sender_name()`, `sender_has_permission(node)` | Contexto de comando autorizado pelo host. |
| `command_arg_count()`, `command_arg(index)` | Argumentos zero-based; índice ausente retorna nil. |
| `dispatch_command(line)` | Até quatro pedidos nativos pelo jogador corrente; requer server_commands e commands; host repete autorização. |
| `task_schedule(delay,period)`, `task_cancel(id)` | IDs por instância; requer tasks. |

Handles de jogador, mundo e entidade são strings decimais, inclusive os argumentos de `on_event`; zero é `"0"`. Não converter EIDs em `tonumber`: LuaJIT não representa todo u64. Posições são tabelas 1..3; índices de argumentos/slots/entidades começam em zero. Guardar o handle não estende sua validade para outro callback.

Até 32 comandos/mensagens por processo, mensagens até 1024 bytes, fonte 32 KiB, manifesto 16 KiB, linha IPC 1 MiB, oito processos e filas de 64. Tarefas e janelas têm os limites do [contrato compartilhado](PLATFORM_EXTENSION.md). I/O arbitrário não é concedido. `legacy_data` e `historical_nbt` autorizam somente as operações limitadas do serviço do host descritas abaixo, sem abrir arquivos no worker.

Ticks continuam notificações assíncronas. Eventos canceláveis e comandos com contexto usam uma chamada síncrona ao supervisor, sem expor memória do engine. Há prazo/orçamento finito; falha e saturação vetam a ação. Janela pequena usa prazos 10/20 ms (supervisor/owner); janela a partir de 32 KiB usa 25/40 ms. Payload de evento até 32768 bytes e binários em hex canônico. Não há eventos canceláveis arbitrariamente assíncronos. Ordem Rust → WASM → Lua e ameaças/limites estão no contrato compartilhado.

Executar `cargo test -p aetheris-lua-worker` e o runner completo. Testes exercitam os processos reais, negação de filesystem/rede/exec, loop infinito, memória, getters, tarefas e cancelamento. `scripts/sdk_lua_smoke.py` integra os dois runtimes por UDP. Homologação visual no MCPE original é separada.

## Dados históricos e persistência

| API `aetheris` | Contrato |
| --- | --- |
| `legacy_data_size(path)` | Tamanho exato do arquivo do namespace deste plugin; ausência gera erro. |
| `legacy_data_read(path,offset,size)` | String Lua binária (inclui NUL), até 4096 bytes; EOF retorna string vazia. |
| `legacy_data_write(path,bytes)` | Substituição inteira, até 1 MiB, inclusive arquivo vazio. |
| `historical_nbt_size(key)` | Tamanho de documento NBT indexado; exige historical_nbt. |
| `historical_nbt_read(key,offset,size)` | Leitura binária até 4096 bytes; NBT é somente leitura. |

`path` é relativo ao nome exato do manifesto: o plugin Slapper lê `config.yml` e o host resolve `Slapper/config.yml`. Barras iniciais, `..`, segmentos vazios, controles, dois-pontos e barras invertidas são recusados. Caminho completo até 256 bytes. As chaves NBT são as mesmas do WASM (entity/tile/player/map/book/world e item/hash), sem enumeração ou resolução de caminhos do sistema operacional. Dados são snapshots imutáveis, capturados **ao enfileirar** o callback, com leitura das próprias gravações já confirmadas.

Cada callback admite até 1024 chamadas históricas, 4 MiB de leitura e 16 substituições somando até 1 MiB. Arquivos são enviados em trechos de 32 KiB sem exceder a linha IPC. A cota agregada do mundo é 1024 arquivos/4 MiB; o backlog do supervisor tem teto global de 9216 arquivos/32 MiB. Trap, erro, escrita parcial, prazo expirado ou excesso de cota não confirmam alterações daquele callback. Capturar exceções com pcall não confirma uma transferência incompleta. Sem mundo válido, a escrita é recusada.

O host recolhe alterações confirmadas no proprietário do mundo, valida e marca seu snapshot para o journal normal. A confirmação do callback não equivale a fsync imediato. Troca de mundo não redireciona alterações pendentes; o shutdown recolhe gravações dos hooks antes de fechar os stores. Não há gravação no arquivo estrangeiro arquivado nem concessão de filesystem/rede ao plugin.

Exemplo completo: `plugins/lua-historical`. Validação real host/worker em `tests/historical.rs`, e migração Anvil/LevelDB → Lua → comando UDP → shutdown → restart em `scripts/historical_full_smoke.py`.

## Fronteira Windows

A crate `aetheris-lua-isolation` concentra a FFI documentada; o restante da workspace conserva `unsafe_code=forbid`. O launcher deriva um SID único sem criar perfil gravável, copia o executável para diretório temporário e concede leitura/execução somente dessa cópia ao SID. O filho recebe pipes explicitamente enumerados, ambiente vazio e zero capabilities. Nasce suspenso, é associado ao Job Object (um processo, 512 MiB, kill-on-close) e só então executa. O worker confirma AppContainer e cotas do job antes de executar fonte Lua. Executá-lo diretamente fora do launcher falha.

AppContainer permite acesso aos recursos que o próprio Windows disponibiliza a containers (por exemplo DLLs do sistema); isso difere da allowlist de syscalls Linux. Não representa filesystem absolutamente inexistente. A sonda Windows usa arquivo-canário privado do host, rede loopback e criação de subprocesso; os testes de loop, heap, capacidades, dados e eventos também são executáveis no Windows. O job `windows` da CI executa os testes nativos; compilação cruzada não comprova esses controles em execução.

## Escritas e reload público

As vinte escritas controladas, suas capacidades, nomes/argumentos e o reload entre runtimes estão em [CONTROLLED_WRITES_AND_RELOAD.md](CONTROLLED_WRITES_AND_RELOAD.md). Exemplo executável: `plugins/lua-writes`; escritas só saem do callback se ele completar e o supervisor revalidar os pedidos.
