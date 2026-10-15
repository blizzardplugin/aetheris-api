# Cavernas e minérios — underground-v1

AETHERIS ENTERPRISE — Engenharia brasileira. Desempenho sem fronteiras.

O gerador opcional `underground` combina a superfície de `biomes-v1` com cavernas fechadas e seis minérios. É independente da geração vanilla/PocketMine; a mesma seed não reproduz seus mundos. `flat`, `terrain` e `biomes` continuam com os algoritmos publicados. Não é necessário atualizar o Windows nem testar o iPhone nesta etapa; a aceitação original pode ocorrer na rodada integrada ao fim das etapas de geração.

## Cavernas

Dois campos de ruído tridimensional inteiro definem túneis e câmaras. Coordenadas globais e domínios separados derivados da seed tornam o resultado independente da ordem de carregamento. A escavação só substitui pedra por ar entre Y=5 e Y=96, mantendo pelo menos oito blocos da coluna superior sem alteração. Bedrock e as quatro camadas inferiores adicionais permanecem intactos.

Não há entradas de superfície, lava ou água. As cavernas iniciais ficam escuras: o teto não é aberto, o skylight subterrâneo permanece zero e não há fontes de block light. Heightmap, biomas e luz da superfície permanecem iguais aos de biomes-v1. Isso não implementa propagação lateral de iluminação; abrir um teto durante o jogo ainda usa a atualização vertical simplificada já existente. Luz de tochas, líquidos e iluminação completa dependem de etapas próprias.

O teto é uma proteção vertical por coluna, não uma garantia universal para qualquer algoritmo futuro de superfície. O relevo atual tem continuidade limitada testada nas fronteiras. Spawn na superfície continua validado antes da abertura de sockets, inclusive após recuperação de alterações persistidas.

## Minérios

Os IDs foram conferidos em `BlockIds.php` da referência histórica PocketMine fornecida pelo operador; nenhum PHP é carregado/copiado. Altitudes e frequências abaixo são regras próprias, não reprodução vanilla.

| Minério | ID histórico | Y mínimo | Y máximo | Células candidatas aceitas |
| --- | ---: | ---: | ---: | ---: |
| Diamante | 56 | 5 | 15 | 32/256 |
| Lápis-lazúli | 21 | 5 | 31 | 24/256 |
| Ouro | 14 | 5 | 31 | 48/256 |
| Redstone | 73 | 5 | 15 | 64/256 |
| Ferro | 15 | 5 | 63 | 96/256 |
| Carvão | 16 | 5 | 96 | 128/256 |

Células globais de 12×12×12 geram candidatos a veios elipsoidais, com raios horizontais de 2..3 e verticais de 1..2. A seleção de cada célula e a posição do veio usam hashes separados. As proporções indicam seleção de candidatos, não porcentagem de blocos nem quantidade garantida por chunk.

Cada chunk examina também células do halo de três blocos. Um veio pode atravessar a borda, mas cada geração escreve somente no próprio chunk. Os limites de altitude são aplicados a **cada bloco** do veio; candidatos não podem ocupar solo protegido, bedrock, ar de cavernas ou outro minério. A prioridade de sobreposição segue a ordem da tabela. A população de minérios acontece depois da escavação.

Minérios usam metadata zero, colisão sólida e o efeito de quebra do ID original. Não acrescentam drops, ferramentas, dureza, fundição, crafting, redstone ativa ou itens ao catálogo criativo. O modo de gameplay atual permanece criativo limitado.

## Mundo versionado e ativação posterior

O preset completo está em `config/underground.toml`. Para um mundo novo, selecione outro diretório na configuração efetivamente usada pelo servidor:

```toml
[world]
path = "../data/world-underground"
cache_mb = 16
view_distance = 2
chunks_per_tick = 2
seed = 12345
generator = "underground"
spawn_on_surface = true
spawn = [0.5, 4.0, 0.5]
```

No Windows, o [roteiro de atualização](BIOMES.md#ativar-no-windowsdocker-sem-perder-o-mundo-atual) permanece válido, usando a tabela acima no lugar de biomes. Preserve seu modo de autenticação e o mesmo volume. Essa configuração é texto do TOML, não comando PowerShell. Não é permitido combinar `underground` com `[world.source]` Anvil/LevelDB.

A identidade persistida é `underground-v1`, vinculada à seed. Metadados recusam misturas entre os quatro geradores sem reescrever o mundo existente. Não há conversão silenciosa: novos estágios incompatíveis terão outra identidade e outro diretório. Alterações persistem no overlay .aech; chunks intactos são regenerados.

## Verificação

```bash
source scripts/dev-env.sh
cargo test --locked -p aetheris-world -p aetheris-core -p aetheris-game
python3 scripts/terrain_smoke.py --generator all
cargo run --locked --release -p aetheris-world --example generation_bench
```

Testes verificam camadas protegidas, altitude de todos os minérios, ausência de luz nas cavernas, halos e clipping de veios, fronteiras negativas, seeds, ordem de geração e coordenadas extremas. A integração UDP inclui exploração vertical por um poço escavado, quebra de minério com partículas e recuperação das alterações no reinício. Dados de desempenho e validação ficam em docs/benchmarks/UNDERGROUND.md e docs/validation/underground.json.

Cliente original iPhone/Windows com underground: **NOT VERIFIED**, adiado pelo operador. Medições do gerador isolado não comprovam capacidade comercial ou TPS sob exploração concorrente.

## Próximo marco

Árvores e vegetação determinísticas, com resolução de fronteiras entre chunks, colisão de blocos parciais/transparência e testes de spawn. Água e estruturas exigem física/iluminação e aceitação próprias. Manter os geradores anteriores disponíveis e adiar uma única atualização do Windows até a rodada desejada pelo operador.
