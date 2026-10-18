# LevelDB histórico somente leitura

`aetheris-leveldb` implementa leitor independente, sem biblioteca nativa no servidor. A biblioteca `rusty-leveldb` é usada **somente nos testes**, como escritor independente para WAL/SST, Snappy e compressão zlib registrada no ID 2.

Referência de schema: PHAR do repositório fornecido, commit `65274c89ccbe3708e364b063b8c178c6a2ae452d`, `level/format/leveldb/{LevelDB,Chunk}.php`, inspecionado como dados, sem executar/copiar PHP. Keys: x e z i32 little-endian, seguidos de ASCII `v` versão, `f` flags, `0` terreno, `1` tiles, `2` entities, `3` ticks, `4` extra-data. A referência seleciona `LEVELDB_ZLIB_COMPRESSION`; o contrato de compressão aceito aqui é listado explicitamente abaixo. Uma amostra de banco gerado por essa instalação histórica ainda não foi fornecida/testada.

- Versão de chunk aceita: `[2]`. Terreno: 83.200 bytes (IDs, metadata, sky/block light, heightmap, BiomeColors big-endian). A rede acrescenta extra-data count zero.
- Flags omitidas usam 3, conforme referência; aceita somente bits 0..2 e exige terreno gerado/populado. Dados de entities/tiles/ticks não vazios e extra-data diferente de vazio/count zero são rejeitados.
- `CURRENT` resolve somente `MANIFEST-<dígitos>`. VersionEdits aplicam criação/remoção de SST; tabelas obsoletas nunca entram na consulta. Apenas logs vivos segundo log-number/previous-log são incorporados.
- Log de blocos 32 KiB, fragmentos FULL/FIRST/MIDDLE/LAST, CRC32C mascarado, WriteBatch com sequência e tombstones. Truncamento/corrupção não é tratado como ausência.
- SST footer/magic/handles, índices prefixados/restarts, keys internas com sequence/type, CRC32C e ordenação. Maior sequência prevalece, inclusive tombstone WAL sobre SST; conflito de mesma sequência é erro.
- Compressão aceita: 0 sem compressão, 1 Snappy raw, 2 zlib, 4 deflate raw. Stream comprimido deve terminar exatamente, sem trailing e sem exceder a cota. Outros IDs são rejeitados.

Limites atuais: 128 SST vivos, 64 MiB/SST, 512 MiB somados; manifest/logs de 16 MiB (logs somados também), 4.096 entradas de diretório, 1 MiB/bloco ou registro expandido, 256 bytes/key, 256 KiB/value, 65.536 entradas WAL/bloco, 16.384 entradas de índice. Estes limites são políticas do leitor atual, não limites gerais do LevelDB. Banco maior exige evolução e medições, não remoção das cotas.

O leitor rejeita symlinks nos arquivos lidos, tamanho divergente do manifesto, comparador diferente de BytewiseComparator e VersionEdit desconhecido. Não executa recovery de WAL incompleto, repair, compactação, escrita ou formatos modernos. Somente tabelas/blocks pertinentes à leitura são decodificados; abrir o banco não prova integridade de cada bloco de dados. A origem deve continuar imutável: não há snapshot atômico de um escritor concorrente nem defesa contra administrador que altera arquivos durante leitura.

Testes usam escritor independente com tabelas ativas/obsoletas, versões/tombstones, Snappy/zlib, CRC/log/footer corrompidos, formatos recusados, mutações e comparação de bytes de origem. O smoke Python adicional constrói manifest/WAL sem usar o leitor para gerar sua entrada e valida o loader no servidor real. Compatibilidade com um banco histórico real: **NOT VERIFIED**.

## Extensões da conversão offline

`Database::migration_chunks` e `read_dimension_chunk_with_history` enumeram/lêem também prefixos x/z/dimensão i32 LE (13 bytes incluindo a tag), mantendo **terrain v2**. `live_keys` reconcilia tabelas/WAL/tombstones antes de expor registros; `global_keys` inclui mapas e perfis globais reconhecidos. A CLI converte `~local_player`/`player_*` por associação explícita, sem inferir autenticação. O loader de terreno antigo não equivale à conversão desses perfis ou à ativação de dimensões. Contrato, slots e mundos adicionais em [MIGRATION.md](../world/MIGRATION.md). Subchunks/paletas Bedrock modernas e registros desconhecidos continuam fora do formato v2 e são recusados.
