# Migração offline de mundos

A ferramenta `aetheris-cli world migrate` converte um snapshot parado para um **diretório novo**, sem alterar a origem. O resultado contém `world/` executável, `archive/` com os arquivos históricos integrais, `migration-report.json` e, para Anvil/LevelDB, `world-config.toml`. Não usa o loader de terreno como substituto da conversão de estado. Não mescla mundos e não modifica a configuração do servidor existente. A publicação do código no Git é independente da publicação local do mundo convertido.

O contrato abaixo inclui inventários PHP por nome com associação explícita de identidade, Slapper **1.3.0 / API 2**, spawners, atributos de entidades, livros/mapas e NBT adicional limitado. Dados de plugins são preservados integralmente no estado ativo e acessíveis pela API nativa; **código PHP e regras de outros plugins exigem portabilidade própria**. Não há alegação de equivalência universal de plugins ou formatos vanilla. Dimensões adicionais, jogadores globais LevelDB, mapas Java em paleta e registros sem representação segura continuam recusados. Nenhum mundo real do operador foi fornecido nesta sessão.

## Caminhos e escopo

| Origem | Aplicado ao mundo novo | Condições e diferenças |
| --- | --- | --- |
| Aetheris | chunks, inventários/domínios/UUIDs, contêineres e snapshot completo; versões AESM 1..11 | Abre exclusivamente a **cópia** para recuperar `pending.aetx`; valida CRCs e limites. Reescreve AESM0010 ou AESM0011 quando há dados históricos adicionais, preservando documentos, propriedades tipadas e NBT opaco. Lê variantes locais antigas 8/9 sem combinação ambígua de extensões. |
| PocketMine Anvil | regiões MCA 128 de altura, metadatas, sky/block light, heightmap e biome colors | Diretório raiz contém `level.dat` gzip e `region/r.x.z.mca`. Não é Anvil Java moderno. Rejeita IDs altos, paletas, biomas Java ou chunks não populados. |
| PocketMine LevelDB | tabelas/WAL vivos, tombstones e terrain v2, entidades/tiles em NBT LE | Raiz contém `level.dat` versão 3 e `db/`. Chaves são x/z LE: `0` terreno, **`1` tiles, `2` entidades**, `3` ticks, `4` extra-data. Não há escrita/recovery/compactação no banco de origem. |
| Entidades | tipos reconhecidos pelo contrato, posição, velocidade, saúde, fogo, efeitos, item/idade/pickup, TNT/falling block, veículos e carga | EIDs novos e determinísticos, separados dos jogadores. Filhotes/criação, lã, companhia/dono mapeado, sela, equipamento equino convertível, armadura e bloco carregado de enderman são validados por espécie. Converte `Equipment` (mão e quatro armaduras), nome/visibilidade, rotação, Air, OnGround, FallDistance e Invulnerable; aplica respiração, queda e imunidade na simulação. Campos de espécies sem equivalente são recusados. Não importa relações de passageiro/lançador por EID transitório. |
| Contêineres | baús por metade, fornalhas e progresso, hopper/cooldown, dispenser/dropper, brewing e layouts nativos reconhecidos | Slots únicos e capacidade exata; nomes de itens e encantamentos tipados; catálogo compartilhado com gameplay. O par do baú é derivado da adjacência pela regra do Aetheris. Não reproduz estados de plugins ou tempos de máquina não representáveis. |
| Placas / note blocks | quatro linhas de texto e tom da nota, persistentes | Placas enviadas por BlockEntityData nativo; quebra remove texto do save. Edição de placas pela interface original não é implementada por esta importação. Spawners possuem conversão própria abaixo; cabeças, vasos ou tiles sem conversor continuam recusados. |
| Ticks | água/lava/fogo, prazo relativo exato até 1.728.000 ticks, bloco correspondente e prioridade zero | AESM0010, até 8.192 registros; pausa se descarregado, não avança offline e executa no máximo 128 vencidos por tick. Mudança do bloco invalida o registro. Outras callbacks/prioridades são recusadas. |
| level.dat | seed i32, spawn, hora e clima dentro dos limites do motor | Arquivo original integral arquivado; regras, gerador histórico, spawn de jogador individual e metadados administrativos não são aplicados automaticamente. `Time` é convertido módulo 24.000. IA/colisão seguem o motor Aetheris; os atributos de entidades reconhecidos são persistidos no snapshot ativo. |

O importador não inventa autenticação a partir de um nome/UUID do PocketMine. Para donos de animais, `--identities mapa.json` recebe explicitamente `{"dono-historico":"0000112233445546778899aabbccddeeff"}`: exatamente **34 dígitos hexadecimais**, primeiro byte `00` local ou `01` autenticado, seguido de 16 bytes de UUID. O valor mostrado é apenas um exemplo de formato. O operador precisa fornecer uma associação já conhecida; o arquivo não autentica ninguém. Essa mesma associação converte os inventários PHP por nome. Ausência de associação necessária recusa a conversão.

Mundos estrangeiros usam `generator = "imported"` e identidade `imported-v1`: **não geram chunks novos**. O servidor lê somente os chunks convertidos. Um chunk solicitado fora da área disponível retorna erro explícito; não fabrica plano nem reproduz a geração do PocketMine. Para entrar, forneça a área de chunks necessária ao spawn e à distância de visão configurada. Um upgrade de overlay Aetheris `historical-*` mantém sua dependência da fonte configurada; o relatório marca `self_contained = false`. Para eliminar essa dependência, migrar o mundo histórico inteiro, não apenas seu overlay.

## Inventários PHP, Slapper e dados históricos

`--players DIRETORIO` e `--plugins-data DIRETORIO` incluem snapshots externos, comuns em instalações PocketMine. Sem flags, usa `players/` e `plugins/` dentro da origem. Fontes sobrepostas/duplicadas são recusadas. Todos os arquivos auxiliares entram no inventário de integridade e em `archive/players` / `archive/plugins`.

- Perfis `<nome>.dat`: zlib/gzip, NBT big-endian; nomes são associados sem diferença de caixa pelo arquivo `--identities`. Slots 9..44 viram mochila 0..35; 100..103 viram armadura. Slots 0..8 são espelhos `TrueSlot`, conferidos contra a mochila sem duplicar itens. Conflitos, identidade ausente e armadura incompatível interrompem a conversão. Preserva seleção, saúde/fome/saturação/exaustão, XP disponível derivado de XpLevel/XpP (arredondado ao ponto mais próximo; XpTotal é o contador vitalício independente no PHP e serve de fallback quando nível/barra estão ausentes), bits da semente de encantamento, efeitos e fogo. Posição pessoal/spawn individual continuam regidos pela configuração do destino.
- Slapper: entidades `SlapperHuman` e espécies reconhecidas; posição, rotação, nome com placeholders, visibilidade, menu, skin binária 8192/16384, mochila/hotbar completas, mão/armaduras e comandos. NPCs estáticos e invulneráveis. Interação exige entidade visível, alcance de seis blocos, cooldown de 20 ticks e orçamento global de 32 comandos por tick. Comandos Slapper usam console como na referência; `rca {player} /comando` usa as permissões normais do jogador. Placeholders são substituídos depois da separação de argumentos. Comandos de plugins ausentes retornam erro; não criam implementação fictícia. Scale diferente de 1 é recusado por faltar contrato correspondente no protocolo 84.
- Plugins: bytes exatos por caminho relativo portátil, dentro de AESM0011; `Game::legacy_plugin_data(path)` fornece leitura para plugins nativos portados, inclusive após backup/reinício sem a origem. Até 1024 arquivos, 1 MiB por arquivo e 4 MiB no total. Isso conserva dados/configuração, sem interpretar PHP/YAML nem executar PHARs.
- Spawner: tile `MobSpawner`/`MonsterSpawner` sobre bloco 52; tipo (zero desativado), delay, mínimo/máximo, contagem e alcance. Até 1024 spawners, 32 visitas por tick, oito tentativas configuradas por ciclo; verifica espaço, jogadores próximos e população. Pausa em chunk descarregado e sem jogadores; não avança offline. Semântica de movimento continua a do Aetheris.
- Livros: `pages` strings ou compostos `text`, título/autor/geração em 340/386/387 tornam-se documentos nativos referenciados pelo item 340. Livros assinados conservam assinatura lógica e conteúdo, sem inventar assinatura criptográfica. Identidade explícita do autor permite atribuir propriedade. Rascunho sem autor dentro de um perfil PHP fica editável pela identidade explicitamente associada àquele perfil; livros em outras custódias sem associação de autor usam dono nulo, sem conceder edição pelo nome.
- Mapas: `data/map_<id>.dat` big-endian raw/gzip/zlib e registros globais LevelDB `map_*` little-endian, com imagem RGBA de 128×128, centro e escala. IDs zero/colidentes são remapeados a documentos positivos; referências dos itens são resolvidas. Mapas de paleta Java e dimensões extras são recusados.
- NBT adicional de itens: mantém tipos, valores binários e campos desconhecidos em composto little-endian canônico de até **512 bytes**, inclusive extensões de `display`. Campos tipados (nome, encantamentos, lore, RepairCost etc.) continuam validados e não podem ser sobrepostos pelo NBT opaco. O payload completo de rede permanece limitado a 2048 bytes. Tags maiores, duplicadas ou inválidas são recusadas; não há truncamento silencioso. Conversão de endianness e extração de propriedades não preservam a serialização/compressão original; os bytes originais completos permanecem em `archive/`.

Persistência nova somente quando necessária: inventários AEIN0007, contêineres AECT0006, journal AETX0007 e simulação AESM0011. Leitores anteriores continuam cobertos; um downgrade que perderia os novos dados é recusado. Eventos WASM usam o marcador adicional 254 e propriedades de 811 bytes; recompilar guests com o SDK atual. Jogadores ficam alocados individualmente no heap para evitar grandes cópias dos inventários históricos durante inserção/remoção no mapa de conexões.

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
