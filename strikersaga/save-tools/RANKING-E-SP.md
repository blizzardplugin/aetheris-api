# Contadores da carreira, perfil publicado e SP

## Confirmação vigente — 21/10/2026

O usuário confirmou que `downloads/StrikerSaga-g3000-j1866-a852-sp.sssave`
funcionou no iPhone, **inclusive a atualização do perfil/ranking**. Esta
confirmação é posterior à investigação e ao relatório de geração abaixo.
A atualização remota dessa cópia não deve continuar marcada como teste pendente.
O [registro da confirmação](downloads/StrikerSaga-g3000-j1866-a852-sp-device-confirmation.json)
identifica o arquivo e distingue o retorno do aparelho das verificações offline.

Não foram obtidos logs do backend nem uma exportação posterior ao teste.
A confirmação não estabelece teto de SP, estabilidade prolongada ou regras de
aceitação para outras cópias/eventos competitivos. O save continua sendo uma
adaptação do mundo V2 para o formato legado V1, sem migração V2 integral.

## Retorno anterior, preservado como histórico

A revisão anterior com gols 3000 / nível 200 mostrou esses números dentro da
carreira, enquanto a tela pública “Carreira do jogador” ainda exibia nível 11,
25 gols, 6 assistências e 17 jogos da cópia Santa Cruz. Naquele teste, eram
116 pontos de gol com outra carreira Botafogo de 91 gols. Esse foi o motivo da
investigação; não descreve o resultado mais recente da cópia G3000/J1866/A852/SP.

## Cópia atual confirmada

`downloads/StrikerSaga-g3000-j1866-a852-sp.sssave` contém:

- `careerGoals` e `seasonGoals`: 3000, como na cópia anterior.
- `careerGoalPoints`: 3000.0; antes continuava em 25.0.
- `careerMatches` e `seasonMatches`: 1866.
- `careerAssists` e `seasonAssists`: 852.
- `seasonDifficulty`: normal = 1866, coerente com o contador da temporada editado.
- `progression.skillPoints`: 2147483647.
- Nível 200, overall 100 e os 15 atributos em 100, já presentes.

Só a linha `player_box/current_player` muda. Mundo, resultados, histórico,
dinheiro, identidade, caches, habilidades desbloqueadas e autenticação são
idênticos. O arquivo parte do mesmo snapshot usado anteriormente; não incorpora
o progresso jogado depois no telefone. O relatório JSON ao lado registra hashes,
campos e limitações na data da geração. O usuário confirmou posteriormente
o funcionamento no dispositivo, inclusive a atualização do perfil/ranking.
O relatório original permanece inalterado como registro histórico.

SP é lido por `PlayerMapper.fromMap` como inteiro, sem clamp específico de SP
identificado nesse caminho. 2147483647 é o limite positivo de int32 adotado
pelo editor, **não um teto máximo demonstrado do jogo**. O runtime Dart usa
inteiros maiores; não há motivo para chamá-lo de “SP infinito”. O usuário
confirmou o funcionamento da cópia; o comportamento ao gastar esse saldo,
sua persistência prolongada e o teto real do jogo não foram estabelecidos.

## O que a análise demonstra sobre o ranking

Alvo: App 1.2.55/build 1026, SHA-256
`e0b43de7bbfd0ba505ec43a8cd2a13802d477d2cabe368e6975f18af889d3638`.
Referências conferidas estaticamente:

| Caminho | Endereço | Constatação |
| --- | --- | --- |
| `LocalDataSource.getCareerSyncDataForSlot` | `0x292714` | Lê o perfil do espaço; transações pendentes podem impedir leitura |
| `CareerSyncSource.load` | `0x28a76c` | Combina espaços legados e cartões V2; tem falhas para conflito/duplicação de identidade |
| `ServerEntitlementService._syncCareerSummaryBatch` | `0x273fb4` | Monta resumo com gols, pontos, assistências, jogos, overall e nível; usa revisão/fingerprint e chama `syncCareerSummary` |
| `GoalLeaderboardService.loadPlayerProfile` | `0xe3eca0` | Carrega a tela pública com `getGoalLeaderboardPlayerProfile` |
| `GoalLeaderboardService._performFlush` | `0x3c23cc` | Eventos de partidas seguem outro fluxo, `recordGoalMatch` |
| `ServerEntitlementService.synchronizeAfterResume` | chamada em `0x299d1c` | Retomar o app pode executar sincronização de resumos |
| `PlayerMapper.fromMap` | `0x34300` | Lê SP como inteiro; campo observado em `0x348d4` |

A primeira ferramenta preservava `careerGoalPoints` por escolha de escopo.
Isso deixou o contador ponderado em 25 apesar dos 3000 gols. O novo arquivo
agora também edita esse campo. Essa divergência explica um dado local omitido,
mas **não demonstra a causa única do perfil remoto desatualizado**: o nível
também ficou antigo no perfil público.

A sincronização de resumo e a contabilização competitiva de eventos são fluxos
distintos. O código do backend e seus logs não estão neste repositório. Não
foram estabelecidos os limites gerais do backend ou se seus rankings reutilizam
o resumo ou somente eventos aceitos. A atualização do perfil/ranking desta
cópia foi confirmada posteriormente pelo usuário; isso não garante a mesma
aceitação para outra edição ou comprova eventos competitivos. Nenhum evento ou recibo
de partida foi criado, nenhum endpoint remoto foi chamado por estas ferramentas
e não foi alterada a identidade da carreira para provocar recontagem.

## Novo clone Benfica e posição semanal

**Pedido posterior:** uma nova cópia Benfica aplica 6620 gols, 1153 jogos,
1225 assistências e `careerGoalPoints=19440.0`, mantendo nível 38. A edição
corresponde ao contador local da carreira: não é uma atribuição direta do total
remoto da conta, do valor semanal ou da posição no ranking. A nova revisão
ainda precisa de teste no iPhone e preserva o ID local do Benfica.

A confirmação acima não foi estendida à nova cópia Benfica. Ela tem outro ID
local e, na revisão anterior, os totais 1224 gols / 721 jogos / 322 assistências. O usuário confirmou
posteriormente importação em espaço vazio e abertura como Benfica/nível 38,
mas o perfil online continuou exibindo apenas Botafogo e Real Madrid.
A exportação posterior do espaço 3 foi recebida e confirmou todas as seis
tabelas idênticas às importadas, inclusive o ID novo e timestamps. O usuário
também confirmou partida online e atualização do perfil, sem uma entrada Benfica.
Isso não demonstra submissão/aceitação nem fusão no backend. A separação online
continua pendente. O [comparativo](downloads/StrikerSaga-Benfica-nivel38-post-import-comparison.json)
registra os hashes e limites da análise. É necessária uma referência sem edição
de carreira criada pelo jogo para comparar seus dados legítimos de identidade;
não basta trocar novamente o ID do clone. Top 1 semanal não foi
definido: não é um campo de posição demonstrado no pacote legado. O usuário
esclareceu o pedido posterior como **1024 gols/pontos semanais**, mantendo os
1224 gols da carreira; a alteração semanal ainda não foi aplicada. Veja
[NOVA-CARREIRA-BENFICA.md](NOVA-CARREIRA-BENFICA.md).

## Procedimento de conferência para novas cópias

A cópia atual já foi testada com sucesso. Para revisões futuras:

1. Preserve o save confirmado e importe a nova cópia em um espaço de teste.
2. Abra a carreira e confira gols, jogos, assistências, nível e SP localmente.
3. Com internet, feche e reabra o aplicativo e entre nessa carreira. Isso dá
   oportunidade ao fluxo normal de inicialização/retomada de sincronizar.
4. Abra a tela pública e toque no botão de atualizar no canto superior direito.
5. Se ainda permanecer antigo, registre quais campos mudaram. Um `.sssave`
   exportado dessa cópia depois do teste confirma os valores persistidos; não
   fornece necessariamente logs do servidor.

Se uma revisão futura apresentar dados locais corretos e remotos antigos,
investigue a sincronização/aceitação daquela revisão. Não atribua automaticamente
a novas cópias a confirmação obtida para o arquivo atual.

## Reprodução

```sh
python3 strikersaga/save-tools/set_career_stats.py \
  strikersaga/save-tools/downloads/StrikerSaga-overall100-gols3000-nivel200.sssave \
  nova-copia.sssave --report nova-copia.json \
  --goals 3000 --level 200 --matches 1866 --assists 852 \
  --skill-points 2147483647 --goal-points 3000
```

Foram conferidos os valores exatos, todos os registros de mundo e resultados
idênticos, a reprodução byte a byte da cópia anterior com os argumentos antigos,
e a rejeição de entradas fora dos limites. Os 11 testes existentes do formato
e mundo também passaram. Nenhuma dessas verificações executa o backend ou o app.
