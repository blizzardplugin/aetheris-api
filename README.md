# AETHERIS ENTERPRISE 🇧🇷

**Engenharia brasileira. Desempenho sem fronteiras.**

Motor independente em Rust para Minecraft Pocket Edition **0.15.10**, protocolo de aplicação **84**, RakNet **6/8**. O operador confirmou anteriormente entrada, colocação/quebra de blocos, reconexão local e partículas no iPhone; isso não homologa as interfaces e mecânicas da revisão atual. [Registro manual](docs/compatibility/IOS_FIRST_PLAYABLE.md). **Não há release comercial homologada.**

## Estado atual

Consolidado do código publicado em **`b525c0a`**: [recursos, evidências e pendências reais](docs/STATUS_ATUAL.md). O [histórico de implementação](docs/IMPLEMENTATION_STATUS.md) preserva os resultados das revisões anteriores.

[IA, drops, conexões de blocos e combate fracionário](docs/gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md): saúde/absorção preservadas em rede e saves, com resolução de 1/10000 de ponto e leitura dos formatos antigos.

Inventário/armadura/hotbar agora têm snapshots persistentes, e o [livro de crafting/fundição](docs/gameplay/CRAFTING_AND_SMELTING.md) anuncia 469 receitas de crafting e 27 de fornalha, com XP na coleta survival e validação/commit atômico. Transações implementadas podem ser canceladas por eventos nativos/WASM, com snapshots limitados e decoder no SDK Rust. [Contrato e limites](docs/gameplay/INVENTORY.md). Água/lava/fogo, correntes e iluminação têm simulação limitada por tick; o gerador [landscape-v1](docs/world/LANDSCAPE.md) acrescenta lagos e ruínas sem alterar mundos existentes. A interface de crafting no iPhone e a paridade integral de survival continuam pendentes conforme a matriz de cada recurso.

| Frente | Recursos implementados |
| --- | --- |
| Núcleo/rede | Tick de 20 TPS alvo, configuração/localização, login ES384, cache limitado, streaming de chunks, movimento autoritativo, chat/comandos, métricas e desligamento ordenado |
| Inventário/survival | Catálogo de **577 variantes**, mochila/armadura/hotbar persistentes, **469 receitas de crafting + 27 de fornalha**, mineração/drops, saúde/fome, efeitos/poções/combate e contêineres/máquinas com journal |
| Mundo | Geradores próprios Overworld/Nether, fortalezas, cavernas/minérios, árvores/ravinas, lagos/ruínas e portais; agricultura, clima/neve, líquidos/fogo, redstone/pistões e veículos |
| Criaturas | Domesticação/tosa/criação, montaria/equipamento, predação/fuga, arqueiros/ghasts/bruxas, repouso de morcegos, enderman/blocos, aldeias/portas/explosões e cura de zumbi-aldeão |
| Itens especiais | Encantamentos/poderes e bigorna, pesca, livros por chat/API, mapas RGBA, molduras e propriedades tipadas |
| Plugins | Eventos nativos e decisões WASM canceláveis documentadas, capacidades/fuel/memória, SDK Rust e Lua opcional isolado em Linux/Windows x86_64 |
| Dados/operação | Upgrade de saves Aetheris, migração offline limitada Anvil/LevelDB, comandos administrativos, ativação de licença HTTPS via CLI e arquivos de implantação |

“Implementado” vale para os contratos e cotas documentados; **survival, IA e todas as mecânicas vanilla ainda não têm equivalência integral**. As pendências atuais incluem conversões históricas recusadas, regras pontuais de gameplay, reload público entre runtimes, operação comercial de licenças, homologação original e carga comercial. Consulte a [matriz de recursos](docs/gameplay/ITEMS.md), o [roteiro](docs/ROADMAP.md) e o [estado/evidências](docs/IMPLEMENTATION_STATUS.md).

Formatos legíveis: **AEIN0001..0009, AECT0001..0007, AETX0001..0009 e AESM0001..0015**. O escritor escolhe o formato exigido pelos campos. Saúde/absorção decimais e repouso de morcegos têm proteção de versão; portais usam custódia AETR0001. Faça backup integral parado antes de atualizar; downgrade exige restauração compatível. [Formatos e atualização](docs/storage/FORMATS.md).

Guias: [inventário](docs/gameplay/INVENTORY.md), [estações](docs/gameplay/STATION_INTERFACES.md), [encantamentos/bigorna/pesca](docs/gameplay/ENCHANTMENTS_AND_ANVIL.md), [livros/mapas](docs/gameplay/BOOKS_MAPS_AND_ITEM_PROPERTIES.md), [ecologia](docs/gameplay/ECOLOGY.md), [montaria](docs/gameplay/MOBILITY_AND_COMBAT.md), [equipamento](docs/gameplay/EQUINE_EQUIPMENT.md), [redstone](docs/gameplay/REDSTONE.md) e [fluidos/veículos](docs/gameplay/MECHANICS_CONTINUATION.md).

A [ABI WASM](docs/plugin-api/ABI_V1.md) usa handles opacos e snapshots limitados; callbacks não recebem referências à memória do motor ou acesso arbitrário ao mundo. [SDK Rust](sdk/rust/README.md), [Lua e limites](docs/plugin-api/LUA.md) e [compatibilidade PocketMine](docs/POCKETMINE_COMPATIBILITY.md). Comércio moderno e bosses posteriores à 0.15.10 ficam fora do alvo nativo escolhido.

Líquidos, iluminação e física: o [contrato de fluidos/luz/física](docs/gameplay/FLUIDS_LIGHTING_PHYSICS.md) integra natação/correntes, fontes de água, luz lateral e colisões com vizinhos. A validação visual dos novos comportamentos no iPhone continua pendente.

[Migração histórica](docs/world/MIGRATION.md): perfis PHP por nome com identidade explícita, Slapper API 2 (skins, equipamento e comandos), spawners, atributos de entidades, livros/mapas e NBT adicional. Dados de plugins permanecem acessíveis no estado ativo; código PHP exige portabilidade própria. Preview, arquivo integral e destino novo preservam a origem.

## Administração integrada

O servidor inclui comandos essenciais e sete módulos oficiais no próprio binário: WorldTP, WorldManager, Profiler, Doctor, Backup, PluginTools e SecurityTools. Nenhuma instalação individual é necessária. Configure os opcionais em `config/aetheris.yml`; comandos do núcleo permanecem ativos. Veja [comandos, permissões, API e limites](docs/plugin-api/BUILTINS.md). O controle de acesso persiste separadamente do mundo. Inventários/armaduras/hotbar, efeitos/XP e custódias implementadas são persistentes; isso não significa migração de todos os dados PHP ou de todas as regras vanilla.

## Compilar e executar

Rust 1.99.0, linker/compilador C, make e Python para testes; wasm32-unknown-unknown para o SDK. No ambiente cloud: `source scripts/dev-env.sh` ativa ferramentas retidas.

```bash
cargo build --locked --release
bash scripts/start.sh
```

Console: ola, status, stop. SIGINT/SIGTERM encerram ordenadamente. --no-console desativa stdin; --run-ticks 100 executa passos finitos. Caminhos de plugins/mundo são relativos ao TOML. Cada instância deve ter portas e diretório de mundo próprios.

UDP padrão 19132; HTTP loopback 9090. /ready indica operação pronta para login, **não compatibilidade comprovada**. Status contém ready_for_login e client_compatibility_verified. Métricas/status requerem Bearer se AETHERIS_ADMIN_TOKEN estiver configurado; bind público exige token. Não salvar credenciais no repositório.

Autenticação padrão trusted: raiz pública histórica e assinaturas válidas. SelfSigned exige assinaturas e validade temporal para identidades autodeclaradas. `legacy_local` é uma opção explícita para um certificado local antigo expirado, mantendo assinaturas e vínculo da skin; não autentica conta nem concede privilégios e amplia a janela de replay. Veja o [guia do login local](docs/compatibility/LOCAL_LOGIN.md). O UDP legado implementado não é criptografado. [Modelo de segurança](SECURITY.md).

## Validar

```bash
python3 -m pip install -r scripts/requirements-test.txt
bash scripts/check.sh
```

A evidência mais recente do código de `b525c0a` registra **826 testes Rust, 19 parsers SDK e 51 testes Python**, fmt/Clippy/release/WASM e cenários UDP/CLI. A suíte foi retomada após corrigir uma premissa do teste de domesticação; os códigos de saída e logs estão no [relatório](docs/validation/gameplay-completion.json). Isso não equivale a uma execução única sem falhas nem homologa o cliente original. Resultados anteriores permanecem históricos.

O cliente sintético usa cryptography somente nos testes; o motor não depende de Python. Verifica assinatura inválida, spawn de 25 chunks, chat/comando WASM, autoridade de movimento, blocos, disconnect e recuperação após novo processo. Testes do cliente original são um marco separado.

Reconexão local e presença das partículas foram confirmadas pelo operador; movimento e atrasos de interação motivaram as correções atuais, ainda pendentes de reteste no iPhone. O [guia de gameplay](docs/gameplay/CREATIVE.md) descreve orçamentos por tempo monotônico e limites. Os geradores opcionais [terrain](docs/world/TERRAIN.md) e [biomes](docs/world/BIOMES.md) criam relevo próprio por seed em outro mundo, preservando o flat existente. `biomes` acrescenta planícies, regiões de floresta sem árvores, desertos e montanhas; não reproduz a geração vanilla completa.

O gerador [underground](docs/world/UNDERGROUND.md) mantém essa superfície e acrescenta cavernas fechadas e seis minérios por altitude, em mundo versionado separado. Esse gerador não acrescenta árvores, água ou iluminação lateral; o modo survival pertence ao módulo de gameplay. O teste original dos novos geradores pode aguardar a rodada integrada solicitada pelo operador.

O gerador separado [nature](docs/world/NATURE.md) acrescenta carvalhos/bétulas, plantas e ravinas próprias abertas/subterrâneas. O [catálogo e a matriz atual](docs/gameplay/ITEMS.md) contêm 577 variantes e discriminam as mecânicas implementadas e suas lacunas; seleção criativa não prova funcionamento integral de cada item.

O [procedimento do cliente original](docs/compatibility/ORIGINAL_CLIENT.md) inclui relay UDP sanitizado. A captura registra fases/IDs, sem JWT, skin ou conteúdo de chat, e exige confirmação visual/manual para aceitar compatibilidade.

## Ferramentas do operador

Uma [prévia do painel iOS/ESign](tools/ios-control/README.md) prepara controle HTTPS, pastas de mundos/plugins, envio de arquivos e chat/console de uma instância nativa no PC/VPS. O chat público no log é opt-in (`--console-chat`); a dylib UIKit arm64 ainda exige compilação Apple e teste no aparelho.

`aetheris-cli license init/import/status/activate/refresh` cria identificação de instância e verifica respostas ES384, expiração, revogação e grace offline. As raízes públicas pertencem ao emissor do operador: não há chave fictícia e a CLI oferece activate/refresh HTTPS; política comercial não é aplicada ao servidor. [Contrato e comandos](docs/licensing/SIGNED_LICENSE.md).

A CLI também oferece `world inspect` para leitura Anvil histórica limitada, sem alterar arquivos. O servidor também carrega fontes Anvil/LevelDB históricas com overlay separado: [configuração e limites](docs/storage/HISTORICAL_WORLD.md). [Comandos](docs/cli/COMMANDS.md) e [restrições do formato](docs/storage/ANVIL.md).

## Hospedagem

```bash
docker build -f deploy/docker/Dockerfile -t aetheris-enterprise:local .
python3 scripts/docker_smoke.py
```

O build usa uma base Debian bookworm para não depender da glibc da máquina cloud. Em redes com CA própria, fornecer a autoridade pública via BuildKit secret build_ca; TLS permanece verificado. [Docker, Pterodactyl e systemd](docs/hosting/DEPLOYMENT.md).

- [Arquitetura e limites](docs/architecture/FOUNDATION.md)
- [Pesquisa histórica](docs/protocol/MCPE_0_15_10.md)
- [ABI WASM](docs/plugin-api/ABI_V1.md)
- [Compatibilidade PocketMine](docs/POCKETMINE_COMPATIBILITY.md)
- [Medições após eventos WASM](docs/benchmarks/API_EVENTS.md)
- [Roteiro](docs/ROADMAP.md)

Não há SLA, certificações, benchmark PocketMine ou serviço comercial de emissão/cobrança publicados. As condições de uso estão em LICENSE.

## Comandos, módulos oficiais e ferramentas PHP

Os [sete módulos oficiais](docs/plugin-api/BUILTINS.md) são compilados no servidor e habilitados por padrão; opções em `aetheris.yml` não removem comandos essenciais. WorldTP carrega perfis separados por mundo e compartilha o journal atual com survival.

A [política comercial](tools/commercial-policy/README.md) avalia pagamento único de R$ 50 e proibição de compartilhamento, conforme LICENSE. O [conversor PHP/PHAR](tools/php-migrate/README.md) produz módulos WASM para um subconjunto modular com estado, argumentos, eventos, configuração e tarefas; APIs sem conversão impedem emissão. Não é compatibilidade PHP universal.

Continuação de survival: [criação de animais e mesa de encantamento](docs/gameplay/ANIMALS_ENCHANTING.md). Registra a entrega inicial de reprodução/alimentação e mesa de encantamento. As ampliações atuais estão nos guias de ecologia e encantamentos; não há alegação de survival vanilla integral.

## Migração offline de mundos

A CLI converte snapshots parados de Anvil/LevelDB e atualiza saves Aetheris em um diretório novo, com arquivo histórico, validação e preview. Contêineres, estado convertível de entidades, placas e prazos passam a usar a persistência própria. Registros sem equivalente executável são recusados; não há alegação de migração vanilla integral. Consulte [formatos, limites e roteiro Windows/Docker](docs/world/MIGRATION.md).

```sh
cargo run --release -p aetheris-cli -- world migrate --format anvil --source ./backup-mundo --destination ./migrado --check --json
```

Hospedagem e distribuição: [Multicraft/AMP](docs/hosting/PANELS.md), [pacotes e imagens de release](docs/hosting/RELEASES.md). O empacotamento gera artefatos verificáveis; publicar pacotes/imagens e homologar hosts são operações separadas da publicação do código.

## Validação de bordas e expansão

A entrega iniciada sobre `8c8ed6a` e integrada ao código publicado acrescenta regressões de coordenadas/negativos/população, cache/persistência e probe para mundos grandes. [Contrato e reprodução](docs/world/EXPANSION_VALIDATION.md). Resultados e limitações são registrados por carga; não há alegação de terreno vanilla idêntico por seed. A autorização de publicação posterior está registrada no histórico; este guia descreve o código integrado.

### Plataforma de plugins publicada

Entity/Inventory/CommandSender possuem snapshots limitados; WASM e Lua têm tarefas por instância e acesso aos eventos de gameplay do núcleo. Lua recebe Player/World e decisões canceláveis por IPC síncrono com prazo, mantendo isolamento por processo (seccomp Linux ou AppContainer Windows). [Contrato, capacidades e limites](docs/plugin-api/PLATFORM_EXTENSION.md), [guia Lua](docs/plugin-api/LUA.md) e exemplos `plugins/sdk-example` / `plugins/lua-hello-world`. Lua e WASM acessam arquivos históricos por namespace e NBT somente leitura; ver o contrato e os limites no guia Lua. Compilação cruzada Windows não substitui homologação nativa. Reload público entre runtimes e homologação comercial continuam etapas separadas.

A plataforma agora inclui [vinte escritas controladas e recarga pública WASM/Lua](docs/plugin-api/CONTROLLED_WRITES_AND_RELOAD.md), com capacidades negadas por padrão, CAS, validação no proprietário e preparação do grafo antes da troca.
