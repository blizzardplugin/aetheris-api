# Entidades, efeitos, estações e combate — MCPE 0.15.10

> **Registro histórico.** Este texto conserva o contrato da etapa inicial de sistemas. Dispensers, encantamentos, criaturas, veículos e propriedades foram ampliados em revisões posteriores; suas antigas listas de ausências não são a situação atual. Consulte [ITEMS.md](ITEMS.md), [redstone](REDSTONE.md), [encantamentos](ENCHANTMENTS_AND_ANVIL.md) e [formatos](../storage/FORMATS.md).

Histórico iniciado sobre e6fe55f e ampliado nas revisões publicadas. Implementação independente em Rust; referências históricas consultadas para IDs, campos e regras, sem incorporar/executar PHP. Protocolo 84 permanece o alvo. Esta etapa implementa sistemas funcionais, mas não certifica paridade integral com survival vanilla nem UI no iPhone.

## Ativação e persistência

Use `config/survival.toml`, ou configure na seção `[gameplay]` existente:

```toml
game_mode = "survival"
pvp = false
mob_spawning = true
keep_inventory = false
daylight_cycle = true
```

Criativo permanece o padrão. `pvp` controla dano entre jogadores; mobs hostis podem causar dano em survival. `mob_spawning=false` impede geração natural, sem remover mobs existentes ou impedir ovos/API. `keep_inventory=false` produz entidades de inventário/armadura/XP na morte; veto de plugin ou capacidade insuficiente conserva o inventário. O relógio de 24.000 ticks avança enquanto há jogador ativo e pausa offline; noite permite hostis na geração básica.

Mantenha uma cópia parada do mundo antes de atualizar. Leitores novos aceitam inventários AEIN0001/2 e recipientes AECT0001. Inventários com encantamentos/saúde ampliada usam AEIN0003; novos recipientes/encantamentos usam AECT0002. `simulation.aesm` usa envelope AESM0001 com CRC e limites; armazena entidades, efeitos, XP, fogo e horário. Journals AETX0002/3 integram esses dados ao inventário/terreno/recipientes. Um journal v3 sem snapshot de simulação não apaga o arquivo existente. Recuperação ocorre antes de aceitar login. Corrupção é erro explícito, sem regeneração silenciosa. **Versões anteriores do servidor não leem os formatos novos: rollback exige restaurar o backup completo.**

O tick calcula estados em memória. Codificação, escrita, fsync e recuperação usam o worker de persistência existente. Há um lote em andamento e coalescimento de checkpoints; não se promete persistência síncrona de cada pacote antes da resposta ao cliente. Mobs e itens em chunks não residentes pausam. Efeitos de jogador não avançam offline.

## Funcionalidades e limites

| Frente | Comportamento implementado | Limite explícito |
| --- | --- | --- |
| Itens físicos | quebra, queda/arrasto/colisão, descarte, coleta, união de pilhas idênticas, inventário cheio, expiração e restart | 1.024 entidades totais; sem simulação de chunks descarregados |
| Mobs | ovos históricos, API, geração natural básica, movimento/colisão, perseguição/ataque, esqueletos com flechas, vida, drops, XP, efeitos e restart | Criação de seis espécies, alimentação, filhotes, ordenha e ovos ampliados em [ANIMALS_ENCHANTING.md](ANIMALS_ENCHANTING.md); sem domesticação/comércio, bosses completos ou equivalência de cada espécie |
| Efeitos | poções/bebida/arremesso, leite, alimentos, duração/remoção; veneno/wither/regen, fogo/resistência, saúde/absorção, força/fraqueza, velocidade, salto, mineração e metadados visuais | níveis limitados; efeitos aceitos em mobs não reproduzem todos os modificadores de jogador |
| Combate | alcance/visão/cooldown autoritativos, armadura/desgaste, crítico, encantamentos básicos, projéteis varridos, knockback, morte e respawn | saúde/absorção decimais persistentes; equivalência integral com física/combate vanilla não certificada; [contrato](SPECIES_BLOCKS_COMBAT_PRECISION.md) |
| Funil | cinco slots, puxar de cima, empurrar pela face, coletar item físico, conservação e bloqueio por sinal adjacente | processamento limitado; sem rede completa de redstone/comparadores |
| Dropper/dispenser | nove slots, borda de sinal adjacente, recipiente vizinho/drop físico; dispenser dispara flecha/ovo/bola de neve/poção | outros comportamentos especiais de itens não implementados |
| Alquimia | quatro slots históricos, receitas de poções, ingrediente para até três frascos, 400 ticks, progresso e restart | sem combustível moderno; cadeia limitada ao catálogo/receitas implementados |
| Bigorna | três slots, reparar por material/item, combinar encantamentos, custo real de XP e saída conservativa | preview virtual, confirmação explícita e nome limitado; cálculo próprio, sem penalidade vanilla completa |
| Encantamento | dois slots, três ofertas históricas, escolha explícita, até 15 estantes, requisito de XP e custo de 1/2/3 níveis/lápis | distribuição própria de um encantamento por oferta, sem toda a tabela vanilla; UI original NOT VERIFIED |

Bigorna e mesa de encantamento usam custódia privada e confirmação explícita; contrato atualizado em [STATION_INTERFACES.md](STATION_INTERFACES.md). A mensagem de cada estação explica seu contrato. O servidor não aceita NBT arbitrário: lista `ench` e `display.Name` tipadas e limitadas, com IDs 0..24 e níveis limitados. Pilhas/transações com tags diferentes não são equivalentes. Nem todo encantamento desse catálogo possui efeito de gameplay: o suporte de transporte/persistência não implica implementação de todos os poderes.

Há 469 receitas de crafting e 27 de fornalha anunciadas, incluindo máquinas, ferramentas básicas, armaduras e ingredientes. Isso não representa todo o livro vanilla. As 101 posições anteriores preservam seus identificadores; novas receitas são acrescentadas.

## API compartilhada e cancelamento

`Game::spawn_item`, `spawn_mob`, `entity_snapshots`, `apply_effect`, `clear_effects`, `apply_mob_effect` e `grant_experience` são pontos nativos reais. Não há uma segunda engine de plugins. Hooks nativos de dano e transação são consultados antes de confirmar saúde/equipamento; falha/veto preserva a operação.

WASM mantém ABI v1 e ações 1..7. Acrescenta Drop=8, Pickup=9 e Projectile=10 ao kind 6. Itens encantados usam o bit alto da contagem para sinalizar registros estendidos, sem mudar o byte de ação. Buffers de evento passam a até 1.024 bytes. **Plugins antigos devem ser recompilados/revistos para novas ações e itens com tags**; parsers antigos devem recusar formatos desconhecidos.

Automações usam kind **7 / WorldTransaction**, com ator **zero**, diferenças de slots/coordenadas reais e sem PlayerHandle fictício. Getters de jogador falham nesse contexto. Nativo `GameplayEvent::player()` agora retorna `Option<PlayerHandle>`, mudança de fonte que exige adaptar matches. O veto de qualquer listener/erro impede o lote inteiro. Isso não inclui um hook WASM dedicado para todo dano/efeito/XP.

`plugins/survival-observer` é um exemplo externo compilável usando o mesmo SDK público, exercitado por UDP com itens encantados e automações. Não é ativado por padrão nem representa controle de permissão de jogador.

## Validação reproduzível

Execute `source scripts/dev-env.sh` e `bash scripts/check.sh`. O runner compila os exemplos WASM, testa os parsers reais do SDK em harness nativo, roda testes Rust, Clippy, release, testes Python e cenários UDP, inclusive `survival_systems_smoke.py`.

O novo cenário usa login assinado, veto WASM com ator zero, encantamento/reparo com XP, descarte/coleta com restart, ovos/morte/loot, arco contra mob, poção/leite, alquimia, funil e acionamento de dispenser/dropper. Não equivale a jogar no cliente original. UI/gestos de todas as novas janelas no iPhone e capacidade sob carga precisam de medição própria. Consulte `docs/validation/survival-systems.json` para resultados efetivamente executados.
