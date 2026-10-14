# Estado de implementação — AETHERIS ENTERPRISE

Continuação em 14/10/2026 após publicação informada pelo usuário. Ferramentas, fontes e artefatos foram encontrados/restaurados; 37 testes da fundação passaram antes das novas alterações. Não foi criada worktree nem copiado/executado código PHP. As fontes da referência serviram para fatos de protocolo; o cliente sintético Python é independente do codec Rust.

| Fase | Estado | Evidência / porta de aceitação |
| --- | --- | --- |
| 1 — Fundação | COMPLETE / VERIFIED | Workspace, configuração, logging, runtime, testes e documentação |
| 2 — Rede/protocolo | PARTIAL / VERIFIED sintético | RakNet 6, ES384, login/chunks/codecs; cliente original NOT VERIFIED |
| 3 — Simulação/mundo | PARTIAL / VERIFIED sintético | Player lifecycle, mundo plano, columns, spawn e cache; entrar no APK original pendente |
| 4 — Gameplay/persistência | PARTIAL / VERIFIED sintético | Movimento/correção/AABB, chat, /ola, nove blocos criativos, break/place e recuperação após reinício |
| 5 — Plugin API | PARTIAL | WASM com comandos/tick; eventos reais de gameplay são nativos, ainda sem imports WASM Player/World |
| 6 — Confiabilidade | PARTIAL | Cotas, ES384, traps, checksum/atomic/fsync/lock, watchdog e logging limitado; processo isolado/licenciamento pendentes |
| 7 — Hospedagem | PARTIAL / VERIFIED Docker | Imagem Debian bookworm e launcher Pterodactyl com teste; painel Wings/systemd real NOT VERIFIED |
| 8 — Otimização/release | PARTIAL | Harness idle/carga local; benchmark PocketMine, densidade, cliente original e release não aprovados |

## Código novo desta continuação

Crates auth, world, storage e game, ligadas ao executável e transporte. Total: 14 crates/apps reais. Esqueleto vazio não foi usado para representar componentes ausentes.

- Autenticador ES384 com raízes públicas, tempo, cabeçalhos/algoritmo, cadeia reordenada e prefixo redundante sem extraData arbitrário; skin validada. SelfSigned é explícito, sem concessão administrativa.
- Codecs 84 fixos BE, sem varints modernos: PlayStatus/StartGame/radius, movement, chat, player list/add/remove, inventory e blocos.
- Game owner com handles de conexão não reutilizados, inputs/outputs limitados, jobs de auth/disco/compressão fora do tick, timeout e cleanup. Batches inbound têm orçamento por tick, inclusive em erro.
- Mundo flat-v1 16×16×128, columns históricos, blocos/nibbles/luz vertical simplificada, cache LRU/revisões. Dirty chunks não são eliminados; ACK stale de gravação não limpa revisão nova.
- ChunkStore .aech próprio, tamanho/checksum/coordenadas, replace/fsync e lock exclusivo. Dados corrompidos ou seed incompatível falham sem regenerar/reescrever arquivo existente.
- Gameplay criativo mínimo: spawn, posição/rotação, colisão simples/correção, chat, /ola para jogador, seleção de hotbar, nove blocos e break/place com alcance/estado/inventário verificados. PvP/dano/survival/crafting não são fingidos.
- Eventos Join/Quit/Chat/Move/Command/BlockBreak/BlockPlace realmente despachados; cancelamento de bloco impede mutação/persistência. ABI WASM ainda é v1 limitado.
- Métricas de jogadores/chunks/auth/disco/log drops; /ready operacional=200 quando pronto, separado de client_compatibility_verified=false e gameplay_ready=false.
- Docker, launcher/egg Pterodactyl e unit systemd. Overrides validados/transacionais não reescrevem TOML. Logging assíncrono com 1024 linhas, overflow contabilizado.

## Validação registrada

O log de testes contém 61 aprovações, zero falhas/ignorados, incluindo 12.000 mutações determinísticas (não equivale a fuzz contínuo). `bash scripts/setup.sh` passou integralmente após a limpeza do cache: formatter, Clippy estrito, testes workspace, build release e os dois smoke tests. Scripts smoke.py e mcpe_smoke.py exercitaram o binário real. Log local em /tmp/aetheris-setup-final.log; o script permite reproduzir as verificações.

mcpe_smoke.py comprovou assinatura inválida rejeitada antes de StartGame, login válido, 25 chunks/spawn, chat, comando WASM, movimento aceito/correção de teleporte, break/place e estado recuperado em novo processo. Não foi usado APK original nem são testes originais Microsoft/Xbox.

Docker default e launcher Pterodactyl passaram em UDP/login/spawn, HTTP autenticado, recursos limitados (512 MiB / 2 cores), shutdown e preservação byte a byte de configuração do operador. A receita final, sem duplicar toolchain, compilou em 5m15s; imagem `sha256:ff0c39a7bdcee5b5df11bd4bec751d067846ffed04f63df31ac4d6775f0d0935` passou novamente nos dois cenários. Evidência em docs/hosting/docker-validation.json. Painel Wings não foi disponibilizado; o teste é do launcher na imagem. systemd e Windows reais não foram executados.

Durante builds o limite de disco de 32 GiB foi atingido. Foram removidos somente artefatos dev reproduzíveis e registros BuildKit identificados como builds deste projeto. Documentação interrompida foi reparada; mundo/fontes preservados. Perfil dev usa símbolos de linha sem incremental para limitar caches. Build Docker usa a toolchain 1.99.0 já instalada em vez de duplicar alias stable, preservando TLS/assinaturas/checksums. Ao concluir, foi removida somente a camada regular de build identificada pelo projeto, retendo a imagem funcional e cache mounts; ficaram aproximadamente 5,1 GiB livres. Nenhum contêiner de teste permaneceu ativo.

Medições novas e condições devem ser consultadas em docs/benchmarks/PLAYABLE_FOUNDATION.md e JSON anexos. A medição anterior de 12,3 MiB pertence à fundação sem mundo e não representa a versão nova.

## Limitações e próximo passo exato

Prioridade: conectar cliente MCPE 0.15.10 original, coletar captura sanitizada e conferir handshake/login/skin, StartGame, metadata, inventário e spawn. A aceitação do produto permanece NOT VERIFIED até entrar no mundo pelo cliente original.

Depois: API WASM versionada com Player/World handles e eventos síncronos canceláveis, SDK Rust, permissões de jogador, inventário/transações/crafting, entidade/dano/PvP, leitores Anvil/LevelDB separados, persistência de jogadores e Lua em processo isolado quando não confiável.

Licenciamento assinado/offline grace, compilação JIT isolada, failure injection de máquina/disco, stress maior/densidade, baseline PocketMine, Windows, Wings real e Multicraft/AMP continuam pendentes. Protocolo UDP legado não é criptografado; validação JWT não impede replay de bearer capturado. Sem SLA/certificações/resultados comerciais inventados.

## Ambiente reutilizável

install_script/start_skill foram salvos com sucesso no novo rascunho, que exige publicação. O install executado é `bash scripts/setup.sh`; o start foi atualizado para ferramentas Rust/Python, mundo/locks, readiness, testes e limites reais. A configuração publicada anterior continha somente a fundação. Esta continuação altera arquivos/dependências/startup e precisa de novo snapshot para reutilizar os avanços. Revise/salve as alterações nas configurações do ambiente e publique; salvar rascunho não executa scripts nem publica. Processos não sobrevivem ao snapshot; restart usa scripts/start.sh e diretório de mundo exclusivo. Não remover lock de instância viva. Reutilização em uma tarefa nova ainda NOT VERIFIED.
