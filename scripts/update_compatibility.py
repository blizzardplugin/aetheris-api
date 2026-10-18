#!/usr/bin/env python3
"""Gera inventário da API e detecta relatório desatualizado na CI."""
import argparse
import hashlib
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "docs/POCKETMINE_COMPATIBILITY.md"
CRATES = ["aetheris-items", "aetheris-plugin-api", "aetheris-plugin-wasm", "aetheris-events", "aetheris-scheduler", "aetheris-auth", "aetheris-world", "aetheris-game", "aetheris-protocol", "aetheris-storage", "aetheris-anvil", "aetheris-leveldb", "aetheris-plugin-lua", "aetheris-lua-isolation", "aetheris-migration"]


def generate():
    digest = hashlib.sha256()
    inventory = []
    for crate in CRATES:
        symbols = set()
        for path in sorted((ROOT / "crates" / crate / "src").rglob("*.rs")):
            text = path.read_text()
            digest.update(path.relative_to(ROOT).as_posix().encode())
            digest.update(text.encode())
            symbols.update(re.findall(r"pub (?:struct|enum|trait|fn|const|type)\s+([A-Za-z_][A-Za-z0-9_]*)", text))
        inventory.append(f"| {crate} | " + ", ".join(f"`{symbol}`" for symbol in sorted(symbols)) + " |")
    return """# Compatibilidade com PocketMine-MP 2.x / API 2.0.0

Relatório regenerado por `python3 scripts/update_compatibility.py`; `--check` impede aceitar mudanças de contrato sem atualização. A tabela de equivalência é conservadora e deve ser revisada pelo implementador ao criar novos conceitos. Inventário e fingerprint são automáticos; extração de símbolos não prova equivalência funcional.

Autenticação mantém `trusted` como padrão e `self_signed` com validade temporal. `legacy_local` permite um certificado local expirado, exigindo assinatura e vínculo da skin, sem autoridade de conta nem privilégios; exceção não se aplica à expiração declarada pela skin. Reconexão com os mesmos bytes expirados tem cobertura sintética; o operador confirmou reconexão local e partículas no iPhone. A revisão integrada, incluindo movimento, combate fracionário, criaturas, interfaces e geradores próprios Overworld/Nether, aguarda reteste original; ver [estado atual](STATUS_ATUAL.md).

PHP não é executado pelo servidor. O conversor offline lê pasta/ZIP/PHAR e transpila o subconjunto documentado (inclusive classes, estado, argumentos, eventos e tasks) para WASM. Não existe compatibilidade total com plugins PocketMine. Protocolo 84/RakNet 6 e 8 tem testes sintéticos com login assinado, chunks, spawn e gameplay criativo; entrada, colocação e quebra de blocos no iPhone foram confirmadas pelo operador em 15/10/2026, conforme [registro manual](compatibility/IOS_FIRST_PLAYABLE.md). O relato posterior confirma reconexão local e partículas; isso não homologa a revisão integrada, as interfaces ou a versão por inspeção independente. Compatibilidade integral da revisão atual: **NOT VERIFIED**.

| Conceito PocketMine 2.x | Equivalente Aetheris | Estado funcional |
| --- | --- | --- |
| Server / getInstance | executável e proprietário único de simulação | PARTIAL; sem singleton, simulation owner e gameplay criativo/survival básico |
| Plugin / PluginBase / onEnable / onDisable | Manifest, Plugin, on_enable/on_disable | PARTIAL; ABI WASM próprio, cinco hooks; runtime Lua separado |
| PluginManager / enablePlugin / disablePlugin | PluginManager::install/shutdown | PARTIAL; isolamento/fuel, grafo declarativo, recarga pública WASM/Lua com preparação/rollback, limpeza e rebase; sem dependências PHP |
| Event / Cancellable / registerEvent | Event / EventManager::register/dispatch | VERIFIED em testes nativos tipados; sem reflexão PHP |
| Listener / prioridades | ListenerId / priority / ordem de registro | VERIFIED; desempate determinístico, ownership |
| ServerTickEvent | on_tick(i64), subscribe_tick | VERIFIED no WASM; cota de fuel compartilhada com comandos/eventos |
| CommandMap / Command / CommandSender | CommandRegistry / Invocation / ServerCommands / on_command | PARTIAL; registro público unificado, argumentos, aliases, contexto CommandSender e consultas de permissões WASM/Lua; delegação nativa reautorizada |
| ServerScheduler / Task / PluginTask | TaskScheduler::schedule/run_due/cancel_owner | PARTIAL; scheduler guest WASM/Lua com cotas, cancelamento e on_task; não executa threads livres do guest |
| Logger | aetheris.log / tracing JSON | VERIFIED; texto limitado, saída de console |
| Player / Entity / Level / World | Game, ConnectionId, World, Chunk | PARTIAL; lifecycle/posições/skin e fontes flat/terrain/biomes/underground/nature/landscape/climate/nether/Anvil/LevelDB, snapshots Player/World/Entity/Inventory para WASM/Lua, entidades persistentes, criação/alimentação por espécie e IA/navegação/ecologia documentadas, com vinte escritas controladas e recarga pública entre runtimes, sem hierarquia PHP |
| Horse / equipamento de entidade | EquineEquipment / janela ligada ao EID | PARTIAL; custódia/transferências/vetos/journal implementados; metadados específicos e tipo12 inferidos historicamente, interface original NOT VERIFIED; ver [EQUINE_EQUIPMENT.md](gameplay/EQUINE_EQUIPMENT.md) |
| Block / Item / Inventory | Block, ItemStack, inventário de 36 slots / hotbar legada | PARTIAL; catálogo de 577 variantes, blocos simples/variantes/armadura criativa, propostas ContainerSetSlot, espelho de hotbar 0x7a, correção autoritativa, snapshots persistentes e 469 receitas de crafting e 27 de fornalha, com XP na coleta survival; com survival básico, baús/fornalhas e conservação; NBT tipado com lore/cor/Unbreakable/filtros, referências de livros/mapas; NBT adicional validado de até 512 bytes, sem interpretar regras de plugins |
| Permission / PermissionAttachment | capacidades de plugin | PARTIAL; nós declarativos compartilhados, Trusted/operator/grants, console/everyone/denied; sem PermissionAttachment PHP |
| PlayerJoin/Quit/Chat/Move/CommandEvent | GameEvents nativos; on_event para Chat/Move/Command | PARTIAL; cancelamento síncrono WASM com snapshots/PlayerHandle; Join/Quit disponíveis nos kinds 13/14 como notificações; Lua usa decisões síncronas limitadas |
| EntityInteractEvent / EntityBreedEvent | eventos nativos tipados e canceláveis | PARTIAL; alimentação/criação, domesticação, cura, ordem de companhia, tintura e tosa; hooks WASM/Lua dedicados nos kinds 17/18; consumo de slots conserva Animal=12 |
| SignChangeEvent / Cauldron | editor de placas nativo e operações de caldeirão | IMPLEMENTED no contrato [LEGACY_INTERACTIONS.md](gameplay/LEGACY_INTERACTIONS.md); texto por evento nativo e snapshot guest kind 20, veto WASM/Lua; lote kind 8 conserva causas 26/27; cura/tração também implementadas, interface original NOT VERIFIED |
| PlayerDeathEvent / EntityDamage | eventos nativos de morte e dano ambiental/melee | PARTIAL; saúde/absorção decimais persistentes (1/10000), queda/fome/afogamento/PvP opt-in; Damage=15 cancelável e Death=16 notificação, em WASM/Lua |
| InventoryTransactionEvent | GameEvents.inventory e GameplayEventKind::InventoryTransaction (6) | PARTIAL; cancelamento síncrono nativo/WASM/Lua de slots, crafting, baldes, transferências, mineração/colocação, consumo e desgaste em combate; journal conjunto; automações em WorldTransaction (7), sem todos os comportamentos vanilla |
| Tameable / Sheep / IA de criaturas | MobState / CompanionState / FleeceState | PARTIAL; dono UUID/domínio, lã/pastagem, fusível e comportamentos limitados por espécie; ver [MOBS.md](gameplay/MOBS.md); montaria/controles autoritativos, navegação limitada e ataques ampliados em [MOBILITY_AND_COMBAT.md](gameplay/MOBILITY_AND_COMBAT.md); predação/fuga, distância de arqueiros/ghasts/bruxas e repouso de morcegos ampliados em [SPECIES_BLOCKS_COMBAT_PRECISION.md](gameplay/SPECIES_BLOCKS_COMBAT_PRECISION.md); aceitação de metadados/controles originais e IA vanilla integral pendentes |
| Comércio de aldeões / Wither / Ender Dragon | ausentes no alvo nativo 0.15.10 | NOT APPLICABLE nesta política; operador rejeitou extensões por comandos/modelos substitutos; não emitir protocolos posteriores |
| BlockBreak/Place | BlockBreakEvent / BlockPlaceEvent / on_event kinds 2/3 | PARTIAL; cancelamento nativo/WASM/Lua antes da mutação; snapshots limitados com escritas CAS de World sob capacidade explícita |
| EnchantInventory | três ofertas históricas, escolha por slot, estantes e XP/lápis autoritativos | IMPLEMENTED no contrato ENCHANTMENTS_AND_ANVIL.md; distribuição ponderada/múltipla, semente persistente e XP/lápis; UI iPhone NOT VERIFIED |
| AnvilInventory / TemporaryInventory | custódia privada, recuperação, preview virtual e CraftingEvent janela atual/255 | IMPLEMENTED no contrato ENCHANTMENTS_AND_ANVIL.md; raridade, penalidade de trabalho, limite survival e desgaste; UI iPhone NOT VERIFIED |
| Agricultura / BlockGrow | agricultura nativa, lotes Agriculture kind 8 | IMPLEMENTED no contrato documentado; 12 cultivos/fungos, solo/água/luz, fertilização, colheita, pisoteio e journal; chuva integrada ao ciclo climático persistente; árvores/mudas fora do cultivo de lavouras |
| Weather / WeatherChangeEvent | ciclo persistente por mundo, comando weather e evento kind 9 | IMPLEMENTED no contrato documentado; estados históricos e eventos 3001..3004; raios audiovisuais finitos, sem dano/incêndio; neve, gelo, precipitação por bioma e gerador climate-v1 no contrato documentado; sem estações |
| Dimensões / portais | Overworld=0, Nether=1, ChangeDimension 0x36, DimensionTravel kind 21 | IMPLEMENTED no contrato [DIMENSIONS_AND_PORTALS.md](gameplay/DIMENSIONS_AND_PORTALS.md); molduras, busca/viagem 8:1, custódia durável AETR e regras de água/lava/luz/cama/mapas; sem End no protocolo 84, reprodução vanilla por seed ou homologação original |
| Geração de mundo | Chunk::flat / TerrainGenerator / BiomeGenerator / UndergroundGenerator / NatureGenerator / LandscapeGenerator / ClimateGenerator / NetherGenerator / WaterSimulation | PARTIAL; relevo, biomas, cavernas/minérios, árvores/plantas e ravinas abertas/subterrâneas em geradores separados; lagos/ruínas, Nether próprio com fortalezas, baldes e fluidos/fogo com prazos persistentes AESM0005; natação/correntes e iluminação lateral no contrato FLUIDS_LIGHTING_PHYSICS.md; sem reprodução vanilla integral |
| Colisão e luz | World::collides_at / connected_shapes / step_lighting | IMPLEMENTED no contrato [FLUIDS_LIGHTING_PHYSICS.md](gameplay/FLUIDS_LIGHTING_PHYSICS.md); formas conectadas/parciais, propagação/remoção e cotas; sem certificação de física vanilla integral |
| Transmissão de chunks | FullChunkData columns 128 de altura | VERIFIED sintético; mundo acessado no iPhone segundo relato manual, sem certificação de todas as variantes |
| Anvil / LevelDB / saves Aetheris | Region/Database read-only e aetheris-cli world migrate | Migração offline com arquivo integral, mobs/custódias convertíveis, contêineres, placas, note blocks, clima/seed/spawn e ticks de fluidos/fogo; AESM 1..15, perfis PHP e globais LevelDB por identidade explícita, dimensões em mundos independentes, mapas Java em paleta/RGBA, montarias/lançadores remapeados e variantes nativas, Slapper API 2, spawners, livros e NBT adicional; recuperação na cópia, preview e publicação local exclusiva. PARTIAL para formatos/tags sem equivalente no motor: recusa explícita, sem alegação de migração vanilla integral; ver [MIGRATION.md](world/MIGRATION.md) |
| Plugins Lua/PHP | LuaManager/worker isolado; PHP ausente | PARTIAL: Lua Linux/Windows x86_64 por processo, decisões canceláveis e dados históricos limitados; execução nativa Windows depende da CI. PHP convertido para WASM no subconjunto modular documentado; sem runtime PHP |

## Leitura do estado atual

A [matriz consolidada](gameplay/ITEMS.md) e o [roteiro](ROADMAP.md) distinguem implementação, cobertura parcial e homologação. Documentos das primeiras entregas conservam evidências históricas e não tornam ausentes sistemas ampliados posteriormente. O upgrade nativo preserva livros/mapas/propriedades dos saves Aetheris; a migração de dados estrangeiros continua limitada aos registros convertíveis. [Formatos e rollback](storage/FORMATS.md).

## Ecologia nativa da revisão atual

Enderman transfere um bloco com custódia e journal; aldeias usam portas/casas, alimento/reprodução, abrigo, reputação, defensores e ataques de zumbis. Navegação abre portas de madeira por aldeões e permite quebra por zumbis em difícil. Creepers/ghasts compartilham o motor completo de explosões da TNT. Campos novos usam AESM0010; Anvil=21/ItemFrame=22 permanecem estáveis e causas WASM 23/24/25 são aditivas. EntityItemPickupEvent e EntityBreedEvent são buses nativos, sem equivalência automática no ABI WASM. Contratos, cotas, diferenças e validação original pendente estão em [ECOLOGY.md](gameplay/ECOLOGY.md). Isso não estabelece paridade integral com vanilla, comércio moderno ou execução PHP.

## Persistência e transações: diferença intencional

O Aetheris associa inventário a UUID/domínio de confiança dentro do mundo, sem derivar caminhos de nomes. O modelo legado que identifica dados por nome não é reproduzido: renomear mantendo UUID preserva o registro; UUID/domínio/mundo diferente usa outro registro. A CLI migra perfis PHP por nome com associação explícita de identidade; conserva dados de plugins no snapshot ativo, sem executar PHP. Em modo local, UUID continua autodeclarada e não protege inventário contra impersonação. Crafting básico tem commit atômico, mas InventoryTransactionEvent nativo/WASM já permite cancelar as decisões implementadas; baús simples/duplos e fornalhas possuem transferências conservativas com journal de jogador/terreno/block entities. Hoppers, droppers, dispensers, brewing, anvil e enchanting compartilham journal; entidades, efeitos e XP também são persistidos. Estações temporárias têm custódia privada recuperável e a bigorna confirma reparo/combinação/renomeação. Distribuição ponderada e custos/penalidade/desgaste agora estão em ENCHANTMENTS_AND_ANVIL.md; IA vanilla integral e todos os gestos da interface original continuam sem certificação. Água automática não emite BlockPlaceEvent de jogador. Circuitos, pistões e comparadores agora têm simulação finita, cancelamento e estados persistentes AESM0004/0005; dispensers têm ações especiais reais e veículos têm controle/inventários; TNT/lava/fogo e cursos de pistão em MECHANICS_CONTINUATION.md; correntes/colisões de veículos, fogo 30..40 ticks, notificações FIFO e MovingBlock/250 em LEGACY_PHYSICS_AND_UPDATES.md. Validação visual no cliente original continua separada dos testes sintéticos. Contrato, orçamento e diferenças em [REDSTONE.md](gameplay/REDSTONE.md). Contratos e limites em [INVENTORY.md](gameplay/INVENTORY.md) e [LANDSCAPE.md](world/LANDSCAPE.md).

## Migração concreta para WASM

Um plugin PHP que registra comando em `onEnable()` passa a exportar `on_enable()` e chamar `aetheris.register_command(ptr,len)`. O índice devolvido é recebido em `on_command(i32)`. Mensagens para Logger usam `aetheris.log(ptr,len)`. O módulo completo em `plugins/hello-world/plugin.wat` implementa essa migração; o comando `ola` foi exercitado no executável. O host roteia respostas ao Player; argumentos são lidos por command_arg_count/command_arg_read. A capability server_commands permite solicitar comandos nativos em nome do jogador, sempre com revalidação de permissão. Não delega o console. Veja docs/plugin-api/BUILTINS.md e o exemplo opcional plugins/admin-bridge.

PHP usa referências a objetos do servidor; o ABI recebe somente PlayerHandle opaco não-zero, sem referências de memória do engine. O handle pertence à conexão corrente e não concede consultas/mutações livres de Player/World. Hooks retornam traps contidas e têm orçamento. Getters Player name/position/world e World block são implementados com capacidades e snapshot limitado. Vinte escritas controladas e recarga pública entre runtimes estão implementadas no contrato CONTROLLED_WRITES_AND_RELOAD.md; não há setters arbitrários. SDK guest Rust em sdk/rust e plugin completo plugins/sdk-example, sem WASI.

Para migrar um listener PHP de BlockBreak/Place/Chat que chama setCancelled(true), registre subscribe_event(kind, priority) em on_enable e exporte on_event(kind, player)->i32. Copie o snapshot com event_read(ptr, capacity), avalie a regra e retorne 1 para cancelar. Retornar 0 nunca desfaz cancelamento anterior. O módulo completo plugins/example-events/plugin.wat protege a região inicial e filtra chat; docs/plugin-api/ABI_V1.md define campos e endianness. Move/Command também possuem snapshots canceláveis, sem alterações arbitrárias de posição/texto.

Lua possui exemplo executável plugins/lua-hello-world: on_enable registra aetheris.register_command e on_command recebe o nome; aetheris.log gera resposta limitada. Processos Linux x86_64 com seccomp/rlimits ou Windows x86_64 com AppContainer/Job Object, JIT desligado, oferecem Player/World/Entity/Inventory, contexto de sender e tarefas limitadas. Decisões canceláveis usam IPC síncrono com prazo; notificações de tick continuam assíncronas. Isso não oferece equivalência de isolamento WASM. Dados históricos por namespace e NBT somente leitura estão nos dois runtimes; Windows nativo exige ensaio próprio. Contrato em [PLATFORM_EXTENSION.md](plugin-api/PLATFORM_EXTENSION.md). WASM possui exemplos executáveis e testes de capacidades/traps/memória/cancelamento; o comando /ola foi executado por jogador sintético dentro do mundo. Eventos WASM não implementam reflexão PHP nem a API completa do PocketMine.

## Inventário público detectado

Os nomes abaixo incluem métodos de diferentes tipos; não implicam que façam parte do ABI binário.

| Crate | Símbolos públicos |
| --- | --- |
""" + "\n".join(inventory) + f"\n\nFingerprint SHA-256 das fontes de contrato: `{digest.hexdigest()}`.\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    content = generate()
    if args.check:
        if not TARGET.exists() or TARGET.read_text() != content:
            raise SystemExit("Relatório desatualizado: execute python3 scripts/update_compatibility.py")
    else:
        TARGET.write_text(content)
