# Permissões declarativas dos comandos externos

Esta extensão do manifesto ABI v1 compartilha a política de autorização do núcleo e dos módulos integrados. Funciona para plugins WASM e Lua. Não altera protocolo MCPE, inventário, crafting, persistência de jogadores ou geradores.

## Declaração

```toml
name = "example"
# Demais campos do manifesto e limits permanecem obrigatórios.
[permissions]
commands = true

[commands.inspect]
aliases = ["inspectalias"]
permission = "plugin.example.inspect"
default = "operator"
usage = "inspect [alvo]"
```

O módulo continua registrando `inspect` na API existente; metadados não criam callbacks. O host aplica aliases e autorização ao nome canônico antes de executar `on_command`. Os argumentos e o ABI binário dos callbacks permanecem compatíveis.

| `default` | Regra efetiva |
| --- | --- |
| `operator` | identidade Trusted e operador, ou identidade Trusted com grant exato do nó |
| `everyone` | qualquer jogador aceito pela política de login |
| `console` | somente console local, inclusive contra jogadores operadores/com grant |

O console local pode executar todos os comandos. `self_signed` e `legacy_local` não ganham privilégios por op/grants de nome autodeclarado. A regra é pública em `CommandSpec::authorize(PermissionSubject)` e não depende do armazenamento usado para jogadores/inventários.

Omitir `default` **numa declaração** aplica `operator`. Um comando legado registrado **sem declaração** conserva `everyone`, preservando a compatibilidade existente. Portanto, autores de plugins administrativos devem declarar explicitamente seus comandos.

O nó omitido deriva de `plugin.<nome-exato-do-manifesto>.<comando>`. Nós personalizados devem permanecer no prefixo `plugin.<nome-exato-do-manifesto>.`, com segmentos ASCII não vazios. Não há curingas nem herança implícita. O proprietário e o runtime são atribuídos pelo host, sem campos que o módulo possa usar para se passar pelo núcleo.

## Validação e conflitos

- Até 16 declarações e oito aliases por comando; nomes/aliases de até 32 bytes.
- Uso UTF-8 de até 256 bytes, sem controles; nó de até 192 bytes.
- Tipos, políticas desconhecidas e campos digitados incorretamente são rejeitados.
- Toda declaração precisa corresponder a um comando realmente registrado pelo runtime.
- Aliases duplicados, colisões com núcleo/módulos/outros plugins e políticas incompatíveis para o mesmo nó são rejeitados.
- A instalação no registro é transacional: conflito não substitui silenciosamente registros existentes.
- Uma recusa de permissão acontece antes do callback WASM/Lua; o plugin não recebe a execução negada.

`/help alias` resolve a sintaxe canônica e filtra comandos sem autorização. `/permissioncheck jogador alias` usa a mesma decisão. `/pluginpermissions nome` inclui capacidades e nós declarados, mesmo quando o supervisor desabilitou a instância por erro. Mudanças no manifesto exigem reinício ordenado, sem hot reload nesta etapa.

`permissions.commands` concede ao módulo a capacidade de registrar comandos; `commands.<nome>.default/permission` controla quais usuários podem executá-los. `server_commands` continua separado e revalida a autorização de qualquer comando nativo delegado.

## Exemplo e testes

O [permission-example](../../plugins/permission-example/README.md) demonstra acesso público, operador/grant e console-only. Não é carregado por padrão. O smoke `python3 scripts/plugin_permissions_smoke.py` usa dois jogadores com login assinado, um grant sem op, um visitante promovido a operador e um processo Lua real. Verifica aliases, restrição ao console, compatibilidade de manifesto legado e rejeição de colisões/callbacks declarados inexistentes.

Os testes Rust cobrem a matriz de confiança/op/grants, metadados inválidos, atomicidade do registro, namespace de nós e recusa anterior à execução do callback. Nenhum teste novo modifica inventário ou crafting.

Na integração PHP/PHAR, `denied` representa negação por padrão a todos os jogadores, inclusive operadores, até receberem grant explícito Trusted. O console continua autoridade local. Nós PHP são mapeados para `plugin.<Nome>.<nó>` e o relatório conserva o mapeamento.
