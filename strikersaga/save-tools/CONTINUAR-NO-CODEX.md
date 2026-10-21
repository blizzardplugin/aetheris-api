# Continuidade: Striker Saga, save overall 100

## Objetivo e situação real

**Atualização mais recente:** o usuário confirmou 3000 gols e nível 200 dentro
da carreira importada, mas o perfil público continuou em 25 gols/nível 11.
A nova cópia `downloads/StrikerSaga-g3000-j1866-a852-sp.sssave` acrescenta
1866 jogos, 852 assistências, SP 2147483647 e careerGoalPoints 3000. Leia
[RANKING-E-SP.md](RANKING-E-SP.md) antes de investigar a sincronização: o perfil
remoto e os eventos competitivos têm caminhos distintos; a aceitação no ranking
online não foi verificada. SP usa o limite int32 do editor, sem teto do jogo
comprovado. Esta nova cópia ainda aguarda teste no iPhone.

O usuário quer jogar uma cópia de sua carreira com overall 100 e todos os 15
atributos em 100. Usa somente iPhone, iOS 26, e conhece ESign, mas o trabalho
atual é com arquivos de carreira importados pelo próprio jogo. Não precisa
instalar uma dylib para testar o save.

Repositório: `blizzardplugin/aetheris-api`, branch `main`, privado. A nova conta
precisa ter acesso ao repositório. Não refaça o onboarding ou altere o servidor
Aetheris, os painéis iOS e outros projetos deste repositório.

**Confirmado pelo usuário no dispositivo:**

- A primeira versão `.sssave` importa e mostra overall 100.
- Ela aparece como V1 e falha ao abrir a carreira.
- A mensagem é “Não foi possível abrir a carreira. Tente novamente.”
- “Obter suporte” não mostrou nenhum detalhe. Isso já foi perguntado.
- Na imagem, o espaço 1 contém a carreira original V2, agora no Botafogo,
  overall 72, temporada 2. O espaço 2 contém a cópia V1, Santa Cruz, overall 100.
  O espaço 3 está vazio.

**Retorno posterior:** após testar a revisão 2, o usuário disse “foiii” e pediu
3.000 gols e nível máximo. A abertura da revisão 2 passa a ser confirmada pelo
usuário; não há ainda confirmação de partidas subsequentes ou de estabilidade
prolongada. O relatório original da revisão 2 registra o estado anterior a esse
retorno e foi preservado.

**Revisão 2:** acrescenta o mundo doméstico que faltava, e o usuário confirmou
que funcionou no iPhone. Isso não demonstra migração V2 integral ou funcionamento
completo de todas as competições.

**Nova cópia:** `downloads/StrikerSaga-overall100-gols3000-nivel200.sssave`,
gerada por `set_career_stats.py`, com relatório ao lado. Altera apenas cinco
campos do `current_player`: careerGoals/seasonGoals = 3000, level = 200,
levelXp = 0, levelXpRequired = 720674. Todos os demais registros e campos são
iguais aos da revisão 2. O usuário confirmou esses contadores dentro da carreira;
o perfil online permaneceu antigo. Esta é a cópia anterior à atualização de jogos/SP.

O limite 200 vem do clamp da curva `PlayerLevelCurve.requiredXpForLevel`,
endereço `0x3d994`. Constantes do pool PP+0xc6f8 e PP+0xc708 são doubles 1.6
e 75; fórmula `truncate(75 * clamp(level,1,200)^1.6)`, multiplicada por 2 para
nível >= 10. O nível 11 produz 6954, igual ao save original; 200 produz 720674.
O clamp limita a referência da curva; a progressão de partidas pode incrementar
o contador além disso. Não afirme que foi demonstrado um teto absoluto global.
Pontos de habilidade, marcos, placares, históricos, caches e careerGoalPoints
permanecem iguais. O jogo pode reconstruir contadores/caches; conferir no aparelho.

## O que baixar e onde trabalhar

- Save revisado: `downloads/StrikerSaga-overall100-revisao2.sssave`.
- ZIP para o iPhone: `downloads/StrikerSaga-overall100-revisao2.zip`.
- Relatório: `downloads/StrikerSaga-overall100-revisao2-report.json`.
- Primeira versão que reproduz a falha: `downloads/StrikerSaga-overall100-experimental.sssave`.
- Instruções do usuário: `downloads/README.md` e `downloads/LEIA-ME.txt`.
- Edição SQLite offline: `set_overall.py`.
- Formato/primeira conversão: `legacy_package.py` e `IMPORT-FORMAT.md`.
- Reconstrução doméstica: `legacy_world.py`.
- Testes: `test_legacy_package.py` e `test_legacy_world.py`.

Os arquivos pessoais foram publicados mediante solicitação expressa do usuário,
com a privacidade do repositório conferida. O original do backup não foi
sobrescrito. A publicação de revisões e deste direcionamento também foi pedida.

## Entradas para reprodução em outro ambiente

Backup original fornecido pelo usuário:

https://drive.google.com/file/d/1r2Md4cXx0w8We0jh2cHQi-V8tm3eHW1H/view

Download oficial do link público, sem tentar contornar restrições de rede:

```sh
curl -fL 'https://drive.google.com/uc?export=download&id=1r2Md4cXx0w8We0jh2cHQi-V8tm3eHW1H' -o carreira-original.zip
sha256sum carreira-original.zip
```

SHA-256 esperado do ZIP original:
`65cc676cd23d47ca1b96738c0477592874a1f418ade56630308c2c874e7caff3`.
Tamanho: 12.953.001 bytes. Se receber HTML ou hash diferente, pare e diagnostique
o download; não edite o arquivo como se fosse o backup verificado.

```sh
python3 strikersaga/save-tools/set_overall.py carreira-original.zip \
  carreira-overall100-support.zip --report edicao.json
python3 strikersaga/save-tools/legacy_world.py \
  strikersaga/save-tools/downloads/StrikerSaga-overall100-experimental.sssave \
  carreira-overall100-support.zip carreira-revisao2.sssave --report revisao2.json
python3 -m unittest discover -s strikersaga/save-tools -p 'test_legacy*.py'
```

Use caminhos de saída novos. As ferramentas recusam sobrescritas. O hash de
um SQLite recriado pode variar conforme a versão SQLite; confira a equivalência
dos dados, além do checksum do artefato específico publicado.

Essa entrada é uma fotografia anterior à carreira atual da imagem: o backup
contém Santa Cruz/temporada 1/overall 65, não o Botafogo/temporada 2/overall 72.
Não apresente a revisão como atualização automática do progresso mais recente.

## Conteúdo do backup

Formato `strikersaga.v2.support-export`, versão 1, `restorable:false`.

- `v2_state.sqlite`: estado do mundo, 134 tabelas, cerca de 50 MB.
- `journey.sqlite` e `journey.sqlite-wal`: 439 registros de jornada.
- `manifest.json`, `diagnostics.json`, `presentation/active.json`, `card_map.json`.
- Falta `presentation/pack.zip`, listado no manifesto original com 37.997.570 bytes.

Leia o banco de jornada com seu WAL. Não use `immutable=1`, pois ignora registros
confirmados do WAL. A edição consolida esses registros no banco de saída e
remove o WAL antigo para não reaplicá-lo sobre dados modificados.

O jogador controlado é identificado por `career_journey_character.player_id`,
confirmado contra `meta.playerCharacter.playerId`. Não escolha por nome apenas.
A cópia de jornada usa id de perfil em string, diferente do id inteiro do mundo.
O vínculo foi confirmado pelo nome, pelos 15 atributos e pelo nível.

Apesar de `sourceSlot=1`, as chaves do banco de jornada usam `save_slot_4:`.
Isso é normalizado na exportação legada; não transporte esse prefixo diretamente
para um espaço V1 do usuário.

## Overall e formato legado já recuperados

O mundo usa `players.quality` na escala 0–10000; overall 100 corresponde a
10000. A tabela possui CHECK máximo 10000. Atributos individuais usam 0–100,
com soma 1500 para os 15 atributos no máximo. Foram atualizados o personagem,
as habilidades correntes na escala 0–10000 e sua cópia de jornada. O potencial
foi elevado a pelo menos 10000 e as revisões relevantes incrementadas. Os
gatilhos e as restrições SQLite permanecem ativos.

`.sssave` é GZIP contendo JSON com `format="striker-saga-career"`, versão 3,
SHA-256 hexadecimal e `payload` como string JSON. O payload contém `metadata`
e `tables`. O checksum cobre os bytes UTF-8 exatos da string, não um objeto
reformatado depois. O importador aceita versões 1, 2 e 3.

O esquema legado possui seis tabelas, definidas em `legacy_package.SCHEMA`.
As chaves perdem o prefixo do espaço na exportação, e índices de espaço nos
registros ficam em zero. O importador os remapeia para o destino escolhido.
As versões `save_version` e `world_league_system_version` originais são 2 e
foram preservadas. Esse “world system version 2” não equivale ao motor V2.

## Falha e alteração da revisão 2

A primeira conversão continha os 439 registros de jornada, com as outras cinco
tabelas vazias. Isso explica por que o cartão importava sem um mundo jogável.
O código compilado de `LocalDataSource.getWorldLeagues` contém as falhas
`established_world_missing` e `legacy_world_unreadable` para essa situação.
O erro exato de execução no iPhone não foi obtido: a causa foi inferida a partir
dos dados ausentes, do carregador e da imagem, não de um stack trace.

A revisão 2 lê `meta.careerWorldScope.plan.editionBindings`, memberships,
clubes, jogadores, fixtures, results e contributions. Os nomes vêm de
`presentation/active.json`. A projeção resultante contém:

- 43 edições domésticas representadas por 38 ligas V1.
- 789 clubes com uma única inscrição doméstica cada.
- 13.271 partidas e todos os seus 2.663 resultados já registrados.
- 443 linhas de chunks, com índices contíguos e espaço normalizado em zero.
- Os 439 registros anteriores preservados byte a byte nos seus valores.
- 11 registros adicionais de manifesto e estado da liga selecionada.

Há cinco pares de edições Apertura/Clausura com inscrições sobrepostas:
42/44, 43/46, 48/56, 50/54 e 57/58. Foram combinados para evitar um clube em duas
ligas domésticas ao mesmo tempo. Isso adapta o formato; não conserva todas as
regras de classificação originais de campeonatos com etapas.

O armazenamento foi reconstruído conforme o leitor:

- `large_json_chunks`, coleção `world_leagues`, um objeto SimulatedLeague por
  `record_index`, começando em zero; strings JSON partidas em chunks contíguos.
- `league_box/world_manifest_v1` com `{"version":1,"ids":[...]}` na mesma ordem.
- Identidades de competição com `competitionSchemaVersion:1` e
  `competitionKind:"domesticLeague"`.
- Estado selecionado: teams, fixtures, season, currentWeek, seasonStartYear,
  calendarDay/Month/Year e playerLeagueId/Name.

Não substitua isso por um JSON enorme em uma única célula `world_leagues`:
o leitor possui mecanismos de limites de célula e quarentena. Uma alteração
apenas de rótulo V1 para V2 tampouco cria o banco, o runtime ou a propriedade
de cartão que faltam.

## Verificações e limites

Onze testes passaram: envelope/hash, alterações indevidas, tipos SQL, chaves de
espaço, versões e transações pendentes, chunks incompletos, manifesto diferente,
clubes ausentes/duplicados e tabelas incoerentes com resultados.

Uma conferência independente comparou o multiconjunto de partidas/placares
com o banco original, reconstruiu os chunks com SQLite `group_concat` em ordem
e comparou os 439 registros anteriores. Tudo correspondeu. Isso **não executou
o validador Dart original nem abriu o save no iPhone**.

Ainda não são restaurados integralmente: copas, seleções, tarefas do motor V2,
elencos exatos, finanças dos clubes e assets. Forças dos clubes usam médias dos
elencos; orçamento legado fica em zero e cores são neutras. O motor V1 possui
um calendário próprio e pode reagendar partidas. Não prometa equivalência V2.

## Próximos passos para a nova conta

1. Leia este documento e o relatório antes de mudar o código.
2. A revisão 2 funcionou e a cópia posterior mostrou gols 3000 / nível 200 dentro
   da carreira. Teste agora a cópia **G3000/J1866/A852/SP**, distinguindo os valores
   locais da sincronização e aceitação no perfil remoto.
   Não repita a pergunta sobre “Obter suporte” sem um método novo para extrair
   o erro. Não peça para apagar o espaço 1 original.
3. Se ainda falhar, investigue as próximas validações do carregador: manifesto,
   hidratação de chunks, `CareerIdentity.domesticLeague`, definição derivada,
   calendário e recuperação dos elencos. Verifique também o desligamento do
   contexto V2 ao alternar para um espaço legado.
4. Se for necessário novo dado do dispositivo, uma exportação V1 da revisão 2
   após a falha pode mostrar o que o jogo persistiu ou reparou durante a carga.
   Não afirme que ela conterá um log de erro; isso precisa ser conferido.
5. Preserve os arquivos anteriores e gere revisões com nomes novos. Rode os
   testes adequados e compare os resultados contra a entrada original.
6. Antes de publicar, sincronize `origin/main`; não force push. A publicação
   deve manter explícito o que foi testado no dispositivo e o que é inferência.

## Investigação da IPA, se necessária

Alvo analisado: Striker Saga 1.2.55, build 1026, Flutter/Dart AOT 3.13.2,
snapshot `0451907c2eaa8467e848c0067bfe8ed4`, arm64 iOS sem ponteiros comprimidos.
O binário `App` não foi alterado pela reparação prévia de frameworks Meta.

IPA reparada disponível na release privada:
https://github.com/blizzardplugin/aetheris-api/releases/tag/striker-saga-1.2.55-arm64-compat-v1

SHA da IPA: `c00f53d5a80317fcbff89b33149d9e69742acd82cd0ba367c9274dbf08a075cb`.
Extraia `Payload/Runner.app/Frameworks/App.framework/App`.
SHA desse Mach-O: `e0b43de7bbfd0ba505ec43a8cd2a13802d477d2cabe368e6975f18af889d3638`.
Não use offsets em outra versão sem derivá-los novamente.

Há um leitor de snapshot e instruções em [analysis/README.md](analysis/README.md).
Ele gera metadados locais e permite anotar assembly sem invocar funções Dart do
jogo. Não publique indiscriminadamente o pool inteiro de constantes do app.

Endereços relativos úteis neste `App`:

| Função | Endereço |
| --- | --- |
| `_SaveSlotsPageState._openSlot` | `0xf0dbb0` |
| `LeagueLoadOperation._performLoadLeague` | `0x419160` |
| `CareerLoadOperation._onLoadHub` | `0x48e37c` |
| `LocalDataSource.getWorldLeagues` | `0x19cb1c` |
| `LocalDataSource._reloadLargeJsonCache` | `0x1a7c30` |
| `LocalDataSource._writeChangedWorldLeagues` | `0x43d5c` |
| `LocalDataSource._writeLargeJsonCollection` | `0x47598` |
| `SimulatedLeague.fromMap` | `0x192320` |
| `SimulatedTeam.fromMap` | `0x1956f8` |
| `LeagueWeek.fromMap` | `0x192c44` |
| `LeagueFixture.fromMap` | `0x192ed8` |
| `LeagueTeam.fromMap` | `0x198ac0` |
| `readCompetitionKind` | `0x70404` |
| `deriveLegacyCareerDefinition` | `0x190ae0` |

## Mensagem para iniciar a outra sessão

> Continue o trabalho no repositório privado blizzardplugin/aetheris-api, main.
> Leia primeiro strikersaga/save-tools/CONTINUAR-NO-CODEX.md. A primeira versão
> importou overall 100, mas falhou ao abrir. A revisão 2 reconstruiu o mundo
> doméstico e o usuário confirmou que funcionou. Gols 3000 e nível 200 aparecem
> localmente, mas o perfil remoto ficou antigo. Leia também RANKING-E-SP.md;
> a cópia G3000/J1866/A852/SP aguarda teste, inclusive da sincronização remota.
> Preserve a carreira original e não confunda limites do editor com tetos do jogo.
