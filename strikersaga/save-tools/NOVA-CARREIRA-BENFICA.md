# Cópia Benfica — nova identidade local, experimental V1

Pedido recebido em 21/10/2026: tentar uma cópia V2, escolher um clube europeu,
separar a carreira da anterior, usar 1224 gols / 721 jogos / 322 assistências,
maximizar atributos/desbloqueios e obter top 1 semanal.

## Revisão atual — nível 38

[Save experimental Benfica, nível 38](downloads/StrikerSaga-Benfica-g1224-j721-a322-nivel38-V1-experimental.sssave)
([relatório](downloads/StrikerSaga-Benfica-g1224-j721-a322-nivel38-V1-experimental-report.json),
[ZIP para iPhone](downloads/StrikerSaga-Benfica-g1224-j721-a322-nivel38-V1-experimental.zip)).

- SL Benfica, Liga Portugal, com clube, contrato e liga selecionada consistentes.
- ID local novo; nenhuma referência ao ID da carreira de origem permanece no pacote.
- 1224 gols e pontos de gol, 721 jogos, 322 assistências; os mesmos contadores
  foram aplicados à temporada. Não representam 721 novos resultados de partidas.
- Os 15 atributos em 100, forma/moral 100, fadiga 0 e lesões/suspensão zeradas.
- **Nível 38**, conforme a instrução posterior do usuário; XP atual zero e
  XP necessário 50552 pela curva já identificada. SP 2147483647.
- Reputação nas cinco categorias em 100 e saldo 2147483647, usando o limite
  do editor; não é teto comprovado do jogo.

A primeira cópia Benfica de nível 200 foi preservada com nome e relatório
originais. A revisão de nível 38 usa outro nome e outro ID local. O pedido
posterior de valor semanal 1024 está registrado, sem aplicação no ranking:
o usuário esclareceu **1024 gols/pontos semanais**. Não há campo semanal
autoritativo identificado no formato exportado; pontos de gol da carreira
permanecem 1224. O [registro posterior do pedido](downloads/StrikerSaga-Benfica-nivel38-pedido-semanal1024.json)
complementa a nota histórica de interpretação pendente no relatório de geração.

A base é a cópia G3000/J1866/A852/SP confirmada pelo usuário. Nenhum save anterior
foi sobrescrito; o novo pacote não incorpora progresso posterior do telefone.
Nova identidade local não cria outra conta nem comprova independência no backend.
Importação, abertura e tratamento como outra carreira precisam de teste no iPhone.

## Separação e preservação

`clone_career.py` remove da nova cópia 401 entradas de recibos antigos de
partidas/V2 e caches de narrativas, memórias, rede social e empresário.
Recibos não são recriados sob o novo ID. O perfil de vida, aparência e seus
itens existentes permanecem; isso não concede todos os imóveis/veículos/cosméticos.
O contrato passa a apontar para o Benfica e não herda os objetivos do Santa Cruz.
Transferências pendentes são limpas. Mundo, chunks, clubes e placares continuam
idênticos aos da base; o estado selecionado passa à Liga Portugal, semana 1.
O calendário segue a adaptação V1 já existente, sem alegar uma carreira nativa V2.

## O que permanece pendente

**V2 integral:** o importador `.sssave` analisado usa as seis tabelas legadas.
O pacote não inclui `v2_state.sqlite`, o runtime V2 ou os assets que faltam.
`save_version=2` já existia e não identifica o motor V2. Não foram alterados rótulos
para simular a conversão. Veja [IMPORT-FORMAT.md](IMPORT-FORMAT.md) e a continuidade.
Não foi encontrada uma conversão V2 importável nos scripts existentes.

**Todas as habilidades/características:** o catálogo completo de IDs e as
regras de equipar características não estão disponíveis nos arquivos acessíveis.
A cópia preserva as seis habilidades e quatro personas válidas da origem,
com SP alto e o nível pedido pelo usuário. Não adiciona IDs inventados nem declara tudo desbloqueado.
Ainda é necessário conferir o catálogo do App 1.2.55/build 1026 antes dessa etapa.

**Top 1 semanal:** a posição é calculada pelo serviço online. O fluxo de eventos
`recordGoalMatch` é distinto do resumo da carreira; totais locais não comprovam
uma posição semanal. Nenhum endpoint remoto foi chamado ou evento/recibo fabricado.
A confirmação anterior do perfil/ranking pertence à cópia G3000, não a este clone.

## Arquivos de análise indisponíveis neste ambiente

O download da IPA na release privada retornou HTTP 404 pela conexão disponível.
O Drive oficial retornou bloqueio do proxy `Tunnel connection failed: 403 Forbidden`.
Foi salvo um rascunho de configuração acrescentando `drive.google.com` e
`drive.usercontent.google.com`; ele exige aplicação/publicação nas configurações
do ambiente e ainda não comprova acesso liberado. Nenhum mirror ou desvio do proxy
foi usado. O material e os hashes de análise anteriores estão na continuidade.
Não é necessário baixar tudo novamente se outro ambiente já tiver o App e os
metadados verificados; esses arquivos não foram encontrados localmente nesta cópia.

## Reproduzir em outro arquivo

```sh
python3 strikersaga/save-tools/clone_career.py \
  strikersaga/save-tools/downloads/StrikerSaga-g3000-j1866-a852-sp.sssave \
  nova-copia-Benfica.sssave --report nova-copia-Benfica.json \
  --team 'SL Benfica' --goals 1224 --matches 721 --assists 322 --level 38
python3 -m unittest discover -s strikersaga/save-tools -p 'test_*.py' -v
```

O ID novo é gerado no formato decimal da origem; `--new-id` permite fixá-lo
para reprodução, exigindo valor diferente do original. Saídas existentes e
caminhos que coincidam com a entrada são recusados. 17 testes passaram,
incluindo coerência de clube/liga/contrato, isolamento de identidade, preservação
dos chunks e da origem, remoção de recibos e recusas de sobreposição e XP coerente para o nível 38.

No iPhone: salve o `.sssave` no app Arquivos, importe em um espaço vazio e
confira clube, liga, atributos e contadores. Preserve os espaços da carreira
original e da cópia G3000 confirmada. Não há teste de dispositivo deste clone ainda.
