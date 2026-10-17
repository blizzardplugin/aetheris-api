# Survival básico e contêineres históricos

> **Registro histórico.** As listas de ausências e os formatos desta página registram a primeira entrega de baús/fornalhas. Funis/máquinas, combate, criaturas, agricultura/redstone, veículos e itens especiais foram implementados depois. Estado atual em [ITEMS.md](ITEMS.md), [SURVIVAL_SYSTEMS.md](SURVIVAL_SYSTEMS.md) e [formatos](../storage/FORMATS.md).

AETHERIS ENTERPRISE — Engenharia brasileira. Desempenho sem fronteiras.

Esta etapa implementa baús simples/duplos e fornalhas com interfaces reais, transferências conservativas e persistência conjunta. **Survival completo e todos os contêineres da 0.15.10 permanecem PARTIAL.** A abertura visual e os gestos de inventário no iPhone original são **NOT VERIFIED**. Não confundir os recipientes do Minecraft com contêineres Docker.

A fundição foi ampliada na [continuação de crafting e fundição](CRAFTING_AND_SMELTING.md): 27 entradas, XP na coleta manual survival autorizada e automação por faces. O texto abaixo registra o escopo original desta etapa; suas menções a receitas/XP ausentes foram superadas pela continuação.

## Ativação sem perder o mundo

O padrão continua `creative`. No arquivo TOML que sua instalação já utiliza, acrescente apenas a opção abaixo dentro da seção `[gameplay]` existente:

```toml
[gameplay]
game_mode = "survival"
```

Não crie uma segunda seção `[gameplay]`. Preserve suas outras opções, autenticação, caminhos e volume. Reinicie ordenadamente depois da atualização do executável/imagem. Não existe comando de jogador que altere o modo ou conceda recursos nesta base. O novo `pvp` é opcional e desativado por padrão; [continuação de física/alimentos/melee](SURVIVAL_PROGRESS.md).

Um mundo já usado no criativo conserva os itens fornecidos anteriormente. Para uma experiência survival nova, use OUTRO diretório de mundo, mantendo o antigo. `config/survival.toml` é uma configuração de referência com landscape-v1, seed 12345, spawn na superfície e diretório separado; autenticação padrão continua `trusted`. Não substitua seu TOML `legacy_local` do iPhone por esse exemplo inteiro. Alterar administrativamente para criativo reinicia necessidades básicas e mantém o inventário; voltar ao survival migra essas necessidades para os valores iniciais.

## Comportamento implementado

| Área | Contrato atual |
| --- | --- |
| Inventário novo | 36 slots vazios em survival; kit antigo mantido no criativo |
| Recursos | Colocação consome uma unidade; balde de água vira vazio no survival; coleta faz a operação inversa |
| Mineração | StartBreak inicia relógio monotônico; RemoveBlock verifica alvo, bloco, ferramenta e duração; AbortBreak cancela; repetição de StartBreak não reinicia crédito |
| Ferramentas | Velocidade básica por material/uso, tiers para alguns minérios e desgaste; ferramenta esgotada desaparece |
| Coleta | Item entra diretamente no inventário; falta de espaço impede quebrar e preserva o bloco. Não há entidade de item/drop no chão |
| Saúde | Queda baseada em posição/colisor do servidor, afogamento após 300 ticks submerso, fome e regeneração básica; sem sincronização dedicada da barra de oxigênio |
| Alimentos | Consumo de alimentos ordinários exige 1,6 s e mesmo item selecionado; incrementa fome/saturação e consome uma unidade. Sem efeitos especiais/poções |
| Morte | Inventário mantido explicitamente; morto não move/usa itens e precisa pedir respawn; saúde zero persiste na reconexão |
| Respawn | Posição configurada e colisão revalidadas; restaura saúde/fome. Não confia nas coordenadas do pedido do cliente |
| Movimento | Sem permissão de voo survival; limite de subida por arco de salto, colisores/crédito temporal existentes. Gravidade/hover/anti-cheat completos continuam pendentes |

A simulação não reproduz integralmente as fórmulas vanilla de dureza, fome, drops ou efeitos. Tempos básicos de grama (0,9 s à mão), terra (0,75 s), madeira (3 s) e pedra sem ferramenta (7,5 s) têm regressão explícita; outros casos ainda precisam de auditoria completa no cliente. Drops variáveis de lápis-lazúli/redstone usam o mínimo determinístico de quatro. Na primeira entrega não havia mobs, criação, agricultura, XP, encantamentos ou redstone; esses sistemas foram acrescentados posteriormente. Progressão vanilla integral continua PARTIAL. Melee entre jogadores survival foi acrescentado na continuação, sem alterar o padrão pvp=false. Armadura é transferível/equipável; defesa/desgaste em melee foram acrescentados na continuação, opt-in por pvp. Posição não é persistida: reconexão utiliza o spawn configurado, sem prometer conservação de dano pendente em uma queda desconectada.

## Baús e fornalhas

Baú tem 27 slots. Dois baús adjacentes compatíveis formam 54 slots na ordem determinística de coordenadas; índices 27..53 pertencem à segunda metade. Colocação impede triplos. Os chunks envolvidos devem estar carregados; não se cria terreno extra para abrir uma interface. Bloco sobre o baú impede abertura. Formar um par fecha interfaces antigas para reabrir com 54 slots; confirmação atrasada de fechamento não encerra a janela nova. Metadados de pareamento e animação de tampa são enviados aos observadores. Remover uma metade fecha sessões que envolvem ambas, preservando o outro recipiente.

Fornalha tem três slots: entrada, combustível e saída. Somente entradas com receita básica e combustíveis implementados são aceitos. Saída permite retirada, nunca inserção/aumento proposto. Trocar o tipo de entrada zera o progresso. Uma receita leva 200 ticks; consumo do ingrediente e criação da saída ocorrem juntos. Saída incompatível/cheia não inicia outro combustível. Carvão/carvão vegetal, bloco de carvão, madeira/derivados, ferramentas de madeira e balde de lava têm durações limitadas; lava deixa um balde vazio. O bloco alterna 61/62 conforme queima. Progresso, combustível e itens são persistidos, sem simular tempo offline.

Receitas básicas incluem pedra a partir de pedregulho, vidro, lingotes/minérios, carvão vegetal, corante de cacto, tijolos e alimentos cozidos disponíveis. Não inclui todas as receitas/funções históricas, XP, esponja com baldes ou eventos especializados FurnaceBurn/FurnaceSmelt.

Ao quebrar um recipiente, seus itens precisam caber integralmente na mochila e passar pelos listeners. Se não houver espaço ou o lote ultrapassar 16 diferenças de slots, a quebra é recusada sem perda parcial. No survival, o bloco recuperável também entra nessa verificação. No criativo, o bloco não é concedido, mas o conteúdo é recuperado. Não há destruição silenciosa de um baú cheio.

**Física do baú implementada conforme a referência:** colisor recuado de 0,0625 a 0,9375 em X/Z e altura 0,9475. Startup, colocação e movimento usam o mesmo limite geométrico, com tolerância de contato de 0,001. Regressões cobrem tampa fracionária, pares, colocação e detecção de penetração. O cliente UDP sintético sobe no baú sem correção do servidor; altura/gestos do iPhone original continuam NOT VERIFIED.

**Continuação implementada:** funis, dispensers/droppers, alquimia, bigorna/mesa, contêineres de veículos e propriedades tipadas foram acrescentados nas revisões posteriores. O catálogo atual anuncia 469 receitas de crafting e 27 de fornalha; estas funcionalidades e limites estão na [matriz consolidada](ITEMS.md).

## Transferências sem criação indevida de itens

A janela 0x2c antiga fornece propostas de slots, sem ID transacional moderno. O servidor agrupa até 16 diferenças por jogador, durante no máximo um segundo. Guarda o estado anterior de cada slot e só confirma quando o multiconjunto de `(ID, damage, quantidade)` anterior e posterior é igual entre mochila, armadura e recipiente. Divisão, junção e troca de pilhas não podem acrescentar itens ou reparar durabilidade gratuitamente. A ordem das propostas pode começar pela origem ou pelo destino.

Operação incompleta, slot/tipo inválido, timeout, fechamento, afastamento, estado alterado por outro jogador, cancelamento de plugin ou cota insuficiente não modifica o estado autoritativo: descarta as propostas e corrige a interface. Revalida distância, existência do bloco, janela e slots antes de confirmar. Duas sessões podem observar o mesmo baú; alterações são serializadas pelo único proprietário da simulação e notificadas aos demais observadores. Uma GUI cliente muito antiga ainda pode mostrar correções temporárias e precisa de aceitação no aparelho original.

`InventoryTransactionEvent` nativo/WASM recebe ações Transfer (4), Block (5), Consume (6) e Combat (7), além das anteriores; área Container (2) tem até 54 slots. Todos os callbacks do lote executam antes da mutação. Um trap cancela a decisão corrente e desativa o módulo conforme o contrato existente; isso não mantém a política para futuras decisões. Eventos Damage/Death desta etapa são nativos, sem equivalência WASM dedicada ainda.

## Journal e recuperação

O worker usa `pending.aetx` (`AETX0001`) como redo journal de snapshot consistente: chunks sujos, inventários alterados (inclusive quem saiu) e listas de block entities são capturados na mesma fronteira de simulação. Somente um lote pode estar em andamento. O arquivo inteiro é validado, sincronizado e renomeado antes de qualquer substituição de destino. Depois todos os destinos são sincronizados, o journal é removido e o diretório é sincronizado no Unix. Um ACK de revisão antigo nunca limpa mutação nova.

Após uma falha, o startup valida e reaplica o lote inteiro **antes** de abrir mundo/login. Replay é idempotente. Falha de escrita encerra o serviço e deixa o journal; journal corrompido impede startup e fica preservado. **Não apague o journal para forçar entrada:** pode haver aplicação parcial de seus destinos. Pare o processo e restaure um backup consistente ou investigue a falha de disco. CRC identifica corrupção acidental, não adulteração por um usuário com acesso de escrita ao servidor.

Cada chunk usa `containers_<x>_<z>.aect`, magic `AECT0001`, coordenadas, lista limitada, itens/progresso e CRC. Arquivos ausentes só representam lista vazia se não houver blocos de recipiente naquele chunk. Dado ausente/incompatível com terreno não recria baú vazio silenciosamente. Schema de jogador v1 é lido sem migração destrutiva; v2 (`AEIN0002`, 245 bytes) acrescenta saúde/fome/saturação/exaustão. Mundo/UUID/domínio de confiança continuam delimitando a persistência.

O protocolo não oferece ACK de durabilidade: a confirmação visual/RakNet antecede potencialmente fsync. Um crash anterior ao journal durável pode desfazer o lote inteiro ainda pendente; o contrato evita metade de uma transferência entre os arquivos participantes, sem prometer perda zero ou transação com servidores externos/plugins. Não há operação física de corte de energia certificada; testes de interrupção/aplicação parcial e falha de I/O são executados em fixtures.

## Limites e custo

- Até 32 block entities por chunk; índices, tipos e pilhas validados na fronteira.
- Até 64 fornalhas atualizadas por tick em ordem circular; catch-up máximo de 20 ticks por visita, sem backlog ilimitado. Uma carga acima desse orçamento pode atrasar a fundição.
- Até 16 propostas por jogador, uma janela ativa e prazo de um segundo; fechamento cancela pendências.
- Journal até 192 MiB, 2048 chunks, 8192 inventários e 2048 listas de block entities. Cópia/arquivo de journal crescem com estado sujo; o operador precisa dimensionar a memória além do cache configurado.
- I/O e fsync continuam no worker. Mudança somente de tile marca revisão sem recalcular/copiar o terreno até capturar o lote e reaproveita wire somente quando sua revisão anterior ainda é válida.

TPS sob carga de fornalhas/transações, latência p95/p99 de fsync, densidade e aceitação física iPhone/Windows desta etapa são **NOT MEASURED/NOT VERIFIED** conforme o tipo de ensaio. Os microbenchmarks de geração anteriores não medem estas mecânicas.

## Referência e testes reproduzíveis

Campos consultados na referência histórica indicada pelo operador, commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`: ContainerOpen/Close/SetContent/SetSlot/SetData, BlockEntityData/BlockEvent, UpdateAttributes, EntityEvent/Respawn/PlayerAction e tipos de Inventory. Respawn utiliza posição dos pés; MovePlayer mantém conversão separada para eye height. `UpdateAttributes` usa `generic.health`/`player.hunger`, sem prefixo `minecraft:` moderno; flight é bit 0x80 e auto-jump 0x40. Cabeçalhos de protocolo consultados LGPLv3; implementação própria Rust/Python, sem copiar/executar PHP. Chunks continuam columns de altura 128, sem cabeçalhos de versões modernas.

```bash
source scripts/dev-env.sh # somente no ambiente cloud preparado
bash scripts/check.sh
python3 scripts/docker_smoke.py --image aetheris-enterprise:survival-containers
```

A suíte inclui testes unitários de conservação/concorrência/cancelamento/limites, journal após aplicação parcial/falha de escrita/corrupção, necessidades e morte/respawn. `containers_survival_smoke.py` percorre operações reais de UDP e reinício com cliente independente. O cenário Docker adicional utiliza o SDK WASM compilado nas novas áreas/origens, com 512 MiB/2 CPUs. Resultados medidos desta sessão ficam em `docs/validation/survival-containers.json`; não representam validação visual do cliente original.
