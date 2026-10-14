# Medições da fundação — 14/10/2026

Condições: Linux x86_64, kernel 6.18.44, glibc 2.41, 5 CPUs lógicas visíveis, aproximadamente 33 GiB de memória disponibilizada à máquina. Rust 1.99.0, Wasmtime 49.0.2, release com thin LTO e codegen-units=1. Máquina cloud compartilhada, sem garantia de frequência/isolamento de CPU. Não extrapolar estes números para hardware comercial, gameplay ou clientes reais.

## Idle executável

Comando: `python3 scripts/benchmark.py --duration 10 --output docs/benchmarks/idle-foundation.json`.

Zero jogadores e tráfego UDP, hello-world assinando ticks, HTTP de métricas amostrado uma vez por segundo. Dois segundos de warmup; janela real de aproximadamente 10,012 segundos. As durações de tick excluem espera; percentis são limites superiores de buckets, calculados sobre a vida do processo (inclui warmup), não percentis exatos de amostras brutas.

| Observação | Resultado |
| --- | --- |
| Ticks concluídos na janela | 200 |
| TPS observado na janela | 19,976 |
| RSS máximo amostrado | 12.902.400 bytes (12,305 MiB) |
| CPU média amostrada | 0,0040 core (aproximadamente 0,40% de um core) |
| Média de execução do tick, vida do processo | 24,73 µs |
| Limite superior do bucket p50/p95 | 100 µs |
| Limite superior do bucket p99 | 500 µs |
| Overruns / intervalos descartados na janela | 0 / 0 |

O relógio de host/scheduler e as requisições HTTP acrescentam ruído. A ausência de mundo/jogadores torna este cenário barato; ele verifica somente a fundação. Os valores completos são preservados em `idle-foundation.json`.

## Criterion: codecs

Comando: `cargo bench --locked -p aetheris-raknet --bench codec`. Criterion 0.8.2, 1 s de warmup, 3 s de coleta, 50 amostras por função. Entradas de poucos bytes residentes em cache, black_box, sem I/O nem tráfego de rede. As filas/JIT de gameplay não participam.

| Codec | Intervalo reportado por Criterion |
| --- | --- |
| reliable ordered decode | 27,377–27,728 ns (estimativa central 27,548 ns) |
| ACK range decode | 35,045–35,562 ns (estimativa central 35,301 ns) |
| discovery ping decode | 9,791–10,707 ns (estimativa central 10,109 ns) |

Há outliers, preservados no log; não são garantias de throughput UDP. Log da execução em `criterion-foundation.txt`, estimativas brutas em `criterion-estimates.json`. Repetições futuras podem variar; compare intervalos e condições.

## Ainda NOT MEASURED

Carga moderada/pesada de jogadores, join latency de MCPE original, chunks/disk, overhead de eventos de gameplay, densidade de instâncias, baseline PocketMine e recuperação sob pressão de recursos. Não existem resultados inventados nem compromissos comerciais baseados nesses cenários.
