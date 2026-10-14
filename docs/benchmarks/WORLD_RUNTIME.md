# Medição após loaders históricos, SDK e Lua isolado

Execução em 14/10/2026, Linux 6.18.44 x86_64/glibc 2.41, CPU AMD EPYC 9V74 (cinco CPUs lógicas visíveis, host compartilhado), Rust 1.99.0 release/thin LTO. Nenhum build estava em execução durante as amostras. Artefato servidor SHA-256 `a67766575b783d299319af83990e1955cc85c85f869cb6d4fb4921fa3ff352bd`. Não misturar com o artefato Debian/Docker.

| Cenário | Janela | TPS medido | RSS | Overruns/intervalos pulados |
| --- | --- | --- | --- | --- |
| Idle | 10.085 s, após warmup 2 s | 19.930 | máximo 13.723 MiB | 0/0 na janela |
| Quatro clientes sintéticos | 10.005 s | 19.990 | final 17.430 MiB | 0/0 na vida medida |

Idle consumiu em média 0.02199 core, amostrado por /proc. Limites superiores de buckets p50/p95/p99 do tick lifetime: 0.0001, 0.0005, 0.005 segundos; não são percentis exatos nem exclusivos da janela. Spawn sintético variou de 1.143 a 1.310 s.

Condições: mundo plano, plugin hello-world assinando ticks, loopback; no cenário de carga, chat por jogador 1/s, sem movimento contínuo, rate limit 500/s no IP compartilhado pelos clientes. Lua, plugin SDK e fonte histórica não estavam habilitados nesses benchmarks. Foram verificados em testes funcionais separados; seu overhead/latência ainda é NOT MEASURED. Não extrapolar quatro clientes para capacidade/densidade comercial.

Reproduzir após `bash scripts/check.sh`, sem builds/outros testes concorrentes:

```bash
python3 scripts/benchmark.py --duration 10 --output docs/benchmarks/world-runtime-idle.json
python3 scripts/stress.py --clients 4 --duration 10 --output docs/benchmarks/world-runtime-four-clients.json
```

JSONs adjacentes guardam condições e métricas. Baseline PocketMine, WAN/perda, densidade de instâncias, join iOS original, Lua/getters e latência de banco histórico: **NOT MEASURED**.
