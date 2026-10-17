# Comandos administrativos

`aetheris-cli` é uma ferramenta independente do processo do servidor. Operações de
licença estão descritas em [contrato de licenciamento](../licensing/SIGNED_LICENSE.md).

## Inspecionar coluna Anvil histórica

```bash
target/release/aetheris-cli world inspect --region mundo/region/r.-1.-1.mca --region-x -1 --region-z -1 --chunk-x -1 --chunk-z -1 --json
```

O comando lê uma única chunk pelo leitor `aetheris-anvil`, sem modificar a região
ou o mundo ativo. Coordenadas são i32, inclusive negativas; o chunk deve pertencer
à região declarada. Sem `--json`, a saída padrão é PT-BR; `--language en-US` seleciona
o catálogo secundário. Com JSON, apresenta
posição, presença, classe de formato histórica, timestamp do header, metadados
opcionais, contagens de IDs de bloco e resumo dos nibbles de iluminação.

`read_only=true` e `server_world_loading_implemented=true` são sempre explícitos.
Uma entrada ausente é um resultado válido: `chunk_present=false`, `format=null`,
`chunk=null`, retorno 0. Região inválida, coordenadas incompatíveis ou formato não
suportado retornam 1 sem substituir dados nem inventar iluminação/bioma.

Extensão `.mca` não comprova compatibilidade. O reader aceita apenas o contrato
histórico documentado em `docs/storage`; Sections legadas com arrays de blocos são
suportadas, enquanto chunks modernos com paletas e
outros recursos não suportados são rejeitados. O comando não é importação para o
servidor e não prova compatibilidade com mundos de produção.

Ativação HTTPS: `aetheris-cli license activate --config config/licensing.toml --json`; refresh é alias. Resposta precisa ser ES384 válida; falha preserva cache e deve ser seguida por status offline. Configuração de fontes no servidor está em docs/storage/HISTORICAL_WORLD.md.

## Migração offline de mundos

`aetheris-cli world migrate --format anvil|leveldb|aetheris --source ORIGEM --destination DESTINO --check --json` verifica a conversão em temporário. Após revisar o relatório, repetir sem `--check` publica apenas no disco local, em destino novo. Origem precisa ser snapshot parado; não há alteração in-place ou `--force`. Ver [contrato, cotas e exemplos Windows/Docker](../world/MIGRATION.md). `world inspect` permanece uma leitura isolada; o leitor e o conversor não são a mesma operação.

Migração histórica: `world migrate` aceita `--players DIRECTORY` e `--plugins-data DIRECTORY` para snapshots externos parados, além de `--identities JSON`. Perfis PHP, Slapper API 2, spawners e documentos possuem conversão própria; dados de plugins têm leitura/escrita persistente no host/SDK; PHP é convertido offline no subconjunto documentado, sem execução de PHP. Para uma pasta inteira: `python tools/php-migrate/aetheris-php batch PASTA --out DESTINO_NOVO`. Contrato e limites em [MIGRATION.md](../world/MIGRATION.md).

Transição por cliente: `python tools/php-migrate/aetheris-php transition MUNDO --client ID --format anvil|leveldb --plugins PASTA --players PERFIS --identities JSON --out DESTINO_NOVO` reúne os conversores, gera uma fila de adaptações e só produz a candidata de ativação quando a preparação passa. [Guia e procedimento salvo](../world/CLIENT_TRANSITION.md). A homologação dos plugins reais e do cliente MCPE continua separada da preparação.
