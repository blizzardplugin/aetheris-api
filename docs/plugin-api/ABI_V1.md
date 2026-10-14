# ABI WASM v1

Este contrato experimental não substitui uma API de gameplay. Imports usam o namespace `aetheris`; não há WASI. Manifestos desconhecidos, capacidades sem implementação e versões diferentes de 1 são rejeitados.

| Import | Assinatura Wasm | Limite/semântica |
| --- | --- | --- |
| log | `(i32 ptr, i32 len) -> i32` | UTF-8, 1..1024 bytes, no máximo 64 mensagens retidas |
| register_command | `(i32 ptr, i32 len) -> i32` | capacidade commands; no máximo 16 nomes; retorna índice ou -1 |
| subscribe_tick | `() -> i32` | capacidade events; retorno 0 ou -1 |

Todos os hooks `on_load`, `on_enable`, `on_disable`, `on_unload`, `on_error` são exports obrigatórios `() -> ()`. Assinar ticks exige `on_tick(i64) -> ()`. Registrar comandos exige `on_command(i32) -> ()`. Atualmente comandos não recebem argumentos nem CommandSender; são comandos de console. Texto retornado por `log` é saída estruturada, não mensagem enviada a jogadores.

Ponteiros referem-se exclusivamente à memória linear exportada como `memory`. Faixas inválidas retornam -1; não são referências Rust. Fuel é renovado por hook, inclusive cleanup/error. Limites do manifesto são tetos, não recursos reservados.

`plugins/hello-world` é um módulo WAT completo, executado diretamente por Wasmtime, que registra `ola` e assina ticks. Para testar: iniciar o servidor e digitar `ola` no console. Pode-se distribuir `.wasm` compilado a partir do WAT; não são aceitos caches JIT serializados externos.

Recarga pela API `PluginManager::install` inicializa um candidato antes da troca. Uma falha na inicialização mantém a instância antiga. Estado de gameplay arbitrário não é preservado. Não existe comando público de reload ainda. Dependências de plugins, handles de Player/World, permissões de jogadores e callbacks de jogo serão versionados antes de existir uma promessa de API estável.

Registro de comandos e assinatura de tick são permitidos somente durante inicialização; o host fecha o registro antes de habilitar dispatch. Isso evita colisões adicionadas após a validação global. Se o shutdown da instância antiga falhar depois de o candidato ser aprovado, a nova instância é instalada e o erro retornado declara explicitamente esse resultado; não há rollback de efeitos de hooks de shutdown.

LuaJIT não está implementado. Um runtime Lua futuro em processo exigirá identificação explícita como confiável; plugins Lua não confiáveis deverão usar processo separado/IPC limitado.
