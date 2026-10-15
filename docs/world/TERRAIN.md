# Relevo próprio por seed — terrain-v1

Para biomas e superfícies variadas, há a opção separada [biomes-v1](BIOMES.md). `terrain` mantém seu algoritmo e seus mundos existentes.

Geração de colinas independente em Rust, com interpolação inteira e quatro escalas de ruído. Seed e coordenadas globais determinam o resultado, inclusive em chunks negativos. Não reproduz o gerador normal vanilla do Minecraft PE. Alturas de superfície limitadas a 32..96 numa coluna histórica de 128 blocos.

O terreno contém bedrock, stone, três camadas de dirt e grass. Mantém heightmap, skylight vertical e cor de bioma fixa. Não gera água, biomas variados, árvores, cavernas, minérios, mobs ou estruturas; não implementa propagação completa de luz. Não apresentar isso como geração vanilla completa.

## Preservar o mundo atual

O padrão continua flat. Configuração antiga continua abrindo o mesmo mundo. Um mundo existente vincula seed e identidade do gerador em world.toml; alterar apenas o gerador ou seed é recusado e preserva o arquivo. Para usar o novo terreno, escolher OUTRO diretório, guardando uma cópia da configuração atual para poder voltar.

No arquivo efetivamente montado pelo Docker, manter authentication e demais opções e ajustar somente a tabela world:

```toml
[world]
path = "../data/world-terrain"
cache_mb = 16
view_distance = 2
chunks_per_tick = 2
seed = 12345
generator = "terrain"
spawn_on_surface = true
spawn = [0.5, 4.0, 0.5] # X/Z escolhidos; Y é calculado na superfície carregada.
```

O mesmo volume Docker conserva data/world (antigo) e data/world-terrain (novo). Para voltar, restaurar a configuração anterior, incluindo seed, generator, spawn_on_surface e path. Não é necessário apagar mundos ou volumes. Fontes históricas Anvil/LevelDB são escolhas distintas e não podem ser combinadas com terrain ou spawn_on_surface.

O arquivo completo config/terrain.toml pode iniciar uma instância nova com a política trusted padrão. Para a instalação local já configurada, preservar legacy_local no arquivo existente. Atualizar a imagem e reiniciar uma vez é necessário para carregar configurações; não há hot reload de mundo.

## Execução e validação

Geração e compressão de chunks novos ocorrem no worker. Somente o chunk de spawn e sua validação são carregados durante inicialização antes do socket. spawn_on_surface usa o chunk carregado (inclui overlay existente), exige espaço para o corpo e falha com diagnóstico se não houver. Não garante spawn seguro para todos os formatos ou recursos futuros.

Alterações persistem no overlay .aech já existente no motor; chunks não modificados podem ser regenerados deterministicamente. A identidade terrain-v1 deve mudar se o algoritmo mudar de maneira incompatível. Não há migração silenciosa entre algoritmos.

```bash
source scripts/dev-env.sh
cargo test -p aetheris-world
python3 scripts/terrain_smoke.py
```

Testes cobrem seeds, repetição, coordenadas negativas/extremas, camadas/heightmap, fronteiras de chunks, rejeição de alteração de gerador em flat existente, 25 chunks transmitidos, spawn automático, colocação/quebra, shutdown/restart e preservação de chunk regenerado. Aparência do terreno no iPhone: NOT VERIFIED até teste do operador.
