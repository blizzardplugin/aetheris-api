#!/usr/bin/env python3
"""UDP84: placa, caldeirão, cura e anzol em mundo temporário com reinício.

O contador de conclusão é acelerado apenas na fixture parada; a duração sorteada
de produção é conferida antes disso. Nenhum arquivo do operador é alterado.
"""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port
from mcpe_smoke import public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed, propose
from survival_systems_smoke import content, use, equip, pose, barrier, drain, entity_id
from gameplay_latency import update
from ecology_smoke import entity, mob_state, BASE_ID


def read_state(path):
    data = (path/'world/simulation.aesm').read_bytes()
    assert data[:4] == b'AESM'
    assert struct.unpack_from('>I', data, 8)[0] == len(data)-16
    assert zlib.crc32(data[:-4]) == struct.unpack('>I', data[-4:])[0]
    return json.loads(data[12:-4])


def write_state(path, state):
    payload = json.dumps(state, separators=(',', ':')).encode()
    data = b'AESM0013'+struct.pack('>I', len(payload))+payload
    (path/'world/simulation.aesm').write_bytes(data+struct.pack('>I', zlib.crc32(data)))


def sign_packet(pos, lines):
    def string(name, value):
        name, value = name.encode(), value.encode()
        return b'\x08'+struct.pack('<H', len(name))+name+struct.pack('<H', len(value))+value
    nbt = b'\x0a\x00\x00'+string('id', 'Sign')
    for i, line in enumerate(lines, 1):
        nbt += string(f'Text{i}', line)
    return b'\x32'+struct.pack('>iii', *pos)+nbt+b'\x00'


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-legacy-interactions-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', str(path/'world')).replace('../plugins/', str(ROOT/'plugins')+'/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config = config.replace('mob_spawning = true', 'mob_spawning = false').replace('daylight_cycle = true', 'daylight_cycle = false')
        survival = config.replace('[gameplay]', '[gameplay]\ngame_mode="survival"')
        process = client = None
        with (path/'server.log').open('w+') as log:
            def launch(settings):
                nonlocal process, client
                process = start(binary, settings, path, log)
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

            def operate(index, expected_level):
                held = equip(client, index)
                marker = len(client.records)
                use(client, 2, 4, 0, held)
                client.until(lambda: any(update(p, 2, 4, 0, 118) and p[-1] & 15 == expected_level for p in client.records[marker:]))
                barrier(client)

            try:
                launch(config)
                confirmed(client, (323, 1, 0))
                barrier(client)
                marker = len(client.records)
                use(client, 1, 3, 0, content(client)[0])
                client.until(lambda: any(update(p, 1, 4, 0, 63) for p in client.records[marker:]))
                lines = ['Aetheris', 'Brasil', '', 'Olá']
                marker = len(client.records)
                client.application(sign_packet((1, 4, 0), lines))
                client.until(lambda: any(p[:13] == b'\x32'+struct.pack('>iii', 1, 4, 0) and 'Olá'.encode() in p for p in client.records[marker:]))
                client.application(sign_packet((1, 4, 0), ['replay', '', '', '']))
                barrier(client)
                confirmed(client, (380, 1, 0))
                barrier(client)
                marker = len(client.records)
                use(client, 2, 3, 0, content(client)[0])
                client.until(lambda: any(update(p, 2, 4, 0, 118) for p in client.records[marker:]))
                for index, item in [(0, (322, 2, 0)), (9, (325, 1, 8)), (10, (374, 2, 0)),
                                    (11, (351, 2, 1)), (12, (299, 1, 0)), (13, (325, 1, 8)),
                                    (14, (438, 1, 5)), (15, (346, 1, 0)), (16, (325, 1, 0))]:
                    propose(client, item, slot=index)
                barrier(client)
                shutdown()
                state = read_state(path)
                assert state['signs'][0]['lines'] == lines
                state['time'] = 14000
                zombie = entity(0, 44, [3.5, 4., .5], 20, mob_state())
                zombie['effects'] = [dict(id=18, amplifier=0, ticks=72000)]
                state['entities'] = [zombie]
                write_state(path, state)
                launch(survival)
                client.until(lambda: any(p[0] == 0x0b and entity_id(p) == BASE_ID for p in client.records))
                equip(client, 0)
                client.application(b'\x21\x01'+struct.pack('>Q', BASE_ID))
                client.until(lambda: content(client)[0][:3] == (322, 1, 0))
                operate(9, 6)
                assert content(client)[9][:3] == (325, 1, 0)
                operate(16, 0)
                assert content(client)[16][:3] == (325, 1, 8)
                operate(16, 6)
                operate(10, 4)
                assert any(i[:3] == (373, 1, 0) for i in content(client))
                operate(11, 4)
                assert content(client)[11][:3] == (351, 1, 1)
                operate(12, 3)
                assert b'customColor' in content(client)[12][3]
                operate(13, 6)
                operate(12, 5)
                assert b'customColor' not in content(client)[12][3]
                operate(14, 0)  # Water and a splash potion cancel each other.
                shutdown()
                state = read_state(path)
                z = next(e for e in state['entities'] if e['id'] == BASE_ID)
                assert z['kind'] == 44 and 3000 <= z['mob']['cure_ticks'] <= 6000
                assert not any(e['id'] == 18 for e in z['effects'])
                z['mob']['cure_ticks'] = 2
                z['position'] = [5.5, 4., 5.5]
                # Static dropped item: actual collision, pull and item-specific wear.
                dropped = entity(1, 0, [.5, 4., 3.5], 5)
                dropped['item'].update(id=264, count=1)
                dropped['delay'] = 500
                state['entities'].append(dropped)
                write_state(path, state)
                launch(survival)
                client.until(lambda: any(p[0] == 0x0b and entity_id(p) == BASE_ID and struct.unpack_from('>I', p, 9)[0] == 15 for p in client.records))
                client.until(lambda: any(p[:11] == b'\x19'+struct.pack('>Q', BASE_ID)+b'\x01\x09' for p in client.records))
                pose(client, .5, 4., .5, 0, 20)
                equip(client, 15)
                marker = len(client.records)
                use(client, 0, 0, 0, content(client)[15], 255)
                client.until(lambda: any(p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == 77 for p in client.records[marker:]))
                drain(client, .35)
                marker = len(client.records)
                use(client, 0, 0, 0, content(client)[15], 255)
                client.until(lambda: content(client)[15][2] > 0)
                assert content(client)[15][:3] == (346, 1, 3), content(client)[15]
                client.until(lambda: any(p[:9] == b'\x23'+struct.pack('>Q', BASE_ID+1) for p in client.records[marker:]))
                expected = content(client)
                shutdown()
                state = read_state(path)
                assert next(e for e in state['entities'] if e['id'] == BASE_ID)['kind'] == 15
                assert state['signs'][0]['lines'] == lines
                assert not any(e['kind'] == 77 for e in state['entities'])
                assert state['players'][0]['experience'] == 0
                launch(survival)
                assert content(client) == expected
                shutdown()
                assert not (path/'world/pending.aetx').exists()
                return dict(result='PASS', native_sign_edit_and_replay_rejection='PASS',
                            cauldron_bucket_bottle_dye_leather_wash_and_mismatch='PASS',
                            weakness_apple_cure_timer_and_restart='PASS', actual_hook_collision_pull_and_wear='PASS',
                            inventory_and_world_restart='PASS', fixture='temporary world; final cure timer accelerated offline',
                            original_client_visuals='NOT VERIFIED')
            except Exception:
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
    print(json.dumps(run(parser.parse_args().binary.resolve()), ensure_ascii=False, indent=2))
