# Alterações

- SDK/API: vinte escritas WASM/Lua sob capacidades explícitas, lotes CAS, eventos e validação no proprietário.
- Recarga pública `reload plugins`/Game API, grafo e candidatos isolados, validação de aliases/dados, cleanup inverso e tarefas rebaseadas.


## Documentação consolidada — código b525c0a

- Estado atual e roteiro separados da cronologia de entregas; README, guias de mobs/montaria e inventário atualizados.
- Corrigidas ausências antigas de cura, geração Nether/fortalezas, versões de persistência e referências de validação.
- Evidências automatizadas, relato do operador, homologações pendentes e lacunas funcionais discriminados; sem mudanças no motor ou novas medições de desempenho.

## IA, geometria e combate fracionário

- Saúde e absorção decimais em combate, atributos, snapshots e recuperação; formatos antigos legíveis, AEIN0009/AETX0009/AESM0015 quando necessários.
- Predação/fuga por espécie, distância de arqueiros/ghasts/bruxas, repouso de morcegos e drops limitados por espécie/abate/Saque.
- Hit position histórica, slabs superiores/duplas, eixos de pilares, cantos de escadas e conexões de cercas/painéis compartilhadas com colisão.
- Gravidade/arrasto/atrito por meio, subida em escadas/vinhas, teias, slime/feno e críticos condicionais. [Contrato e limites](docs/gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md).

## Dimensões históricas e portais — integração com c4a0432

- Migração multidimensional Anvil/LevelDB, perfis globais, mapas Java em paleta e relações/variantes históricas, conciliados com as alterações de plugins/Lua e hospedagem.
- Portais Overworld/Nether com molduras nos dois eixos, busca segura, viagem 8:1 e custódia durável de inventários, documentos e entidades; recuperação e reconexão no destino.
- Regras dimensionais de luz/clima, água/lava, camas, mobs e mapas; eventos públicos kind 21 e Portal=28; leitores antigos preservados, escrita AESM0014/AETR0001 quando necessária.
- Protocolo 84 preservado; sem End, gerador Nether vanilla novo ou certificação do cliente original. [Configuração e limites](docs/gameplay/DIMENSIONS_AND_PORTALS.md).

## Hospedagem e distribuição — integração com e94c4b0

- Adaptadores Multicraft Linux/AMP Generic, instalação imutável por versão e preservação de configuração, plugins e mundos.
- Pacotes Linux/Windows, imagem offline, checksums/avisos de terceiros e workflow manual de distribuição; documentação e evidências dos painéis incluídas no pacote offline.
- Interface Multicraft 2.5.0 verificada no binário f354169; instalação/login/importação do template AMP 2.8.0.8 verificados, com criação de instância bloqueada por falta de licença do painel.
- Conflitos de documentação resolvidos mantendo a atualização remota de plugins/Lua/Windows; suíte integrada, adaptadores e Docker/Pterodactyl revalidados nas fontes integradas. [Evidência](docs/validation/hosting-merge.json).

## Plataforma integrada e dados históricos Lua — publicação autorizada

- Entity/Inventory/CommandSender por snapshots, tarefas WASM/Lua e ponte dos eventos nativos implementados, sem alterar protocolo 84.
- Lua acessa arquivos históricos por namespace e NBT somente leitura via host; confirmação por callback, quotas, mundo capturado e journal/restart.
- Launcher Windows x86_64 com AppContainer/Job Object e worker fail-closed; compilação cruzada verificada, execução nativa no runner Windows ainda pendente.
- Integra as entregas locais de bordas/expansão e plataforma sobre f354169; a autorização atual permite sua publicação. Evidências antigas de não publicação conservam seu sentido histórico.

## Bordas e expansão — alterações locais sobre 8c8ed6a

- Rejeita chunks não endereçáveis antes de expulsar dados válidos, limita a retenção de regiões com erro e verifica cache/visão antes de abrir o mundo, preservando bloqueios residentes.
- Regressões de população em bordas/esquinas/negativos, identidades, ordem/seed, cache e reabertura; probe de mundos grandes e cenário UDP integrados.
- Resultados medidos e referência PocketMine documentados separadamente de igualdade vanilla, cliente original e capacidade comercial. Sem commit/push desta etapa.

## Migração histórica e integração com bfc267d — publicação autorizada

- Perfis PHP por nome e identidade explícita: hotbar/armadura, vitais, XP, efeitos e semente.
- Slapper API 2: skin/nome/equipamento, comandos com alcance, cooldown e permissões RCA.
- Spawners e atributos persistentes de entidades; livros/mapas históricos e NBT adicional conservado.
- Dados de plugins no snapshot ativo/API nativa; formatos de disco/ABI estendidos, leitores anteriores mantidos.
- Conflitos resolvidos com a base publicada; líquidos/luz/física e crafting/fundição integrados, 469+27 receitas e prefixo publicado estável.
- Origem imutável, preview, arquivo integral e reinício sem fonte nos testes. Contrato e limites em docs/world/MIGRATION.md. As notas “sem publicação” abaixo registram entregas anteriores.

## Continuação local — crafting e fundição

- Livro ampliado para 467 receitas de crafting e 27 de fornalha, com cobertura das 313 definições históricas normalizadas e UUIDs anteriores preservados.
- Variantes/madeiras misturadas, grades 2×2/3×3, bancada para shapeless grande, reparos calculados e devolução atômica dos baldes do bolo.
- XP de fundição por coleta survival autorizada, com persistência conjunta, veto/replay e extração automática sem XP.
- Combustíveis e faces de automação corrigidos; progresso/itens protegidos por veto, pausa em chunk descarregado e catch-up limitado.
- Testes Rust/UDP e referência reproduzível; contrato em docs/gameplay/CRAFTING_AND_SMELTING.md. Alterações apenas locais, sem publicação Git.

## Continuação local — líquidos, iluminação e física

- Corrige a aproximação da fixture de mobs com posição autoritativa e percurso proporcional à distância, finito; adiciona três regressões ao runner oficial.

- Propagação/remoção de luz de céu e blocos nos chunks, com fila limitada, reconstrução e atualização de clientes.
- Natação/correntes com contato por volume, arrasto, respiração por nível e metadata de oxigênio legado.
- Colisões conectadas e formas parciais, suporte/colocação/lavagem de tochas e preservação das regras de lava/fontes já existentes.
- Testes Rust e cenário UDP de luz/fontes/reinício; detalhes e limitações em docs/gameplay/FLUIDS_LIGHTING_PHYSICS.md.
- Alterações apenas locais, sem publicação Git.

## Documentação consolidada sobre bfc267d

- README, roteiro e matriz de recursos atualizados para distinguir implementação, limites e testes originais pendentes.
- Licenciamento HTTPS, migração, fluidos/redstone, criaturas/equipamento, pesca, livros/mapas e propriedades deixam de aparecer genericamente como ausentes em guias antigos.
- Tabela central de formatos/rollback, narrativa gerada de compatibilidade atualizada e evidências históricas preservadas. Sem mudança funcional no motor ou nova alegação de benchmark/homologação.

## Integração com 55c83e6 — publicação autorizada

- Ecologia e migração conciliadas com encantamentos, bigorna, pesca, livros, mapas, molduras e propriedades tipadas.
- AESM0010 evita colisão com formatos publicados 8/9, mantendo leitores históricos e recusando downgrade misto. Upgrade nativo conserva documentos e propriedades.
- ABI mantém Anvil=21/ItemFrame=22; EndermanPickup=23/EndermanPlace=24/MobDoor=25. Atualizar guests locais de ecologia com o SDK atual.
- Validação integrada e limitações em docs/IMPLEMENTATION_STATUS.md.

## Migração offline — implementação integrada

- CLI para Anvil/LevelDB → mundo próprio e upgrade de saves Aetheris, com arquivo histórico integral, preview, cotas, checksums, recuperação de journal somente na cópia e destino exclusivo.
- Mobs/custódias convertíveis, contêineres/itens tipados, placas/notas, metadados e prazos longos de água/lava/fogo; AESM0010 protege placas e ticks importados e lê 1..9.
- Catálogo compartilhado entre protocolo/gameplay/importação; correção da cota de integridade de contêineres nomeados.
- Fontes read-only/overlay existentes preservadas; registros sem conversão segura continuam recusados. Contrato e limitações em docs/world/MIGRATION.md.


## 0.1.0 — em desenvolvimento

Entrega local de ecologia sobre `7716cef`: custódia de bloco de enderman, aldeias por portas/alimento/famílias/reputação/defensores, travessia/quebra de portas de madeira por IA e explosões de creeper/ghast unificadas com TNT. Journal AESM0010 lê os formatos anteriores; causas WASM 23..25 preservam as anteriores. Testes e diferenças em [ECOLOGY.md](docs/gameplay/ECOLOGY.md). Publicação autorizada na conciliação acima; visuais no iPhone e novos benchmarks permanecem separados da validação sintética.

Integração com `462b5e7`: redstone, veículos e física preservados junto de criaturas, montaria e equipamento. IDs WASM 13..18 mantidos; Graze/MobExplosion usam 19/20. AESM0007 reúne as duas frentes com leitura dos snapshots anteriores e proteção contra downgrade misto. Publicação autorizada após validação integrada.

Equipamento de equinos: sela e armadura com pilhas persistentes, janela ligada ao EID, quinze slots de carga para burro/mula com baú, transferências/vetos/quotas e recuperação conjunta no AESM0007. Flags de sela, armadura e tipo de janela são inferências históricas explícitas, ainda sem homologação visual no cliente84; ver [contrato](docs/gameplay/EQUINE_EQUIPMENT.md).

Montaria de cavalo/burro/mula e porco, sela/temperamento no
AESM0007, ocupação temporária, controles e colisão autoritativos e saída segura.
Navegação A* com orçamento compartilhado, escalada/saltos/água/voo limitado.
Ghast/blaze com carga/rajadas e bolas de fogo, rebatida com PvP, bruxa defensiva,
mira balística e agressão/evasão de enderman. Testes e limites em
[montaria e combate](docs/gameplay/MOBILITY_AND_COMBAT.md). controle/visuais no iPhone original ainda NOT VERIFIED.

Criaturas integradas a `462b5e7`: dono persistente por UUID/domínio,
domesticação/companhia/cura, criação ampliada, tinturas/tosa/pastagem e conversão
de coguvaca. Fusível de creeper, retaliação neutra, defesa de companhias/golems,
slimes divididos com cota e ataques específicos consultam os eventos existentes.
Persistência AESM0007 lê formatos anteriores e recusa downgrade com campos novos;
causas aditivas Graze=19/MobExplosion=20 no SDK. Somente recursos nativos da
0.15.10: sem comércio por comandos ou substitutos de bosses. IA vanilla integral,
certos metadados/visuais permanecem parciais; montaria foi ampliada na continuação acima; contrato em
[docs/gameplay/MOBS.md](docs/gameplay/MOBS.md).

Estações temporárias privadas por jogador, devolução/overflow persistentes e recuperação conjunta com a mochila. Bigorna passa a preview virtual e confirmação histórica (inclusive janela 255), com reparo, combinação de livros/encantamentos compatíveis e renomeação UTF-8 limitada; forja/replay/veto não cobram XP. Nomes acompanham transações, drops, snapshots e SDK; leitores preservam formatos antigos e usam novos envelopes somente para itens personalizados. Sem certificação da UI no iPhone nem conclusão de todas as mecânicas vanilla. Contrato em docs/gameplay/STATION_INTERFACES.md.

Criação de seis espécies com alimentação, filhotes, cooldowns e crescimento persistentes, ordenha/ensopado e postura de ovos físicos. Eventos nativos de interação/reprodução e Animal=12 no ABI/SDK de inventário. Mesa de encantamento passa de operação automática a três ofertas legadas, escolha explícita, até 15 estantes e custo autoritativo de XP/lápis; rejeita propostas forjadas e antigas. Interface original e survival integral permanecem pendentes.

Integração de 16/10/2026: comandos administrativos essenciais e sete módulos oficiais incorporados, com registro/permissões/dependências compartilhados por WASM/Lua. YAML opcional controla os módulos; perfis e journals isolados por mundo preservam survival. Backups v3 incluem contêineres/simulação e esperam a barreira de gravação; save-all confirma o ACK. Administrative=11 preserva ações de inventário existentes. Unload aguarda operações de manutenção.

Política comercial independente de R$ 50 em pagamento único, sem compartilhamento, consolidada em LICENSE; avaliador reutiliza licenciamento assinado sem impor bloqueios à engine. Conversor PHP/PHAR offline para WASM, com modo modular avançado (classes/helpers, estado, argumentos, eventos, configuração, permissões e tarefas) e diagnóstico impeditivo para APIs sem equivalente. Compatibilidade PHP universal, emissão/cobrança, survival vanilla completo e aprovação integrada no iPhone permanecem pendentes. Evidência atual em docs/validation/all-features-integration.json; registros antigos abaixo preservam sua data/escopo.

Survival básico opcional (`gameplay.game_mode`), inventário novo vazio, consumo de blocos/baldes/alimentos, mineração temporizada, tiers/coleta direta/desgaste, queda/fome/afogamento/regen e morte/respawn com inventário mantido. Baús simples/duplos, metadados de pareamento, tampa, janelas e transferências conservativas; fornalhas com combustível, fundição básica, progresso e persistência. Journal conjunto com replay/falhas de escrita/corrupção preservada; schema AEIN0002 para necessidades, mantendo leitura v1. ABI/SDK ampliam origens/área de transação. Original iOS e todos os contêineres/survival completo continuam pendentes.

InventoryTransactionEvent nativo e kind 6 do ABI WASM v1: lotes readonly de até 16 diferenças, origem/área/slots reais e itens antes/depois. Slots criativos, armadura, crafting e coleta com baldes consultam o hook antes do commit; erros/traps/cancelamento não concedem itens. SDK Rust sem heap e exemplo opcional de política de inventário; testes de backpressure e falha de listener. Transações survival/containers e journal conjunto continuam pendentes.

Inventário persistente versionado por UUID/domínio, slots/armadura/hotbar/seleção, checkpoints assíncronos e login bloqueado perante corrupção sem sobrescrever o arquivo. Reconexão espera revisão confirmada. CraftingData/Event/ContainerClose históricos, 101 receitas próprias, bancada e rollback por materiais/espaço/resultado inválido. Modo criativo e ausência de transações survival/containers completos permanecem explícitos.

Água básica com baldes, fonte/níveis/queda/retração, fila/carga por tick limitadas e reativação no carregamento; cancelamento de baldes por eventos. Novo landscape-v1 com lagos revestidos e ruínas abertas, seed/halos globais e metadados separados. Reinício aceita água/vegetação atravessável no spawn, mantendo recusa de colisores sólidos. Métricas reais de fila, gravações e crafting. Sem lava, natação, loot ou geração vanilla.

Nature-v1: carvalhos/bétulas, plantas e ravinas próprias abertas/subterrâneas, halos determinísticos e identidade separada. Catálogo de 573 variantes, pilhas por tipo, armadura criativa autoritativa, variantes/logs e formas básicas de blocos; itens não sofrem truncamento para IDs de bloco. Mecânicas pendentes recebem mensagem e restauração de previsão. Folhas atenuam luz vertical e plantas não bloqueiam movimento. Todas as mecânicas de itens ainda PARTIAL; crafting/survival/veículos/redstone não estão prontos.

Gerador opcional underground-v1: mantém biomes-v1 na superfície, escava cavernas fechadas por ruído 3D inteiro e distribui seis minérios em veios elipsoidais globais, com halo de fronteira e altitude por bloco. Teto vertical de oito blocos e base preservados; cavernas inicialmente sem skylight/block light. Configuração e identidade separadas, testes de invariantes/fronteiras e integração de mineração com persistência. Sem entradas, árvores, líquidos, drops/fundição ou propagação lateral de luz; aceitação original adiada pelo operador.

Gerador opcional biomes-v1: clima/relevo determinísticos, planícies, regiões de floresta sem árvores, desertos com areia/arenito e montanhas com pedra exposta. IDs/cores históricos, heightmap, skylight vertical e spawn na superfície; configurações e identidades separadas preservam flat-v1/terrain-v1. Testes de camadas, fronteiras, seeds, ordem e metadados; integração UDP/restart e microbenchmark reproduzível de geração. Árvores, água, cavernas, minérios e estruturas ainda pendentes; teste visual original do novo gerador ainda não realizado.

ES384, mundo plano/chunks, jogadores, movimento/chat/comandos, nove blocos criativos, persistência .aech, eventos canceláveis, WASM limitado, logging não bloqueante, Docker e launcher Pterodactyl testáveis. Cliente sintético chega ao mundo e recupera blocos após reinício. Entrada/colocação/quebra no iPhone confirmadas pelo operador em 15/10/2026; compatibilidade integral e release comercial ainda não aprovadas.

Continuação: cinco eventos de gameplay WASM, snapshots/handles/cotas compartilhadas e plugin example-events; PlayerAction/PlayerInput/Animate históricos, metadata de flags e correção de AdventureSettings. Roteamento de diagnósticos de plugins separado das respostas ao jogador, orçamento de movimento calculado sobre a posição final dos listeners. Relay/captura sanitizada e procedimento de aceitação do cliente original. Licenciamento ES384 offline com cache/UUID/grace/revogação e CLI operacional.

Leitor Anvil histórico read-only com parser NBT limitado, checksums e conversão explícita, CLI world inspect e fixtures independentes; fontes Anvil/LevelDB agora integram o worker com overlay separado.

SDK Rust guest compilado e getters Player/World por capability/snapshot; LuaJIT em processos Linux com seccomp/rlimits/IPC assíncrono e exemplos reais. Cliente HTTPS/CLI activate/refresh com cache/grace e testes de socket. Configuração de spawn/origem, guardas de caminhos e namespace entre runtimes, Docker/cache/launcher corrigidos e testes de integração/security. Guia iOS preparado; suíte integral original, banco histórico real, API completa e release comercial permanecem não aprovados.

Correções baseadas no teste Windows/iPhone: negociação RakNet 8, diagnóstico sanitizado de login/IDs e sincronização ContainerSetSlot/MobArmorEquipment. Inventário inicial com nove slots auxiliares e hotbar legada +9; seleção/remapeamento e propostas criativas validados contra estado autoritativo. Essas correções precederam a confirmação manual de entrada em 15/10/2026.

Reteste iOS: reconhece a janela de hotbar 122 (0x7a) como confirmação em leitura de vínculos/itens autoritativos. Índices/hints divergentes recebem ressincronização limitada; espelhos válidos são idempotentes e não criam itens/remapeamento.
Entrada original confirmada pelo operador: coloca e quebra blocos no iPhone/Windows Docker. Adicionado LevelEvent 2001 com partículas/som da quebra efetiva, material anterior e metadata; cancelamento e recusas não emitem efeito. Golden, simulação e UDP cobrem o envio; aparência no iPhone aguarda reteste. Falhas de tempo no login agora distinguem expiração, validade futura e intervalo inválido; a rejeição intermitente na reconexão original continua dependente do log específico. Catálogo de nove blocos e gerador plano permanecem limites explícitos.

Modo explícito legacy_local para certificado local expirado observado no iPhone: apenas um certificado, assinatura e vínculo da skin obrigatórios, nbf/intervalo preservados, skin com tempos ainda validada e autoridade sempre SelfSigned. Trusted/self_signed/default inalterados, sem fallback. Aviso de startup PT-BR/en-US e documentação de replay/nomes autodeclarados. Testes com os mesmos bytes de login expirado em novas conexões e após restart; reteste da política no iPhone ainda pendente.

Correções de gameplay: crédito monotônico horizontal/vertical para input agrupado e voo, tolerância de contato AABB, percurso por segmentos/eixos, ack sem ciclo e espaçamento de correções; colocação com AABB simétrica e restauração após recusa. StartBreak não duplica gasto da cota. Bloco/partículas compartilham batch e só alcançam observadores do chunk. NACK tem duas recuperações rápidas espaçadas; loop UDP usa seleção justa. Novas métricas de correções/limite de taxa, cliente sintético com NACK/ordenação e ensaio comparativo de perda. Próxima etapa: gerador opcional terrain-v1 por seed, spawn na superfície e persistência/identidade preservadas, sem vanilla completo.

## Survival — implementado em 15/10/2026, publicado em d4d1d37

- Entidades físicas persistentes, mobs/XP/efeitos/projéteis e combate autoritativo básico.
- Funis, dropper/dispenser, alquimia, bigorna e encantamento com custos/conservação reais e 141 receitas.
- Journal conjunto ampliado, leitura de formatos anteriores e eventos WASM de automação sem jogador fictício.
- SDK e exemplo externo de survival; limites de IA, interfaces vanilla e aceitação no iPhone em docs/gameplay/SURVIVAL_SYSTEMS.md.

## Plataforma de plugins — alteração local

- Entity/Inventory/CommandSender por snapshots e tarefas limitadas WASM/Lua.
- Eventos antes somente Rust disponíveis aos guests; decisões Lua com prazo antes do commit.
- SDK, exemplos e testes de isolamento/integração atualizados; sem publicação.
