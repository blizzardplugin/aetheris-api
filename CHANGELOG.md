# Alterações

## 0.1.0 — em desenvolvimento

ES384, mundo plano/chunks, jogadores, movimento/chat/comandos, nove blocos criativos, persistência .aech, eventos canceláveis, WASM limitado, logging não bloqueante, Docker e launcher Pterodactyl testáveis. Cliente sintético chega ao mundo e recupera blocos após reinício. Sem aceitação do cliente original ou release comercial publicada.

Continuação: cinco eventos de gameplay WASM, snapshots/handles/cotas compartilhadas e plugin example-events; PlayerAction/PlayerInput/Animate históricos, metadata de flags e correção de AdventureSettings. Roteamento de diagnósticos de plugins separado das respostas ao jogador, orçamento de movimento calculado sobre a posição final dos listeners. Relay/captura sanitizada e procedimento de aceitação do cliente original. Licenciamento ES384 offline com cache/UUID/grace/revogação e CLI operacional.

Leitor Anvil histórico read-only com parser NBT limitado, checksums e conversão explícita, CLI world inspect e fixtures independentes; fontes Anvil/LevelDB agora integram o worker com overlay separado.

SDK Rust guest compilado e getters Player/World por capability/snapshot; LuaJIT em processos Linux com seccomp/rlimits/IPC assíncrono e exemplos reais. Cliente HTTPS/CLI activate/refresh com cache/grace e testes de socket. Configuração de spawn/origem, guardas de caminhos e namespace entre runtimes, Docker/cache/launcher corrigidos e testes de integração/security. Guia iOS preparado; cliente original, banco histórico real, API completa e release comercial permanecem não aprovados.

Correções baseadas no teste Windows/iPhone: negociação RakNet 8, diagnóstico sanitizado de login/IDs e sincronização ContainerSetSlot/MobArmorEquipment. Inventário inicial com nove slots auxiliares e hotbar legada +9; seleção/remapeamento e propostas criativas validados contra estado autoritativo. Cliente original ainda sem entrada visual aprovada.

Reteste iOS: reconhece a janela de hotbar 122 (0x7a) como confirmação em leitura de vínculos/itens autoritativos. Índices/hints divergentes recebem ressincronização limitada; espelhos válidos são idempotentes e não criam itens/remapeamento.
