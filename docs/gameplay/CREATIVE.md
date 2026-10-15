# Movimento e interação criativa

O operador confirmou reconexão no iPhone e partículas presentes; relatou teleporte/travamento ao andar/pular e voar e atrasos em quebra/colocação. A versão anterior reproduziu correções indevidas com pacotes agrupados em um cliente independente. As correções atuais aguardam reteste no aparelho.

## Movimento

O limite anterior era recalculado a partir do último pacote aceito, mas ainda somava distância já usada no tick. O primeiro pacote de um burst podia consumir um orçamento maior; o seguinte passava a comparar o total com um orçamento menor. Agora cada jogador tem crédito finito de deslocamento horizontal e vertical, reabastecido por tempo monotônico Instant e limitado para tolerar jitter. Nenhum pacote cria crédito novo. A avaliação usa a posição final após listeners; cancelamento não concede movimento.

```toml
[gameplay]
horizontal_speed = 24.0 # Blocos/s: permite o voo criativo, sem física survival.
vertical_speed = 80.0 # Inclui queda; não é simulação de gravidade no servidor.
movement_burst_ms = 250
block_actions_per_second = 20.0
block_action_burst = 8
```

Arquivos antigos sem a tabela recebem esses padrões. Valores não finitos, negativos e excessivos são recusados pelo loader. Crédito horizontal padrão: 6 blocos; vertical: 20. Longo tempo ocioso nunca acumula crédito infinito. Limites não são promessa de anti-cheat completo.

AABB usa largura 0,6 e altura 1,8 com tolerância de contato 0,001. O percurso é amostrado com incremento de até 0,25 bloco por eixo, até 512 passos; subida/queda também pode usar caminho por eixos inteiramente livre. Blocos não-air são tratados como cubos sólidos no conjunto atual. Teleporte distante, parede atravessada e chunk ausente continuam recusados. Slabs, escadas, líquidos e colisores especiais não estão implementados.

Pacote MovePlayer modo 1/2 coincidente é tratado como confirmação no servidor, ainda sem captura original que comprove essa variante; só é aceito perto (0,05 bloco) da posição já autoritativa e não a altera. Não dispara novo teleporte. Correções repetidas têm intervalo mínimo de 100 ms para evitar tempestade de respostas; a posição recusada permanece recusada durante esse intervalo.

## Blocos e partículas

StartBreak é aviso validado por alcance/chunk, e RemoveBlock confirma a mutação. Só a mutação consome crédito de ação. Colocação compara a AABB real com o volume do bloco; recusas por sobreposição/quota restauram o bloco autoritativo no cliente. Alcance e catálogo continuam validados. O [catálogo](ITEMS.md) agora anuncia 573 variantes históricas, com pilhas e armadura por slot. Blocos simples e variantes têm colocação; itens sem mecânica não viram blocos por truncamento de ID e recebem aviso/restauração. Todas as mecânicas de itens continuam PARTIAL, sem crafting/inventário survival.

Quebra transmite UpdateBlock + LevelEvent 2001 em um único batch pequeno (menos de 64 bytes antes de comprimir), evitando ACKs separados e mantendo a ordem. A compactação desse payload fixo é limitada; chunks continuam no worker. Somente observadores que receberam o chunk recebem mudanças. Streaming recebe atualização sem partículas; spawned recebe ambos. Cancelamento/air/bedrock não emitem efeito de quebra.

NACK agora antecipa até duas retransmissões de cada datagrama, espaçadas em 50 ms. Sem NACK, o timeout continua 500 ms, com até oito retries. NACK duplicado não adianta o prazo nem amplia a janela. O transporte continua reliable ordered; não muda o canal ou usa protocolo Bedrock moderno. A seleção Tokio deixa de priorizar comandos sobre a entrada UDP de forma fixa.

## Diagnóstico e limites

GET /metrics expõe aetheris_movement_corrections_total, aetheris_block_corrections_total e aetheris_rate_limited_packets_total. Sem labels arbitrários. Correções por cancelamento legítimo também contam. Cota de datagramas por IP continua ativa; NAT/Docker podem agregar jogadores. Aumentar um limite só é justificado por observação e capacidade do host, não remove as verificações de conteúdo.

O diagnóstico sanitizado registra movement_mode, sem posição/rotação. O novo cliente Python emite NACK e só entrega reliable ordered em ordem, para que perda não pareça latência baixa de um evento que deveria estar bloqueado.

```bash
source scripts/dev-env.sh
python3 scripts/gameplay_latency.py --verify
python3 scripts/gameplay_latency.py --samples 12
```

Ensaio: um cliente sintético, relay UDP loopback, uma perda de datagrama do servidor, caminhada/voo agrupados, colocação e quebra. Limite por IP 500 para isolar o algoritmo da cota. Os resultados não medem Wi-Fi/iPhone, quatro jogadores, densidade ou pico de carga. Repetir no Windows/iPhone após a atualização, mantendo o mundo e legacy_local.
