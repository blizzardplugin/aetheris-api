# Medições do núcleo com mundo — 14/10/2026

Resultados medidos no binário release `1f219acc541aec9e1e6f810fadb0ecea95945807c61d09b5fc1c974cb5ec20de`. Linux x86_64, kernel 6.18.44, glibc 2.41, CPU apresentada pelo host Intel Xeon Platinum 8573C, 5 CPUs lógicas disponíveis. Rust 1.99.0, Wasmtime 49.0.2, thin LTO. Máquina cloud compartilhada: frequência, isolamento de CPU e hardware dedicado não são garantidos.

Os processos de compilação estavam encerrados durante as medições. O harness cria diretório de mundo temporário e consulta métricas por HTTP. Estas janelas curtas comprovam somente os cenários descritos; não são garantia de capacidade comercial.

## Idle

Reprodução: `source scripts/dev-env.sh && python3 scripts/benchmark.py --duration 10 --output docs/benchmarks/idle-playable.json`.

Zero jogadores e tráfego UDP; mundo plano inicial e plugin hello-world assinando ticks. Warmup de 2 segundos, janela medida de 10,026 segundos. RSS é o máximo amostrado; CPU é média em unidades de core. A distribuição do tick inclui warmup e os percentis são limites superiores dos buckets Prometheus, não valores exatos de amostras individuais.

| Medição | Resultado |
| --- | --- |
| Ticks concluídos / TPS na janela | 200 / 19,949 |
| RSS máximo amostrado | 14.192.640 bytes (13,535 MiB) |
| CPU média | 0,0070 core (0,70% de um core) |
| Execução média do tick, vida do processo | 24,50 µs |
| Limite superior p50 / p95 / p99 | 100 / 100 / 100 µs |
| Overruns / intervalos descartados | 0 / 0 |

Dados completos em [idle-playable.json](idle-playable.json). A medição anterior da fundação sem mundo permanece identificada separadamente em FOUNDATION.md.

## Quatro clientes sintéticos

Reprodução: `source scripts/dev-env.sh && python3 scripts/stress.py --clients 4 --duration 10 --output docs/benchmarks/load-four-clients.json`.

Login ES384, mundo plano com 25 chunks por jogador e chat 1/s por jogador. Todos os clientes compartilham loopback; por isso o limite configurado no teste é de 500 datagramas/s por IP. Não há movimento contínuo, crafting, combate ou tráfego de Internet. O protocolo do cliente Python é implementado independentemente dos codecs Rust. O arquivo registra as latências de spawn individuais, sem criar percentis com apenas quatro observações.

| Medição | Resultado |
| --- | --- |
| Janela medida | 10,004 segundos |
| TPS na janela | 19,992 |
| RSS ao fim da janela | 18.030.592 bytes (17,195 MiB) |
| Latência de spawn individual | 1,251 / 1,199 / 1,147 / 1,307 segundos |
| Overruns / intervalos descartados, vida do processo | 0 / 0 |

Dados completos em [load-four-clients.json](load-four-clients.json). Esta carga verifica conexões simultâneas e não determina o limite de jogadores do motor.

## Sem medição ou aprovação

Cliente MCPE 0.15.10 original: NOT VERIFIED. Latência real de entrada, carga pesada, perda/jitter de WAN, custo isolado dos eventos de gameplay, baseline PocketMine e densidade de instâncias: NOT MEASURED. Docker/launcher possuem testes funcionais separados; estes números são do executável nativo, sem cgroup de contêiner.
