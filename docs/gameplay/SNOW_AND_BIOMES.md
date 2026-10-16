# Neve e precipitação por bioma — MCPE 0.15.10

Continuação local do ciclo climático e da agricultura, conciliada com o GitHub em `68f3f2d68c5875afcd7efafcbec8ad5eac5a4432`. As entregas anteriores partiram de `d278216`. Sem commit, push ou alteração do checkout original. O estado global `/weather` continua por mundo; cada coluna agora decide se recebe chuva, neve ou nenhuma precipitação usando seu ID histórico, altitude e cobertura.

## Biomas e protocolo

O ID já existe no byte alto de cada inteiro `BiomeColors`, seguido dos três bytes RGB. Não se infere o bioma pela aparência, cor ou tipo de bloco. `Chunk::biome_id/set_biome`, `World::biome_id/climate_at/precipitation_at` e `Game::precipitation_at` fornecem esse contrato publicamente. Coordenadas negativas usam divisão euclidiana; chunks ausentes e IDs desconhecidos permanecem ausentes, sem gerar terreno no tick.

| Grupo | IDs base | Precipitação |
| --- | --- | --- |
| Desertos, Nether, End, savanas e mesas | 2, 8, 9, 17, 35..39 | Nenhuma |
| Taigas frias, oceano/rio congelados, planícies/montanhas geladas e praia fria | 5, 10..13, 19, 26, 30, 31 | Neve |
| Planícies, florestas, pântanos, rios e demais grupos úmidos conhecidos | Outros IDs reconhecidos de 0..39 | Chuva, conforme temperatura/altitude |
| Variantes mutadas reconhecidas | 129..134, 140, 149, 151, 155..158, 160..167 | Clima da variante base registrada |
| Não reconhecido | Demais IDs | Sem suposição de precipitação |

A tabela explícita de temperatura está em `aetheris-world/src/climate.rs`, em milésimos. Acima de y=64 subtrai `(y-64)/600`; temperatura inferior a 0.15 produz neve. Montanhas ID 3 usam 0.20: chuva até y=94 e neve a partir de y=95. O resultado combina **chuva global ativa + clima da coluna + céu sem cobertura**. Vidro bloqueia precipitação mesmo transmitindo luz.

A referência fornecida classifica Taiga ID 5 como SnowyBiome com temperatura 0.05; essa semântica histórica é mantida no servidor. A tabela e a redução por altitude constituem o contrato Aetheris documentado, sem alegação de reproduzir integralmente a implementação PHP ou todas as versões vanilla.

O pacote global existente LevelEvent 3001/3003 ativa/desativa precipitação. Os IDs de bioma no FullChunkData permitem ao cliente histórico escolher sua apresentação local de chuva/neve. Não há pacote moderno ou ID inventado de “iniciar neve”. O teste UDP confere os bytes; renderização e áudio no iPhone original continuam **NOT VERIFIED**, inclusive eventuais diferenças do cliente para biomas históricos.

## Deposição, camadas e suporte

Durante chuva/tempestade em coluna fria exposta, deposita Snow Layer **78:0** no ar sobre uma superfície válida. Não substitui plantas, recipientes, água ou blocos existentes. Aceita folhas e faces superiores completas apropriadas; recusa vidro, gelo comum, água, slabs inferiores, cercas, baús e outras formas sem superfície completa. Neve sobre água é substituída pela regra de congelamento abaixo, sem colocar uma camada de neve sobre gelo comum.

Por padrão a deposição natural para na primeira camada. `snow_max_layers=2..8` permite engrossar a mesma célula, metadata 0..7; nunca produz uma torre natural nem converte automaticamente em Snow Block 80. Neve manual pode empilhar camadas e usar uma camada completa como suporte. A colisão é `(metadata & 7)/8`: a primeira camada não bloqueia o movimento; as seguintes têm altura fracionária. Acúmulo/congelamento que intersectaria jogador ou entidade é adiado, evitando aprisioná-los. Para entidades a verificação usa envelope conservador, podendo adiar também quando ainda haveria uma pequena folga.

Perda de suporte remove a camada por atualização limitada, mesmo com sorteios desativados, sem criar itens. Água pode lavar neve; passa pelo mesmo veto de lote que a lavagem de plantas e não cria bolas de neve. Substituição manual segue as regras de blocos substituíveis do servidor.

## Congelamento e derretimento

Água fonte 8/9 com metadata zero pode virar Ice **79:0**, mesmo durante tempo limpo, se o clima local é frio, está exposta, tem margem vizinha não aquática, todos os vizinhos necessários estão residentes e luz artificial é inferior a 10. Água corrente não congela. Margens congeladas podem permitir congelar mais água em visitas posteriores. Telhado ou entidade ocupando o volume impede a transformação.

Snow Layer e gelo comum são mantidos num índice próprio, incluindo posições sob telhados. Podem derreter se a temperatura local atingir 0.15 ou se a luz artificial atual for pelo menos 12. **Luz solar não é luz artificial:** neve fria não desaparece só porque amanheceu ou o clima limpou. A busca local considera emissores reais (tocha, glowstone etc.), com raio finito e obstáculos; não usa um nibble antigo de iluminação importada como fonte permanente depois que a lâmpada foi removida.

Neve derretida vira ar, sem água e sem itens; gelo comum vira água fonte e reativa o fluxo existente. Packed Ice 174 e Snow Block 80 não participam desse derretimento automático. Pausar o ciclo global não remove a precipitação vigente nem pausa os efeitos físicos; para pausar sorteios superficiais use a opção específica abaixo.

## Ferramentas, recursos e agricultura

Pá quebra Snow Layer e produz **uma** bola de neve física por célula, preservando a regra da referência histórica inclusive em camadas mais grossas. Snow Block produz quatro bolas com pá, ou o bloco com pá e Silk Touch. Sem pá não há drop desses dois tipos. Gelo comum sem Silk Touch não dá item e sua quebra em survival deixa água; com Silk Touch produz o bloco e deixa ar. Criativo remove gelo sem produzir água ou drops. Mineração, desgaste, autorização, cotas de entidades, coleta e persistência usam os mecanismos survival existentes.

Chuva líquida continua hidratando farmland e apagando jogadores/mobs expostos em chamas. **Neve e bioma seco não são chuva líquida**: não hidratam solo nem apagam fogo. Água de irrigação mantém suas regras independentemente do bioma; se congelar, deixa de servir como água. Raios de tempestade com precipitação só escolhem colunas onde o clima potencial permite chuva líquida; o modo histórico `thunder` seco continua uma escolha manual distinta. Raios permanecem audiovisuais, sem dano/incêndios.

## Configuração e custo

Adicione às opções do ciclo existente, se desejar:

```toml
[gameplay.weather]
cycle = true
min_duration_seconds = 300
max_duration_seconds = 900
storm_chance_percent = 20
lightning_interval_seconds = 30
surface_random_tick_speed = 1
snow_max_layers = 1
```

`surface_random_tick_speed`: 0..16, chance `valor/16` por visita; zero pausa deposição, congelamento e derretimento aleatórios. `snow_max_layers`: 1..8. Valores inválidos são rejeitados antes da inicialização. Ausência mantém os padrões; nenhuma chave nova é obrigatória.

O proprietário visita no máximo 16 colunas superficiais e 32 células de neve/gelo por passo, com **no máximo 16 mutações por mundo/tick**. Cursores circulares repartem trabalho entre chunks residentes; não existem scans integrais de blocos, I/O, geração de vizinhos ou tarefas novas no tick. O índice de neve/gelo é separado do agrícola: não consome a cota de 128 células das lavouras. Reserva mais 4096 bytes por chunk no orçamento do cache, mantendo o teto de memória configurado com capacidade de entradas ajustada. Ambos os índices são reconstruídos no carregamento e atualizados na mutação/evicção.

Tempo offline, mundo descarregado ou mundo sem jogador Spawned não recebem simulação climática superficial. Áreas maiores compartilham as cotas e podem atualizar mais lentamente. O cenário de teste acelerado usa velocidade 16 e cota de rede 1000 PPS; outro cenário verifica a velocidade padrão 1 e a cota padrão 100 PPS. Isso não constitui benchmark de densidade sob carga prolongada.

## Mundos novos com regiões frias

O gerador opcional **`climate` / `climate-v1`** mantém relevo, vegetação, lagos e ruínas de Landscape e acrescenta regiões frias determinísticas. Um campo independente de temperatura por seed transforma planícies frias em ID 12 e florestas frias em ID 30, com cores correspondentes. Não troca as espécies das árvores nem reproduz geração vanilla. Não há neve pré-colocada para fingir crescimento: o ciclo físico deposita neve em mundo ativo durante precipitação e congela água elegível.

Use `config/climate.toml` em um diretório de mundo novo, ou adapte sua configuração:

```toml
[world]
path = "../data/world-climate"
generator = "climate"
spawn_on_surface = true
```

Preserve as demais seções da sua configuração. Os geradores flat/terrain/biomes/underground/nature/landscape anteriores mantêm seus resultados. A identidade versionada impede aplicar `climate` por cima de metadados de outro gerador. Não há migração silenciosa ou regeneração de chunks existentes. Mundos existentes usam os IDs que já possuem: planícies continuam com chuva e montanhas altas podem receber neve; biomas frios importados também são reconhecidos. Conversão de tags Java `Biomes` continua uma frente separada, sem alteração de política nesta etapa.

## Plugins e persistência

Mesmo ABI/runtime, inventário, owner, trabalhadores e DurableBatch. O evento de lote **Agriculture kind 8** agora também representa efeitos de superfície com causas aditivas **10 Snow, 11 Freeze e 12 Melt**; causas 1..9 mantêm seus valores. Support=7 e Wash=9 são reutilizados para suporte e lavagem de neve. Eventos naturais têm ator zero; colocação manual tem ator real e também passa por BlockPlace e InventoryTransaction. O SDK `agriculture::Agriculture::parse` passou a reconhecer 1..15 com a extensão de [redstone](REDSTONE.md); decoders antigos estritos podem recusar causas novas e devem ser atualizados. Cancelamento/trap/falha impede toda a alteração e o consumo associado. Não há um segundo sistema de plugins nem um novo comando fictício de neve.

IDs de bioma, neve/gelo e metadata usam **AECH0001** já existente. Estado global usa **AESM0003** da etapa climática anterior. Nenhum envelope persistente adicional foi criado. O journal conjunto preserva blocos, inventário, entidades e custos; salvar/reiniciar conserva camadas, gelo e biomas. Diretórios/fontes históricas permanecem separados e somente leitura; overlay contém alterações. Backups e limites seguem a infraestrutura atual.

## Evidências e limites

Referência: [PMMP API 2.0.0 / MCPE 0.15.10](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-) em `65274c89ccbe3708e364b063b8c178c6a2ae452d`, PHAR lido com CRC/assinatura/limites e sem executar PHP. Consultados Biome/SnowyBiome/Taiga/IcePlains, SnowLayer/Snow/Ice e o armazenamento de BiomeColors. A implementação Rust é independente e completa regras ausentes na referência, conforme o contrato acima.

Testes: tabela/altitude, bytes de biomas, IDs desconhecidos, cobertura, fontes de luz, índices/cotas/evicção, congelamento, colisão, suporte, ferramentas, consumo/drops/coleta, veto nativo/WASM, água, persistência e novo gerador. O cenário `scripts/snow_biomes_smoke.py` usa servidor real por UDP assinado e reinícios; integra `scripts/check.sh`. Resultados executados em [snow-biomes.json](../validation/snow-biomes.json).

Sem estações do ano, derretimento com escoamento de neve, deslizamento por gelo, dano térmico/hipotermia, acúmulo offline ou equivalência integral vanilla. Reação visual do cliente original e painel Wings continuam **NOT VERIFIED**; densidade de hospedagem sob carga não foi medida.
