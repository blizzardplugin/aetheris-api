#!/usr/bin/env python3
"""Nether protocol-84, generated loot custody/restart and honest offline comparison."""
import argparse
import hashlib
import json
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import chunks, public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from containers_survival_smoke import (AIR, close_window, last_contents,
                                      last_inventory, open_window, slot)
from smoke import ROOT, free_port


def generate(cli, x, z, extra=(), expected=0):
    result = subprocess.run([str(cli), 'world', 'generate', '--generator', 'nether',
                             '--seed', '12345', '--chunk-x', str(x), '--chunk-z', str(z), *map(str, extra)],
                            capture_output=True, text=True, timeout=20)
    assert result.returncode == expected, (result.returncode, result.stdout, result.stderr)
    return json.loads(result.stdout) if result.stdout else None


def run(binary, cli):
    with tempfile.TemporaryDirectory(prefix='aetheris-nether-udp-') as directory:
        path = Path(directory)
        zero = generate(cli, 0, 0)
        assert zero['certified_vanilla_parity'] is False
        candidates = [c for f in zero['features']['nearby_fortresses'] for c in f['chests']
                      if any(max(abs(c[0]-s[0]), abs(c[2]-s[2])) <= 24 for s in f['blaze_spawners'])]
        assert candidates, 'fixed Aetheris seed fixture has no fortress chest'
        chest = candidates[0]
        cx, y, cz = chest
        exports = {}

        def column(x, z):
            pos = (x // 16, z // 16)
            if pos not in exports:
                target = path / f'generated-{pos[0]}-{pos[1]}.columns'
                generate(cli, *pos, ['--output-columns', target])
                exports[pos] = target.read_bytes()
            return exports[pos]

        def block(x, y, z):
            return column(x, z)[(x % 16 << 11) | (z % 16 << 7) | y]

        assert block(cx, y, cz) == 54
        spawn = next((cx + dx + .5, y, cz + dz + .5)
                     for dx, dz in [(1, 0), (-1, 0), (0, 1), (0, -1)]
                     if block(cx + dx, y, cz + dz) == block(cx + dx, y + 1, cz + dz) == 0
                     and block(cx + dx, y - 1, cz + dz) == 112)
        fixture = path / f'generated-{cx//16}-{cz//16}.columns'
        before = fixture.read_bytes()
        identical = generate(cli, cx//16, cz//16, ['--reference-columns', fixture])
        assert identical['comparison']['columns_equal'] and not identical['certified_vanilla_parity']
        mutated = bytearray(before)
        at = (cx % 16 << 11) | (cz % 16 << 7) | y
        mutated[at] = 0
        reference = path / 'different.columns'
        reference.write_bytes(mutated)
        different = generate(cli, cx//16, cz//16, ['--reference-columns', reference], expected=2)
        assert different['comparison']['blocks_different'] == 1
        assert different['comparison']['first_differences'][0]['position'] == chest
        generate(cli, cx//16, cz//16, ['--output-columns', fixture], expected=1)
        assert fixture.read_bytes() == before
        invalid = path / 'invalid.columns'
        invalid.write_bytes(b'invalid')
        generate(cli, 0, 0, ['--reference-columns', invalid], expected=1)
        generate(cli, 2**31-1, 0, expected=1)
        for x, z in [(-134217728, 134217727), (134217727, -134217728)]:
            extreme = generate(cli, x, z)
            assert sum(n for _, n in extreme['blocks']) == 32768

        root = ec.generate_private_key(ec.SECP384R1())
        original = (ROOT / 'config/nether.toml').read_text()
        original = original.replace('../data/world-nether', str(path / 'world'))
        original = original.replace('../plugins/', str(ROOT / 'plugins') + '/')
        original = original.replace('[gameplay]', '[gameplay]\nmob_spawning = false\nagriculture_random_tick_speed = 0')
        original = original.replace('spawn_on_surface = true', 'spawn_on_surface = false')
        original = original.replace('spawn = [0.5, 4.0, 0.5]', f'spawn = [{spawn[0]}, {spawn[1]}.0, {spawn[2]}]')
        original = original.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        loot = inventory_slot = loot_slot = None
        for phase in range(2):
            udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
            config = original.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
            process = client = None
            with (path / f'server-{phase}.log').open('w+') as log:
                try:
                    process = start(binary, config, path, log)
                    wait_ready(process, admin)
                    client = connect(udp, root, ack_interval=.02)
                    start_packet = next(p for p in client.records if p[0] == 9)
                    assert start_packet[5] == 1, 'StartGame dimension is not historical Nether=1'
                    terrain = chunks(client)
                    assert len(terrain) == 25
                    assert terrain[(cx//16, cz//16)][at] == 54
                    assert any(p[0] == 0x32 and b'MobSpawner' in p
                               and b'\x03\x08\x00EntityId' + struct.pack('<i', 43) in p
                               for p in client.records), 'generated blaze tile was not streamed'
                    for data in terrain.values():
                        assert not any(data[49152:65536]), 'Nether has solar light'
                        for x in range(16):
                            for z in range(16):
                                i = (x << 11) | (z << 7)
                                assert data[i] == data[i+127] == 7
                                assert data[81920+z*16+x] == 127
                    held = last_inventory(client)[0]
                    window = open_window(client, cx, y, cz, held, 0, 27)
                    contents = last_contents(client, window)
                    if phase == 0:
                        loot_slot = next(i for i, item in enumerate(contents) if item != AIR)
                        loot = contents[loot_slot]
                        inventory_slot = next(i for i, item in enumerate(last_inventory(client)) if i > 0 and item == AIR)
                        slot(client, window, loot_slot, AIR)
                        slot(client, 0, inventory_slot, loot)
                        client.until(lambda: last_contents(client, window)[loot_slot] == AIR
                                     and last_inventory(client)[inventory_slot] == loot)
                    else:
                        assert contents[loot_slot] == AIR, 'generated loot was regenerated on restart'
                        assert last_inventory(client)[inventory_slot] == loot, 'loot custody was lost on restart'
                    close_window(client, window)
                    client.close(); client = None
                    stop(process); process = None
                except Exception:
                    log.seek(0); print(log.read())
                    raise
                finally:
                    if client:
                        client.socket.close()
                    if process and process.poll() is None:
                        process.kill(); process.wait(timeout=5)
        return {'result': 'PASS', 'generator': 'nether-v1', 'seed': 12345,
                'protocol': 84, 'nether_dimension': 1, 'chunks_per_phase': 25,
                'chest': chest, 'taken_loot': loot, 'joint_inventory_chest_restart': 'PASS',
                'offline_equal_and_different_reference': 'PASS', 'no_output_overwrite': 'PASS',
                'columns_sha256': hashlib.sha256(before).hexdigest(),
                'original_mcpe_seed_equivalence': 'NOT IMPLEMENTED', 'original_ios': 'NOT VERIFIED'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/release/aetheris-server')
    parser.add_argument('--cli', type=Path, default=ROOT / 'target/release/aetheris-cli')
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve(), args.cli.resolve()), ensure_ascii=False, indent=2))
