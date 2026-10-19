# Verificacao concreta

- PASS: compilacao Rust 1.99.0, destino aarch64-apple-ios, panic=abort.
- PASS: link Mach-O arm64 dinamico com rust-lld; minimo iOS 14.
- PASS: inspecao do arquivo gerado, entrada do inicializador dentro de __text
  e apontando para BTDiagnosticsInitialize.
- PASS: imports limitados a APIs do sistema e bibliotecas C/Objective-C do host;
  sem simbolos Rust pendentes e sem chamadas para contratos privados do Roblox.
- PASS: formatacao Rust e compilacao com avisos tratados como erros.
- PASS: quatro testes nativos de layout: retrato, paisagem com notch, iPhone
  compacto e rejeicao de geometria invalida/janela ainda encolhida.
- PASS: hashes das fontes associados ao build e verificados antes do Mach-O.
- PASS: cinco testes do catalogo: runtime com mais de 50 mil classes, amostra
  real de 113.423 sem corte, limite de 200 mil, diretorio renomeado, pontes
  nativas, exclusao dos renderizadores GAD relatados e nomes UTF-8 limitados.

Feedback do aparelho na versao 0.1: captura mostrou o botao BT; operador informou
que tocar nele nao produziu resposta visivel. Isso comprova o carregamento do
bootstrap antigo, mas nao o funcionamento do compartilhamento. A causa em runtime
nao foi determinada. A versao 0.2 eliminou a dependencia desse compartilhamento
para visualizar/copiar: cria painel proprio, abre uma vez automaticamente e
mantem a folha de compartilhamento como opcao adicional.

Feedback do aparelho na versao 0.2: operador forneceu o relatorio completo,
com janela do aplicativo 844x390 pontos, RBMainNavigationController e RobloxLib
carregado. Isso comprova a coleta basica e disponibilizacao desse relatorio,
sem validar acesso ao DataModel ou reconhecer o jogo ativo. A secao de classes
veio vazia inclusive sem a contagem final. O codigo da 0.2 pula a secao se a
lista for NULL ou se houver mais de 50 mil classes; o relatorio nao distingue
essas condicoes. Nao ha prova de qual aconteceu no aparelho.

A versao 0.3 informa essas condicoes, evita descartar o runtime inteiro por ser
grande e examina um prefixo limitado em callbacks sucessivos. A lista fica
alocada durante a coleta e e liberada ao finalizar ou cancelar. Nao foi
executada no aparelho: leitura dos metadados, custo dos lotes e novas contagens
precisam de verificacao manual. Classes Objective-C nao equivalem a estados de
objetos Luau nem fornecem automaticamente posicoes, velocidades ou colisores.

Feedback do aparelho na versao 0.3: lista disponivel, 113.423 classes retornadas,
100.000 examinadas e 20 nomes impressos, todos GAD/renderizadores de anuncios.
Havia 966 classes dos binarios Roblox/RobloxLib no prefixo e 42 correspondencias
de nomes. O filtro generico Render incluiu SDKs estaticamente vinculados e
preencheu as vagas antes de pontes uteis. Esse relatorio valida a coleta em lotes
e evidencia tanto o corte do prefixo quanto a selecao inadequada; nao valida
leitura de objetos do jogo ou identificacao automatica de Beatball.

A versao 0.4 troca o filtro amplo por pontes de jogo/views, exclui GAD, permite
examinar ate 200 mil classes e registra controladores/views visiveis pela API
UIKit. Inclui encodings de metodos e metadados de ivars limitados, reservando
espaco para contagens. Nao le os valores de ivars e nao chama metodos privados.
O filtro nao garante que uma ponte util exista. A hierarquia visivel nao prova
qual place esta aberto. Encodings Objective-C nao validam layouts ou contratos
privados C++ de DataModel/camera/fisica.

O codigo usa imports dynamic_lookup porque foi compilado sem SDK Apple. Nao
foi carregado no iPhone, assinado no ESign nem executado no Roblox na versao 0.4. As chamadas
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
