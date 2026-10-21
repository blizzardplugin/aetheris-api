# Striker Saga — saves de carreira

## Mais recente: gols, jogos, assistências e SP

[Baixar .sssave — G 3000 / J 1866 / A 852 / SP 2147483647](StrikerSaga-g3000-j1866-a852-sp.sssave?raw=true)

Mantém nível 200, overall e atributos em 100. Acrescenta os novos contadores e
altera também `careerGoalPoints` para 3000; esse campo continuava em 25 na
cópia anterior. O usuário confirmou 3000 gols e nível 200 dentro da carreira
anterior, enquanto o perfil online mostrava os dados antigos.

Importe a nova cópia em um espaço de teste, confira os valores na carreira e,
com internet, feche/reabra o jogo e atualize a tela pública pelo botão no canto
superior direito. **Ainda não foi demonstrado que o servidor aceitará os novos
valores no ranking.** A edição local e os eventos competitivos são fluxos distintos.
SP 2147483647 é o limite int32 escolhido pelo editor, sem teto do jogo comprovado.
Consulte a [investigação e os passos de teste](../RANKING-E-SP.md) e o
[relatório da nova cópia](StrikerSaga-g3000-j1866-a852-sp-report.json).

## Novo: 3.000 gols e nível 200

[Baixar .sssave — overall 100, gols 3000 e nível 200](StrikerSaga-overall100-gols3000-nivel200.sssave?raw=true)

O usuário confirmou que a revisão 2 funcionou no iPhone. Esta nova cópia parte
daquela revisão e altera somente os contadores de gols da carreira e da
temporada para 3.000, o nível para 200, XP atual para zero e XP necessário para
720.674. Overall e atributos continuam em 100; mundo e resultados são idênticos.
O nível 200 é o limite de referência da curva de XP identificada no aplicativo;
isso não comprova um limite absoluto em todos os modos de execução do jogo.

Importe pelo mesmo procedimento abaixo, usando o novo nome de arquivo e um
espaço de teste. O usuário confirmou esses contadores dentro da carreira. Ela representa
o progresso da revisão 2, sem incorporar partidas jogadas depois da importação.
O histórico de placares e os resumos antigos ficam preservados: o jogo pode
recalcular os contadores durante a partida. Consulte o
[relatório específico](StrikerSaga-overall100-gols3000-nivel200-report.json).

## Revisão 2 — abertura confirmada pelo usuário

[Baixar o arquivo .sssave — revisão 2](StrikerSaga-overall100-revisao2.sssave?raw=true)

[Baixar ZIP com o save, instruções e relatório](StrikerSaga-overall100-revisao2.zip?raw=true)

O repositório é privado: entre na conta do GitHub com acesso a ele para baixar.
Na página do arquivo, use **Download raw file** se o navegador não iniciar o
download automaticamente.

## Testar no iPhone

1. Salve o `.sssave` no app **Arquivos**. Se baixar o ZIP, extraia primeiro.
2. No Striker Saga, abra **Exportar / importar save → Importar save**.
3. Selecione `StrikerSaga-overall100-revisao2.sssave`.
4. Se o jogo reconhecer o arquivo, escolha um **espaço vazio** — o espaço 3 estava vazio na imagem enviada.
5. Feche e abra novamente o jogo, depois tente abrir a carreira importada.
6. Preserve a carreira V2 original do espaço 1.

O usuário confirmou que a primeira tentativa importou o jogador com overall
100, mas a carreira V1 não abriu. Ela não continha o mundo necessário para a
abertura. A revisão 2 acrescenta 38 ligas, 789 clubes, 13.271 partidas e o
manifesto de registros do mundo, preservando os 2.663 resultados dessas ligas
e os 439 registros de jornada anteriores. Os 15 atributos continuam em 100.

O envelope, o hash, os vínculos, as tabelas e a reconstrução SQL dos blocos foram
conferidos. As partidas foram comparadas com o banco original. Onze testes
passaram. **Depois da publicação, o usuário confirmou que a revisão 2 funcionou.**
O relatório original foi mantido como registro das verificações anteriores ao
retorno do dispositivo; sua indicação de teste pendente corresponde àquele momento.

Esta é uma adaptação doméstica para V1. Competições divididas em duas etapas
foram combinadas, e o calendário segue as regras do motor legado. Copas,
seleções, tarefas V2, elencos exatos, finanças dos clubes e os assets do pacote
não foram restaurados integralmente. Não é uma migração completa para V2.

Se houver erro, registre o texto e a etapa: selecionar o arquivo, confirmar a
importação ou abrir a carreira. O [relatório da revisão 2](StrikerSaga-overall100-revisao2-report.json)
documenta as verificações e os pontos ainda não demonstrados.

Este save pessoal foi publicado aqui por solicitação expressa do usuário.

Para continuar o desenvolvimento em outra conta, leia
[CONTINUAR-NO-CODEX.md](../CONTINUAR-NO-CODEX.md).

A [primeira tentativa](StrikerSaga-overall100-experimental.sssave) foi mantida
para reprodução do erro; sua falha ao abrir já foi confirmada no dispositivo.
