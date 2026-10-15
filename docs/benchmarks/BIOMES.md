# Geração de chunks — flat, terrain e biomes

15/10/2026. Medição local do exemplo Rust release `generation_bench`, em uma thread. Dados completos e hashes: [biomes-generation.json](biomes-generation.json).

| Algoritmo | Amostras | p50 (ms/chunk) | p95 | p99 |
| --- | ---: | ---: | ---: | ---: |
| flat-v1 | 256 | 0,065 | 0,153 | 0,294 |
| terrain-v1 | 256 | 0,087 | 0,199 | 0,509 |
| biomes-v1 | 256 | 0,099 | 0,254 | 0,365 |

São distribuições de uma execução curta em hardware compartilhado, sem garantia estatística de superioridade entre algoritmos. O novo gerador tem custo adicional em relação ao plano e ao relevo simples. Não extrapolar os números para jogadores, estabilidade de TPS, densidade comercial ou desempenho no notebook do operador.

## Condições e reprodução

```bash
source scripts/dev-env.sh
cargo run --locked --release -p aetheris-world --example generation_bench
```

Rust 1.99.0, perfil release do workspace com LTO thin, uma thread, seed 12345, oito chunks de aquecimento por algoritmo. Para `i=0..255`, coordenadas de chunk `x=((i%16)-8)*16`, `z=((i/16)-8)*16`, com divisão inteira. As três variantes usam o mesmo conjunto. Percentis pelo vizinho mais próximo, sem interpolação.

A região medida inclui alocação, preenchimento do buffer histórico de 83.204 bytes, heightmap e iluminação vertical. Checksum, contagem de biomas e desalocação ficam fora do intervalo medido. A vazão JSON usa 256 dividido pela soma dos tempos medidos; não é vazão de envio de chunks pelo servidor. Nenhuma compilação iniciada pela tarefa estava concorrendo com a medição final; não existe reserva exclusiva do hardware.

Linux 6.18.44 x86_64/glibc 2.41; modelo informado AMD EPYC 9V74; cinco CPUs visíveis, `cpu.max=400000 100000`, `memory.max=34359738368`. Esses limites são do workspace; os testes Docker separados usam 512 MiB e duas CPUs.

O conjunto de `biomes-v1` contém os quatro IDs históricos: 16.845 colunas de planície, 9.751 de deserto, 14.644 de montanhas e 24.296 de floresta, totalizando 65.536. É cobertura desse conjunto de coordenadas, não uma estimativa da proporção de biomas em todo o mundo. Floresta ainda não contém árvores.

## Compatibilidade e limites

Teste UDP separado comparou os buffers descomprimidos de 25 chunks terrain, seed 12345, antes e depois desta entrega: SHA-256 idêntico `e19423ac20deb17bcb0228d079e76dfedea01bff3389b3c7ef2aaa0b8f8d10fc`. O binário anterior é o publicado no commit 191f1cc, SHA-256 `8e1967cff905d7dc4d06ca58d4cf747c68b2423df562d3cc983970e912581518`. A fixture foi incorporada ao teste de integração para detectar mudanças futuras sem versionamento.

NOT MEASURED: pico de RSS por geração, custo completo de iluminação futura, latência de entrada sob exploração concorrente, TPS sob carga, Windows/iPhone/Wi-Fi, múltiplas instâncias e baseline PocketMine. Testes funcionais de login, blocos e persistência não substituem essas medições.
