# Striker Assist — protótipo visual iOS

Código de uma dylib arm64 para o Striker Saga 1.2.55 / build 1026, cuja IPA foi
examinada. Não contém a IPA, os binários do jogo ou seus assets. O app é Flutter
AOT/Flame; nenhum método interno Dart foi resolvido como uma interface chamável.

**Estado:** dylib arm64 compilada e verificada no GitHub Actions com Xcode 16.4 /
iPhoneOS SDK 18.5. Os testes sintéticos passaram também no macOS. A integração
UIKit/ReplayKit e o funcionamento no jogo ainda não foram testados no iPhone;
compilação não significa homologação ou resultado de partida garantido.

Arquivos publicados nesta pasta: `StrikerAssist.dylib`,
`StrikerAssist-ios-arm64.zip`, `SHA256SUMS`, `BUILD-INFO.txt` e
`MACHO-VALIDATION.json`. O binário foi produzido a partir do commit
`2a97612e26068159ac4ad0ca433ae41c60936c56`; ele precisa ser assinado ao ser injetado.
[Execução de compilação aprovada](https://github.com/blizzardplugin/aetheris-api/actions/runs/39434811648).

| Recurso | Implementação | Limite atual |
| --- | --- | --- |
| Painel SS | Janela sobreposta e controles que deixam os toques passar ao jogo | Precisa de teste de carregamento e interação no iPhone |
| Captura | ReplayKit iniciado pelo usuário, conversão Core Image para RGBA | Consentimento, formato e disponibilidade precisam de teste no aparelho |
| Timing | Barra horizontal/vertical, ponteiro por amostra visual, zona verde, aviso e vibração | Calibração manual; latência do aparelho não medida |
| Mira | Leitura de um arrasto iniciado perto da bola; alvo marcado na tela | Apenas estimativa; o gesto original é encaminhado sem alteração |
| Trajetória | Modelo 2D com desaceleração e curva ajustáveis | Não usa a física real do app, gravidade 3D ou colisões recuperadas |
| Goleiro | Acompanhamento visual e sugestão do canto mais distante | Não prevê a decisão futura ou garante evitar uma defesa |
| Passe/escanteio | Alvo com antecipação linear do receptor dentro da área marcada | Mesma aproximação 2D; altura de cruzamento não recuperada |
| Cabeceio | Orientação por arrasto e alerta se houver medidor calibrável | Altura e velocidade interna não recuperadas |
| Toque automático | Gate de timing e ABI de callback opcional | **Desativado:** falta adaptador de entrada do jogo; não sintetiza toques |
| Isolamento do ranking | Nenhuma alteração em registros/resultados ou chamadas de rede | **Não demonstrado.** O próprio app pode sincronizar resultados assistidos |

## Compilar

O cálculo é C++17 e não depende da Apple:

```sh
cd strikersaga/client
make test
make sanitize
```

Em um Mac com Xcode e iPhoneOS SDK:

```sh
make ios
```

Saída, somente se a compilação concluir: `build/StrikerAssist.dylib` e
`build/SHA256SUMS`. O binário não é assinado pelo Makefile. Assine a dylib com a
mesma identidade da IPA ao injetá-la. O resultado da injeção ainda precisa ser
validado no dispositivo.

O workflow `.github/workflows/striker-assist.yml` executa testes, sanitizers,
compilação arm64 e verificações Mach-O em `macos-15`, e disponibiliza o artefato
`StrikerAssist-arm64`. Ele pode ser iniciado manualmente para recompilar. O código
e o workflow foram publicados e a execução acima concluiu com sucesso. Consulte
`VALIDATION.md` para os testes realizados e as verificações no aparelho que
continuam pendentes.

## Primeiro uso no iPhone

1. Inicie o app com a dylib compilada e assinada. O botão **SS** deve aparecer.
2. Entre na tela do minijogo a calibrar. Abra SS e escolha Chute, Falta, Passe,
   Escanteio ou Cabeceio. Mudar de modo apaga a calibração anterior.
3. Toque **Iniciar captura ReplayKit** e aceite o diálogo do sistema. Não é
   necessário habilitar microfone; o módulo descarta buffers de áudio.
4. Toque **Calibrar mira**. O painel fecha, aguarda um quadro novo e mostra uma
   imagem congelada para selecionar quatro retângulos: bola, referência fixa 1,
   referência fixa 2 e área alvo. Arraste cada retângulo com um dedo. As duas
   referências devem ficar afastadas; traves ou detalhes distintos funcionam
   melhor do que áreas lisas. O botão **Ocultar texto** libera a imagem sob as
   instruções. A imagem congelada não pausa a partida.
5. Para acompanhar o goleiro, use **Marcar goleiro / receptor** e enquadre um
   detalhe distinguível dele. Em Passe/Escanteio marque o receptor. Se esse
   acompanhamento falhar, a sugestão volta ao centro da área manual, sem inventar
   a posição de um ator.
6. Para timing, deixe o medidor visível no jogo e escolha **Calibrar timing**.
   Marque a barra inteira e depois uma caixa justa do ponteiro, inteiramente
   dentro dela. Se o medidor for vertical, habilite a opção correspondente.
7. Feche o painel. A linha magenta contínua/pontilhada e o alvo são aproximações
   visuais; **AGORA** e a vibração sinalizam uma entrada estimada na zona verde.
   O módulo observa o arrasto perto da bola, sem modificá-lo.
8. Ajuste ganho, desaceleração, curva e antecipação comparando com chutes reais.
   Esses números são parâmetros do modelo visual, não atributos recuperados do
   jogador. A curva do jogo não é lida automaticamente pelo módulo.

A calibração visual é mantida somente em memória; não há exportação de frames
nem envio pela rede. Somente os parâmetros numéricos, a orientação do medidor e
o modo escolhido são guardados em UserDefaults. Parar descarta a imagem completa
mais recente; **Limpar calibração e desligar** também apaga as amostras em memória.
Ao entrar em segundo plano a captura é encerrada e não reinicia automaticamente.

## Falhas e limites observáveis

- Se o ReplayKit não entregar frames, o assistente não dispõe de uma captura
  alternativa oculta. A calibração expira com uma mensagem após três segundos.
- Há no máximo um processamento/resultado pendente; frames são descartados em
  vez de formar uma fila crescente. A captura é limitada a 15 análises/s e 640
  pixels na maior dimensão. Esse limite não comprova desempenho no iPhone.
- A câmera é compensada com duas referências por uma transformação 2D de escala,
  rotação e translação. Perspectiva/oclusão 3D e animação de sprites podem
  invalidar o reconhecimento; não foi implementada reconstrução 3D.
- Rotação/tamanho de frame incompatível exige nova calibração. Perda da bola ou
  de referências retira a trajetória. Resultados com mais de 250 ms não são
  desenhados; ações de timing vencidas também são descartadas.
- As amostras usam correspondência visual de cores/contraste. Objetos parecidos
  podem ser confundidos; a pontuação de correspondência não é uma probabilidade
  calibrada. Reconhecimento em imagens reais deste jogo ainda não foi medido.
- ReplayKit também captura a sobreposição. O desenho preserva regiões das
  amostras e do medidor; a eficácia dessa proteção e a influência de efeitos
  visuais/oclusões ainda precisam ser medidas no aparelho.
- A trajetória tem horizonte limitado. Seu último ponto não significa que a bola
  parará ali. Não foram implementadas colisões com jogador, goleiro, traves ou
  barreira a partir da física do jogo.
- O caso de uso sem afetar o ranking continua pendente. Não foi encontrado um
  contrato que garanta treino isolado da carreira ou da sincronização. Não há
  botão que alegue desativar o ranking sem validação correspondente.

## Adaptador de toque automático

`SSAssistBridge.h` expõe `SSAssistRegisterTimingAction(action, context)`. Um
adaptador verificado pode registrar a ação real do jogo; o gate chama esse
callback na fila principal uma vez por passagem pela zona, com cooldown. A
substituição/desregistro é síncrona com a fila principal; o contexto deve viver
até o desregistro retornar. Não bloqueie a fila principal esperando uma thread
que esteja registrando o callback.

**Nenhum adaptador para Striker Saga está incluído.** O UIKit público não oferece
uma operação de toque sintético em widgets Dart que substitua esse adaptador. O
botão permanece desabilitado enquanto não houver callback registrado. Um
callback de demonstração não validaria autochute no app.

## Arquivos

- `AssistCore.*`: reconhecimento, câmera, movimento, modelo 2D e timing.
- `StrikerAssist.mm`: captura ReplayKit, painel, calibração e desenho UIKit.
- `tests/core_tests.cpp`: cenários sintéticos determinísticos e falhas.
- `VALIDATION.md`: evidência e pendências concretas.
- `TROUBLESHOOTING.md`: diagnóstico de fechamento ao abrir, inclusive sem dylib.
