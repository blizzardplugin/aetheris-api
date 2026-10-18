# Escritas controladas e recarga pública WASM/Lua

Extensão aditiva da ABI v1 sobre `80b7823`, integrada a `b525c0a`/`b9f3c0f` sem remover saúde fracionária, IA, física ou a documentação consolidada. Mantém protocolo 84 e imports anteriores. Não executa PHP nem implementa sua hierarquia de classes. Os mesmos vinte pedidos existem no SDK Rust e no worker Lua isolado.

## Capacidades e operações

Todas as capacidades novas são negadas por padrão. Concedê-las no manifesto é uma autorização do operador para o plugin alterar estado dentro da janela do callback; não depende de o jogador ser operador. A política do comando que expõe a operação deve ser declarada separadamente. Os exemplos `plugins/sdk-writes` e `plugins/lua-writes` exigem operador confiável. `server_commands` continua reautorizando o executor e não concede essas capacidades.

| Capacidade | SDK Rust | Funções Lua |
| --- | --- | --- |
| `players_write` | `Player::set_health`, `set_food`, `set_gamemode`, `teleport`, `set_motion`, `add_effect`, `clear_effects`, `send_message` | `player_set_health`, `player_set_food`, `player_set_gamemode`, `player_teleport`, `player_set_motion`, `player_add_effect`, `player_clear_effects`, `player_send_message` |
| `entities_write` | `Entity::set_health`, `set_motion`, `teleport`, `close`, `add_effect`, `clear_effects`; `World::spawn_mob` | `entity_set_health`, `entity_set_motion`, `entity_teleport`, `entity_close`, `entity_add_effect`, `entity_clear_effects`, `world_spawn_mob` |
| `inventory_write` | `Inventory::set_slots` | `inventory_set_slots` |
| `world_write` | `World::compare_set_block`, `set_time`, `set_weather`; `Player::set_sign` | `world_compare_set_block`, `world_set_time`, `world_set_weather`, `player_set_sign` |

Equivalências funcionais: PocketMine `Player/Entity::setHealth`, `setMotion`, `teleport`, `addEffect`, `removeAllEffects`, `close`; `Player::setFood`, `setGamemode`, `sendMessage`; `Inventory::setItem/setContents` por lote CAS; `Level::setBlock/setTime` e criação de criaturas; `Sign::setText`. As assinaturas são explícitas e limitadas: não são aliases binários das classes PHP. Mundos e EIDs continuam opacos; no Lua, sempre strings decimais canônicas, inclusive valores acima de 2^53.

As leituras ainda exigem `players_read`, `world_read`, `inventory_read`, `entities_read`. Escrita não concede implicitamente seus getters. Slots e entidades necessários à validação são capturados quando há consumidor de leitura **ou escrita**. A janela local de blocos contém até 27 vizinhos do jogador e o bloco explícito do evento, até 32 entradas, somente residentes. Entidades: até 32 e alcance de 64 blocos em contexto de jogador.

## Confirmação e segurança

O import `mutation_write(ptr,len)->i32` recebe bytes copiados da memória linear. `0` significa pedido admitido, `-1` recusa; nunca é ponteiro ou confirmação de aplicação. Cada callback admite até 16 pedidos; WASM conserva até 64 pendentes por instância, Lua até 512 no supervisor. Cada pedido cabe em 32768 bytes. Há nova validação no supervisor Lua depois de receber a resposta do filho.

Um callback que falha, sofre trap, retorna contrato inválido ou perde o prazo não publica seus pedidos. Pedido recusado que o plugin trata explicitamente não cancela os demais pedidos válidos. Erro de candidato também descarta suas gravações. Eventos podem enfileirar alterações, mas elas só são aplicadas fora da pilha da decisão, evitando reentrada. Comandos aplicam depois do retorno; eventos/tarefas são drenados no próximo `tick_plugins`. `Game::flush_plugin_mutations` permite drenagem explícita pelo proprietário e retorna recusas, também registradas com operação/mundo nos logs. Não chamar de dentro de listeners reentrantes. Escritas novas produzidas durante a drenagem ficam para a seguinte.

Cada pedido conserva o mundo capturado; descarregar o mundo, desconectar/morrer ou mudar de dimensão não redireciona pedidos para outro mundo. Handles de jogadores não são reutilizados. Sem jogador no callback, não se fabrica um sender: ticks e tarefas recebem apenas uma janela limitada do mundo principal e suas entidades. Podem escrever tempo/clima e entidades dessa janela, mas não inventário/saúde de um jogador de um comando anterior.

Dano e teleporte de jogador consultam os eventos nativos e WASM/Lua existentes. Reduções de saúde passam por dano/absorção; listeners podem reduzir ou vetar o dano, portanto `set_health` não promete ignorar proteções. Saúde aceita `f32`, é quantizada em 1/10000 de ponto e conserva os restos persistidos de `b525c0a`. Na redução, a fração original passa ao commit se o listener legado não mudar `amount:u8`; um valor alterado pelo listener passa a ser a quantidade inteira explícita. Máximo de saúde é revalidado pelos efeitos/espécie. Modo de jogo aceita 0/1; efeitos 1..23, amplificador 0..4, duração 1..72000 ticks; impulso até quatro por eixo. Teleporte exige destino residente livre e libera montarias, recipientes e caminhos. Remoção não fabrica loot; criação aceita apenas espécies suportadas e a cota global de entidades. Tempo: 0..23999; clima 0..3 e até 1728000 ticks, conservando a proibição de chuva no Nether.

Lotes de inventário comparam todos os estados anteriores antes do primeiro commit, rejeitam slots repetidos, itens inválidos e equipamento incompatível, consultam os mesmos vetos administrativos e aplicam todos os slots juntos. Cada lote admite até dezesseis diferenças de mochila/armadura. Propriedades históricas novas ou referências de livros/mapas/NBT não podem ser fabricadas: documentos devem existir e propriedades não triviais devem coincidir com as do slot anterior. Não é uma API de criação de documentos. Recipientes abertos conservam transferências e operações especializadas existentes; a escrita bruta de suas custódias não é concedida.

Blocos usam estado anterior exato e os eventos de lote `Agriculture`, causa **Plugin=29**. Alterações atualizam luz, física, fluidos, cache e pacotes pelas rotas normais. Aceitam ar, fluidos, fogo e blocos de colocação simples suportados. Recipientes, portais e mecanismos com custódia exigem suas operações próprias; a API recusa sobrescrevê-los. Placas existentes têm operação separada: quatro linhas UTF-8 sem controles, até 96 bytes por linha, validação final do registro e veto de `SignChange`/`SignEdit`.

Um callback com vários pedidos não é uma transação global de mundo/jogador. Cada pedido é revalidado e pode ser recusado independentemente depois da admissão; o lote de slots é indivisível. Checkpoints seguem o journal usual e não significam fsync imediato.

## Formato do pedido

Cabeçalho LE `code:u8, world:u64, target:u64`. Corpo:

| Code | Corpo |
| --- | --- |
| 1/8 | saúde de jogador/entidade: `f32` LE; corpo `u8` anterior também aceito |
| 2/3 | fome/modo: `u8` |
| 4/5/9/10 | posição/movimento: `3*f32` finitos |
| 6/19 | efeito: `id:u8,amplifier:u8,ticks:u32` |
| 7/11/20 | vazio |
| 12 | `count:u8`, então `area:u8,slot:u8,before:ItemSnapshot,after:ItemSnapshot` por diferença |
| 13 | `xyz:3*i32,before_id:u8,before_data:u8,after_id:u8,after_data:u8` |
| 14 | tempo `u32` |
| 15 | clima `u8`, duração `u32` |
| 16 | mensagem UTF-8, até 256 bytes |
| 17 | espécie `u8`, posição `3*f32` |
| 18 | posição `3*i32`, quatro pares `len:u16,UTF-8` |

`target` é o jogador corrente, EID da janela ou zero nas operações de mundo/criação. Placa usa o jogador corrente. ItemSnapshot conserva os `66 + DOCUMENT_PROPERTY_BYTES` bytes do getter. Lua `inventory_set_slots(world,player,{{area=0,slot=0,before=bytes,after=bytes}})` usa strings binárias; o SDK Rust serializa os itens tipados sem alocador.

## Recarga pública

Console: **`reload plugins`**. API do proprietário: **`Game::reload_plugins(&Config)`** ou **`reload_configured_plugins()`**. A primeira aceita uma configuração já obtida pelo host; a segunda relê `management.server_config`. Somente listas de plugins são substituídas; configuração da engine, módulos nativos e mundos seguem o fluxo de reinício existente. `reload` sem argumento conserva a recarga de acesso. Jogadores e plugins não podem delegar a operação como console.

A recarga é do grafo externo inteiro, permitindo mover a mesma identidade de WASM para Lua e de Lua para WASM. Manifestos/fontes são lidos uma vez em buffers limitados antes de callbacks. Identidades sem distinção de maiúsculas, capacidades, dependências ausentes/cíclicas, limites, comandos/aliases e políticas de permissão são validados. O candidato inicializa na ordem topológica usando stores/processos independentes. A fila Lua antiga passa por uma barreira FIFO sem alterar prazos de tarefas.

Falha de leitura, compilação, sandbox, lifecycle, registro, dados históricos ou rebase preserva os runtimes e o registro anteriores. Os candidatos não recebem jogadores nem ticks durante a preparação. Seus dados históricos ficam separados até a validação da cota do mundo e o commit. Na troca, hooks antigos encerram em ordem topológica inversa entre runtimes. Falhas de cleanup são registradas; depois do commit não se ressuscitam instâncias antigas. Filhos são encerrados/joinados, stores destruídos e comandos/aliases/listeners/tarefas antigos deixam de pertencer ao conjunto ativo. Não há transferência de memória arbitrária do plugin; use dados persistidos no namespace para migração de estado. Gravações antigas de shutdown são drenadas antes das do candidato; no mesmo caminho, o candidato prevalece.

Tarefas novas são rebaseadas ao tick corrente sem execução antecipada; IDs são locais à nova instância. Pedidos já confirmados são drenados antes de preparar o candidato. Viagem dimensional pendente/falha impede recarga. Jogadores e inventários continuam conectados. Preparação ocorre no proprietário, com leitura/compilação finitas, e pode alongar esse tick; não se promete recarga sem pausa ou latência comercial constante. Durante a preparação coexistem os dois conjuntos de processos/stores.

## Validação reproduzível

`source scripts/dev-env.sh && bash scripts/check.sh` compila o exemplo Rust, executa testes do contrato, Wasmtime, proprietário e worker Lua real, e `scripts/sdk_writes_reload_smoke.py`. O smoke verifica permissões, escrituras nos slots via UDP, falha do candidato, dependência entre runtimes, remoção de comandos antigos e mudança WASM→Lua→WASM com o jogador conectado. Evidências desta revisão: [relatório](../validation/sdk-writes-reload-integration.json), [suíte](../validation/sdk-writes-reload-integration-check.txt). Windows nativo e cliente original continuam ensaios separados dos testes Linux/sintéticos.

Validação integrada sobre `b9f3c0f`: 836 testes Rust, 19 parsers SDK, 51 testes Python e suíte completa com exit 0. O cenário SDK/Lua conferiu saúde 19,9375/18,6875 na rede e o valor final no save, além da recarga WASM→Lua→WASM e rollback do candidato.
