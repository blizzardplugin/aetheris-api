# Alterações

## 0.1.0 — em desenvolvimento

ES384, mundo plano/chunks, jogadores, movimento/chat/comandos, nove blocos criativos, persistência .aech, eventos canceláveis, WASM limitado, logging não bloqueante, Docker e launcher Pterodactyl testáveis. Cliente sintético chega ao mundo e recupera blocos após reinício. Entrada/colocação/quebra no iPhone confirmadas pelo operador em 15/10/2026; compatibilidade integral e release comercial ainda não aprovadas.

Continuação: cinco eventos de gameplay WASM, snapshots/handles/cotas compartilhadas e plugin example-events; PlayerAction/PlayerInput/Animate históricos, metadata de flags e correção de AdventureSettings. Roteamento de diagnósticos de plugins separado das respostas ao jogador, orçamento de movimento calculado sobre a posição final dos listeners. Relay/captura sanitizada e procedimento de aceitação do cliente original. Licenciamento ES384 offline com cache/UUID/grace/revogação e CLI operacional.

Leitor Anvil histórico read-only com parser NBT limitado, checksums e conversão explícita, CLI world inspect e fixtures independentes; fontes Anvil/LevelDB agora integram o worker com overlay separado.

SDK Rust guest compilado e getters Player/World por capability/snapshot; LuaJIT em processos Linux com seccomp/rlimits/IPC assíncrono e exemplos reais. Cliente HTTPS/CLI activate/refresh com cache/grace e testes de socket. Configuração de spawn/origem, guardas de caminhos e namespace entre runtimes, Docker/cache/launcher corrigidos e testes de integração/security. Guia iOS preparado; suíte integral original, banco histórico real, API completa e release comercial permanecem não aprovados.

Correções baseadas no teste Windows/iPhone: negociação RakNet 8, diagnóstico sanitizado de login/IDs e sincronização ContainerSetSlot/MobArmorEquipment. Inventário inicial com nove slots auxiliares e hotbar legada +9; seleção/remapeamento e propostas criativas validados contra estado autoritativo. Essas correções precederam a confirmação manual de entrada em 15/10/2026.

Reteste iOS: reconhece a janela de hotbar 122 (0x7a) como confirmação em leitura de vínculos/itens autoritativos. Índices/hints divergentes recebem ressincronização limitada; espelhos válidos são idempotentes e não criam itens/remapeamento.
Entrada original confirmada pelo operador: coloca e quebra blocos no iPhone/Windows Docker. Adicionado LevelEvent 2001 com partículas/som da quebra efetiva, material anterior e metadata; cancelamento e recusas não emitem efeito. Golden, simulação e UDP cobrem o envio; aparência no iPhone aguarda reteste. Falhas de tempo no login agora distinguem expiração, validade futura e intervalo inválido; a rejeição intermitente na reconexão original continua dependente do log específico. Catálogo de nove blocos e gerador plano permanecem limites explícitos.

Modo explícito legacy_local para certificado local expirado observado no iPhone: apenas um certificado, assinatura e vínculo da skin obrigatórios, nbf/intervalo preservados, skin com tempos ainda validada e autoridade sempre SelfSigned. Trusted/self_signed/default inalterados, sem fallback. Aviso de startup PT-BR/en-US e documentação de replay/nomes autodeclarados. Testes com os mesmos bytes de login expirado em novas conexões e após restart; reteste da política no iPhone ainda pendente.

Correções de gameplay: crédito monotônico horizontal/vertical para input agrupado e voo, tolerância de contato AABB, percurso por segmentos/eixos, ack sem ciclo e espaçamento de correções; colocação com AABB simétrica e restauração após recusa. StartBreak não duplica gasto da cota. Bloco/partículas compartilham batch e só alcançam observadores do chunk. NACK tem duas recuperações rápidas espaçadas; loop UDP usa seleção justa. Novas métricas de correções/limite de taxa, cliente sintético com NACK/ordenação e ensaio comparativo de perda. Próxima etapa: gerador opcional terrain-v1 por seed, spawn na superfície e persistência/identidade preservadas, sem vanilla completo.
