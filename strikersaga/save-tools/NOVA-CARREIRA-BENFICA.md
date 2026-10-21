# Cópia Benfica — nova identidade local, experimental V1

Pedido recebido em 21/10/2026: tentar uma cópia V2, escolher um clube europeu,
separar a carreira da anterior, usar 1224 gols / 721 jogos / 322 assistências,
maximizar atributos/desbloqueios e obter top 1 semanal.

## Revisão mais recente — 6620 gols, 1153 jogos, 1225 assistências

[Novo .sssave Benfica G6620/J1153/A1225/P19440](downloads/StrikerSaga-Benfica-g6620-j1153-a1225-p19440-nivel38-V1-experimental.sssave)
([relatório](downloads/StrikerSaga-Benfica-g6620-j1153-a1225-p19440-nivel38-V1-experimental-report.json),
[ZIP](downloads/StrikerSaga-Benfica-g6620-j1153-a1225-p19440-nivel38-V1-experimental.zip)).

Pedido posterior aplicado em **nova cópia**, com 19440 pontos de gol da carreira
(`careerGoalPoints`), nível 38 e os 15 atributos em 100. Gols, jogos e assistências
da temporada acompanham os da carreira. ID local, clube, mundo, resultados e
desbloqueios são preservados. Apenas oito campos do perfil mudam.

As tabelas da base publicada são idênticas às da exportação do espaço 3 recebida;
o relatório identifica os dois hashes. Nenhum save anterior foi sobrescrito.
Esta revisão precisa de teste no iPhone. **Não resolve a ausência do Benfica
no perfil online**, não define diretamente o total da conta, não aplica os 1024
pontos semanais e permanece na adaptação V1.

## Retorno do dispositivo — abertura local confirmada, separação online falhou

O usuário confirmou importação em espaço vazio e abertura como Benfica/nível 38.
A imagem do perfil online continua com duas carreiras, Botafogo e Real Madrid,
sem uma entrada Benfica. O novo ID local do arquivo publicado foi conferido;
a causa de a terceira carreira não aparecer ainda não foi determinada.
O [registro inicial](downloads/StrikerSaga-Benfica-nivel38-device-feedback-identity.json)
complementa os relatórios de geração preservados.

A exportação posterior do espaço 3 foi recebida: SHA-256
`4fc368a03086c1bc982ac7a5197e8ea90d0442758ee3e74c54dace96d6eabf98`,
133981 bytes. **As seis tabelas e o perfil são exatamente iguais ao arquivo
importado, inclusive os timestamps. O ID local novo foi preservado.** Só os
metadados do exportador mudaram; não houve reversão do ID no arquivo exportado.
O usuário também confirmou partida online concluída e atualização do perfil,
ainda sem Benfica. Não há registro de aceitação pelo serviço online no pacote.
O momento da exportação em relação à partida não está estabelecido.
Veja o [comparativo posterior](downloads/StrikerSaga-Benfica-nivel38-post-import-comparison.json).

O próximo comparativo precisa de uma carreira de teste **criada pelo próprio
jogo e exportada sem edição**, preferencialmente já reconhecida no perfil como
carreira separada. Isso permite examinar sua identidade/definição legítima,
preservando a original e G3000. Não há correção comprovada para a separação
online; outra troca especulativa de ID não foi produzida.

## Revisão anterior — nível 38, 1224 gols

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
Importação e abertura como Benfica/nível 38 foram confirmadas pelo usuário.
O tratamento como outra carreira no perfil online não funcionou no teste relatado.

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
original e da cópia G3000 confirmada. O teste relatado confirma abertura local,
mas a independência online permanece sem solução.
