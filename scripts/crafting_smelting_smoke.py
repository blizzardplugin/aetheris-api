#!/usr/bin/env python3
"""Livro legado completo, crafting e XP de fundição pelo UDP, com reinício real."""
import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import socket
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port
from mcpe_smoke import public, start, stop, wait_ready
from inventory_crafting_smoke import connect, book_entries, CRAFTING_COUNT, FURNACE_COUNT
from survival_systems_smoke import (
    AIR, stack, raw, slot, barrier, content, equip, use, open_window, close,
    move_item, place, drain,
)


def total(items):
    out = Counter()
    for ident, count, data, _ in items:
        if ident: out[ident, data] += count
    return out


def do_craft(client, recipe, inputs, outputs=None):
    outputs = outputs or recipe['outputs']
    packet = b'\x30\x00' + struct.pack('>I', recipe['kind']) + recipe['uuid']
    packet += struct.pack('>I', len(inputs)) + b''.join(raw(stack(*i)) for i in inputs)
    packet += struct.pack('>I', len(outputs)) + b''.join(raw(stack(*i)) for i in outputs)
    marker = len(client.records); client.application(packet)
    client.until(lambda: any(p[:2] == b'\x2e\x00' for p in client.records[marker:]))
    return content(client)


def supply(client, ingredients):
    desired = [stack(*item) for item in ingredients] + [AIR] * (36 - len(ingredients))
    changed = [(index, item) for index, item in enumerate(desired) if content(client)[index] != item]
    for number, (index, item) in enumerate(changed, 1):
        slot(client, 0, index, item)
        if number % 8 == 0: drain(client, .08)
    barrier(client)
    assert content(client) == desired



def attribute(client, name):
    name = name.encode()
    matches = lambda p: p[0] == 0x1d and p[23:] == struct.pack('>H', len(name)) + name
    client.until(lambda: any(matches(p) for p in client.records))
    packet = next(p for p in reversed(client.records) if matches(p))
    return struct.unpack_from('>f', packet, 19)[0]


def saved_state(path):
    data = path.read_bytes()
    assert data[:8] in [f'AESM{version:04d}'.encode() for version in range(1, 12)]
    assert struct.unpack_from('>I', data, 8)[0] == len(data) - 16
    assert zlib.crc32(data[:-4]) == struct.unpack_from('>I', data, len(data)-4)[0]
    return json.loads(data[12:-4])


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-crafting-smelting-') as directory:
        path = Path(directory)
        config = (ROOT / 'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', (path / 'world').as_posix()).replace('../plugins/', (ROOT / 'plugins').as_posix() + '/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        client = process = None
        with (path / 'server.log').open('w+') as log:
            def launch(settings):
                nonlocal client, process
                process = start(binary, settings, path, log); wait_ready(process, admin)
                client = connect(udp, root)
            def shutdown():
                nonlocal client, process
                barrier(client); client.close(); client = None; stop(process); process = None
            try:
                launch(config)
                packet = next(p for p in client.records if p[0] == 0x2f)
                recipes, furnaces = book_entries(packet)
                assert len(recipes) == CRAFTING_COUNT and len(furnaces) == FURNACE_COUNT
                assert len({(i, d) for i, d, _ in furnaces}) == FURNACE_COUNT
                for fact in [(21, 0, (351, 1, 4)), (82, 0, (172, 1, 0)),
                             (98, 0, (98, 1, 2)), (349, 1, (350, 1, 1)),
                             (460, 1, (463, 1, 1))]: assert fact in furnaces
                assert (17, None, (263, 1, 1)) in furnaces
                assert (162, None, (263, 1, 1)) in furnaces
                cake = next(r for r in recipes if r['outputs'][0] == (354, 1, 0))
                assert cake['outputs'] == [(354, 1, 0), (325, 3, 0)]
                mixed = next(r for r in recipes if r['outputs'][0] == (58, 1, 0) and r['inputs'][0][2] == 65535)
                ingredients = [(5, 1, d) for d in range(4)]
                supply(client, ingredients)
                assert total(do_craft(client, mixed, ingredients)) == Counter({(58, 0): 1})
                # A real nearby crafting table grants the larger-grid context.
                place(client, 58, 2, 3, 2)
                use(client, 2, 4, 2, equip(client, 0)); barrier(client)
                supply(client, cake['inputs'])
                before = content(client)
                do_craft(client, cake, cake['inputs'], [(354, 1, 0), (325, 4, 0)])
                assert content(client) == before
                made = do_craft(client, cake, cake['inputs'])
                assert total(made) == Counter({(354, 0): 1, (325, 0): 3})
                assert sum(i[0] == 325 for i in made) == 3
                assert do_craft(client, cake, cake['inputs']) == made
                repair = next(r for r in recipes if r['outputs'][0] == (267, 1, 0) and r['inputs'] == [(267, 1, 65535)] * 2)
                damaged = [(267, 1, 200), (267, 1, 150)]
                supply(client, damaged)
                before = content(client)
                assert do_craft(client, repair, damaged, [(267, 1, 0)]) == before
                assert total(do_craft(client, repair, damaged, [(267, 1, 88)])) == Counter({(267, 88): 1})
                close(client, 0)
                place(client, 61, 3, 3, 2)
                supply(client, [(1, 1, 0), (14, 2, 0), (263, 1, 0)])
                # Enter survival before depositing: all following slots conserve real items.
                shutdown()
                survival = config.replace('[gameplay]', '[gameplay]\ngame_mode = "survival"')
                launch(survival)
                assert attribute(client, 'player.experience') == 0
                window = open_window(client, (3, 4, 2), 2, 3)
                move_item(client, 0, 1, window, 0, 2)
                move_item(client, 0, 2, window, 1, 1)
                client.until(lambda: content(client, window)[2] == stack(266), seconds=14)
                assert attribute(client, 'player.experience') == 0
                # Shut down with the second item cooking, then finish from persisted progress.
                drain(client, .4)
                progress = next(p for p in reversed(client.records) if p[:4] == bytes([0x2d, window, 0, 0]))
                assert 0 < struct.unpack_from('>H', progress, 4)[0] < 200
                close(client, window); shutdown()
                statefile = path / 'world/simulation.aesm'
                state = saved_state(statefile)
                assert state['players'][0]['experience'] == 0
                launch(survival)
                window = open_window(client, (3, 4, 2), 2, 3)
                client.until(lambda: content(client, window)[2] == stack(266, 2), seconds=14)
                move_item(client, window, 2, 0, 3, 1); barrier(client)
                assert abs(attribute(client, 'player.experience') - 1/7) < 1e-6
                # Duplicate final proposals grant no additional experience.
                slot(client, window, 2, stack(266)); slot(client, 0, 3, stack(266)); barrier(client)
                assert abs(attribute(client, 'player.experience') - 1/7) < 1e-6
                close(client, window); shutdown()
                state = saved_state(statefile); assert state['players'][0]['experience'] == 1
                # The optional WASM listener vetoes the entire output withdrawal.
                guard = path / 'furnace-guard.wat'
                guard.write_text('(module (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "on_load")) (func (export "on_enable") i32.const 6 i32.const 0 call $sub drop) (func (export "on_event") (param i32 i64) (result i32) i32.const 1) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))')
                manifest = path / 'furnace-guard.toml'
                manifest.write_text('name="FurnaceGuard"\nversion="1"\nauthor="Aetheris tests"\ndescription="Veto de coleta"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                guarded = survival + f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{guard}"\n'
                launch(guarded)
                window = open_window(client, (3, 4, 2), 2, 3)
                slot(client, window, 2, AIR); slot(client, 0, 3, stack(266, 2)); barrier(client)
                assert content(client, window)[2] == stack(266) and content(client)[3] == stack(266)
                assert abs(attribute(client, 'player.experience') - 1/7) < 1e-6
                close(client, window); shutdown()
                assert saved_state(statefile)['players'][0]['experience'] == 1
                launch(survival)
                window = open_window(client, (3, 4, 2), 2, 3)
                move_item(client, window, 2, 0, 3, 1); barrier(client)
                assert abs(attribute(client, 'player.experience') - 2/7) < 1e-6
                close(client, window); shutdown()
                final = saved_state(statefile); assert final['players'][0]['experience'] == 2
                launch(survival)
                assert content(client)[3] == stack(266, 2)
                assert abs(attribute(client, 'player.experience') - 2/7) < 1e-6
                window = open_window(client, (3, 4, 2), 2, 3)
                assert content(client, window)[2] == AIR
                close(client, window); shutdown()
                assert not (path / 'world/pending.aetx').exists()
                return dict(result='PASS', crafting_recipes=len(recipes), furnace_recipes=len(furnaces),
                            book_sha256=hashlib.sha256(packet).hexdigest(),
                            mixed_wood_and_cake_remainders='PASS', damage_derived_repair='PASS',
                            forged_output_and_material_replay='PASS', real_survival_smelting='PASS',
                            partial_extraction_xp_and_replay='PASS', wasm_veto_items_and_xp='PASS',
                            cooking_progress_and_items_xp_restart='PASS', original_ios='NOT VERIFIED')
            except Exception:
                log.seek(0); print(log.read())
                if client: print("disconnects:", [p[3:].decode(errors="replace") for p in client.records if p[0] == 5])
                raise
            finally:
                if client: client.socket.close()
                if process and process.poll() is None: process.kill(); process.wait(timeout=5)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()), ensure_ascii=False, indent=2))
