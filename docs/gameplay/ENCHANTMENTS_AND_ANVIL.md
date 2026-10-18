# Encantamentos e bigorna — MCPE 0.15.10

> **Persistência atual:** [formatos e rollback](../storage/FORMATS.md). Números de schema específicos abaixo descrevem o primeiro formato necessário ao recurso; estados combinados podem exigir formatos posteriores, inclusive AESM0010.

Implementação Rust independente iniciada sobre `7716cef`, publicada em `55c83e6` e conciliada com ecologia/migração em `bfc267d`. Usa os sistemas existentes de itens, estações privadas, eventos nativos/WASM e journal. Não acrescenta plugins, configurações obrigatórias nem pacotes de versões modernas.

## Mesa e distribuição

Três ofertas com requisito de nível derivado de até quinze estantes, em duas alturas, com passagem de ar. A consulta usa somente chunks residentes. Cada opção sorteia sua base: `1..8 + floor(estantes/2) + 0..estantes`; requisitos `max(1,base/3)`, `2*base/3+1` e `max(base,2*estantes)`. A potência combina encantabilidade do material, dois sorteios `0..encantabilidade/4` e variação triangular de ±15%. Cada candidato usa sua faixa histórica de potência e maior nível elegível. Seleção ponderada, repetições com potência decrescente, filtro contra todos os incompatíveis e descarte de um encantamento extra em livros substituem as ofertas fixas anteriores. Ofertas podem conter vários poderes. Uma opção sem candidato válido ou cujo requisito não cubra seu custo mínimo fica desabilitada (custo zero/lista vazia), sem apagar as demais.

Pesos de raridade: 10 comum, 5 incomum, 2 raro, 1 muito raro. Materiais de armadura e ferramenta têm encantabilidade própria; livro/arco/vara usam 1. Respeitam-se níveis máximos, slot e diferenças entre mesa e bigorna: por exemplo, Espinhos na mesa exige peitoral; livros permitem transferi-lo às demais peças pela bigorna. Proteções gerais/fogo/explosão/projéteis são mutuamente exclusivas; Peso Pena é independente. Afiação/Julgamento/Ruína dos Artrópodes e Toque Suave/Fortuna também são incompatíveis. Não há Mending, Frost Walker nem IDs posteriores a 24.

A semente é gerada pelo servidor e persistida por jogador/mundo. Fechar/reabrir, trocar lápis, rejeitar uma proposta ou reconectar não renova o sorteio; somente uma escolha confirmada muda a semente. O cliente precisa devolver exatamente um resultado anunciado, incluindo todos os poderes e metadados. Quando duas ofertas produzem o mesmo item, o formato legado de proposta por item não distingue a opção: aceita-se a primeira oferta correspondente, como no fluxo histórico. Survival exige o nível anunciado e paga 1/2/3 níveis e lápis; criativo dispensa ambos. Vetos não cobram nem renovam a semente. A cobrança de níveis conserva a fração de progresso, arredondada ao ponto inteiro armazenado, impedindo que a diferença entre faixas de XP devolva um nível indevido.

Livros encantados guardam poderes para transferência pela bigorna; segurá-los não ativa bônus de combate, fogo, Saque, Toque Suave ou Fortuna.

## Poderes efetivos

| IDs | Efeito |
| --- | --- |
| 0..4 | Proteções geral, fogo, queda, explosão e projéteis; fatores específicos e teto conjunto de defesa |
| 1, 3 | Também reduzem duração do fogo e impulso de explosão, respectivamente |
| 5 | Espinhos: 15% por nível, 1..4 de dano secundário, desgaste extra de armadura e evento nativo cancelável, sem recursão |
| 6..8 | Respiração poupa ar probabilisticamente; Passos Profundos altera o orçamento de deslocamento submerso; Afinidade Aquática remove a penalidade de mineração submersa |
| 9..14 | Afiação, dano contra mortos-vivos/artrópodes, lentidão em artrópodes, repulsão, fogo e bônus probabilístico de Saque em drops elegíveis |
| 15..18 | Eficiência soma velocidade da ferramenta adequada antes de Haste/Fadiga; Toque Suave conserva blocos elegíveis sem ignorar tier; Inquebrável sorteia cada ponto de desgaste; Fortuna usa bônus probabilísticos por minério, redstone, lápis, cascalho, glowstone e melancia, preservando os cultivos existentes |
| 19..22 | Força usa velocidade da flecha; Impacto preserva nível no projétil; Chama incendeia alvos aceitos; Infinidade exige uma flecha, dispensa seu consumo e impede recuperar a flecha criada |
| 23..24 | Sorte do Mar altera a distribuição peixe/lixo/tesouro; Isca reduz a espera da pescaria real |

A vara lança a entidade histórica 77, com metadata de lançador 17/LONG e movimento limitado. Água inicia espera, exposição/chuva influenciam seu avanço e a mordida abre uma janela de recolhimento. Captura entrega item real, 1..6 XP e desgaste no mesmo fluxo de inventário/journal; sem espaço ou com veto, a captura não é consumida. A propriedade confere UUID/domínio para não reaproveitar EID após restart. Há no máximo uma boia ativa por jogador e 64 por mundo; simulação não gera chunks vizinhos. Troca da vara, saída do jogador, distância excessiva e expiração removem a boia. Espécies de peixe e categorias de lixo/tesouro usam IDs do catálogo legado.

## Bigorna

O servidor calcula o resultado e o custo a partir dos itens em custódia; `RepairCost` enviado pelo cliente nunca escolhe o preço. O campo é histórico de trabalho do item e participa da identidade conservativa, impedindo apagá-lo por transferência ou forjar um resultado mais barato.

- Material repara até um quarto da durabilidade por unidade, consumindo somente as unidades úteis; custa um nível por unidade.
- Dois equipamentos iguais combinam durabilidades restantes com bônus de 12%; o reparo custa dois níveis.
- Níveis iguais aumentam em um, limitados ao máximo; níveis diferentes conservam o maior. Um poder compatível de nível inferior ainda cobra o nível resultante e acumula trabalho, mesmo sem melhorar esse poder. Incompatibilidades são recusadas, ou cobram um ponto por conflito quando há outros poderes aproveitáveis.
- Cada poder transferido custa o nível resultante multiplicado por 1/2/4/8 conforme raridade. Livro divide o multiplicador por dois, com mínimo de um.
- Somam-se as penalidades anteriores dos dois itens. Novo histórico: `2*max(histórico alvo,histórico doador)+1`, saturado no inteiro NBT positivo. A sequência usual é 1, 3, 7, 15, 31, 63.
- Renomear ou remover um nome custa um nível. Se for a única alteração, preserva o histórico e limita o custo a 39. Pedido sem alteração útil não consome itens.
- Survival recusa custo ≥40 ou XP insuficiente. Criativo pode confirmar custos acima desse teto sem descontar XP nem desgastar o bloco. Preview é virtual e não se torna propriedade antes da confirmação.
- Cada uso survival confirmado tem 12% de chance de desgaste. Preserva orientação e passa pelos três estados do bloco; o terceiro desgaste quebra a bigorna, fecha janelas, devolve entradas restantes e remove o recipiente persistente. O desgaste passa pelo lote cancelável de blocos, causa aditiva 21=Anvil, antes de alterar itens/XP/terreno.

O custo é anunciado por ContainerSetData e a confirmação continua aceitando CraftingEvent na janela aberta ou 255, com checagem de alcance, proprietário, proposta e espaço. Não há recarga insegura nem I/O síncrono no tick.

## Persistência, API e compatibilidade

`repair_cost: u32` é campo público de ItemStack, StoredItem e ItemSnapshot, zero nos registros antigos e limitado a `i32::MAX`. NBT LE usa TAG_Int RepairCost. Quando necessário, grava AEIN0005 (inventário), AECT0004 (recipiente), AETX0005 (itens no journal) e AESM0008 (semente, trabalho em entidades/estações, pesca ou flecha com Impacto). Formatos anteriores continuam legíveis; metadados novos sob cabeçalho antigo são rejeitados mesmo com CRC recalculado. Redo recupera inventário, custódia, XP, mundo, drops e equipamentos juntos. Isso não altera a fronteira de fsync: crash antes do journal durável pode reverter o lote inteiro.

ABI WASM conserva eventos e ações anteriores. Bit 0x20 no header de contagem, acompanhado de 0x80/0x40, acrescenta quatro bytes LE por item: item 66 bytes, registro de jogador 134, registro de bloco 145. Contagem passa a `header & 0x1f`, ainda 1..16. Os layouts anteriores continuam idênticos quando não há trabalho acumulado. Recompile guests que leem esses registros com o SDK atualizado; parsers antigos devem rejeitar a extensão. `DamageCause::Thorns` é aditivo na API Rust. Pesca usa InventoryTransaction/Pickup; estações usam Crafting; não há callback Lua síncrono novo.

Antes de substituir um servidor existente, faça backup integral parado. Leitores antigos não compreendem os envelopes novos: downgrade requer restaurar um backup compatível, incluindo jogadores, mundo e journal.

## Referências, evidência e limites

Referência fornecida: [PocketMine API 2.0.0 / MCPE 0.15.10](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`: Enchantment.php, EnchantmentLevelTable.php, EnchantInventory.php, AnvilInventory.php, FishingHook.php, Projectile.php e Binary.php. Arquivos foram lidos como referência, sem executar/incorporar PHP. O fork contém regras incompletas e erros; a implementação não reproduz o cálculo que confia no custo do cliente nem pesos ausentes e o erro de potência do fork.

Testes e comandos executados ficam em [enchantments-anvil.json](../validation/enchantments-anvil.json). Incluem distribuição com sementes fixas, aplicabilidade/incompatibilidades, poderes, custos, criatividade, vetos, desgaste/quebra, persistência e recuperação de journal. O cenário UDP de sistemas usa ofertas reais e rejeita RepairCost forjado antes de confirmar renomeação/restart.

**Limites de evidência:** interface, linha da vara, animações e aceitação dos gestos no iPhone original ainda precisam de teste no aparelho. A saúde e a absorção preservam frações com resolução de 1/10000 de ponto, incluindo persistência e atributos de rede; veja [o contrato](SPECIES_BLOCKS_COMBAT_PRECISION.md). O orçamento de movimento limita propostas do cliente; não substitui sua física aquática. A tração de mobs/veículos/itens/jogadores agora segue [LEGACY_INTERACTIONS.md](LEGACY_INTERACTIONS.md); física visual da linha não foi homologada. Não se declara identidade da sequência RNG com o executável vanilla, paridade integral de combate/física ou homologação visual. Essas limitações não tornam os poderes comandos vazios: efeitos e transações estão ligados às mecânicas reais descritas acima.
