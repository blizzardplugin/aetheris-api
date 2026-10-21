# Edição offline de uma cópia de suporte V2

**Estado atual — 21/10/2026:** a cópia importável
`downloads/StrikerSaga-g3000-j1866-a852-sp.sssave` foi confirmada pelo usuário
no iPhone, inclusive a atualização do perfil/ranking. Leia
[CONTINUAR-NO-CODEX.md](CONTINUAR-NO-CODEX.md) antes de retomar. As seções
iniciais abaixo descrevem as etapas anteriores e seus formatos específicos.

Este utilitário coloca o personagem controlado em overall 100, com seus 15
atributos em 100. Ele trabalha com uma **cópia** de um ZIP de suporte V2 do
Striker Saga. **Não cria um `.sssave` importável e não implementa restauração V2.**

```sh
python3 strikersaga/save-tools/set_overall.py carreira-original.zip \
  carreira-overall100-support.zip --report relatorio.json
```

O editor verifica os checksums do manifesto e a integridade SQLite antes da
edição. Atualiza somente o personagem identificado pelo banco V2 e a cópia de
seus atributos no banco de jornada, exigindo correspondência única de nome,
atributos e nível. A qualidade usa a escala 0–10000, os atributos individuais
usam 0–100 e a soma dos 15 atributos passa a 1500. O potencial é elevado a pelo
menos 10000. As habilidades atuais na escala 0–10000 passam a 10000.

Os gatilhos, limites e chaves estrangeiras continuam ativos. As revisões dos
registros editados são incrementadas. O histórico, atributos iniciais,
compras, saldo, partidas, recompensas e metadados de integridade do jogo
permanecem preservados. O script não altera o app nem escreve em serviços de
ranking. Não há garantia de aceitação pela validação interna do jogo.

O WAL de jornada é lido com SQLite e consolidado no banco de saída, para não
reaplicar um WAL antigo sobre dados editados. O manifesto recebe os novos
checksums. Arquivos ausentes continuam ausentes e são identificados no
diagnóstico. O indicador `restorable` permanece `false`.

Na versão 1.2.55, as mensagens do próprio app distinguem o importador legado
`.sssave` do ZIP de suporte V2, que não é importável. Alterar a extensão não
converte esses formatos. A execução no iPhone e a aceitação dos dados editados
pelo motor do jogo não foram verificadas.

O original nunca é sobrescrito; saídas existentes são recusadas. Backups de
carreira podem conter dados pessoais; sua distribuição depende da autorização
de quem forneceu os dados. O pacote em `downloads/` foi incluído a pedido
expresso do usuário no repositório privado.

## Tentativa de conversão legada

`legacy_package.py` é uma segunda ferramenta, experimental, criada após a
investigação do importador compilado. Ela monta um pacote `.sssave` no formato
GZIP/JSON e SHA-256 recuperado da IPA. Consulte [IMPORT-FORMAT.md](IMPORT-FORMAT.md).

```sh
python3 strikersaga/save-tools/legacy_package.py carreira-overall100-support.zip \
  carreira-overall100-experimental.sssave --report tentativa.json
python3 -m unittest discover -s strikersaga/save-tools -p 'test_legacy_package.py'
```

A tentativa transfere os registros de jornada disponíveis, normalizando as
chaves do espaço de carreira. Não converte o mundo SQL V2 para o mundo legado.
No backup examinado, o jogador ainda referencia um clube V2; a aceitação desse
vínculo pelo mundo legado não está demonstrada. Não se deve apresentar a
validação Python como execução do importador Dart ou como teste no iPhone.

O uso experimental deve ocorrer em um espaço vazio, preservando a carreira
original. Se o importador recusar o pacote ou a carreira não abrir, esse
resultado precisa ser observado no dispositivo antes de afirmar compatibilidade.

O arquivo já gerado está em [downloads/](downloads/README.md), acompanhado das
instruções, relatório e checksums.

## Revisão da falha ao abrir

O teste do usuário confirmou a importação do perfil e overall 100, mas a
carreira não abriu. `legacy_world.py` acrescenta uma projeção das competições
domésticas em registros `large_json_chunks/world_leagues`, com o manifesto
`world_manifest_v1`, estado da liga do jogador, clubes, partidas e resultados.

```sh
python3 strikersaga/save-tools/legacy_world.py \
  strikersaga/save-tools/downloads/StrikerSaga-overall100-experimental.sssave \
  carreira-overall100-support.zip carreira-revisao2.sssave --report revisao2.json
python3 -m unittest discover -s strikersaga/save-tools -p 'test_legacy*.py'
```

A projeção combina edições domésticas com inscrições sobrepostas, conserva
os placares e recalcula tabelas consistentes com esses jogos. O motor V1 pode
reagendar o calendário. Copas e o estado integral do motor V2 continuam fora
do conversor. O usuário confirmou posteriormente que a revisão 2 funcionou.

## Edição dos contadores após a revisão 2

Uma nova cópia pode ser gerada alterando somente o perfil, sem reconstruir o mundo:

```sh
python3 strikersaga/save-tools/set_career_stats.py \
  strikersaga/save-tools/downloads/StrikerSaga-overall100-revisao2.sssave \
  nova-carreira.sssave --report nova-carreira.json --goals 3000 --level 200
```

O nível 200 é a referência superior da curva de XP de 1.2.55/build 1026.
O script mantém os resultados e as outras linhas iguais e valida o novo pacote.
Os contadores alterados não reescrevem partidas antigas; sua persistência após
o jogo recalculá-los ainda precisa ser verificada no iPhone.

O teste de uma cópia anterior confirmou os contadores locais, mas mostrou o
perfil online antigo. A cópia G3000/J1866/A852/SP posterior foi confirmada pelo
usuário, inclusive a atualização do perfil/ranking. A ferramenta aceita
`--matches`, `--assists`, `--skill-points` e `--goal-points`. Leia
[RANKING-E-SP.md](RANKING-E-SP.md) para distinguir esses retornos e os fluxos de
resumo/eventos. Essa confirmação não estabelece limites gerais do backend ou
um teto real de SP, nem se estende automaticamente a novas cópias.

Para outra conta ou sessão do Codex, comece pelo
[documento de continuidade](CONTINUAR-NO-CODEX.md).

## Clone experimental em outro clube

`clone_career.py` prepara uma cópia com outro ID local, clube/contrato/liga
coerentes e os contadores desejados, removendo recibos e caches da carreira
anterior. O mundo e os resultados são preservados. A cópia Benfica ainda é
V1 e precisa de teste no iPhone. [Escopo, reprodução e pendências](NOVA-CARREIRA-BENFICA.md).
