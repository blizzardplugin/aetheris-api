#!/usr/bin/env python3
"""Equipamento/carga por UDP 84 real; dono é preparado somente na fixture parada."""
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
from catalog_smoke import confirmed, propose
from survival_systems_smoke import content, equip, use, stack, barrier, entity_id, action, close, move_item, drain
from mobs_smoke import interact


def open_equine(client, eid, slots):
    action(client, 11)
    marker = len(client.records)
    interact(client, eid)
    client.until(lambda: any(p[0] == 0x2a and p[2] == 12 for p in client.records[marker:]))
    packet = next(p for p in client.records[marker:] if p[0] == 0x2a and p[2] == 12)
    assert len(packet) == 25 and struct.unpack_from('>Q', packet, 17)[0] == eid
    assert struct.unpack_from('>H', packet, 3)[0] == slots
    window = packet[1]
    client.until(lambda: content(client, window) is not None)
    assert len(content(client, window)) == slots
    action(client, 12)
    return window


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-equine-equipment-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', (path/'world').as_posix()).replace('../plugins/', (ROOT/'plugins').as_posix()+'/')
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
                if client:
                    client.close()
                    client = None
                if process:
                    stop(process)
                    process = None
            def snapshot():
                raw = (path/'world/simulation.aesm').read_bytes()
                assert raw[:8] == b'AESM0007'
                return {e['id']: e for e in json.loads(raw[12:-4])['entities']}
            try:
                launch(config)
                animals = {}
                for kind, x in [(23, 1), (24, 3)]:
                    confirmed(client, (383, 1, kind))
                    marker = len(client.records)
                    use(client, x, 3, 1, stack(383, 1, kind))
                    client.until(lambda: any(p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == kind for p in client.records[marker:]))
                    animals[kind] = next(entity_id(p) for p in client.records[marker:] if p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == kind)
                for slot, item in [(9, (329, 1, 0)), (10, (419, 1, 0)), (11, (54, 1, 0)), (12, (264, 5, 0)), (13, (417, 1, 0))]:
                    propose(client, item, slot=slot)
                barrier(client)
                shutdown()
                # Fixture isolada: proprietário real da identidade assinada da conexão de preparo.
                players = list((path/'world/players').glob('*.aein'))
                assert len(players) == 1
                owner = list(bytes.fromhex(players[0].stem))
                raw = (path/'world/simulation.aesm').read_bytes()
                state = json.loads(raw[12:-4])
                for e in state['entities']:
                    if e['id'] in animals.values():
                        e['mob'] = {'companion': {'owner': owner, 'sitting': False, 'collar': 14, 'cat_type': 0}, 'fleece': None, 'anger': None, 'anger_ticks': 0, 'fuse_ticks': 0, 'tame_attempts': 0}
                payload = json.dumps(state, separators=(',', ':')).encode()
                raw = b'AESM0007'+struct.pack('>I', len(payload))+payload
                (path/'world/simulation.aesm').write_bytes(raw+struct.pack('>I', zlib.crc32(raw)))
                launch(survival)
                win = open_equine(client, animals[23], 2)
                move_item(client, 0, 9, win, 0, 1)
                move_item(client, 0, 10, win, 1, 1)
                assert content(client, win)[0][0] == 329 and content(client, win)[1][0] == 419
                client.until(lambda: any(p[:9] == b'\x22'+struct.pack('>Q', animals[23]) and p[9:] == b'\x50\x00\x00\x00\x06\x7f' for p in client.records))
                close(client, win)
                equip(client, 11)
                interact(client, animals[24])
                client.until(lambda: content(client)[11][0] == 0)
                win = open_equine(client, animals[24], 17)
                move_item(client, 0, 12, win, 16, 3)
                assert content(client)[12][1] == 2 and content(client, win)[16][:3] == (264, 3, 0)
                close(client, win)
                status, metrics = http(admin, '/metrics')
                assert status == 200 and b'aetheris_rate_limited_packets_total 0\n' in metrics
                shutdown()
                saved = snapshot()
                assert saved[animals[23]]['mob']['equipment']['armor']['id'] == 419
                assert saved[animals[24]]['mob']['equipment']['cargo'][14]['count'] == 3
                manifest, module = path/'veto.toml', path/'veto.wat'
                manifest.write_text('name="EquineTransferVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veta trocas"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                module.write_text('(module (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "on_load")) (func (export "on_enable") i32.const 6 i32.const 0 call $sub drop) (func (export "on_event") (param i32 i64) (result i32) i32.const 1) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))')
                launch(survival+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{module}"\n')
                win = open_equine(client, animals[23], 2)
                # Duas propostas balanceadas, ambas reais: o veto deve manter sela e mochila.
                client.application(b'\x2c'+bytes([win])+struct.pack('>HHH', 0, 65535, 0))
                from survival_systems_smoke import slot
                slot(client, 0, 9, stack(329))
                barrier(client)
                assert content(client, win)[0][0] == 329 and content(client)[9][0] == 0
                close(client, win)
                shutdown()
                after = snapshot()
                assert after[animals[23]]['mob']['equipment'] == saved[animals[23]]['mob']['equipment']
                assert after[animals[24]]['mob']['equipment'] == saved[animals[24]]['mob']['equipment']
            except Exception:
                log.flush()
                log.seek(0)
                print(log.read()[-12000:])
                raise
            finally:
                shutdown()
    return {'result': 'PASS', 'equine_equipment': ['entity_bound_window', 'saddle_and_armor_conserved_transfer', 'legacy_metadata_fields', 'donkey_15_cargo_slots', 'shared_inventory_entity_restart', 'wasm_transfer_veto', 'zero_rate_limits'], 'fixture_owner': 'prepared_offline_only_in_temporary_world', 'original_iphone_gui_and_metadata': 'NOT VERIFIED', 'metadata_indices_and_window_type': 'HISTORICAL_INFERENCE_NOT_ORIGINAL_CAPTURE'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()), indent=2))
