# AETHERIS ENTERPRISE 🇧🇷

**Engenharia brasileira. Desempenho sem fronteiras.**

Motor independente em Rust para Minecraft Pocket Edition **0.15.10**, aplicação **84**, RakNet **6/8**. Login assinado, chunks e gameplay criativo e survival básico possuem testes sintéticos. **O operador confirmou entrada, colocação e quebra de blocos no iPhone com o cliente informado como 0.15.10.** Veja o [registro manual](docs/compatibility/IOS_FIRST_PLAYABLE.md): reconexão e compatibilidade completa ainda não estão aprovadas; não há release comercial.

Disponível: tick 20 TPS alvo, ES384, skin, mundo persistente com cache limitado, spawn/movimento validado, chat, seleção de inventário, catálogo de 577 variantes históricas e blocos simples, quebra/colocação, eventos canceláveis, WASM com cotas e métricas. Consulte o [estado de implementação](docs/IMPLEMENTATION_STATUS.md).

Inventário/armadura/hotbar agora têm snapshots persistentes, e o crafting básico anuncia 141 receitas com validação/commit atômico. Transações implementadas podem ser canceladas por eventos nativos/WASM, com snapshots limitados e decoder no SDK Rust. [Contrato e limites](docs/gameplay/INVENTORY.md). Baldes e água básica possuem simulação limitada por tick; o novo [landscape-v1](docs/world/LANDSCAPE.md) acrescenta lagos e ruínas sem alterar mundos existentes. Crafting iOS, survival completo, lava e loot ainda não estão verificados/implementados conforme a matriz de cada recurso.

[Survival e contêineres](docs/gameplay/SURVIVAL_CONTAINERS.md) compartilham transferências conservativas e journal. A [continuação de sistemas](docs/gameplay/SURVIVAL_SYSTEMS.md) acrescenta itens físicos, mobs com IA básica, XP/efeitos/poções, projéteis/knockback, funil, dropper/dispenser, alquimia, bigorna e encantamento básico. Criativo continua padrão; política de morte configurável. [Interfaces de estações](docs/gameplay/STATION_INTERFACES.md) usam custódia privada, escolha explícita de encantamento e confirmação de reparo/combinação/renomeação na bigorna. UI no iPhone, regras completas por espécie/estação e survival vanilla integral continuam pendentes.

A [revisão de criaturas](docs/gameplay/MOBS.md) acrescenta dono persistente,
domesticação e companhia, tosa/tintura/pastagem, criação ampliada e comportamentos
limitados por espécie, com vetos e journal. Continua **PARTIAL** para IA vanilla
integral; a [continuação de montaria/navegação/ataques](docs/gameplay/MOBILITY_AND_COMBAT.md) implementa controles autoritativos, sela persistente, caminhos limitados, carga/rajadas e poções defensivas. Metadados/controles específicos ainda precisam de validação original. Conforme a
política de somente recursos nativos, não inclui comércio ou bosses posteriores
à 0.15.10, nem os substitui por comandos/modelos antigos.

O [equipamento de equinos](docs/gameplay/EQUINE_EQUIPMENT.md) acrescenta janela ligada à entidade, sela/armadura, carga de burros/mulas, transferências conservativas e journal AESM0007. Metadados/tipo de janela inferidos historicamente ainda exigem captura e validação visual no iPhone.

A ABI WASM v1 agora oferece Chat, BlockBreak, BlockPlace, Move, Command e InventoryTransaction síncronos/canceláveis, com PlayerHandle opaco e snapshots limitados. O plugin [example-events](plugins/example-events/plugin.wat) protege a área inicial e filtra chat; é opcional e não está habilitado na configuração padrão. Callbacks não recebem referências de memória ou acesso arbitrário ao mundo. Getters Player/World possuem capacidades/contexto limitado e [SDK Rust guest](sdk/rust/README.md). [Lua opcional](docs/plugin-api/LUA.md) executa comandos/tick assíncrono em processos Linux x86_64 com sandbox, sem eventos canceláveis Lua.

## Administração integrada

O servidor inclui comandos essenciais e sete módulos oficiais no próprio binário: WorldTP, WorldManager, Profiler, Doctor, Backup, PluginTools e SecurityTools. Nenhuma instalação individual é necessária. Configure os opcionais em `config/aetheris.yml`; comandos do núcleo permanecem ativos. Veja [comandos, permissões, API e limites](docs/plugin-api/BUILTINS.md). O controle de acesso persiste separadamente do overlay; survival completo e persistência completa de jogadores continuam pendentes.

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

O cliente sintético usa cryptography somente nos testes; o motor não depende de Python. Verifica assinatura inválida, spawn de 25 chunks, chat/comando WASM, autoridade de movimento, blocos, disconnect e recuperação após novo processo. Testes do cliente original são um marco separado.

Reconexão local e presença das partículas foram confirmadas pelo operador; movimento e atrasos de interação motivaram as correções atuais, ainda pendentes de reteste no iPhone. O [guia de gameplay](docs/gameplay/CREATIVE.md) descreve orçamentos por tempo monotônico e limites. Os geradores opcionais [terrain](docs/world/TERRAIN.md) e [biomes](docs/world/BIOMES.md) criam relevo próprio por seed em outro mundo, preservando o flat existente. `biomes` acrescenta planícies, regiões de floresta sem árvores, desertos e montanhas; não reproduz a geração vanilla completa.

O gerador [underground](docs/world/UNDERGROUND.md) mantém essa superfície e acrescenta cavernas fechadas e seis minérios por altitude, em mundo versionado separado. Esse gerador não acrescenta árvores, água ou iluminação lateral; o modo survival pertence ao módulo de gameplay. O teste original dos novos geradores pode aguardar a rodada integrada solicitada pelo operador.

O gerador separado [nature](docs/world/NATURE.md) acrescenta carvalhos/bétulas, plantas e ravinas próprias abertas/subterrâneas. O [catálogo histórico](docs/gameplay/ITEMS.md) anuncia 573 variantes; seleção, blocos simples e armadura criativa têm suporte, enquanto **todas as mecânicas de itens continuam PARTIAL**, com matriz explícita de pendências.

O [procedimento do cliente original](docs/compatibility/ORIGINAL_CLIENT.md) inclui relay UDP sanitizado. A captura registra fases/IDs, sem JWT, skin ou conteúdo de chat, e exige confirmação visual/manual para aceitar compatibilidade.

## Ferramentas do operador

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

Continuação de survival: [criação de animais e mesa de encantamento](docs/gameplay/ANIMALS_ENCHANTING.md). Inclui reprodução/crescimento de seis espécies, alimentação, ordenha/ovos e escolha entre três ofertas históricas; não declara survival vanilla completo.

## Migração offline de mundos

A CLI converte snapshots parados de Anvil/LevelDB e atualiza saves Aetheris em um diretório novo, com arquivo histórico, validação e preview. Contêineres, estado convertível de entidades, placas e prazos passam a usar a persistência própria. Registros sem equivalente executável são recusados; não há alegação de migração vanilla integral. Consulte [formatos, limites e roteiro Windows/Docker](docs/world/MIGRATION.md).

```sh
cargo run --release -p aetheris-cli -- world migrate --format anvil --source ./backup-mundo --destination ./migrado --check --json
```
