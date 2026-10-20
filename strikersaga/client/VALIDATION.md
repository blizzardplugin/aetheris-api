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

## Compilação iOS no GitHub Actions — aprovada

O bloqueio inicial deste Linux (sem Xcode/SDK) foi superado executando a
compilação em um runner macOS do próprio repositório:

- [Execução 39434811648](https://github.com/blizzardplugin/aetheris-api/actions/runs/39434811648).
- Código-fonte: `2a97612e26068159ac4ad0ca433ae41c60936c56`.
- Xcode 16.4, build 16F6, iPhoneOS SDK 18.5; target iOS mínimo 16.0.
- Compilação Objective-C++/C++ com avisos tratados como erro: aprovada.
- Testes normais e ASan/UBSan no macOS: 50 verificações em nove cenários, aprovados.
- `file`, `lipo -verify_arch arm64`, dependências e símbolo público: aprovados.
- Dylib: 171832 bytes; SHA-256
  `6b35d07e1436f9c652a69912228ff7d0225d724360f2a4d2d46150450b8434d9`.
- ZIP original do CI conferido com o digest fornecido pela API do GitHub; CRC e
  hash da dylib extraída conferidos. `MACHO-VALIDATION.json` registra também a
  identidade `@rpath/StrikerAssist.dylib`, a seção de inicialização e o export da
  ponte de timing.

Não foi usada uma dylib antiga ou do Beatball. Esta dylib ainda requer assinatura
junto da IPA e teste de carregamento no aparelho.

## Fechamento da IPA base

O usuário confirmou que a IPA externa fecha **sem nenhuma dylib**, enquanto a
instalação da App Store abre no mesmo iPhone. Isso direciona a investigação para
o pacote externo e sua instalação/assinatura, mas não determina a causa exata.
O `.ips` posteriormente recebido aponta a otimização Objective-C do dyld.
Uma inspeção completa encontrou fatias arm64e malformadas de três frameworks,
removidas por seleção das fatias arm64 legíveis já presentes. O reparo e seus
relatórios estão em `../ipa-repair/`; abertura no aparelho permanece pendente.
Veja `TROUBLESHOOTING.md`.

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
