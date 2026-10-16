# Agricultura — MCPE 0.15.10 / protocolo 84

Entrega local sobre `d278216edb66d64c6def01d307a828139ba030a1`, sem commit/push. Implementação própria em Rust; a referência PocketMine/Genisys API 2.0.0 foi lida como contrato histórico de IDs, metadados, itens e drops, sem executar PHP ou incorporar sua implementação.

## Cultivos e produtos

| Cultura | Item de plantio | Bloco / estágio | Condições e resultado |
| --- | --- | --- | --- |
| Trigo | 295 | 59, 0..7 | Farmland; maduro produz 1 trigo e 0..3+Fortune sementes; jovem devolve 1 semente |
| Cenoura | 391 | 141, 0..7 | Farmland; jovem devolve 1, madura produz 1..4+Fortune |
| Batata | 392 | 142, 0..7 | Mesmo crescimento; madura tem também 2% de chance de batata venenosa |
| Beterraba | 458 | 244, **0..7 histórico** | Jovem devolve semente; madura produz 1 beterraba (457) e 0..3 sementes |
| Abóbora | 361 | 104, 0..7; fruto 86 | Caule maduro tenta uma direção horizontal; exige ar e grass/dirt/farmland abaixo. Um fruto adjacente impede duplicação; colher o fruto permite frutificar novamente |
| Melancia | 362 | 105, 0..7; fruto 103 | Mesma regra de frutificação; fruto produz 3..7 fatias, bônus Fortune limitado a 9; Silk Touch produz o bloco |
| Cana | 338 | 83, idade 0..15 na base | Grass/dirt/sand com água lateral junto ao solo; aceita outra cana como suporte. Crescimento natural até 3 blocos; torre manual pode ser maior |
| Cacto | 81 | 81, idade 0..15 na base | Sand/cacto abaixo, sem vizinho horizontal sólido/lava. Crescimento natural até 3; cada segmento colhido produz 1 cacto, metadata zero |
| Cacau | 351:3 | 127, orientação nos bits 0..1 e idade 0/4/8 | Lateral de tronco de selva (17:3, incluindo orientação do tronco). Jovem produz 1 grão; maduro 3 |
| Fungo do Nether | 372 | 115, 0..3 | Soul sand; cresce independentemente da luz. Jovem produz 1; maduro 2..4+Fortune |
| Cogumelo marrom | 39 | 39; gigante 99 | Suporte sólido e luz menor que 13, ou mycelium/podzol em qualquer luz. Propagação limitada e gigante com fertilizante |
| Cogumelo vermelho | 40 | 40; gigante 100 | Mesmas condições, com formato de chapéu próprio |

Fortune é limitado ao nível III nessas tabelas. As distribuições de sementes/raízes e as chances de cacau/Nether wart seguem a referência histórica consultada. Estágios e propriedades reais ficam no chunk; não há um inventário agrícola paralelo. A escala de crescimento considera a hidratação e a organização da lavoura, em vez de copiar a chance fixa incompleta de Crops.php.

## Solo, luz, suporte e fertilização

- Enxadas 290..294 aram grass/dirt/path com espaço superior livre e face diferente da inferior. Survival gasta 1 de durabilidade, respeitando Unbreaking; criativo conserva a ferramenta. A enxada quebra ao esgotar a durabilidade.
- Farmland 60 usa umidade 0..7. Água 8/9 a até quatro blocos em X/Z, no mesmo Y ou um acima, restaura 7. Sem água, a umidade diminui por atualização aleatória. Com zero e sem cultivo, vira dirt; com lavoura, permanece seco. Cobertura sólida transforma o solo em dirt.
- A chuva agora vem automaticamente do [ciclo climático persistente](WEATHER.md), isolado por mundo e sincronizado com os jogadores. Só chuva líquida molha solo exposto: neve e biomas secos não hidratam. Vidro no teto bloqueia a precipitação. Regras em [SNOW_AND_BIOMES.md](SNOW_AND_BIOMES.md). `Game::set_weather` altera o estado completo; `set_agriculture_rain` permanece como override imediato, reaplicado pelo ciclo no tick seguinte.
- Crescimento de lavouras/caules exige luz efetiva >=9. Luz >=8 ou visão direta do céu permite sobreviver; a noite não destrói plantações a céu aberto. A consulta considera relógio, céu e fontes emissivas próximas, com obstáculos e atenuação. Isso não substitui a iluminação lateral visual ainda pendente do engine.
- Solo hidratado e vizinhança agrícola aceleram o crescimento. Linhas paralelas não sofrem a penalidade de plantas iguais em ambas as direções/diagonais. Bordas de chunks ausentes adiam decisões dependentes de terreno desconhecido; não geram/carregam chunks durante o tick.
- Bonemeal 351:15 avança lavouras/caules em 2..5 estágios, limitado a 7; cacau em um estágio. Cana é completada até altura 3 sem atravessar obstáculos. Cacto e Nether wart não são fertilizados. Plantas maduras não consomem bonemeal.
- Cogumelos gigantes têm tentativa de sucesso de 60%, verificação integral de espaço, caule e chapéu por espécie. Tentativa válida pode consumir bonemeal mesmo sem crescimento. O lote é aplicado inteiro ou vetado inteiro; blocos de cogumelo dão 0..2 cogumelos, ou o próprio bloco com metadata 14 usando Silk Touch.
- Bonemeal no grass gera capim/flores somente em posições válidas, com limite de 32 tentativas. Capim alto pode fornecer sementes de trigo (chance histórica 1/16); tesoura colhe o próprio capim.
- O novo segmento de cacto cresce antes da atualização de suporte; um obstáculo lateral alto provoca sua quebra e produz o item, permitindo fazendas automáticas de cacto.
- Perda de suporte remove a planta e gera seus drops físicos. Segmentos superiores de cana/cacto são removidos pela mesma manutenção. Água lava plantas frágeis conservando os produtos; falta de espaço para entidades ou veto de plugin adia a alteração.
- Quedas de jogadores sobre farmland têm chance proporcional à distância acima de 0,5 bloco. Mobs terrestres grandes usam a mesma regra ao aterrissar; filhotes/espécies pequenas não passam pelo limite de volume. Pisoteio de mobs é configurável. Reverter o solo eleva pés/entidades à nova superfície, evitando aprisioná-los no bloco.

Cultivo de árvores/mudas pertence ao sistema de natureza/florestas e não faz parte deste módulo de lavouras e fungos. Dano geral de contato/combate, automação redstone, neve/raios com dano e paridade integral de todas as mecânicas do Minecraft permanecem frentes distintas.

## Configuração e limites de trabalho

As chaves são opcionais dentro da seção `[gameplay]` existente:

```toml
agriculture_random_tick_speed = 3
agriculture_mob_trampling = true
```

Velocidade aceita: 0..4096, padrão 3. Cada célula elegível tem probabilidade `speed/4096` por passo atendido. Zero pausa crescimento/hidratação aleatórios; perdas de suporte e obstruções continuam sendo tratadas. O smoke usa 4096 para validar maturação automática rapidamente, com esse valor explícito no relatório; não altera o padrão de produção.

O índice usa 4096 bytes por chunk, já incluídos na reserva do cache, e acompanha inserção/alteração/evicção. Cada mundo atende até 128 células agrícolas por tick em ordem circular. Fazendas que excedem essa capacidade dividem a cota e crescem mais lentamente. Lotes têm até 128 alterações; propagação da água mantém sua cota anterior de 16 mudanças. Nenhum I/O ocorre no tick e nenhum crescimento offline é simulado. 20 TPS sob carga não foi certificado.

## Plugins, atomicidade e persistência

`GameEvents.agriculture` recebe `BlockUpdateEvent`, com causa, ator opcional e diferenças readonly. Cancelamento/falha recusa todo o lote. Plantio também passa pelos eventos de BlockPlace existentes; consumo/desgaste passa por InventoryTransaction com a ação Block=5 existente. Nenhum ID anterior de ação foi reutilizado.

O evento WASM aditivo **kind 8 Agriculture** usa o host/manifesto existentes. Ator zero significa atualização natural. Payload little-endian: causa u8, quantidade u16 e registros de 16 bytes (`x:i32,y:i32,z:i32,old_id:u8,old_data:u8,new_id:u8,new_data:u8`). Até 128 registros/2051 bytes. Causas: 1 Plant, 2 Till, 3 Grow, 4 Fertilize, 5 Hydrate, 6 Dry, 7 Support, 8 Trample, 9 Wash. Retorno 1 veta; traps/falta de orçamento também vetam. O SDK fornece `agriculture::Agriculture::parse`, validando o lote antes de iterar. Não é uma capability de escrita arbitrária de mundo.

O owner pré-valida residência, metadados, duplicações, revisões, inventário e espaço para drops antes de aplicar. Chunks, inventário, itens físicos e simulação são salvos pelo journal conjunto já publicado, incluindo o shutdown/save-all/backup existentes. Não houve mudança no formato persistente nem migração destrutiva de mundos. Cada Realm conserva seu índice, estado e configuração.

## Verificação

`scripts/check.sh` inclui `scripts/agriculture_smoke.py`. Testes Rust cobrem culturas/drops, Fortune/veneno, luz/escuro/torchas/obstáculos, linhas/solo, bordas, fertilização, fungos, veto nativo/WASM/inventário, lavagem, pisoteio, limite de entidades, orçamento e restart. O cliente UDP assinado valida quatro lavouras em survival, ticks reais, desgaste/consumo, veto WASM, colheita/coleta e restart conjunto. A execução na imagem Docker é registrada separadamente.

Evidência final em `docs/validation/agriculture.json`. Cliente original no iPhone: **NOT VERIFIED**. A implementação do contrato acima está entregue localmente; nenhuma publicação no Git foi realizada.
