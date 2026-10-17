#!/usr/bin/env python3
"""Protocolo 84 real: boia, dono, captura, custos e reinício em fixture descartável."""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import start, stop, wait_ready, public
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed
from survival_systems_smoke import content, use, barrier, entity_id, equip, pose
from gameplay_latency import update


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-enchant-fishing-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', str(path/'world')).replace('../plugins/', str(ROOT/'plugins')+'/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config = config.replace('mob_spawning = true', 'mob_spawning = false')
        survival = config.replace('[gameplay]', '[gameplay]\ngame_mode="survival"')
        process = client = None
        with (path/'server.log').open('w+') as log:
            def launch(settings):
                nonlocal process, client
                process = start(binary, settings, path, log)
                wait_ready(process, admin)
                client = connect(udp, root, ack_interval=0.05)
            def shutdown():
                nonlocal process, client
                if client: client.close(); client = None
                if process: stop(process); process = None
            try:
                launch(config)
                confirmed(client, (325, 1, 8))
                marker = len(client.records); use(client, 2, 3, 2, (325, 1, 8, b''))
                client.until(lambda: any(update(p, 2, 4, 2, 8) for p in client.records[marker:]))
                confirmed(client, (346, 1, 0)); barrier(client)
                def cast():
                    marker = len(client.records); use(client, 0, 0, 0, content(client)[0], 255)
                    client.until(lambda: any(p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == 77 for p in client.records[marker:]))
                    return entity_id(next(p for p in client.records[marker:] if p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == 77))
                hook = cast()
                client.until(lambda: any(p[:9] == b'\x22'+struct.pack('>Q', hook) and len(p) == 19 and p[9] == 0xf1 and p[-1] == 0x7f for p in client.records))
                use(client, 0, 0, 0, content(client)[0], 255)
                client.until(lambda: any(p[:9] == b'\x0c'+struct.pack('>Q', hook) for p in client.records))
                hook = cast(); shutdown()
                # Only this stopped, temporary world is modified: give its rod Luck III/Lure III
                # then cast and wait for a real bite through the UDP runtime.
                file = next((path/'world/players').glob('*.aein'))
                raw = file.read_bytes(); assert raw[:8] in (b'AEIN0001', b'AEIN0002')
                assert zlib.crc32(raw[:-4]) == struct.unpack('>I', raw[-4:])[0]
                out = bytearray(b'AEIN0003'+raw[8:25]); levels = bytearray(25); levels[23] = levels[24] = 3
                for slot in range(40): out.extend(raw[25+slot*5:30+slot*5]); out.extend(levels if slot == 0 else bytes(25))
                out.extend(raw[225:235]); out.append(int(raw[:8] == b'AEIN0002'))
                if raw[:8] == b'AEIN0002': out.extend(raw[235:241])
                out.extend(struct.pack('>I', zlib.crc32(out))); file.write_bytes(out)
                statefile = path/'world/simulation.aesm'; data = statefile.read_bytes()
                assert data[:7] == b'AESM000' and data[7] in b'12345678' and zlib.crc32(data[:-4]) == struct.unpack('>I', data[-4:])[0]
                state = json.loads(data[12:-4])
                state['entities'] = [e for e in state['entities'] if e['kind'] != 77]
                payload = json.dumps(state, separators=(',', ':')).encode(); out = b'AESM0008'+struct.pack('>I', len(payload))+payload
                statefile.write_bytes(out+struct.pack('>I', zlib.crc32(out)))
                launch(survival); rod = equip(client, 0); assert b'ench' in rod[3]
                pose(client, .5, 4, .5, -45, 25); barrier(client)
                hook = cast()
                client.until(lambda: any(p[:10] == b'\x18'+struct.pack('>Q', hook)+bytes([13]) for p in client.records), seconds=35)
                before_quantity = sum(i[1] for i in content(client))
                use(client, 0, 0, 0, rod, 255)
                client.until(lambda: content(client)[0][2] == 1 and sum(i[1] for i in content(client)) > before_quantity)
                client.until(lambda: any(p[:9] == b'\x0c'+struct.pack('>Q', hook) for p in client.records))
                expected = content(client); shutdown(); launch(survival); assert content(client) == expected
                shutdown(); state = json.loads(statefile.read_bytes()[12:-4])
                assert not any(e['id'] == hook for e in state['entities'])
                assert 1 <= state['players'][0]['experience'] <= 6
                assert not (path/'world/pending.aetx').exists()
                return {'result': 'PASS', 'legacy_hook_77_and_owner_metadata': 'PASS', 'cast_retrieve_and_real_lure_bite': 'PASS', 'actual_udp_catch_rod_wear_loot_xp_and_restart': 'PASS', 'fixture': 'stopped temporary world only', 'iphone_visuals': 'NOT VERIFIED'}
            except Exception:
                log.seek(0); print(log.read()); raise
            finally:
                if client: client.socket.close()
                if process and process.poll() is None: process.kill(); process.wait(timeout=5)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()), ensure_ascii=False, indent=2))
