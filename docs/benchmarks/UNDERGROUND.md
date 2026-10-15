# Medição de geração — cavernas e minérios

15/10/2026. Microbenchmark local release de uma thread, seed 12345, com 256 chunks e oito aquecimentos por algoritmo. Dados e hashes: [underground-generation.json](underground-generation.json).

| Algoritmo | p50 (ms/chunk) | p95 | p99 |
| --- | ---: | ---: | ---: |
| flat-v1 | 0,067 | 0,182 | 0,306 |
| terrain-v1 | 0,084 | 0,175 | 0,266 |
| biomes-v1 | 0,093 | 0,227 | 0,708 |
| underground-v1 | 0,570 | 1,025 | 1,713 |

O subsolo acrescenta custo de ruído 3D por bloco e distribuição de veios. Não foi observado custo zero ou melhoria de throughput em relação aos geradores simples. O tempo total de geração amostrado correspondeu a aproximadamente 1.570 chunks/s isolados para underground-v1; isso exclui trabalho externo ao gerador e não é capacidade do servidor.

## Reprodução e condições

```bash
source scripts/dev-env.sh
cargo run --locked --release -p aetheris-world --example generation_bench
```

Exemplo Rust sem dependências adicionais, perfil release/LTO thin, Rust 1.99.0. Coordenadas de chunk `x=((i%16)-8)*16`, `z=((i/16)-8)*16`, `i=0..255`, com divisão inteira. Todos os algoritmos usam o mesmo conjunto. Percentis por vizinho mais próximo. Geração retorna o buffer histórico de 83.204 bytes; o intervalo inclui alocação, terreno, heightmap/luz vertical e estágios específicos do algoritmo. Checksum, contagem de biomas e desalocação ficam fora do cronômetro; rede, compressão e persistência não são executadas pelo exemplo.

Sem compilação concorrente iniciada pela tarefa durante a medição, sem reserva exclusiva do hardware. Linux 6.18.44 x86_64/glibc 2.41; CPU informada AMD EPYC 9V74, cinco CPUs visíveis, cgroup `cpu.max=400000 100000`, `memory.max=34359738368`. Não confundir esses limites com os testes Docker separados, limitados a 512 MiB e duas CPUs.

As distribuições têm apenas 256 amostras de uma execução curta. Variação de agendamento explica diferenças pontuais entre percentis e não prova superioridade de um gerador mais complexo. Testes funcionais de mineração, spawn e persistência não medem latência sob exploração concorrente ou densidade comercial.

## Compatibilidade de mundos

Os checksums dos três algoritmos antigos continuam iguais aos da medição anterior. Além disso, a integração UDP usa golden SHA-256 das colunas de 25 chunks, seed 12345, ordenadas por (x,z). Biomes-v1 foi conferido também com o binário anterior a esta entrega, publicado em a5b84b3, SHA-256 `9f7bba094b742b3cc8dbb9c03ad09628bb76dea4d7dfc245234fb34212613c2d`. A identidade nova é underground-v1; não é migração de chunks antigos.

NOT MEASURED: pico de RSS, TPS sob carga, exploração simultânea de vários jogadores, latência de entrada sob carga, Wi-Fi/iPhone/Windows, comparação PocketMine e densidade multi-instância. Aparência no cliente original: NOT VERIFIED, adiada para rodada integrada pelo operador.
