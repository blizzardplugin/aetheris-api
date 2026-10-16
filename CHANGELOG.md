# Alterações

## 0.1.0 — em desenvolvimento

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

## Continuação local não publicada — 15/10/2026

- Entidades físicas persistentes, mobs/XP/efeitos/projéteis e combate autoritativo básico.
- Funis, dropper/dispenser, alquimia, bigorna e encantamento com custos/conservação reais e 141 receitas.
- Journal conjunto ampliado, leitura de formatos anteriores e eventos WASM de automação sem jogador fictício.
- SDK e exemplo externo de survival; limites de IA, interfaces vanilla e aceitação no iPhone em docs/gameplay/SURVIVAL_SYSTEMS.md.
