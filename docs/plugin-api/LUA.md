# Lua opcional em processo isolado

Disponível em Linux x86_64: `aetheris-lua-worker` contém LuaJIT vendorizado. O JIT é desligado antes do código do plugin para permitir orçamento por hook de instruções e impedir geração de páginas executáveis. Esse custo precisa ser medido; não se promete desempenho de JIT.

Compile o workspace completo (`cargo build --locked --release`) e mantenha o worker ao lado de `aetheris-server`. Habilite no TOML:

```toml
[[lua_plugins]]
manifest = "../plugins/lua-hello-world/plugin.toml"
module = "../plugins/lua-hello-world/plugin.lua"
```

O exemplo completo implementa cinco hooks `on_load/on_enable/on_disable/on_unload/on_error`, `on_tick(tick)` e `on_command(name)`. Em on_enable, `aetheris.register_command("luabrasil")` registra comando; `aetheris.log(texto)` gera resposta limitada ao sender nos callbacks de comando, log operacional nos demais. Até 32 registros/mensagens por processo, texto UTF-8 até 1024 bytes, fonte 32 KiB, manifesto 16 KiB, linha IPC 64 KiB, oito processos e filas 64. Comandos não recebem argumentos/Player/World nesta versão.

Capabilities commands é exigida. Eventos canceláveis, players_read/world_read, filesystem/network são recusados. Tick é notificação assíncrona e pode ser descartado sob saturação, com erro/métrica; não pode decidir cancelamento de gameplay. WASM é o runtime para as decisões síncronas implementadas.

A thread supervisora executa todo IPC bloqueante. O tick usa try_send/try_recv, recebe resultados por ConnectionId não reutilizado e verifica se o jogador ainda está spawned. Console/eventos não enviam suas mensagens a outro jogador. Falha, quota ou timeout de callback de 100 ms desabilita/recolhe o filho; inicialização tem prazo de 3 s. Não há restart automático nem preservação arbitrária de estado. Shutdown cancela trabalho pendente e executa hooks limitados antes de recolher filhos.

Contenção: processo separado, ambiente vazio, stdio em pipes e stderr fechado, RLIMIT_AS 512 MiB, CORE/FSIZE zero e NOFILE 3, heap Lua conforme manifesto, hook a cada 1.000 instruções, `no_new_privs` e seccomp allowlist. Após aplicar filtro, somente leitura stdin/escrita stdout, memória anônima sem PROT_EXEC, sinais, relógio, futex e saída são permitidos. Acesso a arquivos, sockets, exec/fork/clone/ptrace e mapeamento de arquivos é negado. Bibliotecas io/os/package/ffi/debug/jit e carregadores são removidos, mas essa remoção sozinha não é apresentada como sandbox.

Testes do processo real cobrem syscall probe, libs removidas, comandos/lifecycle, loop infinito, heap exhaustion e loop que captura erros de hook (timeout do supervisor). Kernel/SO comprometido, falha de energia, side channels e falha global de recursos continuam fora da garantia. Isolamento Lua não é declarado idêntico ao WASM. Windows/arquiteturas sem esse sandbox recusam Lua explicitamente, preservando servidor/WASM sem essa extensão.

Nomes stop/status são reservados. Na instalação do runtime WASM no Game, colisões de comando com Lua são rejeitadas, em vez de sombrear um registro. Reload público entre runtimes continua ausente.
