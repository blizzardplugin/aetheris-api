# Microbenchmark da paisagem — 15/10/2026

Medição real no ambiente cloud, seed 12345, um thread, 256 chunks por gerador e oito aquecimentos. Coordenadas, fontes, hashes, toolchain, CPU e limites de cgroup em [landscape-generation.json](landscape-generation.json). O comando reproduzível é `cargo run --locked --release -p aetheris-world --example generation_bench`.

| Gerador | p50 (ms) | p95 (ms) | p99 (ms) |
| --- | ---: | ---: | ---: |
| flat-v1 | 0.072 | 0.193 | 0.263 |
| terrain-v1 | 0.095 | 0.190 | 0.276 |
| biomes-v1 | 0.104 | 0.193 | 0.245 |
| underground-v1 | 0.629 | 1.243 | 1.443 |
| nature-v1 | 0.689 | 1.109 | 1.742 |
| landscape-v1 | 0.830 | 1.294 | 2.431 |

A região medida contém alocação e geração do payload; exclui checksum/desalocação, rede, compressão, armazenamento, plugins e tick. Os checksums cumulativos ×31 dos cinco geradores anteriores permaneceram iguais; os goldens de protocolo também são verificados separadamente. Uma execução em hardware compartilhado não demonstra superioridade entre implementações nem capacidade comercial.

Nenhuma compilação local concorrente foi executada durante a medição. Docker foi construído posteriormente. TPS sob carga, latência de crafting de um cliente original, propagação massiva de fluidos, Windows, densidade de instâncias e comparação PocketMine permanecem **NOT MEASURED**. O teste de água UDP é funcional e não constitui um benchmark de carga.
