# Biomas próprios — biomes-v1

Há também o gerador separado [underground-v1](UNDERGROUND.md), que mantém esta superfície e acrescenta cavernas fechadas e minérios. O algoritmo biomes-v1 permanece disponível e inalterado.

AETHERIS ENTERPRISE — Engenharia brasileira. Desempenho sem fronteiras.

O gerador `biomes` acrescenta planícies, regiões de floresta, desertos e montanhas ao mundo histórico de 16×16×128 blocos por chunk. É uma implementação independente em Rust: não reproduz o gerador do PocketMine nem os mundos vanilla de uma mesma seed.

## O que está implementado

Cinco campos de ruído inteiro, derivados da seed com domínios distintos, controlam temperatura, umidade, elevação regional, influência de montanhas e detalhes. O relevo mistura esses campos antes de escolher o material; a troca de bioma não introduz um salto de altitude. A superfície fica entre 40 e 112, com espaço para spawn dentro do limite histórico de 128 blocos.

| Região | Superfície |
| --- | --- |
| Planície | Grama, três camadas de terra e pedra |
| Floresta | Grama e terra; identificação e cor de floresta, **ainda sem árvores** |
| Deserto | Três camadas de areia, três de arenito e pedra |
| Montanhas | Grama/terra nas regiões baixas, pedra exposta a partir de Y=92 |

Bedrock ocupa Y=0. Cada coluna inclui ID/cor do bioma, heightmap e skylight vertical. A cor muda conforme a classificação de bioma; não há interpolação de cores ou propagação completa de luz. Areia tem colisão sólida; gravidade e atualização de areia ainda não existem.

O resultado depende somente da versão do algoritmo, seed e coordenadas globais. Não há PRNG compartilhado, dependência da ordem de carregamento ou escrita em vizinhos. Coordenadas negativas usam divisão euclidiana. Geração e compressão seguem no worker com as filas e o cache limitados existentes; o chunk de spawn é preparado antes da abertura do socket.

## Ativar no Windows/Docker sem perder o mundo atual

No PowerShell normal, atualize e compile uma vez usando o cache. O container atual continua funcionando durante a compilação:

```powershell
Set-Location "$env:USERPROFILE\aetheris-api"
git pull --ff-only origin main
if ($LASTEXITCODE -ne 0) { throw "Falha ao atualizar" }
$serverConfigPath = (Resolve-Path .\server-ios-active.toml -ErrorAction Stop).Path
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:ios .
if ($LASTEXITCODE -ne 0) { throw "Falha na build; mantenha o servidor atual" }
notepad .\server-ios-active.toml
```

**O bloco abaixo é configuração para o Bloco de Notas; não é um comando PowerShell.** Substitua somente a tabela `[world]`, mantendo a autenticação e as demais tabelas do seu arquivo:

```toml
[world]
path = "../data/world-biomes"
cache_mb = 16
view_distance = 2
chunks_per_tick = 2
seed = 12345
generator = "biomes"
spawn_on_surface = true
spawn = [0.5, 4.0, 0.5] # X/Z usados; Y calculado acima da superfície.
```

Esse exemplo não usa `[world.source]`. Fonte histórica Anvil/LevelDB e geração `biomes` são alternativas; combiná-las é erro de configuração. Para o teste local pelo nick, preserve seu `[authentication] mode = "legacy_local"`; o preset completo `config/biomes.toml` mantém `trusted` como padrão de uma instalação nova.

Salve o arquivo e feche o Bloco de Notas. Na mesma janela PowerShell, recrie o container com a imagem nova e o mesmo volume/configuração:

```powershell
docker stop --timeout 20 aetheris-ios
docker rm aetheris-ios
docker run -d --name aetheris-ios --memory 512m --cpus 2 -p 19132:19132/udp -v aetheris-ios-data:/srv/aetheris/data --mount "type=bind,source=$serverConfigPath,target=/srv/aetheris/config/server.toml,readonly" aetheris-enterprise:ios
docker inspect --format "{{.State.Health.Status}}" aetheris-ios
```

Se aparecer `starting`, aguarde cerca de 20 segundos e repita **somente o `docker inspect`**. Após `healthy`, conecte o iPhone ao mesmo IP LAN do Windows, porta 19132. A alteração posterior do TOML, com a imagem já atualizada, exige apenas reinício do container e não outra build. O mesmo volume guarda o mundo anterior e o novo em diretórios separados. Não apague volumes e não altere apenas o gerador/seed no caminho do mundo antigo.

Os metadados `world.toml` vinculam seed e identidade (`flat-v1`, `terrain-v1` ou `biomes-v1`). Trocas incompatíveis são recusadas sem reescrever metadados. Para voltar, restaure a tabela anterior completa e reinicie. Mudanças futuras que alterem o resultado terão outra identidade de gerador; não haverá conversão silenciosa.

## Validação e limites

```bash
source scripts/dev-env.sh
cargo test --locked -p aetheris-world -p aetheris-core -p aetheris-game
python3 scripts/terrain_smoke.py --generator all
cargo run --locked --release -p aetheris-world --example generation_bench
```

Testes cobrem os quatro biomas e suas camadas, skylight vertical, metadados, seeds, ordem de geração, fronteiras, coordenadas negativas/extremas e recusa de misturar mundos. O teste UDP cobre login, 25 chunks, spawn, colocação/quebra e recuperação após reinício. Essas verificações usam um cliente sintético; aparência/exploração de `biomes-v1` no iPhone: **NOT VERIFIED**.

Ainda não há árvores, vegetação, água, rios, cavernas, minérios, estruturas ou mobs gerados. Não representa survival completo. O microbenchmark de geração mede somente criação dos buffers; não mede capacidade do servidor, rede, persistência ou número de jogadores. Evidências ficam em [BIOMES.md](../benchmarks/BIOMES.md).

## Continuidade

Próximo passo: cavernas e distribuição de minérios por altitude, com preservação de superfícies e spawn e nova identidade de algoritmo se os chunks mudarem. Depois, população de árvores/vegetação com resolução determinística de fronteiras. Água exige regras de líquido/colisão e iluminação; estruturas e spawn seguro precisam de validação própria. Novos blocos gerados não ampliam automaticamente o catálogo criativo nem implementam suas mecânicas.

O ciclo climático usa o ID de bioma armazenado para precipitação e a altitude para neve em montanhas. O gerador opcional `climate-v1` acrescenta regiões frias sem modificar os geradores existentes. Veja [SNOW_AND_BIOMES.md](../gameplay/SNOW_AND_BIOMES.md).
