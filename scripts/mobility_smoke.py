#!/usr/bin/env python3
"""Montaria nativa por UDP/protocolo 84: sela, controles, limites, saída e restart."""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed, propose
from survival_systems_smoke import content, equip, use, stack, barrier, entity_id, mob_position, drain, pose
from mobs_smoke import interact


def link(packet, eid, kind):
    return packet == b'\x24' + struct.pack('>QQB', eid, 0, kind)


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-mobility-') as directory:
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
            try:
                launch(config)
                confirmed(client, (383, 1, 12))
                marker = len(client.records)
                use(client, 1, 3, 1, stack(383, 1, 12))
                client.until(lambda: any(p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == 12 for p in client.records[marker:]))
                pig = next(entity_id(p) for p in client.records[marker:] if p[0] == 0x0b and struct.unpack_from('>I', p, 9)[0] == 12)
                for slot, item in [(9, (329, 1, 0)), (10, (398, 1, 0))]:
                    propose(client, item, slot=slot)
                barrier(client)
                shutdown()
                launch(survival)
                equip(client, 9)
                interact(client, pig)
                client.until(lambda: content(client)[9][0] == 0)
                equip(client, 10)
                marker = len(client.records)
                interact(client, pig)
                client.until(lambda: any(link(p, pig, 1) for p in client.records[marker:]))
                mounted_at = mob_position(client, pig)
                # Ambos os controles nativos são decodificados; posição é só intenção limitada.
                for _ in range(5):
                    client.application(b'\x33' + struct.pack('>ffB', 0.0, 1.0, 0))
                    drain(client, 0.1)
                client.until(lambda: mob_position(client, pig)[2] > mounted_at[2]+0.25)
                at = mob_position(client, pig)
                pose(client, 100.0, 80.0, 100.0)
                barrier(client)
                assert all(abs(a-b) < 3 for a, b in zip(mob_position(client, pig), at))
                # Sem novos controles, o servidor para após dez ticks.
                drain(client, 0.7)
                stopped = mob_position(client, pig)
                drain(client, 0.2)
                assert mob_position(client, pig) == stopped
                client.application(b'\x11')  # RiderJump vazio não concede salto ao porco.
                barrier(client)
                assert abs(mob_position(client, pig)[1]-stopped[1]) < 0.1
                marker = len(client.records)
                client.application(b'\x21\x03'+bytes(8))
                client.until(lambda: any(link(p, pig, 0) for p in client.records[marker:]))
                # Remonta e desconecta: ocupação antiga não pode sobreviver à sessão.
                client.mob_actor_position = stopped
                marker = len(client.records)
                interact(client, pig)
                client.until(lambda: any(link(p, pig, 1) for p in client.records[marker:]))
                drain(client, 0.8)
                client.close()
                client = connect(udp, root, ack_interval=0.05)
                equip(client, 10)
                marker = len(client.records)
                interact(client, pig)
                client.until(lambda: any(link(p, pig, 1) for p in client.records[marker:]))
                status, metrics = http(admin, '/metrics')
                assert status == 200
                metrics = metrics.decode()
                assert 'aetheris_rate_limited_packets_total 0\n' in metrics, [line for line in metrics.splitlines() if 'rate_limited_packets' in line]
                shutdown()
                data = (path/'world/simulation.aesm').read_bytes()
                assert data[:8] == b'AESM0007'
                saved = next(e for e in json.loads(data[12:-4])['entities'] if e['id'] == pig)
                assert saved['mob']['saddled'] is True
                assert not any(k in saved for k in ('rider', 'ride', 'input'))
                manifest = path/'move-veto.toml'
                manifest.write_text('name="RideMoveVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veta passos montados"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                module = path/'move-veto.wat'
                module.write_text('(module (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32))) (import "aetheris" "event_read" (func $read (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "on_load")) (func (export "on_enable") i32.const 4 i32.const 0 call $sub drop) (func (export "on_event") (param i32 i64) (result i32) i32.const 0 i32.const 12 call $read drop i32.const 4 f32.load f32.const 4.5 f32.gt) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))')
                launch(survival+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{module}"\n')
                marker = len(client.records)
                equip(client, 10)
                interact(client, pig)
                client.until(lambda: any(link(p, pig, 1) for p in client.records[marker:]))
                at = mob_position(client, pig)
                for _ in range(4):
                    client.application(b'\x33' + struct.pack('>ffB', 0.0, 1.0, 0))
                    drain(client, 0.1)
                assert mob_position(client, pig) == at
                shutdown()
            except Exception:
                log.flush()
                log.seek(0)
                print(log.read()[-12000:])
                raise
            finally:
                shutdown()
    return {'result': 'PASS', 'protocol_84_riding': ['saddle_survival_consumption', 'legacy_entity_link', 'player_input_control', 'teleport_forgery_rejected', 'input_expiration', 'rider_jump_bounded', 'leave_vehicle', 'disconnect_releases_seat', 'saddle_persists_restart', 'wasm_veto_reverts_vehicle_and_passenger'], 'rate_limited_packets': 0, 'original_client': 'NOT VERIFIED'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser()
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), indent=2))
