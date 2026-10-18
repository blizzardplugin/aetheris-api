#!/usr/bin/env python3
"""Portais pelo protocolo 84: ignição, custódia, pacote histórico, relogin e retorno.

Fixture AECH temporária, sem fontes do operador. Não certifica um cliente original.
"""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import time
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port
from mcpe_smoke import public, start, stop, wait_ready, chunks, chat
from inventory_crafting_smoke import connect
from catalog_smoke import propose, confirmed
from survival_systems_smoke import content, use, stack, barrier, pose
from agriculture_smoke import changed, saved_block


def pump(client, seconds):
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        client.receive()


def frame(root, active):
    file = root/'chunk_0_0.aech'
    data = file.read_bytes()
    assert data[:8] == b'AECH0001' and zlib.crc32(data[24:]) == struct.unpack_from('<I', data, 20)[0]
    raw = bytearray(data[24:])
    for x in range(1, 5):
        for y in range(3, 8):
            i = (x << 11) | (2 << 7) | y
            raw[i] = 49 if x in (1, 4) or y in (3, 7) else 90 if active else 0
            raw[32768+i//2] &= ~(15 << (4*(i % 2)))
    file.write_bytes(data[:20] + struct.pack('<I', zlib.crc32(raw)) + raw)


def run(binary):
    key = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-portals-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../plugins/', str(ROOT/'plugins')+'/').replace('mob_spawning = true', 'mob_spawning = false')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(key)+'"]')
        config = config.replace('packets_per_second = 100', 'packets_per_second = 1000')
        main = config.replace('../data/world', str(path/'world')).replace('[world]', '[world]\nportal_target="nether"')
        child = config.replace('../data/world', str(path/'nether')).replace('[world]', '[world]\ndimension="nether"\nportal_target="default"')
        (path/'nether.toml').write_text(child)
        (path/'aetheris.yml').write_text('worlds:\n  nether:\n    config: nether.toml\n')
        access = path/'world.administration'
        access.mkdir()
        (access/'access.json').write_text(json.dumps({'operators': ['clientebr']}))
        process = client = None
        with (path/'server.log').open('w+') as log:
            def launch():
                nonlocal process, client
                process = start(binary, main, path, log)
                wait_ready(process, admin)
                client = connect(udp, key, ack_interval=.02)
                client.until(lambda: content(client) is not None)
            def shutdown():
                nonlocal process, client
                if client:
                    client.close()
                    client = None
                if process:
                    stop(process)
                    process = None
            def travel(dimension, marker):
                client.until(lambda: b'\x02\0\0\0\x03' in client.records[marker:] and any(p[:2] == bytes([0x36, dimension]) for p in client.records[marker:]), seconds=20)
                packet = next(p for p in client.records[marker:] if p[0] == 0x36)
                assert len(packet) == 15 and packet[-1] == 0
                assert all(abs(v) < 30_000_000 for v in struct.unpack_from('>fff', packet, 2))
                assert not any(p[0] == 9 for p in client.records[marker:])
                client.until(lambda: content(client) is not None)
            try:
                launch()
                marker = len(client.records)
                client.application(chat('/worldload nether'))
                client.until(lambda: any(p[:2] == b'\x07\0' and b'Carregamento solicitado' in p for p in client.records[marker:]))
                pump(client, 1)
                shutdown()
                frame(path/'world', False)
                frame(path/'nether', True)
                launch()
                assert next(p for p in client.records if p[0] == 9)[5] == 0
                propose(client, (264, 9, 0), slot=9)
                barrier(client)
                confirmed(client, (259, 1, 0))
                marker = len(client.records)
                use(client, 2, 3, 2, stack(259))
                client.until(lambda: changed(client, marker, 2, 4, 2, 90))
                expected = content(client)
                pose(client, 2.5, 4, 0.5)
                barrier(client)
                marker = len(client.records)
                pose(client, 2.5, 4, 2.5)
                travel(1, marker)
                assert content(client) == expected
                nether_chunks = chunks(client)
                assert nether_chunks and all(not any(c[49152:65536]) for c in nether_chunks.values())
                # SpawnNether é apenas ACK: não regenera vida nem refaz a viagem.
                client.application(b'\x23'+bytes(8)+struct.pack('>iiiii', 14, 0, 0, 0, 0))
                pump(client, 1)
                assert sum(p[0] == 0x36 for p in client.records[marker:]) == 1
                shutdown()
                assert saved_block(path/'world', 2, 4, 2)[0] == 90
                launch()
                assert next(p for p in client.records if p[0] == 9)[5] == 1
                assert content(client) == expected
                marker = len(client.records)
                pump(client, 1)
                assert not any(p[0] == 0x36 for p in client.records[marker:])
                pose(client, 2.5, 4, 4.5)
                barrier(client)
                pump(client, 16)
                marker = len(client.records)
                pose(client, 2.5, 4, 2.5)
                travel(0, marker)
                assert content(client) == expected
                shutdown()
                for root in (path/'world', path/'nether'):
                    assert not (root/'pending.aetr').exists() and not (root/'incoming.aetr').exists()
                return {'result': 'PASS', 'protocol': 84, 'ignition': 'PASS', 'inventory_custody_both_directions': 'PASS', 'change_dimension_0x36_without_second_start_game': 'PASS', 'nether_zero_sunlight': 'PASS', 'restart_reconnect_in_destination': 'PASS', 'cooldown': 'PASS', 'original_iphone': 'NOT VERIFIED'}
            except Exception:
                log.flush()
                print((path/'server.log').read_text()[-20000:])
                raise
            finally:
                if client:
                    client.close()
                if process and process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), ensure_ascii=False, indent=2))
