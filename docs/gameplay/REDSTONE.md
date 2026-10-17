# Redstone — MCPE 0.15.10 / protocolo 84

> **Persistência atual:** [formatos e rollback](../storage/FORMATS.md). Números de schema específicos abaixo descrevem o primeiro formato necessário ao recurso; estados combinados podem exigir formatos posteriores, inclusive AESM0010.

Implementação integrada ao proprietário de simulação, aos chunks e ao journal existentes. Não instala plugin, não cria outro relógio ou loader e não altera geradores. A etapa inicial acrescentou 17 receitas (158 naquele momento), preservando os UUIDs anteriores. A implementação publicada e conciliada em `bfc267d` anuncia 161 receitas no total; os resultados de cada etapa continuam históricos.

## Circuitos e fontes

| Componente | Contrato implementado |
| --- | --- |
| Pó 55 / item 331 | Sinal 0..15; perda de um nível por segmento, conexões horizontais e degraus, teto bloqueando subida e emissão conforme direção. Cada fio é resolvido a partir das fontes em seu alcance útil; um anel não conserva energia depois de desligado. Não há teto de 4096 fios por rede conectada. |
| Bloco 152, alavanca 69 | Fonte contínua; orientação e suporte da alavanca; alimentação direta e condução forte pelo suporte. |
| Tochas 75/76 | Inversão pelo bloco de suporte, atraso de dois ticks, burnout após oito comutações numa janela móvel de 60 ticks e recuperação após 160 ticks. |
| Botões 77/143 | Pedra 20 ticks, madeira 30 ticks; faces de suporte históricas. Flecha aciona e mantém botão de madeira, fica presa e permite recuperar munição elegível. |
| Placas 70/72/147/148 | Pedra reage a seres vivos; madeira a entidades; leve conta até 15, pesada usa ceil(entidades/10). Ocupação vem de posições autoritativas. |
| Sensores 151/178 | Saída solar 0..15 conforme horário, teto e escurecimento do clima, com inversão selecionável por interação. |
| Baú-armadilha 146 | Inventário/janela reais de baú, pares somente do mesmo tipo e saída proporcional a observadores atuais. |
| Tripwire 131/132 | Gancho orientado, conexão de até 40 fios entre ganchos opostos, ocupação, estado de conexão, pulso de dez ticks ao romper fio armado e corte seguro com tesoura. Fio suspenso não exige cubo embaixo. |
| Repetidores 93/94 / item 356 | Frente/retrás, quatro atrasos de 2/4/6/8 ticks de jogo e bloqueio lateral por diodo alimentado. Pulso curto produz saída pelo atraso mínimo programado. |
| Comparadores 149/150 / item 404 | Saída analógica 0..15, atraso de dois ticks, comparação e subtração lateral. Leitura de contêineres, inclusive pares de baús, respeita a capacidade real de pilha de cada item; também lê estados de caldeirão, bolo e moldura de portal já presentes no terreno. Leitura através de cubo condutor e mudança de força com o mesmo ID ligado. |

Há condução por cubos elegíveis, com distinção entre potência forte e fraca; vidro, folhas, meios blocos e contêineres não viram condutores fictícios. Suporte removido e água destroem componentes elegíveis com drops canônicos e consulta aos hooks. Componentes com vizinhança necessária ausente aguardam o carregamento; o tick não gera chunks.

A ordem do proprietário resolve fios e em seguida os componentes. Fontes que mudam durante essa etapa podem ser observadas pela rede no próximo passo. Trata-se de simulação Bedrock limitada e determinística; não reproduz quirks de atualização ou quasi-connectivity de Java.

## Receptores e pistões

Lâmpadas 123/124 acendem por sinal e têm quatro ticks antes do desligamento. Portas de madeira/ferro, alçapões e portões respondem às bordas de alimentação; interação manual permanece nos tipos apropriados. As duas metades de porta são colocadas/quebradas como um lote, e colisões da metade superior usam a orientação/abertura da inferior. Trilhos energizados/ativadores propagam alimentação por até oito segmentos; detectores observam vagões residentes. Note blocks preservam 25 alturas e disparam uma vez por borda; o evento `BlockEvent` usa o formato histórico.

Pistões normais 33 e aderentes 29 têm seis direções, cabeça 34 com placa/haste e corpo retraído correspondente, limite de 12 blocos, regras de blocos imóveis e quebra dos componentes frágeis. Retração aderente puxa o bloco elegível; slime 165 amplia o conjunto às ramificações aderidas, compartilhando o limite total. Não há quasi-connectivity.

O plano inteiro é validado antes do commit: destino residente, altura, capacidade de tiles, topologia de baús, itens, colisões e callbacks. Contêineres carregam os slots completos, nomes, encantamentos e progresso; espectadores são fechados e as posições de fornalha atualizadas. Alterações de inventário maiores que 16 slots são autorizadas em lotes ABI antes de mover qualquer bloco. Um veto em qualquer lote impede tudo. Jogadores/entidades são deslocados e slime pode carregar quem está sobre ele; sem espaço seguro para deslocar, o movimento é recusado.

O terreno final e a tile `PistonArm` são sincronizados ao mover e ao receber um chunk. O stream usa um cursor por jogador e no máximo 32 tiles por chamada, sem fila de tiles proporcional ao mundo. Não se persiste NBT de cliente: a tile deriva do estado autoritativo do pistão.

## Dispensers e droppers

A alimentação agenda um disparo após quatro ticks; sinal contínuo não repete. Temporizador e borda usam os campos de máquina já persistentes. O slot é sorteado entre os ocupados. Dropper transfere **o item sorteado** ao contêiner da frente ou ejeta um item; não executa comportamentos de dispenser. Dispenser não deposita automaticamente num baú diante dele.

| Item | Resultado real |
| --- | --- |
| Flecha, bola de neve, ovo, poção arremessável | Projétil do simulador existente, impacto/dano/efeitos correspondentes. |
| Frasco de experiência 384 | Projétil 68; impacto transforma a mesma entidade em XP coletável, 3..11 pontos. |
| Carga de fogo 385 | Projétil 94, contato/incêndio e dano sujeitos aos hooks. |
| Balde 325:0/8/10 | Coleta de fonte de água/lava ou colocação do conteúdo, com devolução do balde correspondente no mesmo slot. Fluxo de água existente é agendado normalmente. |
| Isqueiro 259 | Acende fogo ou TNT, com desgaste/Unbreaking e preservação do item se a ação for recusada. |
| Farinha de osso 351:15 | Reutiliza as decisões agrícolas reais, inclusive plantas e cogumelos suportados. Só consome quando há alteração autorizada. |
| TNT 46 | Entidade 65 persistente, pavio de 80 ticks, explosão finita cancelável, reação em cadeia, dano e drops de contêineres conservados. TNT no terreno também pode receber sinal. |
| Ovos de spawn 383 | Cria a espécie suportada na posição válida, sujeito a espaço/cota. IDs sem simulador são recusados sem consumo. |
| Armaduras, abóbora/cabeças | Equipa jogador ou mob humanoide elegível com slot vazio. Sem usuário elegível, ejeta o item; abóbora também pode completar construção válida de golem de neve/ferro, removendo materiais atomicamente. |
| Barcos 333 | Entidade 90 sobre água, preservando variante, movimento básico e flutuação. |
| Vagões 328/342/407/408 | Entidades históricas distintas 84/98/97/96 sobre trilhos; estado persistente, condução e inventários embarcados. Vagão TNT pode ser armado por trilho ativador. |
| Demais itens | Ejeção conservativa de uma unidade; não são convertidos em blocos ou APIs fictícias. |

TNT, escoamento de lava/fogo, inventários e controle de veículos e cursos de pistão foram ampliados na [continuação de mecânicas](MECHANICS_CONTINUATION.md). O corte anterior de 128 alterações por explosão foi removido: 128 limita somente cada callback, autorizado antes da mutação integral. A continuação documenta os testes e as diferenças ainda sem equivalência vanilla comprovada.

## API, segurança e persistência

`Game::redstone_power([x,y,z])` consulta o sinal entregue a bloco residente; `None` indica ausência/vizinhança incompleta. `Game::activate_dispenser` é o mesmo acionamento usado pelas máquinas. `World::redstone_cells`, `wire_cells`, `piston_tiles` e `collision_block` fornecem consultas finitas sem geração. Colocação/interação preservam alcance, inventário, BlockPlace/Break e autorização existentes.

O lote público `BlockUpdateEvent`/`GameplayEvent::Agriculture` **kind 8** é reutilizado com causas aditivas **13 Redstone, 14 Piston, 15 Dispense**. Causas 1..12 não mudam; Support=7 e Wash=9 também atendem circuitos. Ator zero significa ambiente; interação tem o jogador verdadeiro. O nome histórico do canal não significa outro runtime. `WorldTransaction` autoriza alterações de slots antes do lote de terreno. Cancelamento, falha ou trap recusa a ação e o consumo. O SDK sem heap atual aceita causas 1..25 e até 128 alterações, alinhado ao host; os IDs 13..15 deste contrato permanecem estáveis. Decoders antigos estritos precisam atualização; ver [ABI atual](../plugin-api/ABI_V1.md). `DamageCause::Explosion` distingue dano ambiental de projétil.

O índice acrescenta 4096 bytes por chunk ao cálculo `CACHE_ENTRY_BYTES`, dentro da cota configurada. O cursor de fios é independente do cursor de componentes e compartilha o mesmo bitmap, sem outra alocação por chunk. **Não há limite de fios por rede conectada nem necessidade de segmentar redes acima de 4096.**

O cálculo usa a atenuação real: uma fonte tem no máximo força 15, portanto somente fontes alcançáveis por até 14 arestas de fio podem contribuir. Cada alvo recebe o máximo `fonte - distância`, sem usar metadados de outros fios como fonte. BFS local com poda pela melhor potência já encontrada resolve laços e múltiplas fontes analógicas. O cache é descartado antes de sair da chamada; mudanças de fonte, chunks ou Realm não podem aplicar um resultado de rede obsoleto num tick posterior. Se uma dependência ausente ainda puder aumentar o resultado, aquele alvo aguarda; um vizinho distante incapaz de contribuir não paralisa toda a rede. Não há geração de chunks nessa consulta.

A cota de **4096 visitas de busca por passo** controla trabalho, não tamanho de rede. A consulta local já iniciada termina antes de ceder o tick. Seu domínio tem no máximo 12209 posições (diamante horizontal de raio 14 × 29 alturas); logo há no máximo 16304 visitas por chamada, mesmo no pior arranjo tridimensional. Também há teto de 1024 alvos por passo. O cursor avança somente sobre o alvo realmente atendido, garantindo progresso sem saltar fios quando a cota acaba. Redes grandes convergem em vários passos; o prazo depende da densidade e do orçamento, sem promessa de atualização simultânea de todo o mundo. Updates de metadados de fio são autorizados individualmente, para um veto em área protegida não bloquear um circuito independente. Pistões e outras operações que precisam de atomicidade continuam usando seus lotes integrais.

Demais cotas por mundo/passo: **1024 componentes visitados, 16 tentativas de pistão e quatro explosões**; até 8192 estados persistem saída analógica, atrasos, botões, burnout e notas. Sob saturação, atualizações/timers podem atrasar. Projéteis têm cota própria de 64 nos disparos especiais; entidades mantêm a cota global 1024.

Tudo pertence ao `Dynamics`/`World` do Realm; a troca de mundo já existente isola cursores, temporizadores e inventários. Somente chunks residentes avançam; offline não avança. Não há I/O de disco nem leitura de PHAR no tick.

Chunks permanecem **AECH0001**, contêineres usam os envelopes existentes e a simulação passa a **AESM0004 quando utiliza os novos estados/entidades**. Leitura de AESM0001/2/3 preservada. Versionamento, CRC, cotas, coordenadas únicas, família/potência/temporizadores e itens são validados antes de aplicar disco/journal. Cabeçalho rebaixado com CRC recalculado é rejeitado. Redo recupera terreno, tiles, inventários e circuitos juntos depois de aplicação parcial em disco. Downgrade exige backup integral compatível.

## Referência e verificação

Referência histórica: [PocketMine API 2.0.0 / MCPE 0.15.10](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-) em `65274c89ccbe3708e364b063b8c178c6a2ae452d`. PHAR lido como dados limitados com CRC/assinatura, sem executar PHP. Consultados Wire, Torch, Repeater, Lever, Button, PressurePlate, Tripwire, Door, Dispenser, os IDs de veículos/projéteis e os pacotes de eventos. A referência não fornece um simulador completo de pistões/comparadores; o código Rust e seus contratos foram implementados independentemente, sem copiar PHP.

Testes Rust incluem uma malha conectada de 4225 fios, troca de fontes durante alterações no mundo, reinício real com progresso parcial, fontes analógicas concorrentes, cursor justo, vetos e bordas ausentes, além de força/desligamento de anéis, subida/tetos, direção/atrasos/lock, analogia, burnout, ocupação, portas, tripwire, limite/ramificações/colisões de pistões, baú cheio com tags cruzando chunk, vetos nativos/WASM, ações especiais, quotas, retomada e falhas de journal. `scripts/redstone_smoke.py` verifica o executável por UDP 84 e reinicia o mundo, com taxa de rede padrão. Evidências desta continuação ficam em [redstone-networks.json](../validation/redstone-networks.json); [redstone.json](../validation/redstone.json) registra a entrega anterior, com seu algoritmo e limites históricos.

**Não verificado:** animação/áudio/interface no iPhone original, painel Wings externo e densidade máxima sustentada. A entrega não declara paridade vanilla integral; o estado atual de veículos, lava, fogo e movimento de pistões está na continuação vinculada acima.
