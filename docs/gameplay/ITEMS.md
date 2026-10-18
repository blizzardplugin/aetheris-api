# Catálogo e mecânicas — MCPE 0.15.10

Estado consolidado, incluindo as interações de cura, anzol, placas e caldeirão sobre `fcce89e`. IA/drops, orientação/conexão e saúde/absorção decimais foram ampliados sobre `80b7823` no [contrato de precisão](SPECIES_BLOCKS_COMBAT_PRECISION.md). Esta matriz substitui as listas de pendências das primeiras entregas. **O conjunto de todas as mecânicas vanilla permanece PARTIAL**; um recurso implementado abaixo corresponde ao contrato vinculado, sem certificar todas as regras do executável original.

## Origem e contagem

O catálogo compartilhado por gameplay e migração está em `crates/aetheris-protocol/src/game/catalog{,_data}.rs`. IDs e variantes foram pesquisados na referência PocketMine fornecida, revisão `65274c89ccbe3708e364b063b8c178c6a2ae452d`, sem incorporar PHP. O catálogo atual contém **577 pares ID/metadata e 304 IDs**: os 573 pares iniciais mais quatro variantes históricas de peixe. A câmera técnica 498 não faz parte do catálogo jogável. O teste de catálogo confere a contagem; isso não homologa apresentação ou gestos no iPhone.

## Matriz atual

| Recurso | Implementação existente | Limite ou pendência real |
| --- | --- | --- |
| Catálogo e pilhas | Seleção criativa, variantes, limites por tipo, hotbar e correção autoritativa | Aceitação visual de todas as variantes no cliente original |
| Blocos e ferramentas | Colocação/quebra, formas parciais, mineração temporizada, tiers, desgaste e drops | Cobertura integral de regras de orientação/conexão, drops e todos os itens ainda não certificada |
| Inventário e armadura | Mochila, hotbar, seleção, equipamento, saúde/fome e snapshots persistentes | Migração PHP com identidade explícita no [contrato offline](../world/MIGRATION.md) |
| Survival e combate | Saúde, fome, alimentação, queda/afogamento, respawn, melee, PvP, armadura, efeitos e projéteis | Equivalência vanilla integral e todos os gestos/UI não certificados |
| Crafting e fundição | **469 receitas de crafting e 27 de fornalha**, bancada, conservação, commit atômico e fornalhas persistentes | 313 definições históricas cobertas e XP na coleta survival; interface original e drops universais não certificados |
| Contêineres e automação | Baús simples/duplos, fornalhas, funis, droppers, dispensers e alquimia | Validação visual das janelas e cobertura integral de regras vanilla |
| Bigorna e encantamentos | Custódia privada, preview/confirmação, nomes, RepairCost, desgaste, ofertas ponderadas e poderes documentados | Sem afirmação de sequência RNG ou combate idênticos ao vanilla; [contrato](ENCHANTMENTS_AND_ANVIL.md) |
| Poções e projéteis | Poções, leite, efeitos, arco, flechas e projéteis documentados | Regras e interações além dos contratos em [SURVIVAL_SYSTEMS.md](SURVIVAL_SYSTEMS.md) |
| Agricultura, clima e neve | Culturas, hidratação, crescimento/colheita, ciclo climático e neve/gelo | Não equivalem a todas as espécies/regras ambientais vanilla; [agricultura](AGRICULTURE.md) e [clima](WEATHER.md) |
| Água, lava e fogo | Baldes, fontes/fluxos, retração, regeneração de fontes de água, mistura água/lava, ignição e prazos persistentes | Física integral de natação/entidades e equivalência completa do algoritmo original não certificadas; [mecânicas](MECHANICS_CONTINUATION.md) |
| Redstone e pistões | Circuitos, comparadores, repetidores, fontes/receptores, pistões/slime, máquinas, notificações e movimento de blocos | Não reproduz quirks de Java nem garante convergência instantânea sob saturação; [redstone](REDSTONE.md) |
| Veículos e montarias | Barcos, vagões, cargas, assentos, controle autoritativo, equinos/porcos e equipamento persistente | Gestos, vínculos, metadados e janelas precisam de reteste original; [montaria](MOBILITY_AND_COMBAT.md) e [equipamento](EQUINE_EQUIPMENT.md) |
| Criaturas e ecologia | Domesticação, alimentação/criação por espécie, lã/tosa, navegação, ataques, bloco carregado de enderman, aldeias/portas e explosões | Cura de zumbi-aldeão implementada; IA integral não certificada; [ecologia](ECOLOGY.md) |
| Pesca | Boia histórica 77, dono, lançamento/recolhimento, mordida, loot/XP/desgaste e encantamentos | Tração de entidades implementada; visual no iPhone não homologado |
| Placas e caldeirão | Editor nativo autorizado após colocação; baldes/garrafas/poções, tinturas e couro com conservação | [Contrato](LEGACY_INTERACTIONS.md); interface original não homologada |
| Livros, mapas e propriedades | Livros por chat/API, mapas RGBA/UUID, molduras, lore/cor/Unbreakable/filtros e custódia persistente | NBT adicional validado até 512 bytes; sem BookEdit posterior ou modo Adventure; [contrato](BOOKS_MAPS_AND_ITEM_PROPERTIES.md) |
| Eventos e segurança | Decisões implementadas consultam hooks nativos/WASM, cotas e validação antes do commit | Nem todo evento nativo tem equivalente WASM; [API](../POCKETMINE_COMPATIBILITY.md) |

O protocolo alvo continua **84 / MCPE 0.15.10**. Comércio moderno de aldeões e bosses de versões posteriores estão fora do escopo nativo escolhido; não são pendências a resolver enviando pacotes modernos.

## Persistência e migração

Inventários, contêineres e simulação usam envelopes versionados e redo journal. Documentos e propriedades tipadas de saves Aetheris são preservados pelo upgrade nativo; **AESM0010** representa ecologia/placas/prazos e combinações novas, mantendo leitura dos formatos anteriores. Nem todo save precisa de todos os campos: o escritor seleciona o formato necessário. Não reduzir cabeçalhos manualmente; downgrade exige backup integral compatível.

A [migração Anvil/LevelDB](../world/MIGRATION.md) aplica somente dados com conversão executável. Spawners, inventários PHP por nome, Slapper, livros/mapas e NBT adicional reconhecidos são convertidos ao estado ativo. Dados de outros plugins permanecem disponíveis pela API; código PHP exige portabilidade. Registros sem equivalente continuam recusados, conforme as cotas e formatos do contrato.

## Validação e prioridades

A revisão `bfc267d` passou em 637 testes Rust, 14 parsers SDK, 39 testes Python e cenários integrados; [relatório](../validation/migration-publication-review.json). Estes resultados pertencem àquela revisão, não a uma nova execução causada por esta atualização documental. Reteste do iPhone/Windows/Docker, mundos reais e carga comercial continuam separados.

Próximas entregas devem fechar lacunas específicas e sua porta de aceitação no [roteiro](../ROADMAP.md), sem reclassificar sistemas já implementados como ausentes.
