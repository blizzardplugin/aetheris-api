#!/usr/bin/env python3
"""Cliente UDP 84: lava real, inventário de vagão, barco/links/input e restart.
Não certifica a interface/renderização do aplicativo MCPE original.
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
from mcpe_smoke import start, stop, wait_ready, public
from inventory_crafting_smoke import connect
from catalog_smoke import propose
from survival_systems_smoke import content, equip, use, barrier, move_item, close, drain, pose
from agriculture_smoke import changed


def entity(records, kind):
    return next((struct.unpack_from('>Q', p, 1)[0] for p in records
                 if len(p) == 52 and p[0] == 0x0b and struct.unpack_from('>i', p, 9)[0] == kind), None)


def snapshot(world):
    data = (world/'simulation.aesm').read_bytes()
    assert data[:8] == b'AESM0005'
    assert struct.unpack_from('>I', data, 8)[0] == len(data)-16
    assert zlib.crc32(data[:-4]) == struct.unpack_from('>I', data, len(data)-4)[0]
    return json.loads(data[12:-4])


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-mechanics-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', (path/'world').as_posix()).replace('../plugins/', (ROOT/'plugins').as_posix()+'/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config = config.replace('view_distance = 2', 'view_distance = 1').replace('mob_spawning = true', 'mob_spawning = false')
        process = client = None
        with (path/'server.log').open('w+') as log:
            def launch():
                nonlocal process, client
                process = start(binary, config, path, log)
                wait_ready(process, admin)
                client = connect(udp, root)

            def shutdown():
                nonlocal process, client
                if client:
                    client.close()
                    client = None
                if process:
                    stop(process)
                    process = None

            def interact(target, action=1):
                client.application(b'\x21'+bytes([action])+struct.pack('>Q', target))

            def open_cart(target):
                marker = len(client.records)
                interact(target)
                client.until(lambda: any(p[0] == 0x2a for p in client.records[marker:]))
                packet = next(p for p in client.records[marker:] if p[0] == 0x2a)
                assert packet[2] == 0 and struct.unpack_from('>H', packet, 3)[0] == 27
                assert struct.unpack_from('>Q', packet, len(packet)-8)[0] == target
                window = packet[1]
                client.until(lambda: content(client, window) is not None)
                return window

            try:
                launch()
                for index, value in [(9, (66, 4, 0)), (10, (342, 1, 0)), (11, (264, 3, 0)),
                                     (12, (333, 1, 4)), (13, (325, 1, 8)), (14, (325, 1, 10))]:
                    propose(client, value, slot=index)
                    barrier(client)
                # Lava runs on its own clock; this is real block output, not a command response.
                marker = len(client.records)
                use(client, -2, 3, -2, equip(client, 14))
                client.until(lambda: changed(client, marker, -2, 4, -2, 10, 0))
                client.until(lambda: any(p[0] == 0x13 and p[9] == 4 and p[10] == 10
                                        and (p[11] & 15) == 2 for p in client.records[marker:]))
                held = equip(client, 9)
                marker = len(client.records)
                use(client, 2, 3, 2, held)
                client.until(lambda: changed(client, marker, 2, 4, 2, 66))
                marker = len(client.records)
                use(client, 2, 4, 2, equip(client, 10))
                client.until(lambda: entity(client.records[marker:], 98) is not None)
                cart = entity(client.records[marker:], 98)
                window = open_cart(cart)
                move_item(client, 0, 11, window, 0, 3)
                barrier(client)
                assert content(client, window)[0][:3] == (264, 3, 0)
                close(client, window)
                # Boat uses historical link and metadata packets and server-authoritative input.
                marker = len(client.records)
                use(client, 0, 3, 3, equip(client, 13))
                client.until(lambda: changed(client, marker, 0, 4, 3, 8, 0))
                marker = len(client.records)
                use(client, 0, 4, 3, equip(client, 12))
                client.until(lambda: entity(client.records[marker:], 90) is not None)
                boat = entity(client.records[marker:], 90)
                client.until(lambda: any(p == b'\x22'+struct.pack('>Q', boat)+bytes([20, 4, 0x7f]) for p in client.records[marker:]))
                marker = len(client.records)
                interact(boat)
                client.until(lambda: b'\x24'+struct.pack('>QQB', boat, 0, 1) in client.records[marker:])
                pose(client, 0.5, 4, 3.5, yaw=0)
                client.application(b'\x33'+struct.pack('>ffB', 0, 1, 0))
                client.until(lambda: any(p[0] == 0x0f and len(p) == 24 and struct.unpack_from('>Q', p, 1)[0] == boat for p in client.records[marker:]))
                marker = len(client.records)
                interact(boat, 3)
                client.until(lambda: b'\x24'+struct.pack('>QQB', boat, 0, 0) in client.records[marker:])
                assert b'aetheris_plugin_errors_total 0' in http(admin, '/metrics')[1]
                shutdown()
                state = snapshot(path/'world')
                assert next(e for e in state['entities'] if e['id'] == cart)['vehicle']['items'][0]['count'] == 3
                assert next(e for e in state['entities'] if e['id'] == boat)['item']['data'] == 4
                assert not (path/'world/pending.aetx').exists()
                launch()
                client.until(lambda: entity(client.records, 98) == cart)
                window = open_cart(cart)
                assert content(client, window)[0][:3] == (264, 3, 0)
                move_item(client, window, 0, 0, 11, 3)
                barrier(client)
                assert content(client)[11][:3] == (264, 3, 0)
                close(client, window)
                shutdown()
                return {'result': 'PASS', 'protocol': 84, 'lava_flow': 'PASS',
                        'cart_real_eid_window_and_transfer': 'PASS', 'boat_variant_link_input_leave': 'PASS',
                        'vehicle_and_inventory_joint_restart': 'PASS', 'retail_iphone': 'NOT VERIFIED'}
            except Exception:
                log.flush()
                log.seek(0)
                print(log.read()[-16000:])
                raise
            finally:
                shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()), indent=2))
