# Arquitetura e modelo operacional

AETHERIS ENTERPRISE é um motor brasileiro independente em Rust para MCPE 0.15.10. A integração de login, mundo e gameplay criativo foi verificada com cliente sintético independente; o operador confirmou entrada/blocos e depois reconexão/partículas no iPhone, mas a revisão atual e as interfaces completas continuam NOT VERIFIED. [Registro manual](../compatibility/IOS_FIRST_PLAYABLE.md). Não há PHP no runtime.

## Responsabilidades

| Crate | Responsabilidade |
| --- | --- |
| core | Configuração transacional, limites, localização e relógio monotônico |
| raknet / network | RakNet 6, UDP Tokio, handles de conexão e canais limitados |
| protocol | Codecs fixos do protocolo 84 e batches zlib históricos |
| auth | ES384, cadeia ancorada em raízes, claims/time bounds e skin |
| world | Columns 16×16×128, blocos, revisões e cache LRU |
| storage | Arquivo .aech próprio, checksum, replace atômico, fsync e lock de instância |
| leveldb | Leitor de snapshot CURRENT/MANIFEST/WAL/SST, tombstones, CRC32C e terreno histórico |
| plugin-lua / lua-worker | IPC assíncrono e processos Linux com LuaJIT sem JIT, seccomp/rlimits e quotas |
| anvil | Leitor read-only de regiões históricas/NBT com conversão de columns e rejeições explícitas |
| game | Jogadores, estado autoritativo, inventário criativo, decisões e eventos |
| events / scheduler | Listeners tipados/canceláveis e tarefas em ticks com ownership |
| plugin-api / plugin-wasm | ABI v1, capacidades, sandbox e lifecycle supervisionado |
| licensing / cli | Respostas ES384, identificação/cache offline e comandos do operador fora do tick |
| observability | Métricas reais, watchdog, health/readiness/status |
| server | Supervisão, console, sinais e logging JSON não bloqueante |

## Fluxo e concorrência

```mermaid
flowchart LR
  U[UDP / RakNet] -->|256 eventos| S[Simulation owner / 50 ms alvo]
  S -->|16 trabalhos| A[Worker ES384]
  A -->|16 resultados| S
  S -->|16 trabalhos| W[Worker de mundo / disco / compressão]
  W --> D[ChunkStore / fsync]
  W -->|16 resultados| S
  S --> E[Eventos síncronos / comandos WASM]
  S -->|fila limitada| O[256 comandos de rede]
  O --> R[RakNet: 64 datagrams reliable em voo]
  R --> U
```

Um simulation owner é responsável por mutações de Player/World. Não há disco, fsync nem verificação ES384 dentro do tick. Batches inbound são descomprimidos no proprietário de simulação, com limite de 1 MiB por stream e orçamento de 2 MiB por tick, incluindo erros de compressão. Até 128 eventos e 32 pacotes por jogador/tick são processados; chat e ações têm cotas adicionais. Timings de simulação não incluem espera.

Deadlines de Instant, alvo 50 ms, catch-up de até dois intervalos atrasados e descarte de backlog excessivo impedem drift acumulado. Logs usam fila de 1024 linhas; overflow é lossy e contabilizado em aetheris_log_messages_dropped_total. A saída de console não prende o tick. Não existe promessa de 20 TPS sob qualquer carga.

## Mundo e persistência

O gerador flat-v1 produz bedrock/dirt/grass e luz vertical simplificada. Sem iluminação lateral, biomas gerados dinamicamente, mobs, redstone ou tile entities. Cache reserva payload de colunas e representação encoded; chunks dirty não são eliminados. ACK de revisão antiga não limpa uma mutação nova.

O servidor grava chunks AECH0001 e também inventários, contêineres e simulação em envelopes versionados com redo journal; ver [formatos atuais](../storage/FORMATS.md). Os geradores nativos e as fontes Anvil/LevelDB históricas usam o worker existente; fontes históricas têm overlay separado. A CLI possui inspeção Anvil read-only e um [conversor offline separado](../world/MIGRATION.md) para destino novo; nenhum altera a origem. O loader de fontes consulta os leitores fora do tick. O loader de terreno não aplica entidades/tile entities históricas; o conversor aplica somente os registros suportados. Paletas modernas e outros recursos fora de cada contrato são rejeitados. LevelDB tem leitor independente, limites explícitos e não é intercambiável com MCA. CRC verifica corrupção acidental, não autenticação contra administrador malicioso. Metadados de seed/generator são preservados; incompatibilidade/corrupção falha explicitamente, sem regenerar os dados existentes.

Gravação: temporário exclusivo → write completo → fsync do arquivo → rename → fsync do diretório (Unix). World lock possui um dono; não remover o arquivo de lock para contornar uma instância viva. Temporários incompletos não substituem chunks committed. A gravação é assíncrona: um crash pode perder mutações ainda não persistidas, mas não deve transformar write parcial em chunk aceito. Shutdown tenta drenar dirty revisions por até 10 s e retorna erro se não concluir. Windows/fsync e crash de máquina real ainda precisam de validação própria.

## Segurança e API

Trusted usa raízes públicas configuradas (padrão: chave histórica observada). A cadeia pode estar reordenada; somente links assinados e conectados à raiz fornecem identidade. Prefixo redundante do cliente não pode sobrescrever extraData. Algoritmo ES384 é obrigatório; x5u é DER base64, nunca URL baixada. Skin tem assinatura e dimensões validadas. SelfSigned preserva nomes/UUID autodeclarados e nunca concede permissão administrativa. LegacyLocal é uma política explícita para o certificado local antigo observado: uma entrada na cadeia, assinatura/vínculo da skin obrigatórios, nbf/intervalo validados e expiração do certificado tolerada. Expiração declarada pela skin continua obrigatória. Autoridade continua SelfSigned; não há cache global de aceitação nem fallback dos modos estritos. A mesma credencial pode ser reapresentada, inclusive após restart; proteção por expiração contra replay é intencionalmente ausente nessa política, conforme SECURITY.md.

O protocolo UDP legado implementado não possui criptografia de sessão. Validação de JWT não impede replay de um bearer token capturado dentro da validade. Não há alegação de autenticação atual Microsoft/Xbox nem de proteção equivalente ao Bedrock moderno. A compatibilidade dessas variantes depende de teste com cliente original.

WASM não recebe WASI, filesystem, sockets ou referências do engine. Stores separados, memória/tabela/stack/fuel limitados. Trap desativa a instância; recompilação JIT/OOM/abort e falhas do SO não são universalmente contidos. Callbacks nativos recuperáveis são removidos em erro/panic; extensões nativas permanecem ausentes; Lua possui isolamento separado de processo/IPC/seccomp/rlimits em Linux, distinto do WASM.

Eventos nativos e WASM realmente controlam decisões. O Game possui o PluginManager no mesmo proprietário de simulação; não há mutex, disco ou ponteiro do engine atravessando o ABI. Callbacks de Chat/Break/Place/Move/Command recebem snapshots de até 256 bytes e PlayerHandle não reutilizado na instância. Contexto existe só durante callback, cancelamento é monotônico e quota é compartilhada com comandos/ticks. Native listeners rodam primeiro; módulos WASM seguem prioridade/nome determinísticos. Falha do módulo cancela a ação atual e remove suas assinaturas; proteções obrigatórias pertencem ao engine, porque um módulo desativado não protege ações futuras.

Logs de eventos/console são drenados antes de responder comandos de jogador. Somente a saída gerada pelo callback do comando é encaminhada ao sender correspondente. Getters Player/World possuem capabilities e snapshots limitados; não há mutação arbitrária nem compatibilidade PHP. Respostas stale de workers não recriam jogadores.

Licenciamento é um módulo separado: envelope ES384, UUID aleatório persistente, cache privado atômico, revogação/generation e grace limitado. CLI realiza I/O fora do tick; ativação HTTPS com timeout/verificação é implementada na CLI, enquanto política de desconexão/comercial permanece pendente. Watermarks locais não contêm administrador privilegiado ou restore de snapshot.

## Prontidão e operação

/health verifica progresso de ticks. /ready verifica prontidão operacional de auth, mundo inicial e simulação; pode retornar 200 mesmo com client_compatibility_verified=false. /api/v1/status mantém essa distinção explícita e gameplay_ready=false até aceitação do cliente original.

O prazo de carregamento do jogador é o mesmo no mundo principal e nos adicionais: mais de 400 ticks fora de Spawned causa desconexão por timeout. Desconexões agendadas por sobrecarga localizam o mundo do jogador antes de removê-lo e restauram o contexto anterior ao concluir.

As métricas loaded_chunks, inventory_pending e water_pending somam todos os mundos carregados, incluindo o principal, assim como players_online. Alterar o contexto ativo não muda os totais; descarregar um mundo remove sua contribuição. Readiness continua vinculada ao spawn do mundo principal.

HTTP público requer AETHERIS_ADMIN_TOKEN real; padrão é loopback. Usar TLS/rede privada para acesso remoto. AETHERIS_UDP_BIND, AETHERIS_ADMIN_BIND e AETHERIS_WORLD_PATH são overrides validados e não reescrevem TOML. SIGINT, SIGTERM e console stop coordenam shutdown. Corrupção central/worker indisponível encerra com erro; systemd/painel pode reiniciar o processo com o último estado durável.

Leituras históricas e compressão/disco ficam no worker de mundo; validação inicial do spawn acontece antes do bind. Lua usa sua própria thread supervisora, filas de 64 e execução em filhos: a simulação nunca espera um callback Lua. Contextos WASM Player/World são cópias limitadas do estado atual, sem carregamento de chunks sob demanda.
