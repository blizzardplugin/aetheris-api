# Exemplo de permissões declarativas

Exemplo WASM **opcional**, sem tarefas de tick ou acesso a mundo/inventário. Não é habilitado automaticamente.

- `/securehello` e `/securehi`: operador com identidade Trusted ou grant explícito `plugin.permission-example.greet`.
- `/publichello` e `/publichi`: qualquer jogador aceito pela autenticação configurada.
- `/consolehello` e `/consolehi`: exclusivamente console, mesmo que um jogador tenha op/grant.

Os callbacks registram somente os nomes canônicos. O host valida o manifesto e reserva os aliases, verifica permissão e só então executa o callback correspondente. As mensagens apenas confirmam o uso desta API de autorização; não representam uma operação administrativa.

Para experimentar, adicione caminhos deste manifesto e WAT a uma entrada `[[plugins]]` no TOML, reiniciando ordenadamente. Caminhos são relativos ao TOML. Detalhes em [COMMAND_PERMISSIONS.md](../../docs/plugin-api/COMMAND_PERMISSIONS.md).
