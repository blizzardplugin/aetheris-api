#!/usr/bin/env python3
"""Protocolo 84: domesticação, lã/tosa, journal e veto de consumo por WASM."""
import argparse
import json
import math
from pathlib import Path
import socket
import struct
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed, propose
from survival_systems_smoke import content, equip, use, stack, raw, barrier, entity_id, read, drain, mob_position, pose
# The actor walks 0.16 blocks per sample while a passive mob can keep moving.
# Budget for a conservative 0.08-block closing distance, capped at 512 samples.
WALK_STEP = 0.16
MIN_CLOSING_STEP = 0.08
MAX_WALK_STEPS = 512


def actor_position(client):
    if hasattr(client, 'mob_actor_position'):
        return client.mob_actor_position
    spawn = next(p for p in client.records if p[0] == 0x09)
    return struct.unpack_from('>fff', spawn, 34)


def interact(client, eid):
    # Approach a live target normally; do not teleport or change server movement limits.
    at = actor_position(client)
    drain(client, 0.15)
    x, _, z = mob_position(client, eid)
    distance = math.hypot(x-at[0], z-at[2])
    budget = min(MAX_WALK_STEPS, max(128, math.ceil(distance / MIN_CLOSING_STEP) + 32))
    for step_index in range(budget + 1):
        x, y, z = mob_position(client, eid)
        dx, dz = x-at[0], z-at[2]
        distance = math.hypot(dx, dz)
        if distance <= 1.8 and abs(y-at[1]) < 1.0:
            break
        if step_index == budget:
            raise AssertionError(
                f'Não alcançou a criatura {eid} após {budget} passos: '
                f'jogador={at}, criatura={(x, y, z)}, distância={distance:.3f}'
            )
        step = min(WALK_STEP, max(0.0, distance-1.5))
        proposed = (at[0]+dx/max(distance, 0.01)*step, at[1], at[2]+dz/max(distance, 0.01)*step)
        marker = len(client.records)
        pose(client, *proposed)
        drain(client, 0.06)
        corrections = [p for p in client.records[marker:] if len(p)==35 and p[:9]==b'\x10'+bytes(8)]
        if corrections:
            px, py, pz = struct.unpack_from('>fff', corrections[-1], 9)
            at = (px, py-1.62, pz)
        else:
            at = proposed
        client.mob_actor_position = at
    client.mob_actor_position = at
    client.application(b'\x21\x01'+struct.pack('>Q', eid))
    barrier(client)


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-mobs-') as directory:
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
                client = connect(udp, root, ack_interval=0.02)
            def shutdown():
                nonlocal process, client
                if client:
                    client.close()
                    client = None
                if process:
                    stop(process)
                    process = None
            def saved():
                data = (path/'world/simulation.aesm').read_bytes()
                assert data[:8] == b'AESM0007'
                return {e['id']: e for e in json.loads(data[12:-4])['entities']}
            try:
                launch(config)
                mobs = {}
                for kind, x in [(14, 2), (22, 3), (16, 4)]:
                    confirmed(client, (383, 1, kind))
                    mark = len(client.records)
                    use(client, x, 3, 1, stack(383, 1, kind))
                    client.until(lambda: any(p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == kind for p in client.records[mark:]))
                    mobs[kind] = next(entity_id(p) for p in client.records[mark:] if p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == kind)
                for slot, item in [(9,(359,1,0)), (10,(351,2,4)), (11,(352,64,0)), (12,(349,64,0)), (14,(351,2,1))]:
                    propose(client, item, slot=slot)
                barrier(client)
                shutdown()
                launch(survival)
                equip(client, 11)
                for _ in range(16):
                    interact(client, mobs[14])
                assert content(client)[11][1] < 64
                equip(client, 12)
                for _ in range(16):
                    interact(client, mobs[22])
                assert content(client)[12][1] < 64
                # Lobos selvagens agora caçam ovelhas: testa domesticação antes de introduzir a presa.
                # Preserva o comportamento do engine e evita uma fixture que depende de IA ausente.
                shutdown()
                launch(config)
                kind=13
                confirmed(client, (383, 1, kind))
                # Confirma a mão com o item recém-proposto; content() ainda pode conter o snapshot anterior.
                client.application(b'\x1b'+bytes(8)+raw(stack(383,1,kind))+bytes([9,0]))
                barrier(client)
                mark=len(client.records)
                at=actor_position(client)
                use(client,math.floor(at[0])+2,3,math.floor(at[2])+1,stack(383,1,kind))
                client.until(lambda: any(p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==kind for p in client.records[mark:]))
                mobs[kind]=next(entity_id(p) for p in client.records[mark:] if p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==kind)
                shutdown()
                launch(survival)
                equip(client, 10)
                interact(client, mobs[13])
                client.until(lambda: content(client)[10][:3] == (351, 1, 4))
                equip(client, 9)
                mark = len(client.records)
                interact(client, mobs[13])
                client.until(lambda: content(client)[9][:3] == (359, 1, 1))
                client.until(lambda: any(p[0] == 0x0d and read(p,9)[0][:3][::2] == (35,11) for p in client.records[mark:]))
                equip(client, 9)
                interact(client, mobs[16])
                client.until(lambda: content(client)[9][:3] == (359,1,2))
                metrics = http(admin, '/metrics')[1]
                assert b'aetheris_plugin_errors_total 0' in metrics
                assert b'aetheris_rate_limited_packets_total 0' in metrics
                shutdown()
                state = saved()
                for kind in [14,22]:
                    assert state[mobs[kind]]['mob']['companion']['owner'][0] == 1
                assert state[mobs[13]]['mob']['fleece']['color'] == 11
                assert state[mobs[16]]['kind'] == 11
                owner = state[mobs[14]]['mob']['companion']['owner']
                manifest = path/'veto.toml'
                manifest.write_text('name="MobVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veta consumo Animal"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                module = path/'veto.wat'
                module.write_text('(module (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32))) (import "aetheris" "event_read" (func $read (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "on_load")) (func (export "on_enable") i32.const 6 i32.const 0 call $sub drop) (func (export "on_event") (param i32 i64) (result i32) i32.const 0 i32.const 1024 call $read drop i32.const 0 i32.load8_u i32.const 12 i32.eq) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))')
                launch(survival+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{module}"\n')
                equip(client, 14)
                interact(client, mobs[13])
                assert content(client)[14][:3] == (351,2,1)
                shutdown()
                after = saved()
                assert after[mobs[13]]['mob']['fleece']['color'] == 11
                assert after[mobs[14]]['mob']['companion']['owner'] == owner
                return {'result':'PASS', 'protocol_84_interactions':'PASS', 'wool_color_and_physical_drop':'PASS', 'shears_durability':'PASS', 'wolves_and_cats_tamed':'PASS', 'mooshroom_conversion':'PASS', 'joint_inventory_and_species_restart':'PASS', 'wasm_consumption_veto':'PASS', 'iphone_visuals':'NOT VERIFIED', 'benchmark':'NOT MEASURED'}
            except Exception:
                if client:
                    print([p[1:].decode(errors="replace") for p in client.records if p[:1]==b"\x05"])
                if process and process.poll() is None:
                    try:
                        metrics = http(admin, '/metrics')[1].decode()
                        print('\n'.join(line for line in metrics.splitlines() if line.startswith(('aetheris_rate_', 'aetheris_packets_', 'aetheris_active_connections'))))
                    except (OSError, TimeoutError):
                        pass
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
