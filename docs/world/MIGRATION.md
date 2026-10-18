# Migração offline de mundos

Para repetir a entrega a cada cliente, o comando `transition` reúne migração, conversão dos plugins e fila de adaptações em um pacote novo. [Guia e skill salva](CLIENT_TRANSITION.md). A preparação não substitui a homologação dos projetos reais do cliente.

A ferramenta `aetheris-cli world migrate` converte um snapshot parado para um **diretório novo**, sem alterar a origem. O resultado contém `world/` executável, `archive/` com os arquivos históricos integrais, `migration-report.json` e, para Anvil/LevelDB, `world-config.toml`. Não usa o loader de terreno como substituto da conversão de estado. Não mescla mundos e não modifica a configuração do servidor existente. A publicação do código no Git é independente da publicação local do mundo convertido.

O contrato abaixo inclui inventários PHP por nome com associação explícita de identidade, Slapper **1.3.0 / API 2**, spawners, atributos de entidades, livros/mapas e NBT adicional limitado. Dados de plugins ficam no estado ativo e têm leitura/escrita pela API nativa e pelo SDK WASM. O [conversor PHP em lote](../../tools/php-migrate/README.md#instalação-inteira-sem-lista-de-plugins) descobre pastas/PHARs/ZIPs, gera WASM para os comportamentos reconhecidos e relata incompatibilidades por plugin; código sem equivalente não é emitido como módulo incompleto. Não há alegação de equivalência universal de plugins ou formatos vanilla. Dimensões adicionais, perfis globais LevelDB, cores de mapas Java em paleta e relações/variantes nativas possuem conversão descrita abaixo. Registros sem representação segura continuam recusados. Nenhum mundo real do operador foi fornecido nesta sessão.

## Caminhos e escopo

| Origem | Aplicado ao mundo novo | Condições e diferenças |
| --- | --- | --- |
| Aetheris | chunks, inventários/domínios/UUIDs, contêineres e snapshot completo; versões AESM 1..13 | Abre exclusivamente a **cópia** para recuperar `pending.aetx`; valida CRCs e limites. Reescreve AESM0010, AESM0011, AESM0012 ou AESM0013 conforme os dados históricos adicionais, preservando documentos, propriedades tipadas e NBT opaco. Lê variantes locais antigas 8/9 sem combinação ambígua de extensões. |
| PocketMine Anvil | regiões MCA 128 de altura, metadatas, sky/block light, heightmap e biome colors | Diretório raiz contém `level.dat` gzip e `region/r.x.z.mca`. Não é Anvil Java moderno. Rejeita IDs altos, paletas, biomas Java ou chunks não populados. |
| PocketMine LevelDB | tabelas/WAL vivos, tombstones e terrain v2, entidades/tiles em NBT LE | Raiz contém `level.dat` versão 3 e `db/`. Chaves são x/z LE: `0` terreno, **`1` tiles, `2` entidades**, `3` ticks, `4` extra-data. Não há escrita/recovery/compactação no banco de origem. |
| Entidades | tipos reconhecidos pelo contrato, posição, velocidade, saúde, fogo, efeitos, item/idade/pickup, TNT/falling block, veículos e carga | EIDs novos e determinísticos, separados dos jogadores. Filhotes/criação, lã, companhia/dono mapeado, sela, equipamento equino convertível, armadura e bloco carregado de enderman são validados por espécie. Converte `Equipment` (mão e quatro armaduras), nome/visibilidade, rotação, Air, OnGround, FallDistance e Invulnerable; aplica respiração, queda e imunidade na simulação. Aceita CustomNameVisible textual da referência. FallingSand usa tipo 66 e pousa como bloco, XPOrb usa 69 e XP explícito, ThrownPotion usa 86 e conserva PotionId. Variantes sem comportamento nativo continuam recusadas; campos adicionais são indexados. Resolve montarias/passagem e lançadores por IDs persistentes/UUID depois de ler todos os chunks, sem usar IDs transitórios como identidade de sessão. |
| Contêineres | baús por metade, fornalhas e progresso, hopper/cooldown, dispenser/dropper, brewing e layouts nativos reconhecidos | Slots únicos e capacidade exata; nomes de itens e encantamentos tipados; catálogo compartilhado com gameplay. O par do baú é derivado da adjacência pela regra do Aetheris. Não reproduz estados de plugins ou tempos de máquina não representáveis. |
| Placas / note blocks | quatro linhas de texto e tom da nota, persistentes | Placas enviadas por BlockEntityData nativo; quebra remove texto do save. O editor nativo só autoriza placas recém-colocadas pela própria conexão; placas importadas conservam seu texto. Spawners, molduras, cabeças, vasos, caldeirões e detectores possuem conversão própria abaixo; tiles sem equivalente de bloco continuam recusadas. |
| Ticks | água/lava/fogo, prazo relativo exato até 1.728.000 ticks, bloco correspondente e prioridade zero | AESM0010, até 8.192 registros; pausa se descarregado, não avança offline e executa no máximo 128 vencidos por tick. Mudança do bloco invalida o registro. Outras callbacks/prioridades são recusadas. |
| level.dat | seed i32, spawn, hora e clima dentro dos limites do motor | Arquivo original integral arquivado; regras, gerador histórico, spawn de jogador individual e metadados administrativos não são aplicados automaticamente. `Time` é convertido módulo 24.000. IA/colisão seguem o motor Aetheris; os atributos de entidades reconhecidos são persistidos no snapshot ativo. |

O importador não inventa autenticação a partir de um nome/UUID do PocketMine. Para donos de animais, `--identities mapa.json` recebe explicitamente `{"dono-historico":"0000112233445546778899aabbccddeeff"}`: exatamente **34 dígitos hexadecimais**, primeiro byte `00` local ou `01` autenticado, seguido de 16 bytes de UUID. O valor mostrado é apenas um exemplo de formato. O operador precisa fornecer uma associação já conhecida; o arquivo não autentica ninguém. Essa mesma associação converte os inventários PHP por nome. Ausência de associação necessária recusa a conversão.

Mundos estrangeiros usam `generator = "imported"` e identidade `imported-v1`: **não geram chunks novos**. O servidor lê somente os chunks convertidos. Um chunk solicitado fora da área disponível retorna erro explícito; não fabrica plano nem reproduz a geração do PocketMine. Para entrar, forneça a área de chunks necessária ao spawn e à distância de visão configurada. Um upgrade de overlay Aetheris `historical-*` mantém sua dependência da fonte configurada; o relatório marca `self_contained = false`. Para eliminar essa dependência, migrar o mundo histórico inteiro, não apenas seu overlay.

## Dimensões, jogadores globais e relações

A CLI descobre automaticamente `DIM-1/region`, `DIM1/region`, outros `DIM<i32>/region` e `dimensions/<namespace>/<caminho>/region` em fontes Anvil históricas. No LevelDB, admite chaves **x/z/dimensão i32 LE + tag ASCII**, de 13 bytes, quando o terreno continua no formato v2 de 128 blocos. As chaves antigas de nove bytes representam a dimensão zero. Duas representações vivas do mesmo chunk zero são ambíguas e recusadas. Isso não implementa terreno Bedrock moderno/subchunks nem paletas de blocos Anvil Java moderno.

Cada dimensão vira um save **executável e independente** em `worlds/<nome>/`, com chunks, contêineres, entidades, documentos, perfis, clima e journal próprios. `world/` continua sendo o mundo principal. O relatório versão 2 identifica ID original, seed, spawn, caminhos e contagens por dimensão; contagens gerais somam todos os mundos. São até **oito mundos adicionais**, limite do WorldManager já existente; a cota de chunks vale para o conjunto. Não há segundo loader ou sistema paralelo de mundos.

O spawn adicional procura terreno realmente transitável, inclusive sob o teto do Nether, priorizando a região com maior cobertura de chunks próximos. A migração não fabrica chunks ausentes: a área necessária à distância de visão deve existir na origem. As regras de terreno, altura 128 e simulação continuam sendo as do Aetheris. Converter os dados de Nether/End **não acrescenta portais automáticos, céu, gravidade ou geração vanilla dessas dimensões**. WorldTP/WorldManager fazem o carregamento e a troca segura.

Saída adicional:

```text
worlds/nether/                 # save independente
worlds/the-end/                # quando presente
dimensions/nether.toml       # TOML completo de exemplo (sem plugins externos)
aetheris-worlds.yml           # fragmento worlds: para mesclar no aetheris.yml atual
```

Conciliar as regras de gameplay desses TOMLs com as do operador e mesclar **somente** o catálogo `worlds` no YAML existente; o conversor não modifica configuração, autenticação, plugins ou permissões de uma instalação. Depois, `/worldload nether` e `/worldtp nether` usam os comandos já existentes. Os caminhos da saída direta são absolutos e devem ser adaptados ao mover o pacote. A rotina `transition` gera candidatos com caminhos relativos para todos os mundos e verifica cada TOML; não deixa dimensões só no arquivo histórico.

Os registros globais LevelDB `~local_player` e `player_*` usam NBT little-endian e slots diretos **0..35**, diferentes dos espelhos PHP. `Armor` possui quatro peças; `Hotbar` admite nove índices ou compostos Slot/TrueSlot, com `-1` vazio. Sem Hotbar, liga as nove posições iniciais sem duplicar itens. Converte seleção, saúde com resolução de 1/10000 de ponto, comida/saturação/exaustão, XP (`PlayerLevel`/`PlayerLevelProgress`, ou aliases XpLevel/XpP), semente de 32 ou 64 bits conforme o tipo NBT original, efeitos, fogo, livros/mapas/NBT e a identidade explicitamente associada. Aliases contraditórios, slots/armaduras inválidos e identidades duplicadas no mesmo mundo são erros. Saúde fracionária é preservada no formato AEIN0009; valores fora da faixa e não finitos são recusados.

A associação usa a **chave exata do banco com prefixo `leveldb:`**:

```json
{
  "leveldb:~local_player": "0100112233445546778899aabbccddeeff",
  "leveldb:player_456": "0100112233445546778899aabbccddee11"
}
```

Cada valor tem 34 dígitos hexadecimais (domínio e UUID). IDs/nomes encontrados no NBT nunca autenticam uma conta. `DimensionId`/`Dimension` escolhe somente um mundo para aquele inventário; dimensão sem terreno é erro. Não replica os itens nos demais mundos. O Aetheris continua com perfis por mundo; posição pessoal/spawn individual seguem as regras já documentadas do destino, e seus campos históricos permanecem no índice NBT. Tombstones não ressuscitam perfis apagados. Registros globais desconhecidos continuam recusados.

Relações de entidades têm duas passagens. `UniqueID`/`EntityId`/`EntityID`, UUID textual, quatro inteiros UUID e UUIDMost/UUIDLeast viram referências a EIDs nativos novos. `OwnerID`/`ShooterID`/`OwnerNew`, Owner/ShooterUUID e identidades textuais explicitamente associadas conservam o lançador. Dono jogador é UUID/domínio, com vínculo à conexão atual revalidado no runtime; um EID antigo não autoriza outra pessoa depois de restart. Dono mob aponta ao EID remapeado do mundo. IDs RuntimeID não são tratados como persistentes.

`Riding`, `Passengers` e Links(entityID/linkID) tornam-se vínculos nativos. Barcos/carrinhos usam seu estado normal; montarias entre mobs usam estado histórico tipado e SetEntityLink 0x24 após todos os AddEntity. O passageiro acompanha a geometria da montaria, pausa a movimentação independente e é desligado se uma das entidades for removida. Ciclos, IDs ausentes/ambíguos, passageiros múltiplos por assento, relações entre dimensões e cadeias acima de 16 são recusados. Não inventa montarias persistentes de jogadores a partir de IDs transitórios nem suporte a entidades sem equivalente nativo.

Variantes convertidas: `Horse.Type` 0..4 para cavalo/burro/mula/cavalo-zumbi/cavalo-esqueleto; `SkeletonType` 0..2 para as espécies nativas; IsVillager para zumbi-aldeão; Minecart.Type 0/1/3/5 para carrinho/baú/TNT/funil; woodID/WoodID 0..5 dos barcos; Profession 0..4 e RabbitType 0..5 com metadata byte histórica 16/18. Aldeões de outras profissões não executam colheita de agricultor. Demais campos de espécie continuam no índice NBT quando não têm comportamento equivalente; preservar uma extensão desconhecida não executa a sua regra PHP.

Mapas Java admitem as cores vanilla alocadas **0..61** e tonalidades 180/220/255/135, com multiplicação inteira por canal e alfa zero para base zero. IDs de cor 62/63, tamanhos diferentes de 128×128 e paletas customizadas são recusados. Isso converte a **imagem do mapa**, não chunks modernos Java nem sua geração. A dimensão -1/1 dos mapas Java é traduzida para 1/2 nas fontes LevelDB (Nether/End). O índice/arquivo original fica preservado. Cada mundo recebe UUID de textura próprio e referências remapeadas para evitar colisões do cache. Mapas de outras dimensões ficam legíveis/congelados, sem marcador de posição nem ampliação que os reprojete sobre terreno errado. São snapshots independentes por mundo, sem biblioteca global de mapas compartilhada em runtime.

A publicação local permanece transacional: valida/reabre todos os saves antes de reservar o destino, grava marcadores em todos e só os remove depois de sincronizar dados/configuração/relatório. Uma falha em qualquer dimensão impede aprovar a instalação parcial. AESM0013 é selecionado para mapas congelados, variantes tipadas, montarias históricas ou lançador jogador sem conexão vinculada; downgrade com CRC refeito é recusado. Os demais saves mantêm a seleção anterior de formatos.

`dimension_migration_smoke.py` cobre fixtures independentes em ambos os formatos, preview, arquivo íntegro, duas dimensões reais, inventários/mapas, pacotes de variante/montaria, WorldTP e reinício com origem/arquivo indisponíveis. Mundos reais do operador e interface do cliente original ainda exigem homologação.

## Inventários PHP, Slapper e dados históricos

`--players DIRETORIO` e `--plugins-data DIRETORIO` incluem snapshots externos, comuns em instalações PocketMine. Sem flags, usa `players/` e `plugins/` dentro da origem. Fontes sobrepostas/duplicadas são recusadas. Todos os arquivos auxiliares entram no inventário de integridade e em `archive/players` / `archive/plugins`.

- Perfis `<nome>.dat`: zlib/gzip, NBT big-endian; nomes são associados sem diferença de caixa pelo arquivo `--identities`. Slots 9..44 viram mochila 0..35; 100..103 viram armadura. Slots 0..8 são espelhos `TrueSlot`, conferidos contra a mochila sem duplicar itens. Conflitos, identidade ausente e armadura incompatível interrompem a conversão. Preserva seleção, saúde/fome/saturação/exaustão, XP disponível derivado de XpLevel/XpP (arredondado ao ponto mais próximo; XpTotal é o contador vitalício independente no PHP e serve de fallback quando nível/barra estão ausentes), bits da semente de encantamento, efeitos e fogo. Posição pessoal/spawn individual continuam regidos pela configuração do destino.
- Slapper: entidades `SlapperHuman` e espécies reconhecidas; posição, rotação, nome com placeholders, visibilidade, menu, skin binária 8192/16384, mochila/hotbar completas, mão/armaduras e comandos. NPCs estáticos e invulneráveis. Interação exige entidade visível, alcance de seis blocos, cooldown de 20 ticks e orçamento global de 32 comandos por tick. Comandos Slapper usam console como na referência; `rca {player} /comando` usa as permissões normais do jogador. Placeholders são substituídos depois da separação de argumentos. Comandos de plugins ausentes retornam erro; não criam implementação fictícia. Scale diferente de 1 é recusado por faltar contrato correspondente no protocolo 84.
- Plugins: bytes exatos por caminho relativo portátil. `Game::legacy_plugin_data` / `set_legacy_plugin_data` e `sdk::legacy::LegacyData` permitem leitura/escrita com persistência no journal, inclusive em hooks de desligamento. WASM exige `legacy_data = true`, só acessa `<nome-do-manifesto>/`, lê em faixas de 4096 bytes e propõe até 16 escritas/1 MiB por callback, contando tentativas recusadas. As APIs históricas limitam leitura a 1024 chamadas/4 MiB por callback antes de copiar a memória guest. Trap descarta as escritas desse callback. Os callbacks globais de tick/desligamento usam o mundo primário; eventos/comandos usam o mundo ativo. Até 1024 arquivos, 1 MiB por arquivo e 4 MiB no total. Os bytes não executam regras PHP: portar/transpilar o código continua necessário.
- Spawner: tile `MobSpawner`/`MonsterSpawner` sobre bloco 52; tipo (zero desativado), delay, mínimo/máximo, contagem e alcance. Até 1024 spawners, 32 visitas por tick, oito tentativas configuradas por ciclo; verifica espaço, jogadores próximos e população. Pausa em chunk descarregado e sem jogadores; não avança offline. Semântica de movimento continua a do Aetheris.
- Livros: `pages` strings ou compostos `text`, título/autor/geração em 340/386/387 tornam-se documentos nativos referenciados pelo item 340. Livros assinados conservam assinatura lógica e conteúdo, sem inventar assinatura criptográfica. Identidade explícita do autor permite atribuir propriedade. Rascunho sem autor dentro de um perfil PHP fica editável pela identidade explicitamente associada àquele perfil; livros em outras custódias sem associação de autor usam dono nulo, sem conceder edição pelo nome.
- Mapas: `data/map_<id>.dat` big-endian raw/gzip/zlib e registros globais LevelDB `map_*` little-endian, com imagem RGBA de 128×128, centro e escala. IDs zero/colidentes são remapeados a documentos positivos; referências dos itens são resolvidas. Também aceita 16384 índices Java: base color = índice >> 2, quatro tonalidades vanilla e transparência da base zero. Mapas de outra dimensão ou marcados locked ficam congelados no mundo de destino.
- Molduras: `Item`, `ItemRotation` 0..7 e `ItemDropChance` tornam-se custódia, rotação e chance de drop nativas. `FlowerPot` conserva planta/variante e drop da planta; `Skull` conserva tipo 0..4/rotação e variante do drop; `Cauldron` conserva PotionId/SplashPotion/CustomColor/Items; `DLDetector` conserva a tile; mesas/recipientes conservam CustomName. As tiles são transmitidas ao cliente e gravadas na simulação; a remoção/substituição do bloco elimina seus campos associados. Operações nativas de caldeirão seguem [LEGACY_INTERACTIONS.md](../gameplay/LEGACY_INTERACTIONS.md).
- NBT adicional de itens: mantém tipos, strings binárias, arrays e campos desconhecidos, inclusive extensões de `display`. Até 512 bytes continuam inline; compostos maiores ficam uma vez na biblioteca do mundo, referenciados por SHA-256/128. O NBT **completo do slot**, incluindo propriedades tipadas, deve caber no comprimento u16 do protocolo 84: **65535 bytes**. Biblioteca com até 8192 compostos/8 MiB. Referências ausentes, hashes inconsistentes, propriedades tipadas sobrepostas, duplicações, profundidade excessiva e payloads fora das cotas são erros; não há truncamento. As referências são resolvidas antes da fila de rede, inclusive em molduras. O cliente recebe o NBT completo, sem marcador interno.
- Campos NBT sem equivalente: extensões de entidades, tiles, perfis PHP, NPCs, spawners e mapas ficam indexadas no save como compostos LE adicionais. Até 8192 registros, 65535 bytes por registro e 4 MiB no total. `Game::historical_nbt` e `sdk::legacy::HistoricalNbt` dão acesso sem a origem; WASM exige a capacidade separada `historical_nbt = true`. Chaves `entity/EID`, `tile/x/y/z`, `player/<domínio-e-UUID-hex>`, `map/ID`, `book/ID`, `world/level` e `item/<hash-hex>`. Em `book/ID`, páginas/tags originais conservam inclusive campos extras dos compostos; o texto editável fica no documento nativo, que pode mudar depois. `world/level` conserva metadados sem comportamento nativo. Campos modelados continuam sob autoridade do engine. Preservar um campo desconhecido não implementa a regra do plugin que o utilizava. `Owner`/`Thrower` de itens são proveniência textual preservada, sem inventar autenticação ou exclusividade que o caminho de coleta da referência não aplica. Endianness/serialização são normalizados; os arquivos originais completos permanecem byte a byte em `archive/`.

Persistência nova somente quando necessária: AEIN0008, AECT0007 e AETX0008 quando há referências a NBT maior; AESM0012 para biblioteca/índice NBT, tiles históricas, falling blocks ou XP explícito. Saves anteriores, inclusive AEIN0007/AECT0006/AETX0007/AESM0011, permanecem legíveis. Downgrade que perderia os campos é recusado. Eventos WASM usam marcador **253** e propriedades de **827 bytes** quando há referência externa; 254/811 bytes e 255/297 bytes permanecem suportados. Recompilar guests com o SDK atual. Os buffers de evento continuam em 32768 bytes; o NBT grande é lido por faixas via API, sem copiá-lo para cada slot.

O relatório separa `historical_tiles`, `item_nbt_documents` e `retained_nbt_records`. Contagens de campos preservados não são contagens de comportamentos PHP convertidos. A [evidência desta continuação](../validation/historical-completion.json) complementa o relatório da entrega anterior.

Exemplo com fontes externas paradas:

```sh
./target/release/aetheris-cli world migrate --format anvil --source ./mundo --players ./players --plugins-data ./plugins --identities ./identidades.json --destination ./migrado --check --json
```

Referência Slapper: [tag 1.3.0](https://github.com/jojoe77777/Slapper/tree/1.3.0), commit `ba88f9962f99d82bd59a55c79108ff231475a278`. A leitura dos fontes PHP foi usada para o layout dos dados; PHP não é executado pelo conversor. `scripts/historical_full_smoke.py` verifica CLI, preview, identidade, skin/nome/comando de NPC via UDP, NBT de inventário, documentos e reinício com fontes e arquivo histórico indisponíveis, em Anvil e LevelDB. Evidência da integração em [historical-integral.json](../validation/historical-integral.json).

## Execução

Parar servidor/cliente de origem e servidor de destino. Usar backup íntegro, nunca copiar um LevelDB enquanto o escritor está ativo. O lock nativo é obrigatório e precisa estar livre; fontes históricas precisam ser snapshots parados. Arquivos da origem são inventariados por tamanho/CRC, copiados, conferidos e inventariados novamente. A conversão usa somente o arquivo copiado. Isso detecta mudanças/corrupção, mas não substitui snapshot consistente nem assinatura criptográfica contra um escritor local adversarial.

```sh
cargo build --release --locked
# Converter/verificar em temporário, sem criar ./migrado:
./target/release/aetheris-cli world migrate --format anvil --source ./backup-mundo --destination ./migrado --check --json
# Publicar apenas no disco local, quando a verificação passar:
./target/release/aetheris-cli world migrate --format anvil --source ./backup-mundo --destination ./migrado --json
# Outros formatos usam o mesmo contrato:
./target/release/aetheris-cli world migrate --format leveldb --source ./backup-leveldb --destination ./migrado-leveldb --json
./target/release/aetheris-cli world migrate --format aetheris --source ./save-antigo --destination ./save-atualizado --json
```

O pai do destino deve existir. O destino **não pode existir**, mesmo vazio. Não há `--force`, alteração in-place nem remoção de dados do operador. Padrão: até 8 GiB de origem, 131.072 arquivos, 65.536 chunks; limites podem ser reduzidos por `--max-source-mb` e `--max-chunks`. Há limites adicionais dos leitores e da simulação (1.024 entidades, 32 contêineres/chunk, 4.096 placas, 8.192 ticks). A operação usa espaço para arquivo histórico e mundo convertido; cotas não reservam espaço livre no disco.

Mesclar **manualmente** o fragmento `world-config.toml` na configuração do servidor, conferindo o caminho no ambiente de execução. Remover uma seção `[world.source]` anterior; usar a seed/spawn importados e `spawn_on_surface = false`. O fragmento não substitui o arquivo de configuração inteiro, nem modifica autenticação, permissões, plugins, rede, dificuldade ou modo de jogo. Para upgrade nativo, conservar o gerador/seed/configuração existente e trocar somente `world.path` para o novo `world/`.

Na publicação local, um diretório exclusivo é reservado; `MIGRATION_INCOMPLETE` impede que um save parcialmente publicado seja aberto. Remoção dos marcadores ocorre somente após dados, relatório e configuração estarem gravados/sincronizados. Uma interrupção nessa janela pode deixar o destino reservado/incompleto: manter para diagnóstico e repetir em **outro diretório novo**, sem remover os marcadores manualmente para iniciar. Não existe retomada automática de destino parcial. Nenhum arquivo da origem é apagado.

## Windows com Docker

Atualize o checkout e reconstrua a imagem com estas fontes antes de usar as extensões. O push do código não altera imagens ou contêineres em execução. Com `C:\Aetheris\origem` contendo o mundo parado e `C:\Aetheris\migracoes` já criado, exemplo PowerShell:

```powershell
docker run --rm --network none --entrypoint /usr/local/bin/aetheris-cli --mount "type=bind,source=C:\Aetheris\origem,target=/input,readonly" --mount "type=bind,source=C:\Aetheris\migracoes,target=/output" aetheris-enterprise:ios world migrate --format anvil --source /input --destination /output/mundo-convertido --check --json
```

Depois de revisar o relatório, repetir sem `--check`; para LevelDB trocar `--format`. Não iniciar a nova instância sobre a origem. O caminho no fragmento será o caminho **do contêiner** (`/output/.../world`); montar esse diretório no mesmo caminho ou ajustar `world.path` na configuração do servidor. Esse roteiro é documentado, **não executado em Windows/Docker nesta sessão**.

## Referência e verificação

Pesquisa de layout, sem copiar implementações PHP: [repositório fornecido](https://github.com/yToqst/PMMP-API-2.0.0-MCPE-0.15.10-), `level/format/{anvil,leveldb}/Chunk.php`, `leveldb/LevelDB.php`, `entity/Entity.php`, `Living.php`, `Item.php` e `tile/{Chest,Furnace,BrewingStand}.php`. Os dados normalizados e codecs Rust são independentes. SHA-256 dos arquivos consultados no snapshot local:

| Arquivo | SHA-256 |
| --- | --- |
| LevelDB.php | `13c0cd611563be59a8b5069d180682ad63f598775bed16527ff15ea3fe8ad2f6` |
| leveldb/Chunk.php | `b497c678c97e0ed104931c20f3b090155fa9564373dc154e93568c6207e1a55c` |
| anvil/Chunk.php | `66d8365c43afd41af4571fe08cb37a3317e9eb8af88c9605d8d6173b71918027` |
| Entity.php | `cd00d47e9111a5e2e9351dd0185d4b20e8ac3f758b33a0fa19c6cbcaa576ce45` |

A referência declara a chave LevelDB `3`, mas não implementa seu salvamento/leitura. O conversor aceita **somente** raízes NBT de ticks com `x/y/z/i/t/p` inteiros, bloco correspondente e prioridade zero. Esse contrato tem fixtures, mas **não comprova** que todos os produtores MCPE 0.15.10 escrevam essa mesma representação. Um registro diferente é recusado, nunca interpretado por tentativa.

`cargo test -p aetheris-migration` cobre conversão, arquivo íntegro, preview, upgrade de formatos AESM1..10, recuperação de journal somente na cópia, contêineres/itens/mobs, identidade explícita, placas/notas, prazos, corrupção, cotas, links e diretórios sobrepostos. `scripts/migration_smoke.py` usa fixtures Python independentes e executáveis release: importa 25 chunks, tira origem **e arquivo histórico** do caminho, conecta via UDP84, recebe placa/mundo e reinicia conservando estado. O runner integra a verificação em `scripts/check.sh`. A evidência da entrega inicial está em `docs/validation/migration.json`; a conciliação com documentos/propriedades e os testes integrados estão no [relatório de bfc267d](../validation/migration-publication-review.json). Os [formatos atuais](../storage/FORMATS.md) incluem AESM0010; cliente original, mundo real, Windows e desempenho de migração em grande escala continuam separados e não medidos nesta sessão.

## Ativação dimensional após migração

Overworld/Nether convertidos agora podem usar portais e regras dimensionais. A migração emite `dimension` e `portal_target` no fragmento principal e no TOML Nether; incorporar ambos e o catálogo de mundos. Outros mundos continuam independentes. Custódia, recuperação, proteção de perfis existentes e limites de geração estão em [DIMENSIONS_AND_PORTALS.md](../gameplay/DIMENSIONS_AND_PORTALS.md). As limitações anteriores sobre ausência de portais descrevem entregas históricas.
