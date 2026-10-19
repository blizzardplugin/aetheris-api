# BeatballDiagnostics 0.4 — painel de diagnostico nativo, sem preditor

Esta dylib arm64 para iOS 14+ verifica a injecao/carregamento da biblioteca e
permite compartilhar um relatorio local de metadados no Roblox. Nao implementa
aim assist, previsao de trajetoria, acesso a bola, leitura de paredes ou camera.
O ID 105452889569708 aparece no relatorio apenas como alvo indicado pelo operador;
o modulo nao detecta em qual experiencia o aplicativo esta.

## Teste no iPhone

A dylib ja compilada esta em `BeatballDiagnostics.dylib`, nesta pasta.
O pacote `BeatballDiagnostics-ios-arm64.zip` inclui fonte e artefatos.

1. Guarde uma copia da IPA original ja baixada.
2. Importe a IPA e `BeatballDiagnostics.dylib` no ESign.
3. Se ja injetou a versao anterior, remova a referencia a dylib antiga antes de
   adicionar esta. Na preparacao da assinatura da IPA, adicione/injete a biblioteca e assine
   tambem a dylib com o mesmo certificado. Conclua a instalacao da IPA resultante.
   Os nomes das opcoes variam entre versoes do ESign.
4. Abra o Roblox. A biblioteca tenta adicionar um botao `BT4` apos dois segundos;
   se a janela ainda nao existir, tenta por cerca de 30 segundos. O painel abre
   automaticamente uma vez para verificar a exibicao mesmo sem tocar no botao.
5. Feche o painel, entre no Beatball e toque em `BT4` para gerar um novo relatorio.
   O painel mostra o texto, com os botoes `Copiar`, `Compartilhar` e `Fechar`.
   Toque em `Copiar`, espere o titulo mudar para `Copiado` e cole o texto no chat.
   O compartilhamento e uma opcao adicional, apresentada pela janela do diagnostico.
6. Confirme `Diagnostics 0.4` no texto e `BT4` no botao. Numeros adicionados pelo
   ESign ao nome do arquivo, como `4.dylib`, nao indicam a versao do modulo. Se o aplicativo
   fechar ou o botao/painel nao aparecer, informe o comportamento e a
   versao do ESign. Um eventual registro de falha pode ser revisado antes do envio.

O teste inicial deve apenas confirmar abertura do aplicativo, do painel e do relatorio.
Ele nao comprova que existe uma forma de obter dados internos do Beatball.
Pode ser necessario um trabalho de analise independente; nenhum offset foi
presumido nem contrato C++ privado foi chamado.

## Dados coletados

- Bundle, versao/build e versao do iOS; tamanho e classes da janela.
- Nomes dos modulos Roblox carregados (sem caminhos completos/enderecos).
- Cadeia de controladores visiveis e classes de views/layers de renderizacao,
  usando somente APIs UIKit (sem ler textos das views).
- Nomes selecionados de classes/metodos Objective-C do aplicativo, encodings
  declarados de metodos e nomes/tipos/offsets declarados de ivars relacionados.
  Esses offsets sao metadados da classe Objective-C; nao sao offsets descobertos
  de bola/camera e os valores dos ivars nao sao lidos nem metodos privados chamados.

Nao le valores de propriedades do jogo, conta, credenciais, chat, imagens ou
dumps de memoria. Nao envia rede. Clipboard e compartilhamento sao usados
somente ao tocar nos respectivos botoes.
Utiliza APIs publicas UIKit/Objective-C/dyld. Fechado, o controle flutuante ocupa
52 x 44 pontos. Aberto, o painel ocupa a tela para receber os toques em seus
controles. Fechar restaura o tamanho do botao e a janela do aplicativo.
A coleta e adiada brevemente para dar feedback visual antes da enumeracao.
O catalogo de classes e examinado em lotes de 256 por callback (ate 200 mil),
com devolucao do controle ao run loop entre os lotes. O texto informa total,
prefixo examinado, nomes selecionados e truncamento. Uma lista NULL ou falha
de alocacao e descrita explicitamente; runtimes grandes nao sao mais descartados
por inteiro. O filtro identifica Roblox/RobloxLib pelo nome do binario, sem
exigir um diretorio chamado Roblox.app. O filtro exige nomes de pontes/telas
de jogo e ignora GAD; o termo generico Render nao seleciona mais renderizadores
de anuncios. A saida de metadados reserva espaco para as contagens finais e
informa se houve corte por limite de texto. A tela pode mostrar Coletando por alguns
segundos; somente ao terminar habilita Copiar/Compartilhar. Fechar cancela o
trabalho restante e libera a lista. O limite de lote nao garante tempo de quadro.
Mesmo sem encontrar a janela principal, o painel abre usando a geometria da
scene e o relatorio identifica o fallback para a janela do diagnostico.
Para mudar de orientacao, feche o painel e reabra depois da rotacao. Rotacao e
transicoes de janela ainda precisam ser verificadas no aparelho.

## Construcao e limites da verificacao

`build.sh` usa Rust e rust-lld com destino aarch64-apple-ios, sem SDK Apple e sem
dependencias externas de crates. A biblioteca importa funcoes do sistema por
dynamic_lookup, pressupondo UIKit/Foundation/Objective-C/libdispatch ja
carregados pelo aplicativo hospedeiro. Isso requer teste real de carregamento.
O link nao substitui a assinatura: o ESign precisa reassinar a biblioteca com
a IPA. A assinatura ad-hoc eventualmente emitida pelo linker nao e distribuicao.

Construir: ativar Rust, executar `bash build.sh` (Rust 1.99.0 usado neste ambiente).
O script grava hashes das fontes em build/SOURCE-SHA256SUMS; o validador rejeita
um binario antigo se as fontes forem alteradas depois da compilacao.
Testes de geometria, sem UIKit: `rustc --edition=2024 --test -D warnings ui_layout.rs -o build/ui-layout-tests`
e `build/ui-layout-tests`.
Testes do catalogo: `rustc --edition=2024 --test -D warnings runtime_catalog.rs -o build/runtime-catalog-tests`
e `build/runtime-catalog-tests`.
Nao altere seu projeto Aetheris para compilar este modulo; a pasta e independente.
Compilacao/estrutura Mach-O e teste no iPhone sao
verificacoes distintas; consulte VALIDATION.md para o resultado concreto.
