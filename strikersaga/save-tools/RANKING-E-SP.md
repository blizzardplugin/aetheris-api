# Contadores da carreira, perfil publicado e SP

## Retorno do usuário

A revisão com gols 3000 / nível 200 mostrou esses números dentro da carreira.
Na tela pública “Carreira do jogador”, continuaram aparecendo os dados anteriores
da cópia Santa Cruz: nível 11, 25 gols, 6 assistências e 17 jogos. O total exibido
era 116 pontos de gol, com outra carreira Botafogo de 91 gols. Isso demonstra
que a importação local funciona e que o perfil remoto ainda não refletiu a
edição. Não foi obtido um log da sincronização do dispositivo.

## Nova cópia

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
campos e limitações. A nova cópia ainda precisa ser testada no dispositivo.

SP é lido por `PlayerMapper.fromMap` como inteiro, sem clamp específico de SP
identificado nesse caminho. 2147483647 é o limite positivo de int32 adotado
pelo editor, **não um teto máximo demonstrado do jogo**. O runtime Dart usa
inteiros maiores; não há motivo para chamá-lo de “SP infinito”. A usabilidade
e a persistência desse saldo ainda dependem de teste no jogo.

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
foi demonstrado se o backend aceita uma alteração importada, quais limites
aplica, nem se seus rankings reutilizam o resumo ou somente eventos aceitos.
Editar o save **não garante** alterar o ranking online. Nenhum evento ou recibo
de partida foi criado, nenhum endpoint remoto foi chamado por estas ferramentas
e não foi alterada a identidade da carreira para provocar recontagem.

## Teste no iPhone

1. Preserve o save que já abre e importe esta nova cópia em um espaço de teste.
2. Abra a carreira e confira gols, jogos, assistências, nível e SP localmente.
3. Com internet, feche e reabra o aplicativo e entre nessa carreira. Isso dá
   oportunidade ao fluxo normal de inicialização/retomada de sincronizar.
4. Abra a tela pública e toque no botão de atualizar no canto superior direito.
5. Se ainda permanecer antigo, registre quais campos mudaram. Um `.sssave`
   exportado dessa cópia depois do teste confirma os valores persistidos; não
   fornece necessariamente logs do servidor.

Se os dados estiverem corretos localmente e antigos remotamente, o ponto ainda
não verificado é a sincronização/aceitação pelo backend. Não chamar a próxima
revisão de “ranking corrigido” sem confirmar essa etapa no dispositivo.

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
