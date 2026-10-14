# SDK Rust guest ABI v1

Biblioteca `no_std`, sem WASI/dependências externas. Compilar para `wasm32-unknown-unknown`:

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path plugins/sdk-example/Cargo.toml --target wasm32-unknown-unknown --release
```

O exemplo em plugins/sdk-example registra `/brasil` e consulta nome/posição/mundo/bloco abaixo dos pés em eventos de chat. O plugin compila para `plugins/sdk-example/target/wasm32-unknown-unknown/release/aetheris_sdk_example.wasm`. Habilite seu manifesto/módulo via `[[plugins]]`. `python3 scripts/sdk_lua_smoke.py` executa o exemplo no servidor real.

Interfaces implementadas: Logger, CommandMap, EventManager, Event, Player, World e Block. Cada import requer capability correspondente. Contexto expira no retorno de on_event; handle antigo ou diferente do jogador corrente é rejeitado. Não há getters globais, setters de mundo, WASI, argumentos/CommandSender, inventário, scheduler guest ou equivalência completa com PocketMine.

As únicas operações unsafe guest são imports ABI e exportação de símbolos com nome fixo. Wrappers mantêm buffers válidos durante chamadas síncronas; o host revalida ponteiros/faixas/capacidades e copia apenas dados limitados da memória linear. Não há unsafe no proprietário de gameplay nem ponteiros do engine no contrato.
