# Física, relógios, notificações e blocos móveis — protocolo 84

> **Persistência atual:** [formatos e rollback](../storage/FORMATS.md). Números de schema específicos abaixo descrevem o primeiro formato necessário ao recurso; estados combinados podem exigir formatos posteriores, inclusive AESM0010.

Esta etapa continua a entrega local de TNT/fluidos/veículos. Os quatro caminhos estão implementados no servidor e exercitados por regressões. O código foi incorporado às revisões publicadas e à conciliação `bfc267d`. Os resultados históricos daquela execução estão em `docs/validation/legacy-physics.json`; isso não é uma nova execução de Docker/Windows.

## Veículos

Barcos recebem a corrente normalizada calculada pelos níveis históricos do líquido, inclusive queda junto de paredes. A aceleração da corrente é 0,014 por tick. Fontes equilibradas não produzem corrente artificial; células ausentes não geram chunks. A amostragem do casco evita somar repetidamente a mesma célula. Flutuação, controle autoritativo, dois assentos, promoção de passageiro e sincronização de vínculos permanecem ativos. O atrito distingue água, ar e aterrissagem. A distância de queda persiste no veículo e é zerada na água ou no pouso; quedas acima de três blocos passam pelo evento de dano antes da destruição conservativa existente.

Carrinhos conservam o módulo da velocidade horizontal ao entrar nas quatro curvas. Recentrar no trilho corrige a posição e não injeta velocidade. Rampas usam o casco inteiro: somente o leito elevado de um trilho conectado é dispensado da interseção do nariz; teto, paredes e bordas ausentes continuam bloqueando o movimento. Fora dos trilhos há gravidade, limite horizontal de 0,4 e arrasto próprio de solo/ar. Pares de carrinhos trocam momento horizontal e se separam, em vez de receberem apenas uma repulsão fixa. Trilhos elétricos, detectores, ativadores e cargas reais de baú/funil continuam usando os mesmos inventários e vetos. Impactos de carrinhos de TNT e quedas fortes usam a explosão autoritativa e cancelável já existente.

Esses contratos são regras implementadas e verificadas; não são uma medição de todas as constantes do executável MCPE proprietário. As fontes históricas de veículos também são incompletas e não permitem declarar uma reprodução binária do cliente.

## Fogo e relógio de simulação

Cada prazo de fogo sorteia **30..40 ticks inclusivos**, preservando um prazo já agendado quando chegam notificações adicionais. Idade, chuva por bioma, suporte, netherrack, propagação e TNT continuam no caminho de decisão cancelável. Água mantém cinco ticks e lava trinta. O estado do gerador aleatório e os prazos relativos são salvos no mesmo journal do terreno; recarregar não sorteia novamente o prazo dos focos existentes. A primeira passagem após carregar estabelece a época local; saltos no número global do tick e o tempo offline não são convertidos em passos extras. O teste de retomada compara propostas, estado aleatório e próximos prazos com a execução contínua.

O RNG é próprio e determinístico, não o `mt_rand` do PHP nem uma sequência extraída do cliente. O intervalo histórico é reproduzido; não se promete a mesma sequência de incêndios para a mesma seed entre engines distintas.

## Ordem de atualizações

Toda mutação confirmada enfileira notificações na ordem **próprio bloco, baixo, cima, oeste, leste, norte, sul**, observada no `Level::setBlock/updateAround` histórico. A fila conserva a ordem e deduplica células ainda pendentes. Operações atômicas terminam de alterar seus blocos antes de expor callbacks. Pacotes de entrada consecutivos drenam notificações entre ações para preservar as bordas observáveis.

Notificações normais podem reavaliar sinais, mas não gastar prazos de repetidores, comparadores, botões, lâmpadas, tripwire, dispensers ou burnout de tochas. O avanço agendado é idempotente por posição e tick. Um prazo recém-iniciado não é gasto novamente no mesmo tick. Células em movimento e dependências ausentes são adiadas sem gerar vizinhos recursivamente. O restante da fila é persistido e restaurado antes do carregamento dos chunks.

Nos dois caminhos de mundos, clima e fluidos precedem redstone/contêineres, agricultura, survival/efeitos e integração de entidades; notificações restantes são drenadas antes do checkpoint. Não se transportam peculiaridades da edição Java para MCPE.

As cotas de segurança são explícitas: 65.536 posições únicas pendentes, 2.048 callbacks normais por drenagem e os orçamentos existentes de fios/componentes/fluidos. Overflow gera aviso; os índices residentes recuperam o estado estável. Não se promete preservar toda pulsação transitória de uma carga que excede essas cotas. O limite de trabalho dos fios continua sem limitar o tamanho da rede conectada.

## Renderização de pistões

O estado durável conserva terreno e inventários finais junto do curso, enquanto colisores e projeção de rede representam a posição intermediária. Para cada bloco transportado, o cliente recebe `UpdateBlock` com ID histórico **250**, seguido de `BlockEntityData` little-endian `MovingBlock`: coordenadas, `movingBlockId` e `movingBlockData` como Float, `pistonPosX/Y/Z` como Int e `isMovable` como Byte. O `PistonArm` inclui coordenadas de origem dos blocos anexados, `Progress`, `LastProgress`, `State`, `NewState` e `Sticky`.

Os pacotes percorrem 0 → 0,5 → 1 na extensão e 1 → 0,5 → 0 na retração. O bloco definitivo e seu tile de contêiner são enviados ao concluir, à frente dos blocos mais próximos da base. A cabeça é animada pelo braço; não se envia um bloco sólido definitivo prematuro sobre a animação. Entrar na região ou restaurar um curso no meio reproduz o placeholder, seu tile e o progresso salvo, sem repetir a primeira meia etapa. Alvos sem chunks residentes pausam o curso inteiro. Nenhum bloco 250 é gravado como substituto permanente do terreno.

A projeção foi testada nas seis direções, extensão/retração, retomada e pacotes UDP reais do servidor. **O aplicativo original no iPhone não foi executado neste ambiente.** Renderização visual no aparelho permanece sem certificação, embora os registros de movimento estejam implementados. Não se descrevem testes sintéticos como captura do cliente original.

## Referências e rastreabilidade

- PocketMine indicado pelo usuário, commit [`65274c89ccbe3708e364b063b8c178c6a2ae452d`](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-/tree/65274c89ccbe3708e364b063b8c178c6a2ae452d): `Liquid`, `Fire`, `Level`, IDs históricos e pacotes. PHAR inspecionado como dados limitados, sem executar código PHP.
- Nukkit, atualização 0.15.10 [`1f008cded002082eab24b696700d198abbfca1dd`](https://github.com/Nukkit/Nukkit/tree/1f008cded002082eab24b696700d198abbfca1dd): protocolo 84 e geometria/contratos de entidades. O carrinho dessa versão contém TODOs; não foi usado como simulador completo.
- Nukkit, implementação posterior de tiles [`1e5242a38ac7e7a4ac2f9d0b6a075a4b87639a56`](https://github.com/Nukkit/Nukkit/tree/1e5242a38ac7e7a4ac2f9d0b6a075a4b87639a56): corroboração do esquema legado `MovingBlock/PistonArm`, **não um oráculo de comportamento 0.15.10**. O spawn usa Float para IDs/metadata e Int para coordenadas, testados pelo decodificador independente. `CompoundTag::getInt` nessa referência converte qualquer NumberTag para inteiro: sua leitura não contradiz a escrita Float. Esse detalhe foi conferido no código de CompoundTag antes de fechar a entrega.

O formato AESM0005 valida RNG, prazos de fogo até quarenta, ordem sem duplicações, coordenadas e distância de queda finita; campos novos têm defaults para snapshots anteriores. Leitores antigos que desconhecem campos novos devem recusar o arquivo. Faça backup integral antes de voltar a um binário anterior; não remova campos nem altere headers para forçar downgrade.
