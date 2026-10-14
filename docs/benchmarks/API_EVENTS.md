# Medições após integração da API de gameplay — 14/10/2026

Binário release medido: `6240f1fbd079160ae883c5028cbf0e8ae80bfc68f5b1ab777456dcc07d6d2a2c`. Mesmo host cloud compartilhado: Linux 6.18.44/glibc 2.41, Xeon Platinum 8573C apresentado pelo host, 5 CPUs lógicas visíveis, Rust 1.99.0 e Wasmtime 49.0.2. Release thin LTO. Nenhuma compilação estava ativa nas janelas de medição.

| Observação | Idle | Quatro clientes sintéticos |
| --- | --- | --- |
| Duração da janela | 10,015 s | 10,001 s |
| TPS observado | 19,970 | 19,997 |
| RSS | máximo 13,258 MiB | final 17,188 MiB |
| Overruns / intervalos descartados | 0 / 0 | 0 / 0 |
| CPU média | 0,006 core | NOT MEASURED nesta janela |

Idle: mundo inicial, zero tráfego UDP, plugin hello-world, warmup de dois segundos e amostragem HTTP 1/s. Média de execução do tick ao longo do processo: 32,48 µs; p50/p95 tiveram limite superior de bucket 100 µs e p99 de 500 µs. Esses limites não são percentis exatos.

Carga: quatro clientes Python independentes em loopback, login ES384, 25 chunks por jogador, chat 1/s, sem movimento contínuo/PvP/crafting. Cota de 500 datagramas/s por IP porque todos compartilham loopback. Latências individuais de spawn: 1,252 / 1,200 / 1,148 / 1,307 s. Não derivar percentis dessas quatro observações.

Reprodução:

```bash
source scripts/dev-env.sh
python3 scripts/benchmark.py --duration 10 --output docs/benchmarks/idle-events.json
python3 scripts/stress.py --clients 4 --duration 10 --output docs/benchmarks/load-events-four.json
```

JSONs preservam os valores completos e SHA do artefato. `example-events` não está habilitado no benchmark: o custo isolado de listeners de gameplay, pressão de quotas e muitos plugins permanece **NOT MEASURED**. O teste funcional separado valida cancelamento/traps, sem prometer latência sob carga.

Cliente original, carga pesada, WAN/perda/jitter, comparação PocketMine e densidade de instâncias continuam **NOT VERIFIED / NOT MEASURED**. São janelas curtas em máquina compartilhada, sem compromisso de capacidade comercial.
