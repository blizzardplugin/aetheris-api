# TNT, fluidos, veículos e movimento de pistões

> **Persistência atual:** [formatos e rollback](../storage/FORMATS.md). Números de schema específicos abaixo descrevem o primeiro formato necessário ao recurso; estados combinados podem exigir formatos posteriores, inclusive AESM0010.

Implementação iniciada sobre `d90a09c` e incorporada às revisões publicadas, incluindo a conciliação `bfc267d`. O envio ao Git não distribui uma imagem Docker automaticamente. O protocolo permanece MCPE **0.15.10, número 84**.

## Explosões

TNT usa 1352 raios na superfície de uma grade 16³, passos de 0,3, força quatro com dispersão 0,7..1,3 e atenuação por material. Não existe o antigo corte em 128 blocos por explosão. Esse número continua sendo o tamanho máximo de **um callback**: todos os lotes de terreno e inventário são autorizados antes da primeira mutação. O plano de terreno valida integralmente até 4096 posições e revisões antes de escrever. A resistência dos materiais está em `aetheris-world/src/explosion.rs`.

Exposição e dano são calculados sobre o terreno **anterior** à explosão, usando colisores de blocos, inclusive formas parciais. O raio de dano é oito; a fórmula histórica pode produzir 65 pontos no centro. Armadura, resistência, absorção, proteção contra explosões e veto de dano continuam atuando. Não se reduz o dano bruto a vinte antes da absorção. Jogadores mortos não recebem novo impulso ativo.

TNT encadeada recebe pavio de 10..30 ticks, direção inicial horizontal e impulso vertical. Itens dos contêineres permanecem em custódia até a autorização de todos os lotes. Drops de blocos usam rendimento de 25% e o catálogo existente. Entidades de item expostas podem ser destruídas; estrela do Nether preserva imunidade à explosão. Veículos recebem dano e conservam seus itens se a destruição for vetada.

O pacote `Explode` 0x15 contém os registros completos, com offsets i8 relativos a floor(centro), quantidade i32 BE e raio f32 BE. Cada espectador recebe somente registros nos chunks que conhece. Isso evita um pacote UpdateBlock por bloco da explosão.

## Água, lava e fogo

`FluidSimulation` amplia a infraestrutura existente; `WaterSimulation` continua sendo um alias público. Água usa cinco ticks; lava, trinta. Há fontes, níveis de escoamento, queda, busca de rota até quatro passos, retração após retirar a fonte e regeneração por duas fontes **somente de água**. Lava em contato com água forma obsidiana ou pedregulho; lava descendo sobre água forma pedra. Baldes de jogador e dispensers coletam e colocam as fontes reais.

O fluxo usa apenas chunks residentes. Uma borda desconhecida não se torna uma queda fictícia nem impede o fluxo em toda a região conhecida. Ao carregar a vizinhança, o índice agenda a recuperação. A fila tem 8192 entradas, processamento por prazo, até 16 propostas por passo e varredura incremental de 128 células indexadas. A saturação agenda recuperação; não cresce uma fila sem limite. O bitmap de fluidos/fogo acrescenta 4 KiB por chunk à reserva de cache.

Há ignição por lava, propagação e consumo de materiais inflamáveis, envelhecimento, extinção pela chuva que realmente alcança o bioma/célula e fogo persistente sobre netherrack. TNT incendiada é armada pelo host, sem virar um bloco de fogo que perdeu o explosivo. Combustão não produz drops de madeira. Alterações de fogo e lava consultam o mesmo evento de lotes de blocos.

Contato ambiental considera o volume do corpo e a superfície do líquido. Lava aplica quatro pontos a cada dez ticks e mantém até 300 ticks de fogo; água extingue. Resistência a fogo protege, e mobs imunes não são incendiados. Itens e veículos também recebem contato ambiental.

Os prazos são relativos ao relógio de simulação do mundo. Tempo offline e saltos do contador externo não consomem os prazos. Descarregar um mundo vazio congela os proprietários enquanto o checkpoint final drena; transferência para esse mundo é recusada até terminar. `/worldunload` pode responder que o descarregamento foi solicitado, e `/worlds` permite acompanhar a conclusão.

## Veículos

Barco 90, vagão 84, vagão de funil 96, TNT 97 e baú 98 usam entidades reais e o mesmo journal. Jogadores embarcam por Interact, controlam por PlayerInput e saem por leave/sneak. Posição de cliente não move um veículo; eixos são limitados e entrada antiga expira. Há alcance, visibilidade, linha de visão, assentos, promoção do segundo ocupante a condutor, saída segura e limpeza ao morrer, desconectar, teleportar ou remover o veículo.

Vínculos usam SetEntityLink 0x24 com EIDs BE64 e tipo 0/1/2. O EID próprio é traduzido para zero no cliente correspondente. Vínculos de mobs são enviados depois dos AddEntity e persistem com validação de integridade. Um mob embarcado não executa movimento de IA independente. A variante de madeira do barco é enviada no índice 20 de metadata legado.

Barcos têm flutuação, aceleração pelo condutor, arrasto, colisão e limite de velocidade. Vagões seguem endpoints dos trilhos retos, curvas e subidas; trilhos ligados aceleram, desligados freiam e uma extremidade sólida permite arrancar. Geometria de trilhos acompanha vizinhos, curvas/junções e subidas. Ativadores armam TNT, controlam funis e ejetam passageiros.

Vagões de baú e funil têm 27/5 slots reais, com abertura de janela pelo **EID do veículo**, não por bloco inventado. Transferências conservativas preservam nomes/encantamentos. Funis de vagão coletam itens e retiram de recipientes; funis de bloco e droppers podem transferir para/de inventários embarcados. Os dois lados são autorizados antes de alterar qualquer slot. Quebra, veto, lotação ou remoção não duplicam a carga.

## Pistões

O terreno final, contêineres e curso são confirmados como uma transação. A colisão usa blocos transladados em dois meios passos, sem ocupar antecipadamente o destino inteiro. Ocupantes e passageiros de slime acompanham os meios passos. PistonArm contém progresso, estado e coordenadas anexadas; o curso pausa se faltar chunk e é retomado por snapshot. Não há avanço duplicado ao chamar duas vezes o mesmo tick. Interações/máquinas sobre células reservadas aguardam a conclusão.

O estado de terreno consultado pela API durante o curso é o destino confirmado. Não se armazenam blocos fictícios de animação no terreno nem NBT arbitrário enviado pelo cliente. Essa escolha conserva inventários e requer distinguir **estado confirmado** de **forma transitória de colisão**.

## API e persistência

A mesma API nativa/WASM autoriza as decisões. Kinds antigos 1..9 e imports do ABI v1 são preservados:

| Kind | Payload little-endian | Ator |
| --- | --- | --- |
| 10 VehicleInventory | mundo u64, EID u64, transação existente de origem Transfer | jogador ou zero na automação |
| 11 VehicleInteract | mundo u64, EID u64, ação u8: embarcar/abrir/sair | jogador |
| 12 Explosion | mundo u64, centro 3×f32, força f32 | zero |

Causas de bloco são aditivas: 16=Explosion, 17=Lava e 18=Fire; origem de inventário 13=Vehicle. SDK fornece decoders sem heap e valida comprimentos, mundo, domínio do EID e slots. Vetos globais de explosão funcionam mesmo quando só existe ar, antes de dano ou impulso.

`AESM0005` é usado quando há timers de fluidos/fogo, curso de pistão ou estado de veículo. Leitura de AESM0001..0004 permanece disponível. Checksum válido não autoriza trocar o header por uma versão antiga. Layouts, prazos, coordenadas, destinos, EIDs, duplicações e referências de passageiros são validados. O redo journal conserva esses estados junto com blocos, inventários e contêineres, inclusive após aplicação parcial no disco.

**Antes de abrir estes mundos com uma versão anterior, faça backup.** Não retire campos ou altere o header manualmente para forçar downgrade.

## Alcance da validação e pendências

A referência histórica é o repositório PocketMine indicado, em `65274c89ccbe3708e364b063b8c178c6a2ae452d`. Foram examinados Explosion, Liquid, Fire, veículos, PlayerInput, Explode e SetEntityLink. O PHAR foi lido como dados limitados, com verificação, sem executar PHP. A referência tem rotinas incompletas e erros próprios; não oferece um oráculo completo de pistões/comparadores ou do cliente original.

As quatro frentes antes pendentes foram implementadas nesta cópia: correntes/colisões/curvas de veículos, prazos de fogo de 30..40 ticks com RNG persistente, notificações FIFO separadas dos temporizadores e projeção `MovingBlock`/250 com três fases. Os contratos, referências e testes estão em [LEGACY_PHYSICS_AND_UPDATES.md](LEGACY_PHYSICS_AND_UPDATES.md).

A implementação e os testes de protocolo não certificam identidade integral com o executável proprietário. A validação visual dos controles, janelas e animação no iPhone MCPE 0.15.10 continua dependendo de um aparelho. Peculiaridades de redstone da edição Java não são o alvo.

A validação anterior está preservada em `docs/validation/mechanics-continuation.json`; a nova execução está em `docs/validation/legacy-physics.json`. Relatórios de entregas anteriores são históricos e não provam os caminhos novos.
