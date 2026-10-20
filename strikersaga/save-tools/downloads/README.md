# Striker Saga — revisão 2 do save overall 100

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
passaram. **A revisão 2 ainda não foi importada nem aberta no iPhone.**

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
