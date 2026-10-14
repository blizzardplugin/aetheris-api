# Estado de implementação — AETHERIS ENTERPRISE

Continuação em 14/10/2026, após a publicação do ambiente informada pelo usuário. O snapshot anterior foi retomado com Rust/Python/artefato medido preservados: 61 testes e smokes passaram antes de novas alterações. A fundação foi publicada em `origin/main`, commit `e2bc750a70d2aae14ff16f67717b7c9bcdb1ca16`. Não houve worktree, execução PHP nem cópia de implementação de referência.

| Fase | Estado | Evidência / limite da aceitação |
| --- | --- | --- |
| 1 — Fundação | COMPLETE / VERIFIED | Workspace, configuração, localização, logging e testes |
| 2 — Rede/protocolo | PARTIAL / VERIFIED sintético | RakNet 6/protocolo 84/ES384; ações/animação/input históricos cobertos; original NOT VERIFIED |
| 3 — Simulação/mundo | PARTIAL / VERIFIED sintético | Mundo plano, 25 chunks, spawn e cache; original não entrou em mundo nesta execução |
| 4 — Gameplay/persistência | PARTIAL / VERIFIED sintético | Movimento, chat/comandos, seleção criativa, nove blocos, break/place e reinício; survival/PvP/crafting ausentes |
| 5 — Plugin API | PARTIAL / VERIFIED contratos implementados | WASM comandos/tick e cinco eventos canceláveis reais; PlayerHandle/snapshots; World/getters/SDK completo pendentes |
| 6 — Confiabilidade/licenciamento | PARTIAL | Traps/cotas/atomicidade; licenças ES384/cache/grace/CLI verificados; ativação HTTP e política comercial ausentes |
| 7 — Hospedagem | PARTIAL | Docker/launcher testáveis e validados; Wings/systemd/Windows reais não executados |
| 8 — Otimização/release | PARTIAL | Medições idle/quatro clientes; original, WAN, baseline PocketMine, densidade e release não aprovados |

## Funcionalidades implementadas nesta sessão

17 crates/apps com responsabilidades reais: 14 existentes, licensing, CLI e anvil. Leitor Anvil é ferramenta independente; o servidor continua carregando .aech.

- ABI WASM v1 estendida sem quebrar hello-world: Chat, BlockBreak, BlockPlace, Move e Command. PlayerHandle opaco não zero, snapshots de até 256 bytes, sem memória/pointer/FS/rede do host. Contexto expira após callback.
- Game possui PluginManager no mesmo proprietário de simulação, sem mutex entre callbacks/estado. Eventos rodam antes da mutação, após listeners nativos, com ordenação/cancelamento monotônicos. Fuel por chamada e agregado por plugin/tick, máximo 128 callbacks de gameplay/tick.
- `plugins/example-events` protege x/z entre -2 e 2 e cancela chat com prefixo bloquear:. Opcional, não habilitado no TOML padrão. Trap cancela a ação corrente, desativa só o módulo e remove subscriptions; proteções obrigatórias devem residir no engine.
- PlayerAction 0x20, PlayerInput 0x33 e Animate 0x27 históricos. Controles auxiliares não concedem posição/velocidade. Sprint/sneak replicam flags; animações usam EID autoritativo para observadores. Ações desconhecidas são rejeitadas explicitamente. AdventureSettings corrigido para 2/2; metadata inicial limitada a flags, não metadata/atributos completos.
- Distância de movimento contabiliza a posição final após listeners. Logs de eventos/console são drenados antes de responder jogador, evitando encaminhar diagnóstico operacional a outro sender. Status localizado PT-BR/en-US.
- Relay UDP de um cliente, captura sanitizada e relatório por fases/IDs, sem JWT/skin/IP/UUID/chat. 11 testes Python e login real do executável via relay; relatório sempre NOT VERIFIED para original, inclusive se declarado original.
- `aetheris-licensing`: envelope ES384 sobre payload literal/domínio, limites, raízes públicas, UUID persistente, expiração/revogação/generation, grace limitado e cache privado atômico. Watermark é operacional, não defesa contra administrador/snapshot malicioso.
- `aetheris-cli license init/import/status`, TOML e PT-BR/en-US/JSON. Sem serviço HTTP fictício, chaves privadas distribuídas ou política de desconexão aplicada ao servidor.
- `aetheris-anvil` read-only: header/offsets/overlap, gzip/zlib/checksum/trailing, NBT BE limitado e conversão explícita de IDs/nibbles/luz/heightmap/BiomeColors para columns 128. Recursos incompatíveis são rejeitados. CLI `world inspect` lê uma chunk e preserva fonte; não importa/carrega mundos no servidor.

## Validação

`bash scripts/check.sh` passou integralmente nesta sessão: fmt, Clippy workspace/all-targets com -D warnings, **113 testes Rust aprovados, zero falhas/ignorados**, build release e todos os testes funcionais. Logs locais em /tmp/aetheris-complete-check.log; scripts permitem reproduzir. Evidência consolidada em docs/validation/2026-10-14.json. CI remoto é NOT VERIFIED; verificações locais não são resultado do GitHub Actions.

Smokes reais: HTTP/auth/RakNet/console/shutdown; JWT inválido rejeitado, 25 chunks/spawn, movimento/chat/comando, blocos e persistência; cancelamento WASM de chat/blocos, restauração/persistência e trap contido, diagnósticos não encaminhados ao jogador; relay discovery→login→chunks→movimento/chat sem erros do parser. CLI testes subprocess validam licença/revogação/replay e região NBT/zlib independente com contagens/luz exatas e fonte preservada. Anvil possui 11 testes, incluindo 128 mutações determinísticas; o corpus de protocolo de 12.000 mutações não equivale a fuzz contínuo.

Artefato nativo servidor: SHA-256 `6240f1fbd079160ae883c5028cbf0e8ae80bfc68f5b1ab777456dcc07d6d2a2c`; CLI: `55705cbba30be3c948a7ac4b8ec861a137be17d442b67f21eef319c42007b1b5`. Não misturar SHA nativo com binário bookworm/Docker.

Imagem Docker foi recompilada com servidor e CLI. A imagem final `sha256:32c18f453eed27f8ac3b8f4563217da1a5f22e747092429c704f4dcffab6c8d7` passou em Docker e launcher, incluindo CLI license init/Anvil inspect, 512 MiB/2 cores, HTTP auth, login/spawn, shutdown e preservação do TOML. A validação atual é registrada em docs/hosting/docker-validation.json; launcher não equivale a painel Wings. systemd/Windows/painel reais continuam NOT VERIFIED. Benchmark e SHA/condições em docs/benchmarks/API_EVENTS.md e JSONs. Um relatório adicional sem origem identificada foi preservado em /workspace/scratch/aetheris-load-events-four-clients.unverified.json e não foi usado como resultado aprovado.

## Bloqueios e limites

**Cliente original: BLOCKED / NOT VERIFIED.** Nenhum APK/IPA foi disponibilizado nos diretórios de anexos/compartilhamento; ADB/emulador não estão instalados. Não houve instalação/dispositivo original executável. O guia docs/compatibility/ORIGINAL_CLIENT.md é o próximo passo de aceitação: conectar MCPE 0.15.10 não modificado em teste direto, registrar evidência visual e captura sanitizada, comparar primeiro estado/layout discordante. Não declarar original validado pelo cliente Python.

/ready=200 significa auth/mundo/tick operacionais; client_compatibility_verified=false e gameplay_ready=false permanecem explícitos. Handshakes exigem porta embutida igual ao bind; relay usa endereços diferentes com mesma porta. UDP legado não é criptografado e ES384 não impede replay de bearer capturado. Metadata/atributos completos, receitas, dimensões, receipts 5..7, IPv6 e congestion control adaptativo continuam ausentes.

Anvil aceita somente o contrato histórico documentado em docs/storage/ANVIL.md, rejeitando recursos que não preserva; leitura não é importação, loader ou equivalência LevelDB. Plugins desativados não protegem futuras ações. OOM/abort/JIT/SO não são universalmente contidos dentro do mesmo processo. Há janela de perda de mutações ainda não persistidas; falha de energia/OS/ACL Windows não foi simulada como garantia.

## Próximos passos exatos

1. Executar a aceitação com cliente original conforme guia, anexar evidência sanitizada e corrigir o primeiro desvio observado (login/skin/metadata/atributos/inventário/spawn).
2. Estender ABI/SDK com CommandSender/argumentos, World/Player handles e getters/capacidades, cleanup unificado e reload controlado; manter compatibilidade gerada.
3. Integrar leitura Anvil por worker e política explícita de geração/chunks ausentes; validar mundo real e escrita separadamente. LevelDB é outro formato e permanece NOT STARTED.
4. Permissões e persistência de jogadores, inventário/transações/crafting, entidades/dano/PvP; Lua não confiável somente com isolamento de processo/IPC/limites.
5. Serviço/emissor/cliente HTTP de licenças, timeout/retry/grace/credenciais e política B2B; compilação isolada, failure injection, stress/WAN/densidade e baseline PocketMine; Wings/Windows reais antes de release.

## Retomada e publicação

Use o checkout /workspace/aetheris-api, `source scripts/dev-env.sh`, `bash scripts/setup.sh` para instalação/verificação e `bash scripts/start.sh` para iniciar. Cada instância precisa de portas/mundo próprios; não apagar lock/corrupção para mascarar erro. Processos não sobrevivem ao snapshot. Ambiente anteriormente publicado foi retomado e validado nesta tarefa; novos arquivos/configuração exigem novo snapshot publicado. GitHub e publicação do ambiente são operações distintas. install_script/start_skill foram salvos com sucesso no rascunho atualizado; revise/salve nas configurações e publique pelo produto/usuário, sem confundir isso com testes já executados.
