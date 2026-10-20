# Striker Saga — tentativa de save overall 100

[Baixar o arquivo .sssave](StrikerSaga-overall100-experimental.sssave?raw=true)

[Baixar ZIP com o save, instruções e relatório](StrikerSaga-overall100-experimental.zip?raw=true)

O repositório é privado: entre na conta do GitHub com acesso a ele para baixar.
Na página do arquivo, use **Download raw file** se o navegador não iniciar o
download automaticamente.

## Testar no iPhone

1. Salve o `.sssave` no app **Arquivos**. Se baixar o ZIP, extraia primeiro.
2. No Striker Saga, abra **Exportar / importar save → Importar save**.
3. Selecione `StrikerSaga-overall100-experimental.sssave`.
4. Se o jogo reconhecer o arquivo, escolha um **espaço vazio**.
5. Abra a carreira importada e confira os atributos. Preserve a original.

O pacote contém os 439 registros de jornada disponíveis, com os 15 atributos
em 100. O envelope GZIP/JSON, SHA-256 e a correspondência dos registros foram
verificados localmente. Cinco testes do conversor passaram.

**Ainda é experimental.** A importação e a abertura da carreira no iPhone não
foram testadas. O mundo em `v2_state.sqlite` não foi convertido para o sistema
legado; o vínculo do jogador com um clube V2 pode impedir o funcionamento.
O arquivo não representa uma restauração integral do mundo V2.

Se houver erro, registre o texto e a etapa: selecionar o arquivo, confirmar a
importação ou abrir a carreira. O [relatório](StrikerSaga-overall100-experimental-report.json)
documenta as verificações e os pontos ainda não demonstrados.

Este save pessoal foi publicado aqui por solicitação expressa do usuário.
