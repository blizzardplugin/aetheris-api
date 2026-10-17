# Carregamento de fontes históricas

Além dos geradores nativos configuráveis, o servidor carrega fontes Anvil e LevelDB históricas em modo somente leitura com overlay. Este guia descreve **esse modo de fonte**, não o conversor offline. A origem histórica é uma **cópia consistente com o escritor parado**. Nenhuma escrita, lock, recovery ou compactação é executada na origem. Não aponte para banco/regiões de um servidor vivo.

```toml
[world]
path = "/srv/aetheris/overlay"
cache_mb = 16
view_distance = 2
chunks_per_tick = 2
seed = 0
spawn = [0.5, 4.0, 0.5]

[world.source]
format = "anvil"
path = "/srv/fontes/mundo/region"
# Para LevelDB: format = "leveldb"; path aponta para /srv/fontes/mundo/db.
```

`seed` e `spawn` são explícitos; `level.dat` não é importado automaticamente. O spawn deve estar em terreno existente e livre para a caixa de colisão do jogador. Validação/leitura inicial ocorrem antes do bind. O chunk do spawn é fixado no cache e governa readiness, inclusive fora de (0,0).

O worker consulta primeiro o overlay `.aech`; se ausente, lê a fonte, converte terreno e grava o overlay. Quebras/colocações posteriores persistem exclusivamente no overlay. O metadata do overlay vincula formato/caminho canônico da origem e seed. Mudança de origem exige outro overlay; o operador deve conservar a cópia imutável. Caminhos coincidentes, ancestrais ou descendentes são rejeitados antes da criação do overlay.

Chunks ausentes/corrompidas ou recursos incompatíveis são erros explícitos, **sem substituição por mundo plano**. Falha no spawn impede startup. Falha durante streaming desconecta o jogador afetado; chunks parcialmente importadas podem permanecer no overlay e são preservadas. Não há conversão transacional do mundo inteiro. Metadados de entidades/tile entities e simulação histórica não são importados.

A interface de rede continua columns 16×16×128, distinta do armazenamento. O leitor Anvil aceita o contrato limitado descrito em [ANVIL.md](ANVIL.md). O leitor LevelDB tem contrato próprio em [LEVELDB.md](LEVELDB.md). Não há equivalência com Java Anvil moderno/Bedrock moderno.

Validação reproduzível: `python3 scripts/historical_world_smoke.py` cria fixtures independentes, conecta o executável UDP, recebe 25 chunks por formato, modifica terreno, reinicia e compara todos os hashes de origem. Isso verifica integração, preservação e persistência, sem comprovar migração de um mundo real com recursos fora do contrato.

## Conversão para mundo próprio

A [CLI de migração offline](../world/MIGRATION.md) é uma operação separada: converte dados suportados para um diretório novo, com arquivo íntegro da origem, entidades/custódias/contêineres/placas/prazos convertíveis e reabertura validada. Não se limita ao loader de terreno, mas também não é migração universal. O upgrade de um overlay histórico mantém sua dependência da fonte; para removê-la, converter a fonte histórica inteira.
