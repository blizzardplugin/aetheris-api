# Criação de animais e escolha de encantamentos

Continuação sobre `371f766`, preservando os módulos oficiais, APIs e mundos do repositório. Protocolo MCPE 0.15.10/84; implementação Rust própria. O escopo integral de survival continua **PARTIAL**.

## Animais

As interações usam `Interact 0x21`, ação 1 e EID BE64. O servidor consulta o item realmente selecionado e exige animal vivo, visível no conjunto de entidades da conexão, distância máxima de 3,5 blocos, linha de visão em chunks residentes e cota de ações. O pacote não concede itens nem informa resultados. Ação 2 continua sendo ataque.

| Espécie | Alimento de criação |
| --- | --- |
| Galinha (10) | sementes de trigo, abóbora, melancia ou beterraba |
| Vaca (11), ovelha (13), coguvaca (16) | trigo |
| Porco (12) | cenoura, batata ou beterraba |
| Coelho (18) | cenoura, cenoura dourada ou dente-de-leão |

Adultos prontos entram em estado de reprodução por 600 ticks. Dois da mesma espécie, a até três blocos e sem parede entre eles, podem gerar um filhote em até cinco posições de teste próximas ao ponto médio. Só após criar o EID confirmado ambos saem desse estado e recebem 6.000 ticks de intervalo. Não há reprodução entre vaca e coguvaca. Limite global de 1.024 entidades, espaço bloqueado ou veto impedem o nascimento; veto/obstrução possuem espera de 20 ticks antes de nova tentativa. O alimento usado para ativar os pais já foi consumido; a janela pode expirar sem nascimento.

Filhotes usam metade das dimensões de colisão, inclusive ao receber projéteis, e crescem em 24.000 ticks. Alimentá-los reduz o tempo restante em 10%, arredondado para cima. No survival, cada alimentação aceita consome um item; criativo preserva o alimento. Segurar o alimento correto atrai a espécie a até oito blocos, com linha de visão. O movimento continua sendo a IA básica existente, sem pathfinding completo.

Vacas e coguvacas adultas convertem balde vazio em leite. Coguvacas adultas também convertem uma tigela em ensopado de cogumelos. A operação exige espaço integral para o resultado, passa pelo veto e não perde parte de uma pilha de tigelas quando a mochila está cheia. Estas coletas convertem o recipiente também em criativo. Não se ordenham filhotes.

Galinhas adultas põem um ovo físico a cada 6.000..12.000 ticks de simulação carregada. Falta de cota de entidade adia a postura. O ovo usa a coleta/persistência de itens físicos existente. Filhotes não põem ovos e sua morte não produz loot nem XP. Não há XP de reprodução nesta revisão.

Timers e estados entram em `StoredEntity.animal` no snapshot AESM0001 e no journal existente. Chunks descarregados congelam esses timers; tempo offline não avança. Snapshots antigos sem o campo representam adultos e continuam legíveis. Um binário antigo que não conhece o campo pode recusar o snapshot novo: rollback exige backup integral parado. Não apagar o snapshot nem editar CRC para contornar rejeição.

`EntityInteractEvent` e `EntityBreedEvent` são nativos, tipados e canceláveis; erro de listener também veta. A ação de inventário **Animal=12** consulta o mesmo pipeline nativo/WASM antes de alterar slots/animal. Atualize parsers e plugins antigos para a nova ação. Alimentação criativa sem diferença de slots não emite lote de inventário, mas continua passando pelo evento nativo. Não há callback WASM dedicado de nascimento/interação.

## Mesa de encantamento

Depositar um item não o encanta automaticamente. A mesa anuncia três opções no `CraftingData 0x2f`, entrada `ENTRY_ENCHANT_LIST=4`, com tamanho BE32, lista limitada, custo, ID/nível e nome; `cleanRecipes=false` preserva o livro de crafting. A escolha é uma proposta `ContainerSetSlot 0x2c` para o slot 0 da janela corrente, com o resultado encantado. O host aceita somente um resultado anunciado, idêntico no ID/quantidade/damage/tags tipadas.

Até 15 estantes são contadas no anel de raio dois, em duas alturas, com os blocos intermediários livres. Não há carregamento síncrono de chunks nem geração durante essa consulta. Trocar item/estantes invalida ofertas; escolha antiga, janela antiga, item adulterado, transferência pendente, falta de lápis ou XP são recusados com ressincronização. Escolha confirmada não pode ser cobrada de novo.

Há três famílias por tipo: proteção/fogo/explosão em armadura; afiação/julgamento/ruína dos artrópodes em espada/livro; eficiência/inquebrável/fortuna em ferramentas básicas; força/impacto/chama em arco. Cada oferta aplica **um** encantamento. Os níveis/custos são uma distribuição própria e determinística, não o RNG nem toda a tabela vanilla. Estantes ampliam potência e requisito; a terceira opção chega a exigir nível 30. Selecionar opção 1/2/3 consome 1/2/3 lápis e níveis, respeitando o requisito de nível anunciado. Criativo não paga XP, mas usa o lápis real. Os poderes efetivos continuam limitados ao sistema de encantamentos já documentado.

Inventário, custo e custódia privada passam pelo veto InventoryTransaction/Crafting do dono e são confirmados na mesma fronteira do journal. Cancelamento não cobra XP ou lápis. A continuação [STATION_INTERFACES.md](STATION_INTERFACES.md) substitui os slots compartilhados por custódia privada e acrescenta preview/confirmação/renomeação da bigorna. WorldTransaction permanece para automações reais de blocos.

## Referências e validação

Referência histórica fornecida pelo operador: commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`, `Ageable.php` (metadata byte índice 14, bit 0), `InteractPacket.php`, `CraftingDataPacket.php::writeEnchantList/encode` e `EnchantInventory.php::onEnchant`. Foram consultados campos e sequência, sem copiar/executar PHP. Regras de criação, movimento e distribuição de encantamentos desta implementação não são declaradas equivalência exata da referência.

```bash
source scripts/dev-env.sh
bash scripts/check.sh
# Validação adicional Linux/Docker após construir a imagem:
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:animals-enchanting .
python3 scripts/docker_survival_smoke.py --image aetheris-enterprise:animals-enchanting
```

Testes incluem seis espécies, nascimento único, alimento/alcance/visibilidade, vetos, crescimento, dimensões, ovos, espaço/cota, congelamento fora do cache, snapshots antigos/novos e CRC. UDP assinado cobre criação/ordenha/restart e veto WASM da ação 12; o cenário de sistemas testa oferta real, veto, escolha, custo e persistência. Resultados executados: [animals-enchanting.json](../validation/animals-enchanting.json).

**NOT VERIFIED:** gestos/interface/renderização no iPhone original, inclusive seleção de ofertas e tamanho dos filhotes. **NOT MEASURED:** capacidade/densidade/p95/p99 de animais e mesas. **NOT IMPLEMENTED:** domesticação, comércio de aldeões, reprodução de todas as espécies, lã/tosa e comportamentos completos de mobs/bosses; paridade integral de custos/gestos da bigorna, montarias/veículos/pesca, agricultura/redstone geral, lava/iluminação lateral e todas as regras/receitas vanilla. Próximos trabalhos devem usar o estado e os eventos existentes, mantendo limites e recuperação conjunta.
