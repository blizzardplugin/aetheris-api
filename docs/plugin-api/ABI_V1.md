# ABI WASM v1

Contrato experimental versionado, sem WASI, rede ou filesystem. Manifestos desconhecidos, capacidades não implementadas e versões diferentes de 1 são rejeitados. A extensão de gameplay preserva os imports e exports existentes: `plugins/hello-world` continua executável sem alterações.

| Import | Assinatura Wasm | Limite/semântica |
| --- | --- | --- |
| log | `(i32 ptr, i32 len) -> i32` | UTF-8, 1..1024 bytes, no máximo 64 mensagens retidas |
| register_command | `(i32 ptr, i32 len) -> i32` | capacidade commands; no máximo 16 nomes; retorna índice ou -1 |
| subscribe_tick | `() -> i32` | capacidade events; retorno 0 ou -1 |
| subscribe_event | `(i32 kind, i32 priority) -> i32` | capacidade events; prioridade -1000..1000; uma assinatura por kind; 0 ou -1 |
| event_len | `() -> i32` | bytes do snapshot corrente; -1 fora de on_event |
| event_read | `(i32 ptr, i32 capacity) -> i32` | copia snapshot inteiro para a memória do módulo; capacity 0..32768; bytes copiados ou -1 |
| event_cancelled | `() -> i32` | 0/1 durante on_event; -1 fora dele |

Imports que exigem capacidade não são vinculados quando ela está ausente; tentativa de importá-los impede a instalação. Registros são aceitos apenas durante inicialização, antes de fechar `on_enable`.

Os hooks `on_load`, `on_enable`, `on_disable`, `on_unload`, `on_error` são exports obrigatórios `() -> ()`. Assinar ticks exige `on_tick(i64) -> ()`. Registrar comandos exige `on_command(i32) -> ()`. Assinar gameplay exige **`on_event(i32 kind, i64 player) -> i32`**. Retorno 0 preserva a decisão; 1 cancela. Outros retornos invalidam o contrato, desativam a instância e cancelam a operação corrente.

## Eventos e snapshots

| Kind | Evento | Payload copiado por event_read |
| --- | --- | --- |
| 1 | PlayerChatEvent | Texto UTF-8, 1..256 bytes, sem caracteres de controle |
| 2 | BlockBreakEvent | x/y/z como três i32 little-endian, 12 bytes |
| 3 | BlockPlaceEvent | x/y/z como três i32 little-endian, seguido de ID u8 legado, 13 bytes |
| 4 | PlayerMoveEvent | Posição candidata dos pés x/y/z como três f32 little-endian finitos, 12 bytes |
| 5 | PlayerCommandEvent | Nome sem barra/argumentos, 1..32 bytes ASCII minúsculos ou `_` |
| 6 | InventoryTransactionEvent | Origem u8, contagem sinalizada u8; até 16 diferenças (12 ou 62 bytes), máximo 994 bytes |
| 7 | WorldTransaction | Ator zero; contagem sinalizada u8, coordenadas xyz e diferenças (23 ou 73 bytes), máximo 4096 bytes |

A extensão de inventário é aditiva no ABI v1: kinds 1..5 e suas codificações permanecem iguais. Kind 6 usa origem 1=proposta criativa, 2=crafting, 3=balde, 4=transferência conservativa, 5=mineração/colocação, 6=consumo de alimento, 7=desgaste de arma/armadura em combate. Cada diferença contém área u8 (0 mochila/1 armadura/2 recipiente aberto), slot u8 e dois itens de cinco bytes: ID u16 LE, quantidade u8, metadata u16 LE. Slots são reais, 0..35/0..3/0..53; não são índices de janela/hotbar de rede. Air é integralmente zero. Slots repetidos, lote vazio, mais de 16 diferenças, valores estruturais inválidos ou estados iguais são rejeitados antes de executar guest. Não há NBT, pointers ou snapshot do inventário inteiro.

O engine primeiro verifica catálogo/receita/materiais/espaço, deriva as diferenças e consulta listeners nativos e WASM. Retorno de cancelamento, erro nativo ou trap impedem o commit inteiro. Propostas idênticas ao estado atual, espelhos de hotbar/armadura e alterações de seleção não despacham transação. Coleta de água consulta o inventário antes de remover a fonte: cancelamento mantém fonte e balde. Despejar em criativo mantém o item e passa somente pelo BlockPlaceEvent. Fluxo automático continua sem evento de jogador.

O SDK Rust disponibiliza `InventoryTransaction::parse(payload)`, `action()` e `changes()` sem alocador, sobre o buffer copiado por `Event::read`. `plugins/sdk-example` assina kind 6 e demonstra política **opcional** que nega diamantes/capacete de diamante, crafting de tábuas e coleta de água. Não é habilitado pela configuração padrão e não é uma permissão de engine. Um módulo desativado por trap deixa de proteger futuras operações.

Itens já persistidos não são reavaliados retroativamente por esses callbacks. Transferências survival/recipientes, mineração, colocação e alimentação também consultam o hook antes de confirmar. Há journal conjunto para jogador/terreno/block entities. O snapshot não inclui coordenadas/identidade do recipiente; `area=2` refere-se apenas à janela corrente. Ações que precisariam alterar mais de 16 slots são recusadas integralmente. Não há hook de jogador para progresso automático da fornalha. Plugins compilados com SDK anterior podem rejeitar origens/áreas novas; atualizar o decoder é necessário. Aceitação original no iPhone segue NOT VERIFIED.

Snapshots de blocos exigem y em 1..127; colocação não recebe ID zero. São decisões já verificadas pelo proprietário de simulação. O ABI não permite editar payload, posicionar jogadores nem consultar/mutar livremente Player/World. Cancelar movimento mantém a posição autoritativa anterior e solicita correção; cancelar blocos preserva o mundo.

`player` contém os bits de um **PlayerHandle**, derivado de ConnectionId não-zero e nunca reutilizado nesta execução. O valor pode usar o bit de sinal de i64: não o interprete como número positivo, índice ou ponteiro. O callback recebe somente o jogador associado à decisão corrente. Guardar esse número não concede acesso posterior ao jogador; nenhum import resolve handles arbitrários. Não há handles de Player/World mutáveis, referências Rust ou raw pointers.

Ponteiros `ptr` referem-se exclusivamente à memória linear exportada como `memory`. Faixas inválidas e capacidade insuficiente retornam -1 sem escrita parcial. `event_read` copia no máximo 32768 bytes e só funciona durante o callback; o contexto é removido imediatamente após o retorno/trap, antes de `on_error`. Não há callback assíncrono ou efeito atrasado.

## Ordem, limites e falhas

O proprietário de simulação chama `PluginManager::begin_tick(tick)` antes dos inputs e `dispatch_gameplay(event, cancelled)` antes de publicar a decisão. Dispatch é síncrono, por prioridade crescente e nome de plugin em ordem lexical. Cancelamento é monotônico: retornar 0 nunca desfaz cancelamento anterior. Os módulos observam esse estado por `event_cancelled`.

Cada callback tem o teto `execution_fuel` do manifesto. Comandos, ticks e eventos compartilham um orçamento agregado de **quatro vezes esse teto por plugin/tick**, no máximo 4 milhões de unidades. A admissão exige saldo para o teto inteiro da próxima chamada, mas desconta somente o consumo medido; saldo inferior ao teto rejeita a chamada sem confundir cota agregada com trap de combustível. Lifecycle e cleanup recebem combustível próprio finito. Apenas um índice de tick novo e crescente renova o orçamento; repetir ou retroceder o tick não o renova. Há no máximo **128 callbacks de gameplay por tick**, somando todos os módulos; no máximo seis assinaturas por módulo e 16 módulos no servidor. Limites de memória são tetos, não reservas.

Esgotamento de cota cancela a decisão corrente e reporta erro, mantendo o módulo saudável habilitado. Trap, fuel esgotado dentro da chamada ou decisão inválida desativam o módulo e removem suas assinaturas/comandos. Isso contém falhas de execução sob o modelo de ameaça documentado; não contém bugs do próprio Wasmtime, abort, OOM do processo ou falhas do sistema operacional. A operação atual falha fechada, mas um plugin desativado não protege futuras operações: proteções obrigatórias devem ser regras do engine, não depender exclusivamente de disponibilidade de um plugin opcional.

## Exemplo executável

`plugins/example-events/plugin.wat` registra Chat/BlockBreak/BlockPlace. Copia snapshots e cancela chat que começa com `bloquear:` e alterações de blocos na área x/z de -2 a 2. O exemplo é opcional; habilite acrescentando ao `config/server.toml`:

```toml
[[plugins]]
manifest = "../plugins/example-events/plugin.toml"
module = "../plugins/example-events/plugin.wat"
```

O WAT completo é executado diretamente por Wasmtime. Os testes cobrem leitura de payload, proteção, cancelamento monotônico, capacidade ausente, ponteiros inválidos, traps, loops sem término, retorno inválido e cotas. Para distribuir `.wasm`, compile o WAT; caches JIT serializados externos não são aceitos.

`plugins/hello-world` registra `ola` e assina ticks. `on_command` recebe somente índice, sem argumentos/CommandSender; no servidor, a saída do comando é encaminhada ao jogador que o invocou e ao console. `log` em callback de evento continua saída operacional, não uma função de mensagem arbitrária para Player.

Recarga por `PluginManager::install` inicializa o candidato antes da troca. Falha do candidato mantém o anterior. Se shutdown antigo falhar após aprovação, a nova instância permanece instalada e o erro declara esse resultado. Não há rollback de efeitos de shutdown nem promessa de preservação de estado; o comando público de reload ainda não existe. Lua opcional já possui supervisor isolado (LUA.md). Dependências declarativas têm validação/grafo antes de aceitar tráfego. Recarga pública entre runtimes e setters arbitrários de gameplay permanecem ausentes. Scheduler WASM e extensões de snapshots/eventos estão implementados no [contrato aditivo](PLATFORM_EXTENSION.md).

Overhead de eventos WASM sob carga: **NOT MEASURED**. As cotas tornam o trabalho finito, mas não provam 20 TPS; os testes de correção não substituem profiling/benchmarks.

## Player/World e SDK guest

Capacidades `players_read` e `world_read` habilitam imports independentes. `player_name(i64 handle,i32 ptr,i32 capacity)->i32` copia UTF-8; `player_position` tem mesma assinatura e copia 12 bytes f32 little-endian; `player_world(i64)->i64` retorna handle de mundo ou zero. `world_block(i64 world,i32 x,i32 y,i32 z)->i32` retorna ID | metadata<<8, ou -1. Demais erros de getters retornam -1.

Só o jogador corrente pode ser consultado durante on_event. O contexto usa estado autoritativo anterior à decisão. A janela contém os pés e o bloco alvo de break/place ou abaixo dos pés em outros eventos; máximo estrutural 32 blocos. Ausência não gera/carrega chunks e não faz I/O no tick. Getters fora de contexto, outro handle, buffer insuficiente/inválido ou import sem capability são rejeitados. Não há setters nem acesso geral a entidades/inventário. SDK executável e exemplo em sdk/rust e plugins/sdk-example.

## Extensão de comandos nativos integrados

O ABI continua v1 e `on_command(i32)` permanece compatível. O host fornece importações aditivas:

| Importação em `aetheris` | Assinatura WASM | Requisito |
| --- | --- | --- |
| `command_arg_count` | `() -> i32` | capability `commands`; quantidade de argumentos do callback |
| `command_arg_read` | `(index:i32, ptr:i32, capacity:i32) -> i32` | copia UTF-8 para memória do guest; retorna bytes ou -1 |
| `dispatch_command` | `(ptr:i32, len:i32) -> i32` | capability `server_commands` e `commands`; solicita comando nativo como jogador corrente |

`server_commands` só é suportada no runtime WASM. Solicitações são limitadas a quatro por plugin entre drenagens, com linha de até 256 bytes; são executadas após o callback. O host repete a autorização de usuário, rejeita delegação ao console e não permite encadear comandos de outros plugins WASM/Lua. Falha do callback descarta solicitações pendentes. Imports não concedem filesystem/rede nem referências ao proprietário da engine. Fora de um callback de comando, a delegação é rejeitada.

O SDK Rust oferece `CommandContext::{arg_count,arg_read,dispatch}`. O exemplo opcional `plugins/admin-bridge` solicita `/doctor` por `/adminhealth`; jogador sem privilégio recebe recusa. As capacidades de plugin e permissões do jogador são camadas distintas. Veja [módulos integrados](BUILTINS.md).


## Metadados declarativos de comandos

A tabela opcional `[commands.nome]` declara `aliases`, `permission`, `default` e `usage`, tanto para WASM quanto Lua. O módulo registra o nome canônico pela API existente; o host valida as declarações contra o registro real e autoriza nomes/aliases antes do callback. Uma declaração sem `default` exige operador confiável ou grant exato; comandos de manifestos antigos sem declaração preservam o acesso público existente. Políticas: `everyone`, `operator` e `console`. Os imports e o ABI v1 permanecem iguais. Contrato completo em [COMMAND_PERMISSIONS.md](COMMAND_PERMISSIONS.md).
Só o jogador corrente pode ser consultado durante on_event. O contexto usa estado autoritativo anterior à decisão. A janela contém os pés e o bloco alvo de break/place ou abaixo dos pés em outros eventos; máximo estrutural 32 blocos. Ausência não gera/carrega chunks e não faz I/O no tick. Getters fora de contexto, outro handle, buffer insuficiente/inválido ou import sem capability são rejeitados. Não há setters nem acesso geral a entidades/inventário; kind 6 expõe somente diferenças da operação corrente. SDK executável e exemplo em sdk/rust e plugins/sdk-example.

## Melee e consumo: continuação de e6fe55f

InventoryAction::Combat=7 é aditivo e mantém os bytes de 1..6. Um ataque valida alcance/visibilidade/cooldown, consulta EntityDamageEvent nativo (DamageCause::PlayerAttack contém o handle do agressor) e consulta lotes de equipamento de ambos os participantes antes de mudar qualquer inventário/saúde. Cancelamento em qualquer participante preserva ambos; a interface é corrigida. Com dano aceito, os snapshots de ambos entram no journal conjunto existente. Isso não oferece um snapshot mutável multiparte ao guest. Trap cancela o ataque atual e segue a política existente de desativar o módulo.

Guests antigos que recusam origem desconhecida podem cancelar combate com desgaste; recompile com o SDK atualizado ou trate a nova origem explicitamente. Eventos Damage/Death agora possuem kinds aditivos 15/16 no [contrato compartilhado](PLATFORM_EXTENSION.md); a morte é notificação, não decisão reversível. Sopas/beterraba/cenoura dourada/variantes de peixe usam Consume=6, incluindo diferenças da tigela devolvida antes do commit. Efeitos, poções e drops como entidades foram implementados nos [contratos de survival](../gameplay/SURVIVAL_SYSTEMS.md); isso não acrescenta automaticamente novos kinds WASM.

## Extensão de survival: tags e automação

Ações novas do kind 6: Drop=8, Pickup=9, Projectile=10. Ações 1..7 e seu byte permanecem iguais. Contagem com bit 0x80 seleciona itens de 30 bytes: id u16 LE, count u8, data u16 LE e 25 níveis u8 de encantamentos. Sem esse bit, item continua com cinco bytes. Registro de inventário: área/slot (2 bytes), before/after (5 ou 30 cada). Não aceite comprimentos/tags fora dos limites.

Kind 7 recebe `player=0` e não oferece snapshot/getters de jogador. Header: contagem 1..16, bit 0x80 para tags. Registro: xyz i32 LE (12 bytes), slot u8, before e after (5 ou 30 bytes). Total precisa caber em 4096 bytes; até 16 registros são permitidos. A origem é uma automação de recipientes; retorno 1 veta o lote inteiro. Contexto removido depois do callback. `WorldTransaction::parse` no SDK valida tamanho, posições/slots únicos e itens. `plugins/survival-observer` usa o mesmo SDK e não é ativado por padrão.

Mudança de fonte nativa: `GameplayEvent::player()` retorna Option; WorldTransaction não possui jogador. Parsers antigos devem recusar extensões desconhecidas e ser recompilados antes de proteger operações novas. Detalhes de gameplay e migração em [SURVIVAL_SYSTEMS.md](../gameplay/SURVIVAL_SYSTEMS.md).

## Conciliação de administração com survival

InventoryAction Administrative usa **11**. Transfer permanece 4; ações 1..10 mantêm seus valores. Parsers antigos que desconhecem 11 devem ser atualizados para proteger give/clear. A extensão usa o mesmo kind 6, identificação de itens com tags e limite de 4096 bytes. O SDK público e seus exemplos reconhecem a ação. Políticas de comando podem usar `default="denied"`: jogadores precisam de grant exato com autoridade Trusted, inclusive operadores; o console mantém a autoridade local.

## Interações com animais

A ação **Animal=12** amplia kind 6 sem reutilizar 1..11. Feeding/ordenha/ensopado consultam InventoryTransaction antes de alterar slots e entidade. Criativo pode alimentar sem diferenças de slots, caso em que não há lote de inventário; EntityInteractEvent nativo continua cancelável. EntityBreedEvent nativo permite veto/erro antes de criar o filhote e aplicar cooldown aos dois pais. Estes eventos não têm kind WASM dedicado. Atualize/recompile parsers e políticas para aceitar ou vetar 12 explicitamente; valores desconhecidos continuam recusados.

## Nomes tipados e estações privadas

O bit **0x40**, sempre acompanhado de 0x80, sinaliza itens de **62 bytes**: os 30 anteriores e 32 bytes de nome UTF-8 com preenchimento zero. Contagem = header & 0x3f, 1..16. Sem 0x40, codificações anteriores permanecem byte a byte. Kind 6 usa registros de 12, 62 ou 126 bytes; kind 7 usa 23, 73 ou 137. Nome com UTF-8 inválido, controle ou bytes não zero após o primeiro zero é recusado. Nomes distinguem identidades de pilha. O teto de event_read passa a 4096; parsers antigos devem recusar flags/contagens desconhecidas. Recompile guests, use o SDK atualizado e buffers de 4096 bytes se processar lotes personalizados. Os exemplos oficiais usam esse limite.

Encantar e confirmar bigorna emitem kind 6/Crafting com o dono real, incluindo slots privados e diferenças reais na mochila. Não emitem WorldTransaction de um bloco cujos slots não mudaram. Fechar/recuperar custódia é devolução obrigatória de propriedade, não pode ser vetado e não emite Crafting. Kind 7 continua reservado a automações reais. O resultado da bigorna é virtual até a confirmação e não aparece como item real no snapshot da estação. Detalhes em [STATION_INTERFACES.md](../gameplay/STATION_INTERFACES.md).

## Agricultura — extensão aditiva kind 8

O evento Agriculture preserva kinds 1..7 e as ações de inventário existentes. Usa ator opcional (zero para ambiente), causas 1..9 e registros readonly de antes/depois, com veto síncrono antes do lote. Limite de 128 blocos/2051 bytes; SDK `agriculture::Agriculture` valida causa, comprimentos, coordenadas, metadata e duplicações. O payload e as garantias estão em [AGRICULTURE.md](../gameplay/AGRICULTURE.md). Não é um setter geral do WASM.


## WeatherChange — extensão aditiva kind 9

`on_event(9, 0)` recebe proposta climática sem jogador fictício, sob capability `events`. Payload readonly little-endian de 15 bytes: world:u64 não zero, before:u8, after:u8, cause:u8, duration_ticks:u32 (1..1728000). Estados 0 clear, 1 rain, 2 storm, 3 thunder sem chuva; causas 1 Cycle, 2 Command, 3 Api. Retorno 1/trap/fuel veta antes de estado, hidratação ou rede. O SDK expõe EventKind::WeatherChange e weather::WeatherChange::parse. IDs 1..8 e ações de inventário permanecem válidos. Comandos climáticos delegados por plugins mantêm verificação da permissão do jogador. Contrato, persistência e limites em [WEATHER.md](../gameplay/WEATHER.md).


## Atualizações de superfície no lote kind 8

Causas aditivas 10 Snow, 11 Freeze e 12 Melt compartilham o payload e o veto do lote Agriculture. Support=7 e Wash=9 também se aplicam à neve. Ator natural continua zero; colocação manual tem ator e passa por BlockPlace/InventoryTransaction. IDs de eventos e causas anteriores são preservados. O SDK atual aceita causas 1..12; plugins com decoder antigo estrito precisam atualização para processar as novas causas. Consulte [SNOW_AND_BIOMES.md](../gameplay/SNOW_AND_BIOMES.md).

### Redstone (extensão aditiva do lote kind 8)

Causas 13=Redstone, 14=Piston e 15=Dispense acrescentadas, preservando 1..12. O mesmo lote de até 128 alterações protege circuitos, movimento atômico e ações especiais; ator zero identifica ambiente. Interações conservam o ator jogador. A saída analógica de comparador pode mudar com o mesmo ID/metadata ligado: nesse caso o lote contém o estado de bloco observado antes/depois e continua cancelável. Mudanças de contêineres usam kind 7 em lotes de até 16 slots, **todos autorizados antes de aplicar terreno/slots**. SDKs estritos devem atualizar o decoder. Não há nova capability de mutação arbitrária; [contrato completo](../gameplay/REDSTONE.md).

## Veículos e explosões — extensão local aditiva

Kinds 10=VehicleInventory, 11=VehicleInteract e 12=Explosion usam os payloads e atores descritos em [MECHANICS_CONTINUATION.md](../gameplay/MECHANICS_CONTINUATION.md#api-e-persistência). Todos incluem handle do mundo. Kind 10 prefixa mundo/EID à transação existente, origem Transfer, somente área Container e slots 0..26. Kind 11 tem 17 bytes; kind 12, 24. Nenhum concede setter, privilégio de console ou novo import. Falha ou veto impede a decisão correspondente. As causas do lote kind 8 acrescentam 16=Explosion, 17=Lava, 18=Fire; inventário kind 6 acrescenta origem 13=Vehicle.

## Criaturas e lotes de mundo

Guests da entrega local anterior que codificaram Graze=13/MobExplosion=14 precisam migrar para 19/20 e ser recompilados. Os valores publicados 13/14 permanecem Redstone/Piston; a integração não altera esse contrato.

O kind 8 aceita Graze=19, MobExplosion=20, Anvil=21 e ItemFrame=22; adiciona EndermanPickup=23,
EndermanPlace=24 e MobDoor=25, preservando layout e discriminantes anteriores.
Graze restaura lã após aprovação; pegar/recolocar transfere custódia somente
após o veto; porta por IA não fabrica ator jogador. MobExplosion agora descreve
os lotes completos de terreno de creeper/ghast. O veto de terreno impede a
explosão inteira, inclusive dano; cada alvo conserva veto de dano independente.
Explosion kind 12 permanece o veto inicial da explosão completa.
`EntityItemPickupEvent` e `EntityBreedEvent` são apenas nativos nesta revisão;
não se anuncia exposição WASM automática. Interações de domesticação/tosa/tintura
com diferenças de slots continuam em InventoryTransaction (kind 6), ação Animal=12.
Mão vazia/criativo sem diferenças não emite transação fictícia; EntityInteractEvent
permanece o veto nativo dessas decisões. Contrato: [ECOLOGY.md](../gameplay/ECOLOGY.md).

## Equipamento de equinos

Sela/armadura/carga usam o mesmo InventoryTransaction kind6, ação Transfer=4 e área Container nos índices reais (0=sela, 1=armadura, 2..16=carga). O veto precede qualquer alteração conjunta de mochila/entidade; mirrors de equipamento não concedem itens. Consumo direto usa Animal=12. O enum nativo de interação ganhou Equipment/Chest, sem novos discriminantes no ABI binário de inventário. Compatibilidade visual original e campos inferidos constam em [EQUINE_EQUIPMENT.md](../gameplay/EQUINE_EQUIPMENT.md).

## Histórico de trabalho dos itens

Bit 0x20, acompanhado de 0x80/0x40, acrescenta RepairCost u32 LE após o nome: item 66 bytes, registros kind 6 de 134 bytes e kind 7 de 145. Contagem = header & 0x1f, ainda 1..16; valores acima de i32::MAX, flags incompletas e tamanhos incorretos são recusados. Os layouts antigos não mudam quando todos os históricos são zero. SDK e guests precisam ser recompilados para reconhecer a extensão. Causa de blocos aditiva 21=Anvil protege desgaste/quebra junto de InventoryTransaction/Crafting; causas 1..20 preservadas. Contrato e migração em [ENCHANTMENTS_AND_ANVIL.md](../gameplay/ENCHANTMENTS_AND_ANVIL.md).


## Propriedades de itens em livros, mapas e molduras

A extensão preserva API_VERSION=1 e os bytes antigos quando as propriedades são vazias. Em kind 6, **0xff depois de action** anuncia um header adicional (contagem 1..16 com bits 0xe0 obrigatórios). Em kind 7, **0xff no primeiro byte** anuncia esse header. O marcador era uma contagem inválida nos decoders antigos; guests antigos recusam o lote e devem ser recompilados com o SDK atual antes de usar itens com propriedades. O wrapper de VehicleTransaction reutiliza o decoder kind 6.

Cada item estendido contém os 66 bytes anteriores e **297 bytes** de ItemProperties: lore UTF-8[256], cor RGB+1 u32 LE (zero=None), map_id u64 LE, book_id u64 LE, Unbreakable u8 0/1, CanDestroy[8] e CanPlaceOn[8] em IDs legados ordenados (zero termina), book_revision u32 LE. Total: item 363, registro kind 6=728 e kind 7=739 bytes. Lore é preenchido com zeros, no máximo 16 linhas; referências, cor e listas têm validação canônica. Livro exige ID340/count1/revisão positiva; mapa exige ID358/count1. O SDK recusa registros malformados antes de iterar.

O teto de event_read/Event::read passa a 16384 bytes; um lote completo de 16 diferenças cabe nesse limite. Não amplia buffers de texto/comandos nem cotas de memória/tabelas WASM. Exemplos oficiais usam buffer de 16384 e o observador dispõe de fuel limitado para esse parser. Metadados pertencem à identidade/conservação: não são autorização para criar itens. Conteúdo de livros e pixels permanecem na biblioteca do mundo, com API de host e comandos autorizados; não são copiados integralmente para cada evento.

A causa de bloco **22=ItemFrame** cobre inserção/rotação/retirada de molduras; um evento de rotação pode ter before/after de bloco iguais, pois muda a tile. Alterações do item em moldura também consultam WorldTransaction; consumo do jogador consulta InventoryTransaction. Falha/veto precede toda mutação. Ver [BOOKS_MAPS_AND_ITEM_PROPERTIES.md](../gameplay/BOOKS_MAPS_AND_ITEM_PROPERTIES.md).


## NBT histórico adicional

O marcador **254** substitui 255 quando algum item contém NBT adicional; o header seguinte e os 66 bytes básicos de item permanecem iguais. As propriedades têm **811 bytes**: os 297 existentes, comprimento u16 little-endian e 512 bytes de composto NBT little-endian com cauda zero. Campos tipados não podem aparecer novamente na extensão; campos adicionais de `display` são mesclados sem substituir nome/lore. Todo valor adicional participa da identidade/conservação do item.

O item ocupa 877 bytes; uma diferença kind 6 ocupa 1756 e kind 7 ocupa 1767. Até 16 diferenças cabem no teto atual de **32768 bytes** de `event_read` / `Event::read`. Os formatos anteriores, inclusive o marcador 255, continuam legíveis e byte a byte iguais sem NBT adicional. O SDK valida 254, comprimento, estrutura e cauda antes de iterar; guests anteriores devem ser recompilados. Exemplos oficiais usam buffers de 32768 bytes. Os limites de manifesto, texto/comando e memória do módulo não mudam.

O exemplo `sdk-example` usa agora execution_fuel=1000000, como o observador oficial, para processar o buffer de 32768 bytes e os registros ampliados. Essa é a cota explícita do manifesto do exemplo; cada plugin mantém sua própria cota e orçamento agregado. O cenário de migração integral inclui transferências reais com NBT adicional passando pelo guest compilado.

## NBT externo e dados históricos

O marcador **253** seleciona propriedades de **827 bytes**: 811 anteriores mais uma chave de conteúdo de 16 bytes. Chave zero significa ausência de NBT externo; chave não zero exige comprimento inline zero. O item ocupa 893 bytes; 16 diferenças continuam abaixo de 32768 bytes. Os layouts 254/811 e 255/297 continuam legíveis. `sdk::legacy::HistoricalNbt::item(hash, offset, buffer)` lê o composto adicional completo no mundo ativo, em faixas de até 4096 bytes; exige `historical_nbt = true`. `size(key)` / `read(key, ...)` também acessam extensões históricas de entidade/tile/perfil/mapa. Não são getters de atributos vivos, nem execução da semântica de campos desconhecidos.

| Import `aetheris` | Assinatura i32 | Resultado |
| --- | --- | --- |
| `historical_nbt_size` | key_ptr, key_len | tamanho ou -1 |
| `historical_nbt_read` | key_ptr, key_len, offset, dest_ptr, capacity | bytes copiados ou -1 |
| `legacy_data_size` | path_ptr, path_len | tamanho ou -1 |
| `legacy_data_read` | path_ptr, path_len, offset, dest_ptr, capacity | bytes copiados ou -1 |
| `legacy_data_write` | path_ptr, path_len, data_ptr, data_len | 0 para proposta aceita; -1 em erro |

`legacy_data = true` permite ler/substituir arquivos apenas sob o nome do próprio manifesto. Caminhos são relativos, sem segmentos vazios, `.`/`..`, controles, barra invertida ou drive. Não há I/O de filesystem no callback. Limites: 1024 arquivos, 1 MiB por arquivo, 4 MiB por mundo; até 16 tentativas de escrita/1 MiB por callback, incluindo tentativas rejeitadas, e 1024 chamadas/4 MiB solicitados de leitura para as APIs históricas. As cotas são conferidas antes da cópia da memória guest e renovadas a cada callback/hook. O caminho completo `<manifesto>/<relativo>` tem até 256 bytes. Leitura após escrita no mesmo callback vê a proposta. Callback/hook com trap descarta suas escritas, inclusive quando on_unload posterior termina com sucesso. Escritas bem sucedidas são aplicadas pelo proprietário na transação do mundo. Confirmação da import não é ACK de fsync. SDK: `legacy::LegacyData::{size, read, write}`.

Dados de callbacks de evento/comando pertencem ao mundo ativo; ticks globais e desligamento pertencem ao primário. A troca de mundo confirma propostas anteriores antes de trocar o contexto. Leituras sem capacidade não têm o import vinculado. `historical_nbt` é separado de `legacy_data` para não conceder acesso a metadados históricos de terceiros a um plugin autorizado apenas a seus arquivos.


## Placas e caldeirão — extensão aditiva do lote kind 8

Causas **26 Cauldron** e **27 SignEdit**, sem renumerar 1..25. SignEdit descreve o mesmo bloco antes/depois, pois a alteração é no texto da tile; o texto só é alterável pelo evento nativo `SignChangeEvent`. Caldeirão inclui níveis antes/depois e consulta inventário antes do commit. SDK `agriculture` aceita 1..27. `EntityInteractEvent` nativo acrescenta Cure/FishingPull ao final das variantes; não há novos kinds WASM para eles. [Contrato](../gameplay/LEGACY_INTERACTIONS.md).

## Extensão local de plataforma

Entity/Inventory/CommandSender, tarefas por instância e todos os tipos de evento de gameplay expostos pelo GameEvents têm os contratos e limites em [PLATFORM_EXTENSION.md](PLATFORM_EXTENSION.md). Numeração 1..12 e causas 1..27 anteriores preservadas. Exemplos Rust/Lua atualizados; APIs históricas permanecem específicas de WASM.

## Viagem dimensional — extensão aditiva

Kind **21 DimensionTravel**, ator jogador ou zero para entidade. Payload de **50 bytes LE**: mundo de origem u64, destino u64, EID u64 (zero para jogador), dimensão origem u8, dimensão destino u8, posição origem 3×f32, posição destino 3×f32. Mundos devem ser handles distintos não nulos; dimensões 0/1 opostas; posições finitas. O SDK `NativeEvent::parse` valida comprimento e todos os campos antes de iterar. Veto/trap precede custódia e movimento. Não concede mutação arbitrária ou nova capability.

Causa de blocos **28 Portal** adicionada após 26/27, sem renumerar contratos anteriores. Molduras grandes preflightam todos os lotes antes de aplicar; guests com decoders estritos antigos precisam recompilar com o SDK atual. Explosion kind 12 e SDK aceitam força até **5** para camas no Nether. [Contrato funcional](../gameplay/DIMENSIONS_AND_PORTALS.md).
