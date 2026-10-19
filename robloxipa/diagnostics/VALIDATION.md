# Verificacao concreta

- PASS: compilacao Rust 1.99.0, destino aarch64-apple-ios, panic=abort.
- PASS: link Mach-O arm64 dinamico com rust-lld; minimo iOS 14.
- PASS: inspecao do arquivo gerado, entrada do inicializador dentro de __text
  e apontando para BTDiagnosticsInitialize.
- PASS: imports limitados a APIs do sistema e bibliotecas C/Objective-C do host;
  sem simbolos Rust pendentes e sem chamadas para contratos privados do Roblox.
- PASS: formatacao Rust e compilacao com avisos tratados como erros.

O codigo usa imports dynamic_lookup porque foi compilado sem SDK Apple. Nao
foi carregado no iPhone, assinado no ESign nem executado no Roblox. As chamadas
UIKit por ABI C precisam de verificacao no aparelho. A inspecao estatica nao
comprova que todas as bibliotecas estao disponiveis no namespace do hospedeiro.

A libcore precompilada mantem metadados de unwind. Este modulo panic=abort
fornece uma personalidade que aborta se excepcionalmente chamada, em vez de
deixar um simbolo Rust nao resolvido. O modulo nao tenta recuperar panicos ou
excecoes nativas. A implementacao e de diagnostico e pode falhar no aparelho.

Somente nomes de classes e metodos ajudam a investigar a interface nativa.
Um relatorio bem-sucedido NAO comprova acesso a bola, paredes, camera ou Luau.
O adaptador da fisica do Beatball permanece nao implementado.

Comando de reproducao: ativar Rust, executar `bash build.sh` e
`python3 validate_macho.py`. O JSON em build/MACHO-VALIDATION.json e produzido
pelo validador a partir do binario real e inclui o SHA-256.
