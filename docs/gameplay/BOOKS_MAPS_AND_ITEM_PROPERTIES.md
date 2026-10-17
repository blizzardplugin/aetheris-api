# Livros, mapas e propriedades de itens — protocolo 84

> **Persistência atual:** [formatos e rollback](../storage/FORMATS.md). Números de schema específicos abaixo descrevem o primeiro formato necessário ao recurso; estados combinados podem exigir formatos posteriores, inclusive AESM0010.

Implementação iniciada sobre `7716cef`, publicada em `55c83e6` e conciliada com ecologia/migração em `bfc267d`. A publicação no Git não publica automaticamente uma imagem Docker. Os testes automatizados verificam os contratos abaixo; interface e renderização no iPhone original continuam **NOT VERIFIED**.

## Contrato histórico e uso

O fork PocketMine API 2.0.0 indicado pelo operador (`65274c89ccbe3708e364b063b8c178c6a2ae452d`) anuncia mapas em `Info.php`, IDs 0x3b/0x3c, mas não implementa seus codecs. `ItemIds.php` inclui livro 340, mapa preenchido 358 e vazio 395; não inclui 386/387. Não existe BookEdit nem interface de livro e pena nesse protocolo. A implementação não envia pacotes de versões posteriores: a escrita/leitura funciona pelo chat sobre o livro 340.

Os contratos ausentes de mapas foram confrontados com [MiNET a7adee03574d4b76d926d6d8da09eac8d8e6f9fc](https://github.com/NiclasOlofsson/MiNET/tree/a7adee03574d4b76d926d6d8da09eac8d8e6f9fc/src/MiNET/MiNET): `MCPE Protocol.xml`, `Package.cs`, `ItemMap.cs`, `ItemFrame.cs` e `ItemFrameBlockEntity.cs`. São formatos anteriores à troca para varints. O código Rust é uma implementação própria; fontes PHP/C# não são executadas nem incorporadas à distribuição.

### Livros

Segure um livro sem propriedades:

```text
/book new
/book page 1 Engenharia brasileira
/book append . Desempenho sem fronteiras.
/book add Segunda página
/book read 1
/book delete 2
/book sign Diário da API
/book copy
```

`new` separa exatamente um livro da pilha e exige espaço para o restante. O documento tem dono por UUID **e domínio de autenticação**, autor fixo, revisão, páginas, título e geração. Só o dono edita um rascunho. A assinatura sela o documento; mudanças posteriores são recusadas. Cópias exigem um livro vazio: original → primeira geração → segunda geração; segunda geração não pode ser copiada. O original permanece intacto. O texto não interpreta JSON, comandos, URLs ou PHP.

São até 50 páginas, 1024 bytes UTF-8 por página e 32768 bytes por documento. O chat conserva o limite existente de comandos (256 bytes); use `append` para completar uma página. A API nativa aceita o texto completo. Leitura divide uma página em mensagens de até 300 bytes, sem cortar UTF-8. Segurar e usar o livro também lê a primeira página, respeitando a interação com baús/estações.

`/book`, `/map` e `/iteminfo` usam o registro/permissões públicos existentes, com padrão Everyone. `/itemproperty` é Operator. Os nós são `aetheris.command.<comando>`. O núcleo não conta cada comando como plugin.

### Mapas e molduras

Crie um mapa com papel (nove papéis ou oito e uma bússola) ou obtenha o item 395. Usar o mapa vazio ou executar `/map create` cria um documento de 128×128 pixels, escala zero, centrado na grade histórica. Cada mapa recebe um UUID long aleatório positivo (63 bits, colisões locais recusadas), evitando reutilizar IDs sequenciais entre mundos e contaminar o cache de texturas do cliente. Esse ID é transmitido como **NBT TAG_String decimal `map_uuid`**, separado de damage.

```text
/map info
/map copy
/map zoom
```

`copy` consome um mapa vazio e compartilha o raster/UUID. `zoom` consome oito papéis, substitui o item em mãos por um **novo** UUID e escala 1..4; cópias anteriores conservam seus pixels e escala. Essas operações usam comandos no alvo histórico, além das receitas de mapa vazio; não são anunciadas como receitas de saída dinâmica no CraftingData.

A cartografia usa a superfície real dos chunks residentes já enviados ao jogador. Não gera chunks nem consulta disco no tick. Cada pixel considera a área de sua escala, a cor dominante e sombra por altura; áreas desconhecidas permanecem transparentes. O raster é próprio, com cores por materiais/variantes; **não se declara equivalência pixel a pixel ao rasterizador proprietário**. Os pixels explorados persistem no journal. Mapas em mãos e solicitados por molduras visíveis participam da atualização incremental.

Pacote 0x3c: UUID BE64 não negativo; zero é ignorado como mapa vazio. Pacote 0x3b: UUID BE64, flags BE32=6, escala u8, contagem BE32 de marcadores, ícone/rotação/x/z e retângulo com dimensões/offsets BE32, seguido de RGBA. Não inclui VarLong ou dimensionId moderno. Pedidos só resolvem mapas na mochila ou em molduras de chunks enviados àquela conexão. Há coalescência, cooldown e fila por UUID/conexão; a fila atende os UUIDs e jogadores em rodízio, inclusive durante Streaming.

As três receitas são anexadas às 158 já existentes (total 161), preservando seus UUIDs publicados. Moldura 389 é fabricável com oito gravetos e um couro. Só pode ser colocada na lateral de suporte válido (bloco 199). Recebe um item completo, gira em oito posições, transmite sua tile `ItemFrame` e devolve o item real por 0x3f. A inserção consome um item também em criativo, para conservar documentos únicos. Espelhos forjados são recusados. Rotação produz sinal de comparador 1..8 (vazia=0). Perda de suporte e pistões preservam o item exposto nos drops e consultam hooks antes de confirmar. Funis não extraem/inserem itens de molduras. A moldura não abre uma janela de baú fictícia.

## Propriedades e API

`aetheris-items::ItemProperties` é compacto, `Copy`, limitado e independente de heap. `ItemStack`, `StoredItem`, `ItemSnapshot` e `InventoryItem` carregam as mesmas propriedades. Identidade/conservação inclui todas elas. Conversões entre essas representações, armadura, baús, estações privadas, entidades, veículos e equipamento equino preservam o registro.

| Propriedade | Comportamento |
| --- | --- |
| `display.Lore` | Até 256 bytes UTF-8/16 linhas, mesmo compound de `display.Name`; `/itemproperty lore Brasil\nAPI` |
| `customColor` | RGB de couro 298..301/416; `/itemproperty color 123456` ou `color clear` |
| `Unbreakable` | Desativa o desgaste autoritativo; `/itemproperty unbreakable true/false` |
| `CanDestroy` / `CanPlaceOn` | Até oito IDs únicos por lista, nomes históricos no NBT; `/itemproperty can-destroy stone glass` / `can-place-on stone` |
| `map_uuid` | Referência autoritativa ao raster do mundo |
| `aetherisBook` / `aetherisBookRevision` | Referência e revisão do documento; não substituem um BookEdit inexistente |

`CanDestroy`/`CanPlaceOn` são preservados e inspecionáveis. A engine continua oferecendo Creative/Survival; estas listas **não implementam modo Adventure** e não restringem esses dois modos, assim como a semântica vanilla fora de Adventure. Propriedades desconhecidas são recusadas; este contrato não implementa NBT arbitrário, atributos de versões posteriores ou conversão de livros escritos de clientes modernos.

`/iteminfo` inspeciona o item em mãos. NBT de item tem teto de 2048 bytes, validação de UTF-8, tipos, controles, duplicações, cardinalidade, booleanos, referências e fim exato. Propostas criativas não criam propriedades controladas pelo servidor; transferências conservativas permanecem disponíveis. Valores inválidos nunca são truncados silenciosamente.

APIs de host nativo: `Game::{create_book,read_book,edit_book,copy_book,create_map,read_map,copy_map,zoom_map}` e `BookEdit`. Operam no mundo ativo, exigem conexão/posse/estado válidos e consultam os hooks de inventário existentes antes do commit. Conteúdo dos documentos é acessado por esta API/commands; o snapshot WASM contém referências, revisões e propriedades, não todas as páginas/pixels. Plugins WASM podem usar os comandos públicos com a autorização existente do remetente.

O SDK `no_std` expõe `ItemProperties`, `PROPERTY_BYTES`, `block_id` e `block_name`. `scripts/update_item_properties.py --check` garante igualdade do tipo no SDK e engine. O exemplo SurvivalObserver compila e interpreta os registros reais em on_event; não introduz outro loader de plugins. A extensão de payload está documentada em [ABI_V1.md](../plugin-api/ABI_V1.md).

## Persistência e desempenho

Os documentos pertencem ao mundo e compartilham o journal de inventários/blocos/tick. Edição ou criação recusada por plugin, inventário cheio, autor errado, revisão obsoleta ou custo insuficiente preserva itens/documentos. Livros/mapas em itens guardados ou no chão conservam referências em reinício. Referência ausente em load é erro explícito; não vira livro vazio. Não há garbage collection que recicle IDs enquanto itens descarregados ainda possam referenciá-los.

- Inventário com propriedades: **AEIN0006**, item 363 bytes (66 existentes + 297 de propriedades).
- Block entities com propriedades: **AECT0005**; moldura tem um slot e rotação persistida em burn 0..7.
- Journal com propriedades de inventário: **AETX0006**; inclui snapshots de recipientes e biblioteca.
- Biblioteca/propriedades na simulação: **AESM0009**, com detecção semântica de requisitos e rejeição de downgrade mesmo com CRC recalculado.
- Formatos anteriores continuam legíveis; itens/estados sem extensões mantêm os formatos anteriores. CRC e substituição atômica continuam obrigatórios.
- Leitores/backup/inspeção foram ajustados: inventário até 20 KB, recipientes até 1 MiB e simulação até 32 MiB. Restaurar para binário antigo exige backup integral anterior, não alteração manual do header.

Aplica-se também a cota existente de 32 block entities por chunk. Cotas por mundo: 256 livros, 4 MiB de texto agregado e 64 mapas. Atingir uma cota recusa a criação/cópia sem gastar itens. Renderização alterna mapas, visita até 1024 pixels e amostra até 1024 colunas por tick; envio alterna conexões e limita quatro faixas de oito linhas (cerca de 16 KiB de pixels/tick/mundo). Filas/requisições são limitadas e limpas na saída. Não há threads extras por mapa, leitura de disco ou renderização integral síncrona na requisição. Capacidade sob carga não foi medida; estes são limites de trabalho, não resultados de benchmark.

## Validação

Testes Rust cobrem assinatura/UUID/revisões/gerações, cotas, rollback, Unicode, espelhos criativos forjados, mapas residentes, Streaming/rodízio, molduras, suporte/pistões/vetos, codec e recuperação interrompida com backup. Parsers SDK verificam registros antigos e novos, lote de 16 alterações e entradas malformadas. `scripts/books_maps_smoke.py` usa cliente UDP assinado: escreve/lê/assina/copia livros, colore e guarda armadura, recebe pixels nativos, copia/amplia mapas, exibe/gira/retira mapa de moldura, executa o guest WASM real e reinicia preservando os dados.

A evidência final e os arquivos alterados constam em [books-maps-items.json](../validation/books-maps-items.json). Docker/Windows não foram executados nesta revisão. Interações visuais e gestos no iPhone 0.15.10 ainda precisam de validação no aparelho; o teste UDP não é homologação da interface original.
