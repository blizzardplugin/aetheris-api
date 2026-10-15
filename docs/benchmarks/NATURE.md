# Medição — natureza, ravinas e população

15/10/2026. Microbenchmark release de uma thread, seed 12345, 256 chunks e oito aquecimentos por algoritmo. Dados e hashes em [nature-generation.json](nature-generation.json).

| Algoritmo | p50 (ms/chunk) | p95 | p99 |
| --- | ---: | ---: | ---: |
| flat-v1 | 0,077 | 0,177 | 0,404 |
| terrain-v1 | 0,104 | 0,241 | 0,399 |
| biomes-v1 | 0,110 | 0,260 | 0,406 |
| underground-v1 | 0,623 | 1,068 | 2,533 |
| nature-v1 | 0,668 | 0,911 | 2,064 |

As diferenças de cauda não demonstram que natureza seja mais rápida que subsolo. O custo central aumenta; percentis de uma execução curta em hardware compartilhado sofrem variação de agendamento. A soma dos intervalos medidos corresponde a aproximadamente 1.393 chunks/s isolados para nature-v1, não a capacidade de envio do servidor ou número de jogadores.

## Reprodução

```bash
source scripts/dev-env.sh
cargo run --locked --release -p aetheris-world --example generation_bench
```

Rust 1.99.0, release/LTO thin. Coordenadas de chunk `x=((i%16)-8)*16`, `z=((i/16)-8)*16`, `i=0..255`, divisão inteira; mesmo conjunto para todos. Percentis por vizinho mais próximo. Intervalo inclui alocação, terreno, estágios do gerador e heightmap/skylight vertical do buffer de 83.204 bytes. Exclui checksum, contagem de biomas, desalocação, compressão, rede e disco. Sem compilação concorrente iniciada pela tarefa durante a medição.

Linux 6.18.44 x86_64/glibc 2.41, AMD EPYC 9V74 informado, cinco CPUs visíveis, cgroup cpu.max=400000 100000 e memory.max=34359738368; sem hardware exclusivo. Docker usa limites separados de 512 MiB/duas CPUs. Os quatro checksums dos geradores anteriores continuam iguais às medições anteriores; os goldens de transmissão também permanecem válidos.

NOT MEASURED: pico de RSS, TPS com exploração simultânea, densidade, desempenho no Windows/iPhone/Wi-Fi e comparação PocketMine. A auditoria de 573 variantes e os testes de ravinas não validam todas as mecânicas de itens nem a experiência do cliente original.
