#!/usr/bin/env python3
"""Ecologia por UDP 84 real e journal: fixture isolada, preparada com o processo parado.

Não valida renderização do iPhone nem pressupõe que uma fixture sintética seja vanilla.
"""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from survival_systems_smoke import drain

BASE_ID = (1 << 63) + 100


def item():
    return dict(id=0, count=0, data=0, name=[0]*32, enchantments=[0]*25)


def mob_state(**values):
    return dict(companion=None, fleece=None, anger=None, anger_ticks=0,
                fuse_ticks=0, tame_attempts=0, **values)


def entity(index, kind, at, health, state=None, motion=None):
    return dict(id=BASE_ID+index, kind=kind, position=at, motion=motion or [0.0]*3,
                health=health, age=0, item=item(), owner=0, owner_key=None,
                delay=0, hurt_ticks=0, effects=[], fire_ticks=0, flags=0,
                animal=None, armor=[item() for _ in range(4)], vehicle=None, mob=state)


def prepare(path):
    file = path/'world/chunk_0_0.aech'
    encoded = file.read_bytes()
    assert encoded[:8] == b'AECH0001' and len(encoded) == 83228
    assert zlib.crc32(encoded[24:]) == struct.unpack_from('<I', encoded, 20)[0]
    raw = bytearray(encoded[24:])

    def put(x, y, z, ident, metadata=0):
        index = (x << 11) | (z << 7) | y
        raw[index] = ident
        offset, shift = 32768+index//2, 4*(index % 2)
        raw[offset] = (raw[offset] & ~(15 << shift)) | (metadata << shift)

    for z in range(9):
        put(12, 4, z, 64)
        put(12, 5, z, 64, 8)
        for x in range(7, 12):
            put(x, 6, z, 5)
    for y in range(4, 7):
        put(7, y, 10, 20)
    for x in range(16):
        for z in range(16):
            raw[81920+z*16+x] = max(y for y in range(128) if raw[(x << 11) | (z << 7) | y])
            sky = 15
            for y in reversed(range(128)):
                index = (x << 11) | (z << 7) | y
                ident = raw[index]
                opacity = 0 if ident in (0, 20, 64) else 15
                sky = max(0, sky-opacity)
                offset, shift = 49152+index//2, 4*(index % 2)
                raw[offset] = (raw[offset] & ~(15 << shift)) | (sky << shift)
    file.write_bytes(encoded[:20]+struct.pack('<I', zlib.crc32(raw))+raw)
    file = path/'world/simulation.aesm'
    state = json.loads(file.read_bytes()[12:-4])
    family = dict(home=[12, 4, 0], food=12, wheat=0, growth_ticks=0,
                  breed_ticks=0, courtship_ticks=280, reputation=[])
    state['time'] = 14000
    state['entities'] = [
        entity(0, 38, [3.5, 4.0, 12.5], 40, mob_state(carried=[12, 1])),
        entity(1, 15, [13.5, 4.0, .5], 20, mob_state(villager=family)),
        entity(2, 15, [11.5, 4.0, 1.5], 20, mob_state(villager=family)),
        entity(3, 85, [5.5, 5.0, 10.5], 0, motion=[.02, 0.0, 0.0]),
    ]
    payload = json.dumps(state, separators=(',', ':')).encode()
    data = b'AESM0008'+struct.pack('>I', len(payload))+payload
    file.write_bytes(data+struct.pack('>I', zlib.crc32(data)))


def saved(path):
    data = (path/'world/simulation.aesm').read_bytes()
    assert data[:8] == b'AESM0008'
    assert struct.unpack_from('>I', data, 8)[0] == len(data)-16
    assert zlib.crc32(data[:-4]) == struct.unpack_from('>I', data, len(data)-4)[0]
    state = json.loads(data[12:-4])
    family = [e for e in state['entities'] if e['kind'] == 15]
    assert len(family) == 3
    assert sum(e['mob']['villager']['growth_ticks'] > 0 for e in family) == 1
    assert all(e['mob']['villager']['home'] is not None for e in family)
    assert all(e['kind'] != 85 for e in state['entities'])
    # O bloco único continua em alguma custódia válida após as decisões aleatórias.
    count = sum(e.get('mob', {}).get('carried') == [12, 1] for e in state['entities'] if e.get('mob'))
    count += sum(e['item']['count'] for e in state['entities'] if e['kind'] == 0 and e['item']['id'] == 12 and e['item']['data'] == 1)
    for file in (path/'world').glob('chunk_*.aech'):
        raw = file.read_bytes()[24:]
        count += sum(ident == 12 and ((raw[32768+i//2] >> (4*(i % 2))) & 15) == 1 for i, ident in enumerate(raw[:32768]))
    assert count == 1, ('custódia do bloco transportado', count)
    return state


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-ecology-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', (path/'world').as_posix()).replace('../plugins/', (ROOT/'plugins').as_posix()+'/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config = config.replace('mob_spawning = true', 'mob_spawning = false').replace('daylight_cycle = true', 'daylight_cycle = false')
        process = client = None
        with (path/'server.log').open('w+') as log:
            def launch():
                nonlocal process, client
                process = start(binary, config, path, log)
                wait_ready(process, admin)
                client = connect(udp, root, ack_interval=.02)

            def shutdown():
                nonlocal process, client
                if client:
                    client.close()
                    client = None
                if process:
                    stop(process)
                    process = None
            try:
                launch()
                shutdown()
                prepare(path)
                launch()
                expected = b'\x22'+struct.pack('>Q', BASE_ID)+b'\x30\x00\x0c\x11\x01\x7f'
                client.until(lambda: expected in client.records)
                client.until(lambda: any(p[0] == 0x15 and struct.unpack_from('>f', p, 13)[0] == 1.0 for p in client.records), seconds=12)
                client.until(lambda: any(p[0] == 0x22 and p[9:] == b'\x0e\x01\x7f' for p in client.records), seconds=20)
                drain(client, 1.0)
                status, metrics = http(admin, '/metrics')
                assert status == 200 and b'aetheris_plugin_errors_total 0\n' in metrics
                shutdown()
                before = saved(path)
                launch()
                drain(client, 1.0)
                shutdown()
                after = saved(path)
                assert {e['id'] for e in before['entities'] if e['kind'] == 15} == {e['id'] for e in after['entities'] if e['kind'] == 15}
                return dict(result='PASS', protocol=84, enderman_metadata='PASS', single_block_custody='PASS',
                            ghast_strength_one='PASS', village_birth='PASS', family_restart='PASS',
                            original_iphone_visuals='NOT VERIFIED')
            except Exception:
                state_file=path/'world/simulation.aesm'
                if state_file.exists():
                    observed=json.loads(state_file.read_bytes()[12:-4])
                    print(json.dumps({'family_diagnostic': [dict(id=e['id'],position=e['position'],state=e.get('mob')) for e in observed['entities'] if e['kind']==15]},ensure_ascii=False))
                log.seek(0)
                print(log.read())
                raise
            finally:
                if client:
                    client.socket.close()
                if process and process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), ensure_ascii=False, indent=2))
