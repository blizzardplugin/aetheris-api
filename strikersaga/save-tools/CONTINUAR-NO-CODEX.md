# Continuidade: Striker Saga, save overall 100

## Pedido mais recente — Benfica G6620/J1153/A1225/P19440

O usuário pediu outra alteração de contadores. Foi criada uma nova cópia:
`downloads/StrikerSaga-Benfica-g6620-j1153-a1225-p19440-nivel38-V1-experimental.sssave`.
SHA-256: `d06aad36d08237e480b78ab691a7f43dd229262d0da49089b768d54c4a0ec0ec`;
123610 bytes. Há relatório e ZIP próprios, sem sobrescrever nenhum artefato anterior.

- 6620 gols, 1153 jogos, 1225 assistências e `careerGoalPoints=19440.0`.
- Os contadores da temporada acompanham os da carreira; dificuldade normal=1153.
- Preservados nível 38, SP 2147483647, os 15 atributos 100, Benfica e ID local.
- Somente oito campos do perfil mudaram; mundo, resultados, demais linhas,
  metadados e timestamps permanecem idênticos à base publicada.
- A base publicada foi usada após comprovar suas seis tabelas exatamente iguais
  às da exportação do espaço 3. Assim o validador restrito continua inalterado.

**Esta revisão ainda não foi testada no iPhone e não corrige a separação online.**
19440 altera o contador local da carreira, não define diretamente o total remoto
da conta ou a pontuação semanal. O pedido semanal 1024 continua sem aplicação.
A referência necessária para investigar identidade continua descrita abaixo.

## Retorno mais recente — Benfica abre, mas não aparece como terceira carreira online

O usuário confirmou que importou a cópia Benfica/nível 38 **em espaço vazio**
e que a carreira abre com Benfica e nível 38. A imagem do perfil online ainda
mostra duas carreiras (Botafogo e Real Madrid), sem uma entrada Benfica.
Ele relata que a cópia parece continuar vinculada à antiga carreira Santa Cruz.
Isso não prova por si só que houve fusão no backend: omissão/rejeição da
sincronização e agrupamento remoto continuam sem diagnóstico conclusivo.

O `.sssave` publicado em f44190b foi conferido contra o arquivo local e tem
ID de jogador diferente do original, Benfica, nível 38 e os contadores pedidos.
**Essa alteração do ID local não demonstrou separação online.** Não apresentar
a clonagem como uma nova carreira online já reconhecida.

Registro inicial: [retorno do dispositivo](downloads/StrikerSaga-Benfica-nivel38-device-feedback-identity.json).
**A exportação do espaço 3 já foi recebida e analisada.** Arquivo enviado:
`striker-saga-slot-3-1792543282665.sssave`, 133981 bytes, SHA-256
`4fc368a03086c1bc982ac7a5197e8ea90d0442758ee3e74c54dace96d6eabf98`.
As seis tabelas são exatamente iguais às do Benfica publicado, inclusive
timestamps: 49 entradas e 443 chunks. O jogo preservou o ID local novo,
nível 38 e os contadores 1224/721/322. Só os metadados mudaram: data de
exportação, versão `1.2.55+1026`, espaço de origem 3 e remoção do marcador
particular `worldProjection`. O validador restrito dos scripts não foi relaxado;
a comparação fez leitura do envelope/checksum sem editar o save.

O usuário também confirmou partida concluída com internet e atualização do
perfil, ainda sem Benfica. A relação temporal dessa partida com a exportação
não foi estabelecida; não afirmar que ele não jogou porque os registros são
idênticos. A ausência de `career_definition_v1` é compartilhada pela base G3000
com sincronização antes confirmada e, isoladamente, não explica a falha.
Veja o [comparativo posterior](downloads/StrikerSaga-Benfica-nivel38-post-import-comparison.json).

**Próxima evidência necessária:** exportação sem edição de uma carreira de
teste criada pelo próprio jogo, preferencialmente reconhecida como entrada
separada no perfil. Comparar identidade/definição legítimas antes de transplantar
os atributos pedidos. Não pedir novamente a exportação do mesmo Benfica nem
repetir a pergunta sobre espaço vazio, clube/nível ou partida online: respondidas.
Não gerar outra revisão trocando IDs/flags sem evidência nem pedir que o usuário
sobrescreva a carreira original ou a cópia G3000 confirmada. A exportação recebida
foi preservada fora do repositório, em análise local; nenhum novo save foi gerado.
Os relatórios de geração e ZIPs permanecem intactos como registros anteriores.

## Etapa anterior — cópia Benfica G1224 solicitada em 21/10/2026

O usuário pediu tentar V2 integral, clube europeu, carreira separada, 1224 gols,
721 jogos, 322 assistências, atributos/desbloqueios máximos e top 1 semanal.
Foi preparada uma **nova cópia experimental V1**, com ID local diferente,
SL Benfica/Liga Portugal, os contadores pedidos, atributos 100, **nível 38** (instrução posterior),
SP e saldo 2147483647. A origem e os saves anteriores permanecem intactos.

Leia [NOVA-CARREIRA-BENFICA.md](NOVA-CARREIRA-BENFICA.md) antes de continuar.
Arquivo atual: `downloads/StrikerSaga-Benfica-g1224-j721-a322-nivel38-V1-experimental.sssave`.
A primeira cópia Benfica de nível 200 foi preservada. O pedido semanal 1024
é **1024 gols/pontos semanais**, conforme esclarecido pelo usuário, e ainda
não foi aplicado: não há campo autoritativo de ranking semanal identificado
no `.sssave`. A carreira permanece com 1224 gols/pontos de gol.
O teste posterior confirmou abertura como Benfica/nível 38 em espaço vazio,
mas não a separação online (veja o retorno acima). Sua geração remove recibos/caches
ligados à identidade antiga, sem reemitir eventos. Os chunks e placares do mundo
são preservados; a liga selecionada passa a Portugal. 17 testes passaram.

Pendências explícitas: não há conversão V2 importável nos scripts existentes;
o catálogo completo de habilidades/personas ainda precisa ser conferido;
top 1 semanal é controlado pelo serviço online e não foi definido no arquivo.
A cópia preserva os desbloqueios conhecidos, sem alegar tudo liberado. Acesso à
IPA privada retornou 404, e o Drive foi bloqueado pelo proxy. Foi salvo rascunho
para os dois domínios oficiais do Drive, ainda dependente de aplicação nas
configurações do ambiente. Essa etapa não altera a confirmação da base abaixo.

Publicação desta etapa autorizada pelo usuário: somente `strikersaga/save-tools`,
em `main`, após conferir `origin/main`; preservar os saves anteriores e não usar
force push. V2 integral, desbloqueios completos e pontos semanais continuam pendentes.

## Objetivo e situação real

**Atualização mais recente — confirmação recebida em 21/10/2026:** o usuário
confirmou que `downloads/StrikerSaga-g3000-j1866-a852-sp.sssave` funcionou no
iPhone, **inclusive a atualização do perfil/ranking**. Esse retorno é posterior
às notas de teste remoto pendente e prevalece sobre elas. Não reabrir a
investigação da sincronização como se essa cópia ainda não tivesse sido testada.

Estado da cópia confirmada:

- Overall 100 e todos os 15 atributos em 100.
- Nível 200; 3.000 gols e 3.000 pontos de gol.
- 1.866 jogos; 852 assistências; SP 2.147.483.647.
- SHA-256: `d2d774379131ffb7d9d90e803441e70dc8f737f049ad2ec8451ffea343b31886`.

Leia [RANKING-E-SP.md](RANKING-E-SP.md) e o
[registro posterior de confirmação](downloads/StrikerSaga-g3000-j1866-a852-sp-device-confirmation.json).
O relatório de geração original foi preservado: os campos de teste pendente
registram o momento da geração, antes do retorno do usuário. A confirmação é
relatada pelo usuário no aparelho; não houve execução do app ou inspeção de
logs do backend neste ambiente. Não demonstra estabilidade prolongada, um teto
real de SP ou migração V2 integral. A adaptação continua sendo do mundo V2 para V1.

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

**Cópia anterior:** `downloads/StrikerSaga-overall100-gols3000-nivel200.sssave`,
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
Nessa cópia anterior, pontos de habilidade, marcos, placares, históricos, caches
e careerGoalPoints permaneciam iguais. A cópia G3000/J1866/A852/SP posterior
altera também os campos descritos em RANKING-E-SP.md e já foi confirmada no aparelho.

## O que baixar e onde trabalhar

- Base confirmada atual: `downloads/StrikerSaga-g3000-j1866-a852-sp.sssave`.
- Relatório histórico da geração: `downloads/StrikerSaga-g3000-j1866-a852-sp-report.json`.
- Confirmação posterior: `downloads/StrikerSaga-g3000-j1866-a852-sp-device-confirmation.json`.
- Revisão 2 preservada: `downloads/StrikerSaga-overall100-revisao2.sssave`.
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
2. Use a cópia **G3000/J1866/A852/SP** como base já confirmada: funcionou no
   iPhone, inclusive a atualização do perfil/ranking. Para qualquer nova alteração,
   gere outra cópia com nome novo e registre seu teste separadamente.
   Não repita a pergunta sobre “Obter suporte” sem um método novo para extrair
   o erro. Não peça para apagar o espaço 1 original.
3. Se uma revisão futura regredir, investigue as validações do carregador: manifesto,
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

> Continue no repositório privado blizzardplugin/aetheris-api, branch main.
> Leia também NOVA-CARREIRA-BENFICA.md: há clone Benfica V1 experimental,
> ID local novo, 1224 gols/721 jogos/322 assistências e nível 38, ainda sem teste no aparelho.
> O usuário também pediu 1024 gols/pontos semanais; não foi aplicado no ranking.
> V2 integral, catálogo completo de desbloqueios e top 1 semanal não foram concluídos.
> Sincronize origin/main e leia CONTINUAR-NO-CODEX.md e RANKING-E-SP.md.
> A cópia StrikerSaga-g3000-j1866-a852-sp.sssave foi confirmada pelo usuário no
> iPhone, inclusive a atualização do perfil/ranking. Overall e 15 atributos 100,
> nível 200, 3000 gols/pontos de gol, 1866 jogos, 852 assistências e SP 2147483647.
> Essa confirmação é posterior aos relatórios de geração que indicam teste pendente.
> Preserve a carreira original e todos os saves; novas alterações exigem novas
> cópias. Não confunda o limite int32 do editor com o teto do jogo nem a adaptação
> V2 para V1 com migração integral. Não altere outros projetos do repositório.
