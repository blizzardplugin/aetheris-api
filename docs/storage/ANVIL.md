# Leitor Anvil histórico

`aetheris-anvil` lê regiões MCA de terreno PocketMine histórico para MCPE
0.15.10. A implementação Rust foi escrita a partir dos fatos do formato,
sem copiar ou executar a implementação PHP. A região é aberta com
`File::open`, exclusivamente para leitura; não se cria arquivo ausente e
não se alteram cabeçalho, timestamps ou payloads.

```rust,no_run
use aetheris_anvil::Region;
use aetheris_world::ChunkPos;

let mut region = Region::open("world/region/r.-2.-1.mca", -2, -1)?;
let imported = region.read_chunk(ChunkPos { x: -33, z: -1 })?;
# Ok::<(), aetheris_anvil::AnvilError>(())
```

A API exige coordenadas explícitas de região. Cada região contém 32×32
chunks. Divisão e resto euclidianos mantêm coordenadas negativas corretas:
chunk `(-33,-1)` está na região `(-2,-1)`, entrada local `(31,31)`.
Uma entrada de localização inteiramente zero resulta em `Ok(None)`.
Entrada inválida ou representação não suportada resulta em erro.

O resultado `ImportedChunk` contém `chunk: aetheris_world::Chunk` e
`metadata: ChunkMetadata`. Os metadados preservam timestamp unsigned de
32 bits do cabeçalho e os campos opcionais `LastUpdate`, `InhabitedTime`,
`TerrainPopulated`, `TerrainGenerated` e `LightPopulated`. A ausência de
uma flag permanece `None`; nenhuma flag é inferida a partir de outra.

## Representação aceita

O cabeçalho tem 8 KiB: 1024 localizações com offset de setor de 24 bits e
contagem de setores de 8 bits, seguidas de 1024 timestamps big-endian.
Setores têm 4096 bytes. Todas as localizações são validadas ao abrir:
offset/count coerentes, arquivo alinhado, reserva após o cabeçalho,
reserva dentro do arquivo e nenhuma sobreposição entre chunks.
Somente arquivos regulares são aceitos, com checagem antes da abertura
e nova checagem dos metadados do descritor aberto. O tamanho total não
pode ultrapassar `(0xffffff + 255) × 4096` bytes, o máximo endereçável
pelas entradas históricas de localização.
O tamanho big-endian do registro inclui o byte de compressão, deve caber
nos setores reservados e ser verificado antes de alocar o payload.

Compressão `1` significa gzip, `2` significa zlib. A leitura exige stream
completo, checksum válido e ausência de bytes extras dentro do registro
comprimido. Padding fora do tamanho declarado do registro é permitido.
Outros códigos de compressão, inclusive chunks externos e sem compressão,
são rejeitados.

NBT usa big-endian, raiz `TAG_Compound` contendo `Level: TAG_Compound`.
Os campos obrigatórios são:

| Campo | Tipo e tamanho |
| --- | --- |
| `xPos`, `zPos` | `TAG_Int`, iguais às coordenadas solicitadas |
| `Sections` | `TAG_List` de `TAG_Compound`, até oito seções |
| `HeightMap` | `TAG_Int_Array`, 256 valores de 0 a 127 |
| `BiomeColors` | `TAG_Int_Array`, 256 bit patterns de 32 bits |

Cada seção exige `Y: TAG_Byte` de 0 a 7 sem duplicatas, `Blocks` com
4096 bytes e `Data`, `SkyLight`, `BlockLight` com 2048 bytes cada.
Esses arrays usam `TAG_Byte_Array`. `Add`, quando presente, deve ter
2048 bytes inteiramente zero: IDs de bloco acima de oito bits não cabem
no destino. Uma lista `Sections` vazia pode usar tipo de elemento 0 ou 10.

Seções omitidas seguem os valores históricos de `EmptyChunkSection`:
IDs, metadata e blocklight zero; skylight 15 em todos os blocos. Seções
presentes preservam suas luzes exatamente, inclusive blocos de ar;
não há recálculo de heightmap ou iluminação.

`Entities`, `TileEntities` e `TileTicks` podem estar ausentes ou ser listas
vazias de compounds (tipo 0 também permitido quando vazias). Listas não
vazias são rejeitadas para impedir descarte silencioso. `ExtraData` pode
estar ausente ou ser um `TAG_Byte_Array` exatamente com quatro bytes zero,
correspondente à contagem histórica vazia. Metadados temporais, quando
presentes, exigem `TAG_Long`; flags exigem `TAG_Byte` com valor 0 ou 1.

## Conversão para columns

Para bloco local `(x,y,z)` de uma seção, o índice de origem é
`(y << 8) | (z << 4) | x`. O índice de destino, com altura global `Y`,
é `(x << 11) | (z << 7) | Y`, em um chunk de 16×16×128.
O nibble baixo representa o índice par em ambos os arrays; cada nibble é
reposicionado individualmente porque os eixos diferem. IDs, metadata,
skylight e blocklight são preservados.

Heightmap e cores usam índice `(z << 4) | x`. Cada `BiomeColors` armazena
ID de biome no byte alto e RGB nos 24 bits baixos; o bit pattern é copiado
em big-endian para columns sem interpretação de sinal. O leitor rejeita
`Biomes` Java/legado: não há política inventada de mapeamento biome→cor.
Paletas modernas, `BlockStates`, `block_states`, seções modernas,
heightmaps modernos, `DataVersion`, `biomes` modernos e `TAG_Long_Array`
são rejeitados explicitamente.
NBT com nomes duplicados, tipos incompatíveis, truncamento ou bytes
após a raiz também é rejeitado.

## Limites e escopo

| Limite | Valor |
| --- | --- |
| Cabeçalho lido ao abrir | 8192 bytes |
| Entradas de região | 1024 |
| Tamanho máximo do arquivo MCA | `(0xffffff + 255) × 4096` bytes |
| Payload comprimido por chunk | 1 MiB, também limitado pelos setores MCA |
| NBT expandido por chunk | 1 MiB |
| Profundidade NBT | 16, raiz em profundidade 0 |
| Tags NBT | 8192 |
| Elementos por lista NBT | 1024 |
| Elementos por array NBT | 65536 |
| Bytes de string/nome NBT | 1024, UTF-8 válido |

Comprimentos, limites de tags, disponibilidade de bytes e tipos de lista
são verificados antes de alocar listas ou payloads. Arrays e strings NBT
emprestam slices do buffer expandido. Não se aloca memória proporcional
ao tamanho total do arquivo. O chunk final passa por
`Chunk::from_columns`, com extra count zero.

Este componente é um leitor standalone de terreno histórico. Não é um
importador integral, provedor LevelDB ou camada de compatibilidade com clientes. O loader do servidor o usa com origem read-only e overlay separado. Não emite entidades, ticks ou NBT de tiles.
A compatibilidade com recursos e renderer do cliente original não foi
comprovada por este leitor; decodificar terreno não estabelece essa
compatibilidade visual ou de protocolo.

Testes independentes constroem bytes MCA/NBT em Rust e cobrem conversão
de eixos e nibbles, luzes, cores, coordenadas negativas, seções ausentes,
gzip/zlib, integridade de streams, cabeçalhos corruptos, limites e
representações não suportadas. Execute `cargo test -p aetheris-anvil`.

## Loader do servidor

A integração atual usa este leitor no worker de mundo com fonte read-only e overlay próprio. Veja [HISTORICAL_WORLD.md](HISTORICAL_WORLD.md). A CLI inspect continua somente leitura; não copia o mundo. Não há suporte irrestrito a qualquer MCA nem preservação de recursos rejeitados.
