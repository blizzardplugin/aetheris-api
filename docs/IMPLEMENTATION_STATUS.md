# Estado de implementação — AETHERIS ENTERPRISE

Continuação de 14/10/2026 sobre `d51bcbf877715b8af9e18f61749b3272762c37be`, com publicação no GitHub autorizada pelo operador. Engenharia brasileira. Desempenho sem fronteiras. Implementação Rust independente, sem executar/copiar PHP. O workspace agora contém 20 crates/apps reais; SDK guest e seu plugin Rust são dois pacotes separados, compilados para wasm32-unknown-unknown.

## Natureza, ravinas e catálogo ampliado — 15/10/2026

**ESCOPO CONFIRMADO PELO OPERADOR:** além da geração, solicitou catálogo **e todas as mecânicas dos itens nesta entrega**. Essa parte permanece **PARTIAL**: disponibilidade no inventário não equivale a funcionamento. Matriz de pendências em [ITEMS.md](gameplay/ITEMS.md). Não marcar o pedido integral como COMPLETE nem trocar a meta silenciosamente por catálogo.

**IMPLEMENTADO:** gerador separado nature-v1 com subsolo anterior, ravinas próprias a céu aberto/subterrâneas, carvalhos/bétulas e plantas. Halos limitados, árvores consistentes nas bordas, proteção do spawn padrão, fundo/bedrock/tetos preservados conforme tipo. Novos colisores básicos/vegetação atravessável, folhas com atenuação vertical e variantes/logs; iluminação lateral ainda ausente. Os quatro geradores anteriores continuam disponíveis e seus goldens iniciais são preservados. Configuração em config/nature.toml; guia [NATURE.md](world/NATURE.md).

**ITENS IMPLEMENTADOS:** 573 pares numéricos de ID/variante, 304 IDs normalizados da referência histórica, pilhas por tipo, aceitação criativa, armadura por slot/espelhamento e variantes de blocos simples. ID de item não pode ser truncado para bloco. Usos pendentes recebem aviso localizado, ressincronização e restauração da previsão, com cotas. Não conceder efeitos fictícios. A câmera técnica não integra o catálogo jogável.

**VALIDAÇÃO FINAL PASS para o escopo implementado:** scripts/check.sh completo, 180 testes Rust/34 Python, SDK/fmt/Clippy estrito/release e todos os smokes. Auditoria UDP aceita individualmente os 573 pares, coloca lã metadata 14, substitui grama alta na mesma célula, equipa/espelha/remove armadura e rejeita item como bloco com aviso/restauração. Limite de balde vazio corrigido para 1 conforme referência. Quatro casos UDP de nature (spawn, árvore, ravina aberta/subterrânea), 25 chunks cada; goldens de árvores/ravinas rerodados após a suíte. Os três geradores procedurais anteriores mantêm goldens e os quatro antigos mantêm checksums do microbenchmark. Docker final PASS em sete cenários, 512 MiB/2 CPUs: trusted/default e launcher, legacy_local/launcher, e default legacy_local para terrain/biomes/underground/nature, incluindo catálogo 573 e golden entre builds. Evidência: [nature-items.json](validation/nature-items.json). Pedido de todas as mecânicas permanece PARTIAL.

**PENDENTE DO PEDIDO INTEGRAL:** crafting/fundição/encantamento e NBT, survival/saúde/fome/alimentos, desgaste/drops/defesa, efeitos/poções/projéteis, veículos/montarias/pesca/mobs de ovos, redstone/pistões/automação, líquidos/luz lateral/agricultura, block entities/GUI/transações completas e persistência de inventário/armadura. Essas tarefas são gameplay/protocolo, não ajustes de catálogo ou geração. Não foram simuladas como completas.

**RETOMADA EXATA:** priorizar inventário persistente + transações/receitas e modelo de saúde/fome, com codecs históricos e testes independentes, depois efeitos/entidades/automação. Guardar todos os geradores antigos e criar outra identidade para alterações incompatíveis. O teste no iPhone continua adiado pelo operador para a rodada integrada; não é bloqueio para implementar os subsistemas restantes.

## Cavernas e minérios — 15/10/2026

**COMPLETE / VERIFIED sintético para este escopo:** gerador opcional `underground-v1` sobre a superfície intacta de biomes-v1. Ruído 3D inteiro cria cavernas fechadas; seis minérios (carvão/ferro/ouro/lápis/redstone/diamante) em veios elipsoidais por células globais, com halo de três blocos e limites de altitude por bloco. Oito blocos superiores e base Y=0..4 protegidos; nenhuma substituição de solo, ar ou outro minério. Heightmap, biomas e luz inicial iguais à base; cavernas escuras, sem entradas/lava/água. Não implementa propagação lateral de luz, drops/fundição ou survival. Código em crates/aetheris-world/src/{noise3,underground}.rs e preset config/underground.toml; fontes continuam no worker limitado.

**VALIDAÇÃO NATIVA PASS:** scripts/check.sh completo, fmt, Clippy estrito, **171 testes Rust / 34 Python**, release, SDK e smokes. Testes de camadas protegidas, altitudes, seis minérios/cavernas presentes, veios nas fronteiras e clipping, seeds/ordem/coordenadas negativas/extremas. UDP: três geradores, 25 chunks cada, spawn, blocos e restart; golden anteriores preservados e biomes-v1 também comparado com binário a5b84b3. Cliente sintético procura um veio existente, voa acima do relevo, escava/desce pelo poço sem correção, quebra carvão com efeito e recupera alterações no restart. Primeiro ensaio presumiu minério em duas colunas do spawn; fixture passou a derivar um veio existente, sem alterar o algoritmo. Docker PASS em seis cenários, 512 MiB/2 CPUs: flat/default trusted, flat/launcher trusted, flat/launcher legacy_local e default legacy_local para terrain/biomes/underground. Os três geradores procedurais têm golden idêntico ao nativo; underground também valida os seis minérios, cavernas escuras e mineração pela rede dentro da imagem. Evidência: [underground.json](validation/underground.json).

**MEDIÇÃO REAL:** 256 chunks/algoritmo, uma thread release, seed 12345, oito aquecimentos. Underground: p50 0,570 ms, p95 1,025 ms, p99 1,713 ms por buffer sem rede/disco/compressão. Maior custo que biomes-v1; não comprova TPS/densidade. Dados/condições em [UNDERGROUND.md](benchmarks/UNDERGROUND.md).

**PARTIAL / NOT VERIFIED original:** operador autorizou adiar teste no iPhone/Windows até a rodada integrada de geração. Não é bloqueio para os estágios automatizados nem aprovação visual dos novos geradores. Árvores/vegetação, líquidos/estruturas, iluminação lateral e física ampliada continuam pendentes; catálogos e mecânicas de itens não foram ampliados.

**RETOMADA EXATA:** implementar população determinística de árvores/vegetação com halos, regras de folhas/transparência/colisão e spawn testado, em OUTRA identidade de gerador. Preservar flat-v1/terrain-v1/biomes-v1/underground-v1 e overlays. Não exigir nova build no notebook entre etapas; o [guia do subsolo](world/UNDERGROUND.md) é para a ativação opcional posterior no mesmo volume, outro diretório e autenticação atual preservada.

## Biomas e superfícies — 15/10/2026

**COMPLETE / VERIFIED sintético para este escopo:** novo gerador opcional `biomes-v1`, com campos inteiros de temperatura/umidade/relevo, quatro regiões (planície, floresta sem árvores, deserto, montanhas), areia/arenito/pedra/grama/terra, ID/cor de bioma por coluna, heightmap/skylight vertical e spawn na superfície. Código em crates/aetheris-world/src/biomes.rs, seleção de fonte no worker e preset config/biomes.toml. O padrão permanece flat; terrain-v1 e caminhos antigos não mudam. Teste cruza as três identidades e recusa misturas sem reescrever metadados. Os 25 chunks terrain do release 191f1cc e do novo release têm exatamente o mesmo SHA-256 descomprimido.

**VALIDAÇÃO PASS:** scripts/check.sh, fmt, Clippy estrito, **165 testes Rust / 34 Python**, release, SDK e smokes. Testes de quatro biomas/camadas/skylight, seeds/ordem/coordenadas negativas/extremas/fronteiras; UDP com 25 chunks por gerador, spawn, blocos, golden e persistência após restart. Fixture golden final executada novamente após a suíte. Docker PASS em cinco cenários, 512 MiB/2 CPUs: flat trusted/default, flat trusted/launcher, flat legacy_local/launcher, terrain legacy_local/default e biomes legacy_local/default, incluindo inventário, movimento, efeito de quebra, reconexão, Lua/CLI e shutdown. Evidência: [biomes.json](validation/biomes.json).

**MEDIÇÃO REAL:** 256 amostras por algoritmo, seed 12345, uma thread release, oito aquecimentos. biomes-v1: p50 0,099 ms, p95 0,254 ms e p99 0,365 ms por buffer, sem compressão/rede/disco. Hardware compartilhado, sem compilação concorrente na medição final. Isso não mede capacidade de jogadores/TPS. Condições e dados: [BIOMES.md](benchmarks/BIOMES.md).

**PARTIAL / NOT VERIFIED original:** aparência e exploração no iPhone do novo gerador; cores são discretas e iluminação somente vertical. Floresta indica bioma, não árvores. Gravidade de areia, população, água, cavernas, minérios e estruturas não foram implementados. Catálogo criativo continua limitado. Não declarar normal vanilla ou survival completos.

**RETOMADA EXATA:** seguir [BIOMES.md](world/BIOMES.md) no Windows: uma build pelo cache, editar apenas `[world]` do TOML montado para OUTRO diretório com generator="biomes" e spawn_on_surface=true, preservar legacy_local/volume e recriar uma vez. Retestar andar/pular/voar, entrar/sair e colocar/quebrar. Próximo marco de geração: cavernas/minérios por altitude com iluminação/spawn testados; depois árvores/vegetação com fronteiras determinísticas e, com física adequada, líquidos/estruturas. Mudanças incompatíveis exigem nova identidade de algoritmo; não alterar biomes-v1 silenciosamente.

## Entrega consolidada: movimento, interação e relevo — 15/10/2026

**CONFIRMAÇÃO DO OPERADOR:** após ativar legacy_local e health healthy, relatou “tudo ok” em resposta ao teste de reconexão; partículas agora aparecem. Relatou teleporte/travamento tanto ao andar/pular quanto voar e atrasos intermitentes em quebra/colocação. Não é aprovação de estabilidade prolongada ou compatibilidade integral.

**IMPLEMENTADO / VERIFIED sintético:** crédito finito por Instant para movimento horizontal/vertical, capacidade para jitter sem orçamento novo por pacote, contato AABB tolerante, percurso amostrado/revalidado após listener e resolução por eixos. Pacotes modo 1/2 coincidentes com posição autoritativa são no-op, sem ciclo de correções; espaçamento de correções 100 ms. Colocação usa AABB simétrica e restaura previsão recusada. StartBreak não cobra mutação duas vezes. Atualização/partícula compartilham batch pequeno e respeitam observadores do chunk. NACK tem até duas recuperações rápidas, separadas por 50 ms, além dos retries normais; loop UDP usa seleção justa. Métricas de correções e pacotes limitados; diagnóstico sanitizado inclui modo de movimento.

**PRÓXIMA ETAPA IMPLEMENTADA / VERIFIED sintético:** terrain-v1 com colinas próprias por seed, interpolação inteira, coordenadas negativas, spawn na superfície e overlay persistente. Não é geração vanilla completa; sem árvores/água/cavernas/minérios/biomas variados. Padrão flat e caminho do mundo atual preservados. Metadados recusam misturar seed/gerador em mundo existente. Exemplo config/terrain.toml e guia docs/world/TERRAIN.md.

**VALIDAÇÃO PASS:** scripts/check.sh completo (fmt, Clippy estrito, **160 testes Rust / 34 Python**, release, SDK e smokes), incluindo caminhada/voo, perda UDP com ordenação/NACK, spawn de 25 chunks terrain, blocos/restart/regeneração. Quatro cenários Docker PASS, 512 MiB/2 CPUs: default trusted, launcher trusted, launcher legacy_local, default terrain+legacy_local; inventário, movimento agrupado sem correção, partículas, Lua/CLI, shutdown/configuração preservada. Primeiro ensaio Docker excedeu a fixture de inventário após repetir a sincronização; teste foi isolado e passou sem relaxar cotas. Evidência: docs/validation/gameplay-terrain.json.

**MEDIÇÃO:** mesmo template, processo real release, 1 cliente sintético/relay loopback e uma perda por binário: recuperação **558,769 → 109,693 ms**, burst caminhada **3 → 0** correções e voo **3 → 0**. Colocação sem perda continua em torno de 50 ms; amostras pequenas não provam melhora geral. Condições/hashes e 12 amostras de cada interação em docs/benchmarks/GAMEPLAY_TERRAIN.md. Wi-Fi/iPhone/Windows atual, quatro jogadores, densidade e PocketMine: NOT MEASURED para essa entrega.

**RETOMADA EXATA:** no Windows, compilar pelo cache e recriar o container com o mesmo server-ios-active.toml/legacy_local e volume. Não precisa alterar configuração para as correções. Retestar andar/pular/voar, entrar/sair e colocar/quebrar. Relevo é opcional em OUTRO diretório; aparência original terrain e correções no aparelho ainda NOT VERIFIED. Depois ampliar catálogo/colisores reais, física e persistência de jogadores/inventário; não declarar survival/crafting prontos. Os registros abaixo preservam etapas anteriores.

## Marco original iOS — 15/10/2026

**PARTIAL / VERIFIED por relato manual do operador:** entrada no mundo, colocação e quebra de blocos com o cliente informado como MCPE 0.15.10, no iPhone, servidor Windows/Docker. Registro de escopo em [IOS_FIRST_PLAYABLE.md](compatibility/IOS_FIRST_PLAYABLE.md). O aparelho não é controlado pelo agente; build exato/duração/versão por inspeção independente não foram registrados. Não equivale à certificação integral. Os diagnósticos abaixo preservam o estado histórico anterior a esse relato.

Feedback atual: ausência de partículas de quebra, catálogo restrito a nove blocos, terreno plano e rejeição de login ocasional ao sair/reconectar. A imagem recebida diz `Login rejeitado: assinatura ou identidade inválida`; o diagnóstico v2 fornecido depois confirma `time_status: expired` no token da cadeia, com assinatura local válida e tolerância de 30 segundos. Windows/Docker foram comparados sem desvio relevante. A nova política explícita legacy_local tem validação sintética; ativação e reteste no iPhone permanecem pendentes, conforme seção abaixo. Reiniciar a aba do jogo permite entrar segundo o operador.

Mudança desta rodada: evento histórico LevelEvent 0x16/2001 com material original/metadata e centro do bloco somente após quebra efetiva, pelos mesmos limites de saída. Cancelamento, air e bedrock não emitem efeito. Esse evento solicita partículas e som; efeito visual no iPhone ainda precisa de reteste. Diagnóstico distingue token expirado, ainda não válido e intervalo inválido sem alterar a política de autenticação. Flat continua o único gerador; seed não gera relevo. Anvil/LevelDB são fontes de terreno histórico read-only, não geração normal.

Validação desta rodada PASS: `bash scripts/check.sh`, fmt/Clippy estrito/release/SDK, **143 testes Rust e 27 Python**, todos os smokes, incluindo efeito de quebra recebido por UDP. Docker default e launcher Pterodactyl PASS com 512 MiB/2 CPUs, incluindo o novo evento, shutdown e configuração preservada. Evidência/hashes em [break-effects.json](validation/break-effects.json). Aparência das partículas e reconexão original continuam NOT VERIFIED; benchmarks desta alteração NOT MEASURED. Próximo passo exato: atualizar a imagem, ativar legacy_local explicitamente no arquivo montado e retestar saída/reconexão e efeito de quebra no iPhone, mantendo volume e demais configurações. Ver validação mais recente na seção de política local abaixo.

## Validade na reconexão — continuação de 15/10/2026

O novo log fornecido pelo operador confirma a fronteira temporal de autenticação da versão anterior, não uma falha criptográfica comprovada. Ferramenta `scripts/login_diagnostics.py` v2 agora classifica expiração/validade futura/intervalo/campos/tipos sem expor nbf/exp; usa a tolerância do TOML efetivamente montado (`server-ios-active.toml`) e aceita política self_signed sem raízes. O horário UTC exibido pertence à observação, não aos claims. Não houve alteração no runtime Rust, autoridade ou aceitação de credenciais.

Validação PASS: 13 testes de diagnóstico de login (quatro novos, assinaturas ES384 reais), 11 testes de captura e sete de IDs: **31 testes Python**, sem falhas. Checks Rust/release/Docker da versão 2d2ab47 permanecem históricos, não reexecutados por esta mudança de ferramenta. Diagnóstico real agora CONFIRMADO por foto do operador: observação 15/10/2026 01:41:54 BRT (04:41:54Z), protocolo 84, tolerância 30, um token da cadeia com `expired` e assinatura pela chave declarada válida. Evidência transcrita em [ios-expired-token.json](validation/ios-expired-token.json); não é captura binária nem certificação integral. Relógios e correção da reconexão original permanecem PARTIAL. Próximo passo: conferir data/hora automáticas no iPhone/Windows, comparar instante UTC do Docker, renovar o login e repetir saída/reentrada; guia LOCAL_LOGIN.md. Não exige recompilar ou parar o servidor.

## Política explícita de compatibilidade local — 15/10/2026

Operador comparou Windows UTC 04:58:24Z e Docker 04:58:26Z, em sequência: sem desvio relevante entre os dois; relógio absoluto/iPhone não inspecionado independentemente. Diagnóstico anterior confirma certificado da cadeia expirado com assinatura local válida. Implementado `authentication.mode = "legacy_local"` como escolha explícita: um certificado local expirado permitido, ES384/vínculo da skin/identidade/nbf/intervalo obrigatórios; tempos declarados pela skin continuam validados. Autoridade continua SelfSigned, sem privilégios por conta; replay de certificado/skin antigos é possível. Trusted padrão e self_signed permanecem estritos, sem fallback automático. Startup anuncia a política em PT-BR/en-US. Não altera clientes, clocks ou credenciais.

Validação desta rodada PASS: `scripts/check.sh`, fmt/Clippy estrito/release/SDK, **147 testes Rust e 32 Python**, todos os smokes. O smoke UDP novo usa exatamente o mesmo login expirado em duas conexões e após restart, verifica modos estritos/credencial nova e assinatura inválida. Docker default/Pterodactyl trusted e Pterodactyl legacy_local PASS, 512 MiB/2 CPUs, incluindo reconexão expirada, partículas, Lua/CLI, shutdown e configuração preservada. Evidências/hashes em [legacy-local-login.json](validation/legacy-local-login.json). Teste posterior no iPhone: NOT VERIFIED; ativação exige nova imagem e alteração explícita no TOML já montado. Próximo passo exato: seguir IOS.md, compilar pelo cache, alterar somente mode para legacy_local no arquivo existente, recriar com mesmo volume/bind e repetir saída/reentrada sem encerrar aplicativo. Sem novos benchmarks/CI remoto; não confundir testes sintéticos com aprovação original.

## Diagnóstico Windows/iOS — 14/10/2026

Captura fornecida pelo operador: request RakNet 8 recebia IncompatibleProtocolVersion (0x19) anunciando 6. Corrigida a allowlist para 6/8; versões desconhecidas continuam recusadas e agora contam como rejeição nas métricas. Protocolo Minecraft permanece 84. Referência PHP não validava sua constante 6 na sessão. Teste de regressão offline e smoke de gameplay com transporte 8 adicionados. Validação: scripts/check.sh PASS (fmt, Clippy estrito, 131 testes Rust, release, SDK e todos os smokes; 11 testes Python de captura). Login/chunks/spawn/gameplay sintéticos passam com RakNet 8, preservando sessões 6. Entrada visual pelo iOS continua NOT VERIFIED. Evidência: docs/validation/raknet8-ios-fix.json.

## Login local — continuação do diagnóstico iOS

Após a imagem com correção RakNet 8, o iPhone chegou ao login e exibiu rejeição de autenticação; o log contém `assinatura ES384 inválida`. O operador confirmou apenas nome local, sem conta Xbox. O padrão `trusted` foi preservado; `self_signed` é uma escolha explícita para identidades autodeclaradas, com limites descritos em [LOCAL_LOGIN.md](compatibility/LOCAL_LOGIN.md). Não houve alteração/fallback automático da autenticação nem nova compilação exigida para testar a configuração.

Validação adicional: configuração `self_signed` em processo real com cliente sintético assinado/RakNet 8, StartGame e spawn PASS. Nove testes do diagnóstico categórico PASS; a ferramenta não grava tokens/nome/UUID/skin e distingue assinatura com raiz/assinatura com chave declarada/campos de tempo. A mensagem atual do verificador pode ocultar erros de formato/construção da cadeia; sua causa no cliente real ainda depende de evidência. Login local/entrada visual pelo iPhone e captura AF_PACKET ao vivo: NOT VERIFIED.

## Correção de inventário a partir da captura do iPhone

O operador forneceu Login 7258 bytes, MovePlayer 35, oito ContainerSetSlot 0x2c de 8 bytes, MobEquipment 0x1b de 13 bytes e MobArmorEquipment 0x1c de 17 bytes. Agora há codecs estritos para 0x2c/0x1c, sincronização air e propostas criativas limitadas ao catálogo, sem conceder armadura/transações/sobrevivência. Corrigida também a representação histórica: 36 slots reais + 9 auxiliares air, hotbar com deslocamento +9, seleção vazia 255 e remapeamento validado contra inventário autoritativo. Detalhes em [INVENTORY_SYNC.md](protocol/INVENTORY_SYNC.md).

Validação nativa: scripts/check.sh PASS, fmt/Clippy estrito/release, **138 testes Rust e 26 testes Python**, SDK e todos os smokes. Cliente UDP RakNet 8 reproduz IDs/tamanhos da captura com campos reconstruídos, continua após sincronização e recebe correção de item fora do catálogo; depois executa chat/WASM/movimento/blocos e verifica persistência no restart. Imagem Docker compilada e validada em cenários default/Pterodactyl com 512 MiB/2 CPUs, RakNet 8 e sincronização de inventário, Lua/CLI/shutdown/configuração preservada. Evidência em docs/validation/inventory-sync.json. Entrada visual no mundo pelo iPhone continua NOT VERIFIED; os metadados fornecidos não eram uma captura binária integral e não revelavam índices/EID/janela.

## Correção da janela de hotbar 122

Nova captura do operador: ContainerSetSlot de 13 bytes, janela 0 nos slots 1/2/4/5/6/7/8 e janela 122 (0x7a) com slot 10..17/hint 1..8; ArmorEquipment com EID local zero. A rejeição foi localizada no handler que não reconhecia janela 122. Agora há confirmação em leitura desses vínculos contra inventário/hotbar autoritativos, sem conceder itens ou remapeamento por esse caminho. Divergências geram correção e métricas; quotas continuam ativas. Detalhes em docs/protocol/INVENTORY_SYNC.md.

Validação nativa PASS: três testes Rust novos, scripts/check.sh completo (141 testes Rust/27 Python, fmt/Clippy/release/SDK e todos os smokes), regressão UDP que confirma ausência de ressincronização para espelhos válidos. Docker default/Pterodactyl PASS com 512 MiB/2 CPUs e a sequência da janela 122; evidência em docs/validation/hotbar-window122.json. Entrada visual pelo iPhone continua NOT VERIFIED. Os IDs/índices são observados; os itens usados nas fixtures são reconstruídos do catálogo, porque o diagnóstico não revelou payloads de itens. Próximo passo: atualizar a imagem mantendo server-ios-active.toml e o volume, repetir o teste original e observar o mundo.

## Pendências solicitadas nesta continuação

### Reteste após correção de inventário

O operador informou que o iPhone chegou a mostrar “Pronto”, seguido de `Pacote inválido ou fora dos limites`. Entrada visual continua NOT VERIFIED. Naquele momento a fronteira rejeitada não era conhecida; o JSON posterior identificou a janela 122, tratada na correção descrita acima. O diagnóstico foi ampliado com esses campos categóricos, sem alterar o servidor, permissões ou limites. A imagem compilada pode permanecer em execução; basta atualizar os scripts para a captura.

### Registro anterior à captura de IDs

O operador apresentou logs de `token expirado ou ainda não válido`; após orientação para conferir relógios/renovar a tentativa, a mensagem visível mudou para `Pacote de gameplay ainda não suportado nesta versão`. Naquele momento o ID/variante não havia sido capturado; a captura posterior identificou 0x2c/0x1c e motivou a correção de inventário descrita acima. Não há comprovação visual de entrada no mundo nem de qual fase foi alcançada nessa tentativa.

Ferramenta `scripts/packet_diagnostics.py` entregue para inspeção no namespace do container atual, sem recompilar: IDs/tamanhos e campos categóricos auxiliares, sem payloads/identidade em disco. Seis testes novos e os vinte testes Python anteriores PASS; captura AF_PACKET real em Docker/NET_RAW/namespace compartilhado PASS com fixture. Guia [PACKET_DIAGNOSTICS.md](compatibility/PACKET_DIAGNOSTICS.md). Próximo passo exato: coletar o JSON no Windows/iPhone, identificar o primeiro desvio, implementar o contrato histórico com teste independente e repetir a aceitação original. Nenhum pacote foi aceito/ignorado automaticamente para contornar esse bloqueio.

| Item | Estado real | Verificação / limite |
| --- | --- | --- |
| Cliente original MCPE 0.15.10 | PARTIAL / VERIFIED por relato manual | Entrada/colocação/quebra/reconexão local/partículas confirmadas; correções atuais de movimento e terrain aguardam reteste. Suíte integral pendente |
| Loader Anvil no servidor | COMPLETE para terreno do contrato / VERIFIED sintético | Fonte read-only por worker, spawn validado, 25 chunks, overlay/reinício e origem intacta; entidades/tiles/formatos modernos rejeitados |
| LevelDB | PARTIAL / VERIFIED parser e loader sintéticos | CURRENT/MANIFEST/WAL/SST, versões/tombstones, CRC32C, Snappy/zlib e terrain legado; banco histórico real ainda NOT VERIFIED; sem escrita/recovery e limites explícitos |
| Lua | PARTIAL / VERIFIED Linux x86_64 | LuaJIT em processo separado com JIT desligado, seccomp/rlimits, comandos/ticks assíncronos e supervisão; sem eventos canceláveis, Player/World Lua ou Windows |
| Ativação HTTP de licença | COMPLETE cliente/CLI / VERIFIED loopback | HTTPS obrigatório, timeout, Bearer via ambiente, envelope ES384/cache/grace/revogação; CLI activate/refresh testada com socket real. Emissor externo/política comercial ainda NOT VERIFIED/pendentes |
| SDK e Player/World | PARTIAL / VERIFIED contratos atuais | SDK Rust no_std sem WASI, Logger/CommandMap/EventManager/Event/Player/World/Block, getters com capability/contexto; não implementa toda API PocketMine/Entity/Inventory/Task/CommandSender |

## Fases e aceitação

| Fase | Estado | Evidência |
| --- | --- | --- |
| 1 — Fundação | COMPLETE / VERIFIED | Workspace/configuração/localização/logging/testes |
| 2 — Rede/protocolo | PARTIAL / VERIFIED sintético | RakNet 6/8, protocolo 84/ES384; entrada original confirmada pelo operador, demais variantes pendentes |
| 3 — Simulação/mundo | PARTIAL / VERIFIED sintético | Flat/terrain/Anvil/LevelDB, chunks/spawn/cache/persistência; entrada no flat confirmada pelo operador no iPhone, terrain sintético |
| 4 — Gameplay | PARTIAL / VERIFIED sintético | Movimento, chat/comandos, nove blocos/inventário criativo, break/place; survival/PvP/crafting ausentes |
| 5 — Plugin API | PARTIAL / VERIFIED implementado | WASM cancelável, getters/SDK Rust, Lua isolado assíncrono; API completa/reload público/dependências pendentes |
| 6 — Confiabilidade/licenciamento | PARTIAL / VERIFIED fronteiras testadas | Traps/cotas/atomicidade, Lua process containment, cliente HTTPS/cache; política B2B/emissor/compilação isolada pendentes |
| 7 — Hospedagem | PARTIAL / VERIFIED Docker/launcher | 512 MiB/2 cores, auth/UDP/CLI/Lua/shutdown/config preservada; Wings/systemd/Windows reais NOT VERIFIED |
| 8 — Release | PARTIAL | Benchmarks curtos reais; original/baseline/WAN/densidade/fuzz contínuo/release não aprovados |

## Código entregue

- `aetheris-leveldb`: leitor próprio limitado de snapshot parado, arquivos vivos do manifesto, WAL fragmentado e checksums, tombstones/sequências, SST/restarts/handles, compressão limitada. Escritor independente apenas em testes.
- Game/world worker integra Anvil e LevelDB com escrita exclusivamente em `.aech` separado. Ausência/corrupção é erro, sem fallback plano. Configuração expõe formato/path/spawn; spawn e sobreposição são verificados antes do bind. Symlink seguido de `..` tem teste de regressão para impedir escrita na origem.
- ABI WASM mantém v1 e adiciona players_read/world_read, PlayerSnapshot/WorldHandle e getters limitados ao evento corrente. Não há pointers do engine nem consulta/I/O arbitrários. Novo SDK Rust compila um guest real e executa `/brasil` com leitura de Player/World no servidor UDP.
- `aetheris-plugin-lua` e `aetheris-lua-worker`: processos Linux, ambiente vazio, syscall allowlist/no_new_privs, RLIMIT_AS/CORE/FSIZE/NOFILE, heap/instruções limitados e timeout. Thread própria faz IPC; tick só usa filas sem espera. Loop/heap exhaustion/erro/timeout recolhem o filho. Comandos stop/status são reservados; conflito Lua/WASM rejeita instalação.
- Cliente HTTPS/CLI license activate/refresh valida raiz/issuer/instance/generation antes do cache. Redirect/HTTP público/userinfo/query/fragment são recusados; resposta limitada mesmo sem Content-Length. Timeout/503/inválido preserva cache; sem chave privada no servidor.
- Docker inclui os três executáveis. Cache target serializado e fontes locais com mtime atualizado corrigem reutilização de artefato antigo pelo COPY/cache. Launcher completa exemplos ausentes preservando configuração/arquivos existentes, incluindo Lua opcional. Testes não foram removidos para passar.
- PT-BR/en-US atualizados para fontes históricas; startup/readiness não anunciam mundo plano quando o terreno é importado. Relatório PocketMine regenerado automaticamente com os contratos implementados.

## Validação desta versão

`bash scripts/check.sh` passou: fmt, Clippy workspace/all-targets com -D warnings, **130 testes Rust, zero falhas/ignorados**, release, fmt/Clippy/build do SDK guest e testes funcionais. Captura: **11 testes Python aprovados**. Evidências em `docs/validation/2026-10-14-world-runtime.json`. CI remoto NOT VERIFIED.

Smokes exercitam processo UDP real: login assinado/assinatura inválida, 25 chunks/spawn, movimento/chat/blocos/persistência, eventos WASM/trap, fontes Anvil/LevelDB com reinício e hashes de origem intactos, SDK compilado/getters, `/brasil`/`luabrasil`, conflito de comandos e relay sanitizado. Testes Lua usam processo real: acesso a arquivo/rede/exec negado, libs perigosas removidas, loop/memória e timeout mesmo com pcall capturando erros de hook. CLI activate usa socket HTTP loopback real, resposta assinada e falha de rede sem perder cache.

Docker e launcher Pterodactyl passaram com 512 MiB/2 cores: login/mundo, HTTP auth, CLI init/inspect atual, comando Lua, syscall probe, shutdown e TOML preservado. Imagem e condições em `docs/hosting/docker-validation.json`. Não equivale a painel Wings nem teste iOS.

Medições e hashes atuais em `docs/benchmarks/WORLD_RUNTIME.md`/JSONs: idle 19,930 TPS, máximo RSS 13,723 MiB; quatro clientes sintéticos 19,990 TPS, RSS final 17,430 MiB. Zero overruns/intervalos pulados nos cenários reportados. Baseline PocketMine, fontes históricas/Lua/getters sob carga, WAN, densidade e join iOS: NOT MEASURED. Relatórios antigos de outras versões são históricos e não devem ser combinados com este artefato.

## Limites e bloqueios

O dispositivo iOS está disponível ao operador, mas não acessível ao agente. Houve captura visual de tentativa de transporte: request 8 rejeitado por servidor 6. O relato de 15/10 confirma entrada/colocação/quebra; reconexão local e partículas confirmadas pelo operador; versão por inspeção independente, estabilidade prolongada e aceitação integral continuam NOT VERIFIED. `/ready=200` comprova operação auth/mundo/tick; client_compatibility_verified/gameplay_ready continuam false. Preview HTTP cloud não encaminha UDP do jogo. Use host LAN acessível conforme `docs/compatibility/IOS.md` e registre versão/commit/hash/configuração/observações/captura sanitizada.

Terreno histórico não significa migração integral: entidades/tiles/ticks/extra-data não preservados são recusados, seed/spawn explícitos, sem level.dat automático, LevelDB moderno/repair/escrita ausentes. A origem deve permanecer consistente/parada/imutável; administrador que altera arquivos não é contido. Limites de tamanho podem recusar mundos maiores. Cliente original e banco de uma instalação histórica real são portas distintas de aceitação.

Lua é opcional/Linux e distinto de WASM: sem eventos canceláveis/Player/World Lua, restart automático ou preservação arbitrária de estado. SDK é funcional para o ABI atual, não uma reprodução integral de PocketMine. Dano/saúde/PvP/survival/crafting/inventário transacional/mobs/permissões/persistência de jogador continuam ausentes. UDP legado não é criptografado nem impede replay de bearer; metadata/atributos completos, receitas, dimensões, receipts 5..7, IPv6 e congestion control adaptativo permanecem pendentes.

Serviço emissor próprio, credenciais/endpoint comerciais, refresh automático e política B2B no servidor não foram provisionados; ativação cliente não é enforcement. OOM/abort/JIT/bug de VM/kernel/SO/falha global de recursos não são universalmente contidos. Há janela de mutações não persistidas. Energia/ACL/rename Windows reais não foram simulados como garantia.

## Próximos passos exatos

1. Retestar a entrega consolidada de movimento/interação no iPhone com o mundo atual; depois testar terrain em outro diretório. Registrar build/configuração/duração e ampliar aceitação original a chat, persistência e multiplayer. Reconexão legacy_local e partículas já confirmadas pelo operador.
2. Fornecer/exportar cópia parada de mundo histórico real para validar variantes Anvil/LevelDB, compressão/keys e rejeições; ampliar preservação de entities/tiles/ticks de forma explícita.
3. Ampliar ABI/SDK com CommandSender/argumentos, Entity/Inventory/Task/permissions e consultas/mutações validadas; ownership/reload público, sem alegar compatibilidade PHP completa.
4. Evoluir gameplay/persistência de jogadores, inventário/transações/crafting/dano e física; medir latência de fontes históricas e Lua/getters em carga.
5. Integrar emissor/secret manager/refresh/política comercial, compilação isolada, failure injection adicional, WAN/perda/densidade/baseline e Wings/Windows reais antes de release.

## Retomada/publicação

`source scripts/dev-env.sh`; `bash scripts/setup.sh` instala/verifica, incluindo wasm32 e Lua vendorizado (C/make); `bash scripts/start.sh` inicia. Preserve instâncias/mundos/locks; use portas/diretórios próprios. Processos não sobrevivem ao snapshot. GitHub e publicação do ambiente são operações distintas; salvar install_script/start_skill no rascunho não publica um novo snapshot nem comprova restauração futura. O próximo agente deve ler este arquivo e retomar o primeiro bloqueio verificável, sem recomeçar a fundação ou declarar o original aprovado por testes sintéticos.

Diagnóstico adicional: o teste Ethernet com dois peers reproduziu ausência de captura de saída com ETH_P_IP; ETH_P_ALL + filtro IPv4/UDP no parser corrigiu a observação bidirecional, sem expor conteúdo. Teste Docker dedicado PASS. O primeiro build Docker desta rodada falhou por espaço; caches descartáveis foram liberados e a repetição passou. Fontes/configurações/dados do mundo foram preservados. Não há nova medição de desempenho.
