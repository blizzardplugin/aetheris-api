# Compatibilidade com PocketMine-MP 2.x / API 2.0.0

Relatório regenerado por `python3 scripts/update_compatibility.py`; `--check` impede aceitar mudanças de contrato sem atualização. A tabela de equivalência é conservadora e deve ser revisada pelo implementador ao criar novos conceitos. Inventário e fingerprint são automáticos; extração de símbolos não prova equivalência funcional.

PHP não é carregado. Não existe compatibilidade binária, textual ou total com plugins PocketMine. Protocolo 84/RakNet 6 tem testes sintéticos com login assinado, chunks, spawn e gameplay criativo; cliente original e entrada no mundo por ele: **NOT VERIFIED**.

| Conceito PocketMine 2.x | Equivalente Aetheris | Estado funcional |
| --- | --- | --- |
| Server / getInstance | executável e proprietário único de simulação | PARTIAL; sem singleton, simulation owner e gameplay criativo |
| Plugin / PluginBase / onEnable / onDisable | Manifest, Plugin, on_enable/on_disable | PARTIAL; ABI WASM próprio, cinco hooks |
| PluginManager / enablePlugin / disablePlugin | PluginManager::install/shutdown | PARTIAL; isolamento/fuel, sem dependências PHP |
| Event / Cancellable / registerEvent | Event / EventManager::register/dispatch | VERIFIED em testes nativos tipados; sem reflexão PHP |
| Listener / prioridades | ListenerId / priority / ordem de registro | VERIFIED; desempate determinístico, ownership |
| ServerTickEvent | on_tick(i64), subscribe_tick | VERIFIED no WASM; não equivale a eventos de jogadores |
| CommandMap / Command / CommandSender | register_command / on_command | PARTIAL; console sem argumentos/sender; sem CommandMap público |
| ServerScheduler / Task / PluginTask | TaskScheduler::schedule/run_due/cancel_owner | PARTIAL; ticks nativos limitados, sem import de scheduler WASM |
| Logger | aetheris.log / tracing JSON | VERIFIED; texto limitado, saída de console |
| Player / Entity / Level / World | Game, ConnectionId, World, Chunk | PARTIAL; lifecycle/posições/skin e mundo plano, sem hierarquia PHP nem mobs |
| Block / Item / Inventory | Block, ItemStack, inventário de 36 slots | PARTIAL; seleção e nove blocos criativos, sem crafting/NBT arbitrário |
| Permission / PermissionAttachment | capacidades de plugin | Conceito distinto; permissões de jogador NOT STARTED |
| PlayerJoin/Quit/Chat/Move/CommandEvent | GameEvents e eventos tipados nativos | VERIFIED em decisões reais/sintéticas; ainda sem exports de gameplay no ABI WASM |
| PlayerDeathEvent / EntityDamage / InventoryTransaction | ausente | NOT STARTED; PvP/dano/crafting não implementados |
| BlockBreak/Place | BlockBreakEvent / BlockPlaceEvent | VERIFIED: cancelamento impede mutação e gravação |
| Transmissão de chunks | FullChunkData columns 128 de altura | VERIFIED com cliente sintético independente, não com original |
| Anvil / LevelDB | ChunkStore próprio .aech | Incompatível em disco; leitores Anvil/LevelDB NOT STARTED |
| Plugins Lua/PHP | ausente | Incompatível; LuaJIT NOT STARTED |

## Migração concreta para WASM

Um plugin PHP que registra comando em `onEnable()` passa a exportar `on_enable()` e chamar `aetheris.register_command(ptr,len)`. O índice devolvido é recebido em `on_command(i32)`. Mensagens para Logger usam `aetheris.log(ptr,len)`. O módulo completo em `plugins/hello-world/plugin.wat` implementa essa migração; o comando `ola` foi exercitado no executável. Isto não migra mensagens para Player, argumentos de comando ou permissões.

PHP usa referências a objetos do servidor; o ABI nunca recebe referências de memória do engine. Hooks retornam traps contidas e têm orçamento. Para migrar Player/World, será preciso esperar handles e contratos de gameplay, em vez de adaptar nomes apenas.

Lua ainda não tem runtime/SDK executável. A migração PHP→Lua está **NOT STARTED**; não há exemplo fictício anunciado como funcional. WASM possui exemplo executável e testes de capacidades/traps/memória; o comando /ola foi executado por jogador sintético dentro do mundo. Eventos nativos de gameplay ainda não possuem import/export equivalente no ABI WASM.

## Inventário público detectado

Os nomes abaixo incluem métodos de diferentes tipos; não implicam que façam parte do ABI binário.

| Crate | Símbolos públicos |
| --- | --- |
| aetheris-plugin-api | `API_VERSION`, `Capabilities`, `Limits`, `Manifest`, `ManifestError`, `PluginId`, `validate` |
| aetheris-plugin-wasm | `Plugin`, `PluginError`, `PluginManager`, `PluginOutput`, `active_count`, `command`, `drain_output`, `enabled`, `install`, `load`, `load_files`, `new`, `shutdown`, `tick` |
| aetheris-events | `BlockBreakEvent`, `BlockPlaceEvent`, `DispatchReport`, `Event`, `EventManager`, `ListenerId`, `ListenerLimit`, `PlayerChatEvent`, `PlayerCommandEvent`, `PlayerJoinEvent`, `PlayerMoveEvent`, `PlayerQuitEvent`, `ServerTickEvent`, `dispatch`, `new`, `register`, `remove`, `remove_owner` |
| aetheris-scheduler | `ScheduleError`, `TaskId`, `TaskScheduler`, `cancel`, `cancel_owner`, `clear`, `new`, `run_due`, `schedule` |
| aetheris-auth | `AuthError`, `Authenticator`, `Identity`, `IdentityAuthority`, `new`, `verify` |
| aetheris-world | `BLOCKS`, `Block`, `CACHE_ENTRY_BYTES`, `COLUMNS_BYTES`, `Chunk`, `ChunkPos`, `HEIGHT`, `World`, `WorldError`, `block`, `capacity`, `chunk`, `columns`, `contains`, `dirty`, `flat`, `from_block`, `from_columns`, `insert`, `loaded`, `local`, `mark_saved`, `new`, `position`, `revision`, `set_block`, `snapshot`, `view_chunks` |
| aetheris-game | `EYE_HEIGHT`, `Game`, `GameError`, `GameEvents`, `PlayerCommand`, `block`, `drain_commands`, `healthy`, `loaded_chunks`, `new`, `online`, `player_position`, `reply`, `shutdown`, `start`, `tick` |

Fingerprint SHA-256 das fontes de contrato: `4c74702522eb09870c934d9e61b48b5670521ebc42033339e570d9dd598cb8c5`.
