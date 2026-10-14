#!/usr/bin/env python3
"""Gera inventário da API e detecta relatório desatualizado na CI."""
import argparse
import hashlib
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / "docs/POCKETMINE_COMPATIBILITY.md"
CRATES = ["aetheris-plugin-api", "aetheris-plugin-wasm", "aetheris-events", "aetheris-scheduler", "aetheris-auth", "aetheris-world", "aetheris-game", "aetheris-anvil"]


def generate():
    digest = hashlib.sha256()
    inventory = []
    for crate in CRATES:
        symbols = set()
        for path in sorted((ROOT / "crates" / crate / "src").glob("*.rs")):
            text = path.read_text()
            digest.update(path.relative_to(ROOT).as_posix().encode())
            digest.update(text.encode())
            symbols.update(re.findall(r"pub (?:struct|enum|trait|fn|const)\s+([A-Za-z_][A-Za-z0-9_]*)", text))
        inventory.append(f"| {crate} | " + ", ".join(f"`{symbol}`" for symbol in sorted(symbols)) + " |")
    return """# Compatibilidade com PocketMine-MP 2.x / API 2.0.0

Relatório regenerado por `python3 scripts/update_compatibility.py`; `--check` impede aceitar mudanças de contrato sem atualização. A tabela de equivalência é conservadora e deve ser revisada pelo implementador ao criar novos conceitos. Inventário e fingerprint são automáticos; extração de símbolos não prova equivalência funcional.

PHP não é carregado. Não existe compatibilidade binária, textual ou total com plugins PocketMine. Protocolo 84/RakNet 6 tem testes sintéticos com login assinado, chunks, spawn e gameplay criativo; cliente original e entrada no mundo por ele: **NOT VERIFIED**.

| Conceito PocketMine 2.x | Equivalente Aetheris | Estado funcional |
| --- | --- | --- |
| Server / getInstance | executável e proprietário único de simulação | PARTIAL; sem singleton, simulation owner e gameplay criativo |
| Plugin / PluginBase / onEnable / onDisable | Manifest, Plugin, on_enable/on_disable | PARTIAL; ABI WASM próprio, cinco hooks |
| PluginManager / enablePlugin / disablePlugin | PluginManager::install/shutdown | PARTIAL; isolamento/fuel, sem dependências PHP |
| Event / Cancellable / registerEvent | Event / EventManager::register/dispatch | VERIFIED em testes nativos tipados; sem reflexão PHP |
| Listener / prioridades | ListenerId / priority / ordem de registro | VERIFIED; desempate determinístico, ownership |
| ServerTickEvent | on_tick(i64), subscribe_tick | VERIFIED no WASM; cota de fuel compartilhada com comandos/eventos |
| CommandMap / Command / CommandSender | register_command / on_command | PARTIAL; console sem argumentos/sender; sem CommandMap público |
| ServerScheduler / Task / PluginTask | TaskScheduler::schedule/run_due/cancel_owner | PARTIAL; ticks nativos limitados, sem import de scheduler WASM |
| Logger | aetheris.log / tracing JSON | VERIFIED; texto limitado, saída de console |
| Player / Entity / Level / World | Game, ConnectionId, World, Chunk | PARTIAL; lifecycle/posições/skin e mundo plano, sem hierarquia PHP nem mobs |
| Block / Item / Inventory | Block, ItemStack, inventário de 36 slots | PARTIAL; seleção e nove blocos criativos, sem crafting/NBT arbitrário |
| Permission / PermissionAttachment | capacidades de plugin | Conceito distinto; permissões de jogador NOT STARTED |
| PlayerJoin/Quit/Chat/Move/CommandEvent | GameEvents nativos; on_event para Chat/Move/Command | PARTIAL; cancelamento síncrono WASM com snapshots/PlayerHandle; Join/Quit somente nativos |\n| PlayerDeathEvent / EntityDamage / InventoryTransaction | ausente | NOT STARTED; PvP/dano/crafting não implementados |
| BlockBreak/Place | BlockBreakEvent / BlockPlaceEvent / on_event kinds 2/3 | PARTIAL; cancelamento nativo/WASM antes da mutação; snapshots limitados sem setters de World |
| Transmissão de chunks | FullChunkData columns 128 de altura | VERIFIED com cliente sintético independente, não com original |\n| Anvil / LevelDB | ChunkStore .aech e Region Anvil read-only | PARTIAL: leitor Anvil histórico/CLI inspect; servidor usa .aech, LevelDB NOT STARTED |
| Plugins Lua/PHP | ausente | Incompatível; LuaJIT NOT STARTED |

## Migração concreta para WASM

Um plugin PHP que registra comando em `onEnable()` passa a exportar `on_enable()` e chamar `aetheris.register_command(ptr,len)`. O índice devolvido é recebido em `on_command(i32)`. Mensagens para Logger usam `aetheris.log(ptr,len)`. O módulo completo em `plugins/hello-world/plugin.wat` implementa essa migração; o comando `ola` foi exercitado no executável. Isto não migra mensagens para Player, argumentos de comando ou permissões.

PHP usa referências a objetos do servidor; o ABI recebe somente PlayerHandle opaco não-zero, sem referências de memória do engine. O handle pertence à conexão corrente e não concede consultas/mutações livres de Player/World. Hooks retornam traps contidas e têm orçamento. Getters/setters de Player/World ainda não possuem equivalente.

Para migrar um listener PHP de BlockBreak/Place/Chat que chama setCancelled(true), registre subscribe_event(kind, priority) em on_enable e exporte on_event(kind, player)->i32. Copie o snapshot com event_read(ptr, capacity), avalie a regra e retorne 1 para cancelar. Retornar 0 nunca desfaz cancelamento anterior. O módulo completo plugins/example-events/plugin.wat protege a região inicial e filtra chat; docs/plugin-api/ABI_V1.md define campos e endianness. Move/Command também possuem snapshots canceláveis, sem alterações arbitrárias de posição/texto.

Lua ainda não tem runtime/SDK executável. A migração PHP→Lua está **NOT STARTED**; não há exemplo fictício anunciado como funcional. WASM possui exemplos executáveis e testes de capacidades/traps/memória/cancelamento; o comando /ola foi executado por jogador sintético dentro do mundo. Eventos WASM não implementam reflexão PHP nem a API completa do PocketMine.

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
