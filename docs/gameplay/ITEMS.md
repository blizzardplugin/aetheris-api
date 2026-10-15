# Catálogo e mecânicas — MCPE 0.15.10

O objetivo solicitado inclui catálogo **e funcionamento** de todos os itens. Esta meta deve permanecer PARTIAL enquanto houver mecânicas pendentes; disponibilidade no inventário não prova suporte funcional.

## Origem dos IDs

Fatos numéricos consultados no snapshot histórico `65274c89ccbe3708e364b063b8c178c6a2ae452d` da referência fornecida pelo operador: `resources/creativeitems.json`, `item/ItemIds.php` e `block/BlockIds.php`. Os arquivos PHP têm cabeçalhos GPL; nenhum código PHP, algoritmo ou organização de categorias foi incorporado. O catálogo próprio ordena pares numéricos únicos de ID/metadata. Nomes exibidos e texturas pertencem ao cliente.

A lista JSON contém 566 pares. Há sete IDs adicionais definidos fora dela (336, 358, 395, 403, 405, 415, 459): total de 573 pares e 304 IDs. A câmera técnica 498 não entra no catálogo jogável. O snapshot não substitui aceitação no cliente original; variantes/NBT e comportamento visual precisam de teste específico. Não incluir IDs modernos por suposição.

## Contratos implementados

Catálogo criativo completo desse contrato numérico, pilhas limitadas por tipo, validação de variantes, seleção/espelhamento de hotbar, correção de propostas inválidas e armadura por slot. O inventário inicial de nove pilhas é preservado; a janela criativa anuncia o catálogo inteiro. Janela 0x78 equipa/remove armadura, e MobArmorEquipment é confirmação do estado autoritativo, sem autoridade para conceder itens.

Baldes, inclusive vazios, têm limite de uma unidade, conferido em `item/Bucket.php` da referência histórica. Não aplicar automaticamente limites de pilha de versões modernas. Ter o balde no inventário não implementa coleta/colocação de líquidos.

Somente itens de bloco com ID <=255 e colocação implementada podem alterar o mundo. Ferramentas, comida, poções e veículos nunca passam por conversão truncada de ID. Uso ainda sem mecânica recebe mensagem localizada e ressincronização, sem conceder efeito fictício. Blocos interativos que exigem block entities/estados compostos não devem ser apresentados como funcionais só por existirem no catálogo.

## Matriz real de mecânicas

| Recurso | Estado |
| --- | --- |
| Anúncio/seleção dos 573 pares numéricos | IMPLEMENTED; aceitação original NOT VERIFIED |
| Validação de pilhas/variantes e ID não truncado | IMPLEMENTED |
| Colocação/quebra de blocos simples, variantes e troncos | IMPLEMENTED |
| Colisores básicos de lajes/escadas/carpete/neve | IMPLEMENTED, sem todas as conexões/orientações |
| Vegetação atravessável e folhas com atenuação vertical | IMPLEMENTED |
| Equipar/remover/espelhar armadura criativa | IMPLEMENTED; defesa/durabilidade pendentes |
| Ferramentas: dureza, desgaste, encantamentos e drops | NOT IMPLEMENTED |
| Survival: saúde, fome, consumo e efeitos de comida | NOT IMPLEMENTED |
| Crafting | PARTIAL; 101 receitas básicas, bancada e commit atômico; UI iOS NOT VERIFIED |
| Fundição, bigorna e encantamento | NOT IMPLEMENTED |
| Poções, efeitos e projéteis | NOT IMPLEMENTED |
| Redstone, pistões e automação | NOT IMPLEMENTED |
| Veículos, montarias, pesca e entidades de ovos | NOT IMPLEMENTED |
| Eventos de transação nativos/WASM para slots, crafting e coleta | IMPLEMENTED; snapshots limitados, cancelamento antes do commit |
| Baús, funis, block entities e transações completas survival | NOT IMPLEMENTED |
| Baldes/água | PARTIAL; fonte, queda, níveis e retração; sem lava/natação/fontes infinitas |
| Iluminação lateral/tochas e agricultura | NOT IMPLEMENTED |
| NBT de livros/mapas/encantamentos/personalização | NOT IMPLEMENTED; payload NBT não suportado é rejeitado |
| Persistência de inventário/armadura/hotbar | IMPLEMENTED; snapshots/revisões, reconexão, restart e corrupção preservada |

A matriz registra os itens que ainda impedem concluir a solicitação de **todas as mecânicas**. Implementá-las exige fases de gameplay e protocolo além da geração de mundo. Não desativar validações para simular suporte. Inventário, receitas básicas e água foram ampliados em [INVENTORY.md](INVENTORY.md) e [LANDSCAPE.md](../world/LANDSCAPE.md). Prioridade restante: conservação de transações survival/containers e journal entre jogador/mundo, demais receitas/GUI, saúde/fome, luz/lava, efeitos, entidades e automação, com aceitação por recurso.
