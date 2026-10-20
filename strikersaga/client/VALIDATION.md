# Validação — Striker Assist 0.1

## Verificado no ambiente Linux

- A IPA fornecida é Striker Saga 1.2.55, build 1026, arm64 e Flutter/Dart AOT com
  referências a Flame. Os identificadores de código serviram para reconhecer as
  mecânicas, sem resolver métodos internos.
- O núcleo C++17 compila com `-Wall -Wextra -Werror` e executa testes sintéticos.
- `make test` e `make sanitize` são os comandos de validação. O segundo usa
  AddressSanitizer e UndefinedBehaviorSanitizer.
- Resultado dos dois comandos nesta etapa: **50 verificações aprovadas em nove
  cenários**, sem diagnóstico dos sanitizers.
- Os casos cobrem transformação/inversa da câmera; projeção comparada a soluções
  analíticas sem curva; curva; descarte de valores inválidos; filtragem de
  velocidade e saltos; busca visual com orçamento; recomendações por goleiro ou
  receptor; trajetória de arrasto; perda de bola/referências; mudança de tamanho;
  medidores horizontal/vertical, oclusão pelo ponteiro, latência e prevenção de
  pulsos repetidos.

Os testes usam imagens geradas pelo próprio teste. Eles **não** medem a precisão
do rastreamento em gravações reais, nem demonstram que a captura no iPhone funciona.

## Bloqueio de compilação iOS

`make ios` foi tentado neste Linux e encerrou com erro: falta `xcrun`, Xcode e o
iPhoneOS SDK. Nenhuma dylib de Striker Assist foi gerada. Não foi usada uma dylib
antiga ou do Beatball para substituir esse resultado.

O workflow macOS foi escrito, mas não foi publicado/executado nesta etapa.
Compilação Objective-C++, link com frameworks Apple, verificação Mach-O,
assinatura e carregamento permanecem pendentes. A compilação C++ no Linux não
substitui nenhuma dessas verificações.

## Ainda não verificado no jogo

1. Carregamento da dylib pelo ESign e apresentação da janela.
2. Autorização ReplayKit, orientação e conversão dos buffers no iOS 26.
3. Calibração e reconhecimento da bola, traves, atores e medidor reais.
4. Funcionamento da observação pública de eventos no Flutter deste build.
5. Latência, uso de CPU/GPU, memória, impacto no FPS e precisão do timing.
6. Ajuste do modelo visual ao movimento real, inclusive efeito e câmera.
7. Adaptador de entrada para toque automático; não resolvido e desabilitado.
8. Física 3D, altura do cabeceio/cruzamento e colisões internas; não recuperadas.
9. Forma comprovada de testar sem que os resultados sejam enviados ao ranking.

## Critério para chamar uma função de homologada

Produzir primeiro a dylib com Xcode e verificar o artefato; depois registrar no
aparelho que a função opera, que perde o sinal de maneira visível e que não
reutiliza resultados vencidos. Para timing, comparar repetidas passagens com o
medidor real e medir o atraso; para trajetória, comparar múltiplos chutes e
efeitos. Não existe promessa de gol garantido em nenhum desses critérios.
