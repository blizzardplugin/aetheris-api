# Compatibilidade com PocketMine-MP 2.x / API 2.0.0

Relatório regenerado por `python3 scripts/update_compatibility.py`; `--check` impede aceitar mudanças de contrato sem atualização. A tabela de equivalência é conservadora e deve ser revisada pelo implementador ao criar novos conceitos. Inventário e fingerprint são automáticos; extração de símbolos não prova equivalência funcional.

Autenticação mantém `trusted` como padrão e `self_signed` com validade temporal. `legacy_local` permite um certificado local expirado, exigindo assinatura e vínculo da skin, sem autoridade de conta nem privilégios; exceção não se aplica à expiração declarada pela skin. Reconexão com os mesmos bytes expirados tem cobertura sintética; o operador confirmou reconexão local e partículas no iPhone. Correções atuais de movimento e o novo terrain aguardam reteste original.

PHP não é carregado. Não existe compatibilidade binária, textual ou total com plugins PocketMine. Protocolo 84/RakNet 6 e 8 tem testes sintéticos com login assinado, chunks, spawn e gameplay criativo; entrada, colocação e quebra de blocos no iPhone foram confirmadas pelo operador em 15/10/2026, conforme [registro manual](compatibility/IOS_FIRST_PLAYABLE.md). Compatibilidade integral, reconexão e versão por inspeção independente: **NOT VERIFIED**.

| Conceito PocketMine 2.x | Equivalente Aetheris | Estado funcional |
| --- | --- | --- |
| Server / getInstance | executável e proprietário único de simulação | PARTIAL; sem singleton, simulation owner e gameplay criativo/survival básico |
| Plugin / PluginBase / onEnable / onDisable | Manifest, Plugin, on_enable/on_disable | PARTIAL; ABI WASM próprio, cinco hooks; runtime Lua separado |
| PluginManager / enablePlugin / disablePlugin | PluginManager::install/shutdown | PARTIAL; isolamento/fuel, sem dependências PHP |
| Event / Cancellable / registerEvent | Event / EventManager::register/dispatch | VERIFIED em testes nativos tipados; sem reflexão PHP |
| Listener / prioridades | ListenerId / priority / ordem de registro | VERIFIED; desempate determinístico, ownership |
| ServerTickEvent | on_tick(i64), subscribe_tick | VERIFIED no WASM; cota de fuel compartilhada com comandos/eventos |
| CommandMap / Command / CommandSender | register_command / on_command | PARTIAL; console sem argumentos/sender; sem CommandMap público |
| ServerScheduler / Task / PluginTask | TaskScheduler::schedule/run_due/cancel_owner | PARTIAL; ticks nativos limitados, sem import de scheduler WASM |
| Logger | aetheris.log / tracing JSON | VERIFIED; texto limitado, saída de console |
| Player / Entity / Level / World | Game, ConnectionId, World, Chunk | PARTIAL; lifecycle/posições/skin e fontes flat/terrain/biomes/underground/nature/landscape/Anvil/LevelDB, snapshots Player/World, sem hierarquia PHP nem mobs |
| Block / Item / Inventory | Block, ItemStack, inventário de 36 slots / hotbar legada | PARTIAL; catálogo de 573 variantes, blocos simples/variantes/armadura criativa, propostas ContainerSetSlot, espelho de hotbar 0x7a, correção autoritativa, snapshots persistentes e 101 receitas básicas atômicas; com survival básico, baús/fornalhas e conservação; sem NBT arbitrário/todos os containers |
| Permission / PermissionAttachment | capacidades de plugin | Conceito distinto; permissões de jogador NOT STARTED |
| PlayerJoin/Quit/Chat/Move/CommandEvent | GameEvents nativos; on_event para Chat/Move/Command | PARTIAL; cancelamento síncrono WASM com snapshots/PlayerHandle; Join/Quit somente nativos |
| PlayerDeathEvent / EntityDamage | eventos nativos de morte e dano ambiental | PARTIAL; queda/fome/afogamento, sem callbacks dedicados WASM/PvP |
| InventoryTransactionEvent | GameEvents.inventory e GameplayEventKind::InventoryTransaction (6) | PARTIAL; cancelamento síncrono nativo/WASM de slots, crafting, baldes, transferências, mineração/colocação e consumo; journal conjunto; sem todos os containers |
| BlockBreak/Place | BlockBreakEvent / BlockPlaceEvent / on_event kinds 2/3 | PARTIAL; cancelamento nativo/WASM antes da mutação; snapshots limitados sem setters de World |
| Geração de mundo | Chunk::flat / TerrainGenerator / BiomeGenerator / UndergroundGenerator / NatureGenerator / LandscapeGenerator / WaterSimulation | PARTIAL; relevo, biomas, cavernas/minérios, árvores/plantas e ravinas abertas/subterrâneas em geradores separados; lagos/ruínas, baldes e fluxo básico limitado; sem reprodução vanilla, lava/natação/iluminação lateral |
| Transmissão de chunks | FullChunkData columns 128 de altura | VERIFIED sintético; mundo acessado no iPhone segundo relato manual, sem certificação de todas as variantes |
| Anvil / LevelDB | ChunkStore .aech, Region Anvil e Database LevelDB read-only | PARTIAL: fontes Anvil/LevelDB históricas com overlay .aech; snapshot parado, limites e recursos rejeitados explícitos |
| Plugins Lua/PHP | LuaManager/worker isolado; PHP ausente | PARTIAL: comandos/tick assíncrono Lua Linux; sem eventos canceláveis Lua, PHP incompatível |

## Persistência e transações: diferença intencional

O Aetheris associa inventário a UUID/domínio de confiança dentro do mundo, sem derivar caminhos de nomes. O modelo legado que identifica dados por nome não é reproduzido: renomear mantendo UUID preserva o registro; UUID/domínio/mundo diferente usa outro registro. Não há migração automática dos dados PHP. Em modo local, UUID continua autodeclarada e não protege inventário contra impersonação. Crafting básico tem commit atômico, mas InventoryTransactionEvent nativo/WASM já permite cancelar as decisões implementadas; baús simples/duplos e fornalhas possuem transferências conservativas com journal de jogador/terreno/block entities. Outros contêineres e survival completo permanecem pendentes. Água automática não emite BlockPlaceEvent de jogador. Contratos e limites em [INVENTORY.md](gameplay/INVENTORY.md) e [LANDSCAPE.md](world/LANDSCAPE.md).

## Migração concreta para WASM

Um plugin PHP que registra comando em `onEnable()` passa a exportar `on_enable()` e chamar `aetheris.register_command(ptr,len)`. O índice devolvido é recebido em `on_command(i32)`. Mensagens para Logger usam `aetheris.log(ptr,len)`. O módulo completo em `plugins/hello-world/plugin.wat` implementa essa migração; o comando `ola` foi exercitado no executável. Isto não migra mensagens para Player, argumentos de comando ou permissões.

PHP usa referências a objetos do servidor; o ABI recebe somente PlayerHandle opaco não-zero, sem referências de memória do engine. O handle pertence à conexão corrente e não concede consultas/mutações livres de Player/World. Hooks retornam traps contidas e têm orçamento. Getters Player name/position/world e World block são implementados com capacidades e snapshot limitado. Setters arbitrários ainda não possuem equivalente. SDK guest Rust em sdk/rust e plugin completo plugins/sdk-example, sem WASI.

Para migrar um listener PHP de BlockBreak/Place/Chat que chama setCancelled(true), registre subscribe_event(kind, priority) em on_enable e exporte on_event(kind, player)->i32. Copie o snapshot com event_read(ptr, capacity), avalie a regra e retorne 1 para cancelar. Retornar 0 nunca desfaz cancelamento anterior. O módulo completo plugins/example-events/plugin.wat protege a região inicial e filtra chat; docs/plugin-api/ABI_V1.md define campos e endianness. Move/Command também possuem snapshots canceláveis, sem alterações arbitrárias de posição/texto.

Lua possui exemplo executável plugins/lua-hello-world: on_enable registra aetheris.register_command e on_command recebe o nome; aetheris.log gera resposta limitada. Processos Linux x86_64 com seccomp/rlimits, JIT desligado e IPC assíncrono não oferecem eventos canceláveis nem equivalência de isolamento WASM. WASM possui exemplos executáveis e testes de capacidades/traps/memória/cancelamento; o comando /ola foi executado por jogador sintético dentro do mundo. Eventos WASM não implementam reflexão PHP nem a API completa do PocketMine.

## Inventário público detectado

Os nomes abaixo incluem métodos de diferentes tipos; não implicam que façam parte do ABI binário.

| Crate | Símbolos públicos |
| --- | --- |
| aetheris-plugin-api | `API_VERSION`, `BlockSnapshot`, `Capabilities`, `EngineSnapshot`, `GameplayEvent`, `GameplayEventError`, `GameplayEventKind`, `InventoryAction`, `InventoryArea`, `InventoryChange`, `ItemSnapshot`, `Limits`, `MAX_INVENTORY_CHANGES`, `Manifest`, `ManifestError`, `PlayerHandle`, `PlayerSnapshot`, `PluginId`, `WorldHandle`, `from_id`, `get`, `kind`, `new`, `payload`, `player`, `validate`, `validate_for` |
| aetheris-plugin-wasm | `EventDispatch`, `MAX_EVENT_CALLBACKS_PER_TICK`, `Plugin`, `PluginError`, `PluginManager`, `PluginOutput`, `active_count`, `begin_tick`, `command`, `dispatch_gameplay`, `dispatch_with_snapshot`, `drain_output`, `enabled`, `install`, `load`, `load_files`, `new`, `owns_command`, `shutdown`, `tick` |
| aetheris-events | `BlockBreakEvent`, `BlockPlaceEvent`, `DamageCause`, `DispatchReport`, `EntityDamageEvent`, `Event`, `EventManager`, `InventoryTransactionEvent`, `ListenerId`, `ListenerLimit`, `PlayerChatEvent`, `PlayerCommandEvent`, `PlayerDeathEvent`, `PlayerJoinEvent`, `PlayerMoveEvent`, `PlayerQuitEvent`, `ServerTickEvent`, `changes`, `dispatch`, `new`, `register`, `remove`, `remove_owner` |
| aetheris-scheduler | `ScheduleError`, `TaskId`, `TaskScheduler`, `cancel`, `cancel_owner`, `clear`, `new`, `run_due`, `schedule` |
| aetheris-auth | `AuthError`, `Authenticator`, `Identity`, `IdentityAuthority`, `new`, `verify` |
| aetheris-world | `BLOCKS`, `Biome`, `BiomeGenerator`, `Block`, `CACHE_ENTRY_BYTES`, `COLUMNS_BYTES`, `Cell`, `Chunk`, `ChunkPos`, `Feature`, `FeatureKind`, `HEIGHT`, `LandscapeGenerator`, `NatureGenerator`, `ORE_RULES`, `OreRule`, `QUEUE_CAPACITY`, `Surface`, `TerrainGenerator`, `UPDATES_PER_TICK`, `UndergroundGenerator`, `WaterSimulation`, `World`, `WorldError`, `block`, `capacity`, `changed`, `chunk`, `collides`, `columns`, `contains`, `dirty`, `features`, `flat`, `from_block`, `from_columns`, `generate`, `highest_block`, `id`, `insert`, `is_water`, `loaded`, `local`, `mark_saved`, `new`, `pending`, `position`, `replaceable`, `revision`, `set_block`, `simple_placement`, `sky_opacity`, `snapshot`, `step`, `surface`, `surface_height`, `take_overflow`, `touch`, `view_chunks` |
| aetheris-game | `EYE_HEIGHT`, `Game`, `GameError`, `GameEvents`, `PlayerCommand`, `block`, `drain_commands`, `healthy`, `install_plugins`, `load`, `loaded_chunks`, `lua_active_count`, `lua_command`, `new`, `online`, `open`, `permits`, `player_position`, `plugin_manager`, `refill`, `reply`, `shutdown`, `spend`, `start`, `tick` |
| aetheris-protocol | `ARM_SWING`, `Animation`, `BlockUse`, `ClientPacket`, `ContainerSlot`, `CraftingEvent`, `CraftingRecipe`, `ENTITY_FLAG_SNEAKING`, `ENTITY_FLAG_SPRINTING`, `ItemStack`, `MAX_BATCH_PACKETS`, `MAX_DECOMPRESSED`, `MAX_PLAYER_INPUT_COMPONENT`, `Movement`, `PROTOCOL_VERSION`, `PlayerAction`, `PlayerActionKind`, `PlayerInput`, `Position`, `ProtocolError`, `UnverifiedLogin`, `WAKE_UP`, `add_player`, `animation`, `armor_equipment`, `block_break_effect`, `block_entity`, `chest_lid`, `chunk_radius`, `code`, `container_content`, `container_data`, `container_open`, `container_slot`, `crafting_data`, `creative_items`, `decode`, `decode_batch`, `decode_login`, `disconnect`, `distance_squared`, `encode_batch`, `encode_login`, `entity_event`, `entity_flags`, `equipment`, `food`, `from_code`, `full_chunk`, `health`, `initial_state`, `initial_state_mode`, `inventory`, `inventory_with_hotbar`, `movement`, `play_status`, `player_action`, `player_input`, `player_list`, `remove_entity`, `remove_player`, `respawn`, `start_game`, `text`, `update_block`, `valid` |
| aetheris-storage | `BlockContainer`, `ChunkStore`, `ContainerKind`, `DurableBatch`, `InventoryKey`, `InventorySnapshot`, `MAX_CONTAINERS`, `StorageError`, `StoredItem`, `Vitals`, `commit`, `empty`, `is_empty`, `load`, `load_containers`, `load_inventory`, `open`, `open_with_generator`, `save`, `save_inventory`, `slots`, `valid` |
| aetheris-anvil | `AnvilError`, `ChunkMetadata`, `ImportedChunk`, `MAX_COMPRESSED_BYTES`, `MAX_DECOMPRESSED_BYTES`, `MAX_REGION_BYTES`, `Region`, `open`, `read_chunk` |
| aetheris-leveldb | `Database`, `LevelDbError`, `MAX_RECORD_BYTES`, `byte`, `bytes`, `empty`, `get`, `level`, `new`, `open`, `read_chunk`, `remaining`, `take`, `u32`, `u64`, `varint` |
| aetheris-plugin-lua | `LuaError`, `LuaManager`, `MAX_IPC_BYTES`, `Output`, `Request`, `Response`, `active_count`, `command`, `command_names`, `drain`, `load`, `shutdown`, `take_dropped_outputs`, `tick` |

Fingerprint SHA-256 das fontes de contrato: `93685d562d853e7d9f1f18a4014b24bec1f8078be8ffc64a38e8ab8c7ae2904f`.
