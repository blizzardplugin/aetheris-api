# Arquitetura e modelo operacional

AETHERIS ENTERPRISE é um motor brasileiro independente em Rust para MCPE 0.15.10. A integração de login, mundo e gameplay criativo foi verificada com cliente sintético independente; aceitação com APK/cliente original permanece NOT VERIFIED. Não há PHP no runtime.

## Responsabilidades

| Crate | Responsabilidade |
| --- | --- |
| core | Configuração transacional, limites, localização e relógio monotônico |
| raknet / network | RakNet 6, UDP Tokio, handles de conexão e canais limitados |
| protocol | Codecs fixos do protocolo 84 e batches zlib históricos |
| auth | ES384, cadeia ancorada em raízes, claims/time bounds e skin |
| world | Columns 16×16×128, blocos, revisões e cache LRU |
| storage | Arquivo .aech próprio, checksum, replace atômico, fsync e lock de instância |
| game | Jogadores, estado autoritativo, inventário criativo, decisões e eventos |
| events / scheduler | Listeners tipados/canceláveis e tarefas em ticks com ownership |
| plugin-api / plugin-wasm | ABI v1, capacidades, sandbox e lifecycle supervisionado |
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

Somente formato .aech v1 é suportado em disco. Anvil/LevelDB não são intercambiáveis com ele. CRC verifica corrupção acidental, não autenticação contra administrador malicioso. Metadados de seed/generator são preservados; incompatibilidade/corrupção falha explicitamente, sem regenerar os dados existentes.

Gravação: temporário exclusivo → write completo → fsync do arquivo → rename → fsync do diretório (Unix). World lock possui um dono; não remover o arquivo de lock para contornar uma instância viva. Temporários incompletos não substituem chunks committed. A gravação é assíncrona: um crash pode perder mutações ainda não persistidas, mas não deve transformar write parcial em chunk aceito. Shutdown tenta drenar dirty revisions por até 10 s e retorna erro se não concluir. Windows/fsync e crash de máquina real ainda precisam de validação própria.

## Segurança e API

Trusted usa raízes públicas configuradas (padrão: chave histórica observada). A cadeia pode estar reordenada; somente links assinados e conectados à raiz fornecem identidade. Prefixo redundante do cliente não pode sobrescrever extraData. Algoritmo ES384 é obrigatório; x5u é DER base64, nunca URL baixada. Skin tem assinatura e dimensões validadas. SelfSigned preserva nomes/UUID autodeclarados e nunca concede permissão administrativa.

O protocolo UDP legado implementado não possui criptografia de sessão. Validação de JWT não impede replay de um bearer token capturado dentro da validade. Não há alegação de autenticação atual Microsoft/Xbox nem de proteção equivalente ao Bedrock moderno. A compatibilidade dessas variantes depende de teste com cliente original.

WASM não recebe WASI, filesystem, sockets ou referências do engine. Stores separados, memória/tabela/stack/fuel limitados. Trap desativa a instância; recompilação JIT/OOM/abort e falhas do SO não são universalmente contidos. Callbacks nativos recuperáveis são removidos em erro/panic; extensões nativas e Lua não possuem isolamento WASM e não são implementadas.

Os eventos de gameplay são nativos e realmente controlam decisões. O ABI WASM v1 permanece com comando/ServerTickEvent; ainda não expõe Player/World ou eventos de gameplay a módulos externos. PHP não é compatível. Handles de conexão não são reutilizados na instância, e respostas stale de workers não recriam jogadores.

## Prontidão e operação

/health verifica progresso de ticks. /ready verifica prontidão operacional de auth, mundo inicial e simulação; pode retornar 200 mesmo com client_compatibility_verified=false. /api/v1/status mantém essa distinção explícita e gameplay_ready=false até aceitação do cliente original.

HTTP público requer AETHERIS_ADMIN_TOKEN real; padrão é loopback. Usar TLS/rede privada para acesso remoto. AETHERIS_UDP_BIND, AETHERIS_ADMIN_BIND e AETHERIS_WORLD_PATH são overrides validados e não reescrevem TOML. SIGINT, SIGTERM e console stop coordenam shutdown. Corrupção central/worker indisponível encerra com erro; systemd/painel pode reiniciar o processo com o último estado durável.
