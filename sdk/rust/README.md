# SDK Rust guest ABI v1

Biblioteca `no_std`, sem WASI/dependências externas. Compilar para `wasm32-unknown-unknown`:

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path plugins/sdk-example/Cargo.toml --target wasm32-unknown-unknown --release
```

O exemplo em plugins/sdk-example registra `/brasil` e consulta nome/posição/mundo/bloco abaixo dos pés em eventos de chat. O plugin compila para `plugins/sdk-example/target/wasm32-unknown-unknown/release/aetheris_sdk_example.wasm`. Habilite seu manifesto/módulo via `[[plugins]]`. `python3 scripts/sdk_lua_smoke.py` executa o exemplo no servidor real.

Interfaces implementadas: Logger, CommandMap, EventManager, Event, Player, World e Block. Cada import requer capability correspondente. Contexto expira no retorno de on_event; handle antigo ou diferente do jogador corrente é rejeitado. Getters são limitados à janela, tarefas pertencem à instância e escritas usam capacidades/CAS. Não há WASI nem equivalência universal com as classes PHP do PocketMine.

As únicas operações unsafe guest são imports ABI e exportação de símbolos com nome fixo. Wrappers mantêm buffers válidos durante chamadas síncronas; o host revalida ponteiros/faixas/capacidades e copia apenas dados limitados da memória linear. Não há unsafe no proprietário de gameplay nem ponteiros do engine no contrato.

Comandos recebem argumentos pela extensão aditiva `CommandContext::arg_count` e `CommandContext::arg_read`. `CommandContext::dispatch` solicita comandos nativos em nome do jogador corrente, com a capability `server_commands = true` e revalidação de permissões pelo host. O console não é delegado, e solicitações para outros comandos WASM/Lua são recusadas. O ABI continua v1. Veja [contrato](../../docs/plugin-api/ABI_V1.md) e [exemplo admin-bridge](../../plugins/admin-bridge/plugin.wat).

O manifesto também pode declarar `[commands.nome]` com aliases, nó de permissão, política e sintaxe. O SDK registra somente o nome canônico; o host cuida da autorização anterior ao callback. Veja [permissões de comandos](../../docs/plugin-api/COMMAND_PERMISSIONS.md).

Itens nos parsers InventoryTransaction/WorldTransaction incluem `name: [u8; 32]`, UTF-8 limitado com padding zero. O bit 0x40 sinaliza o formato nomeado e exige 0x80; parsers validam o formato sem alocar. Use buffers de 4096 bytes para eventos. Estações privadas usam Crafting com o dono real; a custódia não é um inventário de bloco. Veja o contrato ABI atualizado.

Agricultura: `EventKind::Agriculture` (8), ator zero para atualizações naturais e decoder sem heap `agriculture::Agriculture`. Regras/payload em docs/gameplay/AGRICULTURE.md. A ação de consumo/desgaste continua Block=5; kinds/ações anteriores permanecem estáveis.

Clima: `EventManager::subscribe(EventKind::WeatherChange, priority)` usa o evento kind 9 com ator zero; `weather::WeatherChange::parse` valida os 15 bytes de mundo/estados/causa/duração. Consulte [WEATHER.md](../../docs/gameplay/WEATHER.md).

O decoder Agriculture também reconhece Snow=10, Freeze=11 e Melt=12 no evento kind 8. Causas anteriores mantêm IDs. Neve natural não usa ator jogador fictício. Contrato em [SNOW_AND_BIOMES.md](../../docs/gameplay/SNOW_AND_BIOMES.md).

Redstone reutiliza o lote `agriculture::Agriculture` kind 8 com causas aditivas 13/14/15 (circuito/pistão/dispenser), ator zero para ambiente e máximo 128 alterações. Eventos de slots kind 7 precedem qualquer movimento físico. Decoders anteriores limitados a 1..12 precisam atualização; formatos/causas anteriores são preservados. Veja [REDSTONE.md](../../docs/gameplay/REDSTONE.md).

`VehicleTransaction`, `VehicleInteraction` e `explosion::Explosion` decodificam os eventos 10..12 sem heap, com mundo explícito. Agricultura aceita causas 1..23; `InventoryAction::Vehicle` representa origem 13. Consulte [o contrato](../../docs/gameplay/MECHANICS_CONTINUATION.md#api-e-persistência).
O evento kind 8 também reconhece Graze=19 e MobExplosion=20. A pastagem restaura lã somente depois do lote aprovado; o veto de terreno da explosão completa agora impede também seu dano; cada alvo conserva veto de dano. Anvil=21 e ItemFrame=22 permanecem estáveis; causas 23/24/25 representam pegar/recolocar bloco de enderman e portas por IA. O decoder continua rejeitando causas desconhecidas. Consulte [MOBS.md](../../docs/gameplay/MOBS.md).

Dados históricos de itens podem usar o marcador ABI 254 e propriedades de 811 bytes (NBT adicional limitado a 512). `InventoryTransaction` e `WorldTransaction` validam a extensão; use buffers de 32768 bytes para `event_read` e recompile guests. Contrato em [ABI_V1.md](../../docs/plugin-api/ABI_V1.md).

Kind 21 `DimensionTravel` usa o dispatcher público, payload validado de 50 bytes e veto antes da custódia. `agriculture` reconhece Portal=28; `explosion` aceita força até 5. Exemplos e limites em [DIMENSIONS_AND_PORTALS.md](../../docs/gameplay/DIMENSIONS_AND_PORTALS.md).

Escritas controladas (`mutations`) para Player/Entity/Inventory/World e recarga pública do grafo no host: [contrato e cotas](../../docs/plugin-api/CONTROLLED_WRITES_AND_RELOAD.md). Exemplo compilável e com permissão de operador: `plugins/sdk-writes`. O retorno do SDK confirma admissão; o proprietário revalida e aplica após o callback.
