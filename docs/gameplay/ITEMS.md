# Catálogo e mecânicas — MCPE 0.15.10

O objetivo solicitado inclui catálogo **e funcionamento** de todos os itens. Esta meta deve permanecer PARTIAL enquanto houver mecânicas pendentes; disponibilidade no inventário não prova suporte funcional.

## Origem dos IDs

Fatos numéricos consultados no snapshot histórico `65274c89ccbe3708e364b063b8c178c6a2ae452d` da referência fornecida pelo operador: `resources/creativeitems.json`, `item/ItemIds.php` e `block/BlockIds.php`. Os arquivos PHP têm cabeçalhos GPL; nenhum código PHP, algoritmo ou organização de categorias foi incorporado. O catálogo próprio ordena pares numéricos únicos de ID/metadata. Nomes exibidos e texturas pertencem ao cliente.

A lista JSON contém 566 pares. Há sete IDs adicionais definidos fora dela (336, 358, 395, 403, 405, 415, 459): contrato inicial de 573 pares e 304 IDs. A continuação sobre e6fe55f acrescenta quatro variantes históricas de peixe (cru 1..3 e cozido 1), definidas nas classes Fish/CookedFish: total atual de 577 pares, mantendo 304 IDs. A câmera técnica 498 não entra no catálogo jogável. O snapshot não substitui aceitação no cliente original; variantes/NBT e comportamento visual precisam de teste específico. Não incluir IDs modernos por suposição.

## Contratos implementados

Catálogo criativo completo desse contrato numérico, pilhas limitadas por tipo, validação de variantes, seleção/espelhamento de hotbar, correção de propostas inválidas e armadura por slot. No criativo, o inventário inicial de nove pilhas é preservado e a janela criativa anuncia o catálogo inteiro. No survival, jogador novo inicia vazio e alterações de slots precisam conservar os itens. Janela 0x78 equipa/remove armadura, e MobArmorEquipment é confirmação do estado autoritativo, sem autoridade para conceder itens.

Baldes, inclusive vazios, têm limite de uma unidade, conferido em `item/Bucket.php` da referência histórica. Não aplicar automaticamente limites de pilha de versões modernas. Coleta e colocação de água estão implementadas; lava como líquido continua pendente (balde de lava serve como combustível de fornalha).

Somente itens de bloco com ID <=255 e colocação implementada podem alterar o mundo. Ferramentas, comida, poções e veículos nunca passam por conversão truncada de ID. Uso ainda sem mecânica recebe mensagem localizada e ressincronização, sem conceder efeito fictício. Blocos interativos que exigem block entities/estados compostos não devem ser apresentados como funcionais só por existirem no catálogo.

## Matriz real de mecânicas

| Recurso | Estado |
| --- | --- |
| Anúncio/seleção dos 577 pares numéricos | IMPLEMENTED; aceitação original NOT VERIFIED |
| Validação de pilhas/variantes e ID não truncado | IMPLEMENTED |
| Colocação/quebra de blocos simples, variantes e troncos | IMPLEMENTED |
| Colisores básicos de lajes/escadas/carpete/neve | IMPLEMENTED, sem todas as conexões/orientações |
| Vegetação atravessável e folhas com atenuação vertical | IMPLEMENTED |
| Equipar/remover/espelhar armadura criativa | IMPLEMENTED; defesa/desgaste e encantamentos básicos em survival opt-in; sem todos os poderes |
| Ferramentas: tempo, desgaste e coleta | PARTIAL; mineração temporizada, tiers/drops básicos e desgaste; eficiência básica, sem tabela vanilla integral |
| Survival: saúde, fome e consumo | PARTIAL; queda, afogamento, fome, alimentação/regen e respawn com inventário mantido; efeitos especiais/mobs e combate completo pendentes; melee/PvP básico opt-in implementado |
| Crafting | PARTIAL; 141 receitas, bancada e commit atômico; livro vanilla integral/UI iOS não certificados |
| Fundição | PARTIAL; entrada/combustível/saída, receitas básicas, 200 ticks, progresso e restart; sem XP/todas as receitas |
| Bigorna e encantamento | PARTIAL; bigorna privada com preview, confirmação e renomeação limitada; mesa com três ofertas, escolha, estantes e XP; UI iOS NOT VERIFIED |
| Poções, efeitos e projéteis | PARTIAL; efeitos/poções/leite/arco e projéteis implementados conforme SURVIVAL_SYSTEMS; sem equivalência de todas as regras |
| Redstone, pistões e automação | PARTIAL; acionamento adjacente de máquinas/funis; circuitos e pistões gerais pendentes |
| Veículos, montarias, pesca e entidades de ovos | PARTIAL; ovos/mobs persistentes e criação de seis espécies; veículos/montarias/pesca pendentes |
| Eventos de transação nativos/WASM para slots, crafting e coleta | IMPLEMENTED; snapshots limitados, cancelamento antes do commit |
| Baús simples/duplos e fornalhas | IMPLEMENTED para o contrato documentado; UI original NOT VERIFIED |
| Funis, dispensers/droppers, alquimia, bigorna e encantamento | PARTIAL; máquinas/receitas/operações documentadas; nem todas as funções vanilla |
| Transferências conservativas / journal conjunto | IMPLEMENTED; lote de até 16 diferenças e recuperação antes do login |
| Baldes/água | PARTIAL; fonte, queda, níveis e retração; sem lava/natação/fontes infinitas |
| Iluminação lateral/tochas e agricultura | NOT IMPLEMENTED |
| NBT de livros/mapas/encantamentos/personalização | PARTIAL; ench e display.Name tipados/limitados; livros escritos/mapas/NBT arbitrário rejeitados |
| Persistência de inventário/armadura/hotbar | IMPLEMENTED; snapshots/revisões, reconexão, restart e corrupção preservada |

A matriz registra os itens que ainda impedem concluir a solicitação de **todas as mecânicas**. Implementá-las exige fases de gameplay e protocolo além da geração de mundo. Não desativar validações para simular suporte. Inventário, receitas básicas e água foram ampliados em [INVENTORY.md](INVENTORY.md) e [LANDSCAPE.md](../world/LANDSCAPE.md). Baús/fornalhas e survival básico são detalhados em [SURVIVAL_CONTAINERS.md](SURVIVAL_CONTAINERS.md). Prioridade restante: demais interfaces/receitas, drops como entidades, combate avançado/mobs, física, luz/lava, efeitos, agricultura e automação, com aceitação por recurso.

Criação de animais e escolha histórica de encantamentos: [ANIMALS_ENCHANTING.md](ANIMALS_ENCHANTING.md). Drops físicos, XP, combate e efeitos já implementados têm contrato atual em [SURVIVAL_SYSTEMS.md](SURVIVAL_SYSTEMS.md); registros de etapas anteriores não anulam essa implementação.
