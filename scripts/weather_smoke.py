#!/usr/bin/env python3
"""Clima por UDP/protocolo 84: comandos reais, agricultura, raios, ciclo e retomada.

Cliente sintético; não certifica o cliente iPhone original.
"""
import argparse
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import tempfile
import time
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import public, wait_ready, chat
from inventory_crafting_smoke import connect
from catalog_smoke import propose
from survival_systems_smoke import equip, use, barrier
from agriculture_smoke import changed


def weather_events(records):
    return [struct.unpack_from('>H', p, 1)[0] for p in records if len(p) == 19 and p[0] == 0x16 and 3001 <= struct.unpack_from('>H', p, 1)[0] <= 3004]


def snapshot(path):
    data = (path/'world/simulation.aesm').read_bytes()
    assert data[:8] in (b'AESM0003', b'AESM0004', b'AESM0005', b'AESM0008')
    assert struct.unpack_from('>I', data, 8)[0] == len(data)-16
    assert zlib.crc32(data[:-4]) == struct.unpack_from('>I', data, len(data)-4)[0]
    return json.loads(data[12:-4])


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-weather-') as folder:
        path = Path(folder)
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('../data/world', (path/'world').as_posix()).replace('../plugins/', (ROOT/'plugins').as_posix()+'/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config = config.replace('[gameplay]', '[gameplay]\nagriculture_random_tick_speed=4096').replace('mob_spawning = true', 'mob_spawning = false').replace('daylight_cycle = true', 'daylight_cycle = false')
        weather = '\n[gameplay.weather]\ncycle=false\nmin_duration_seconds=1\nmax_duration_seconds=1\nstorm_chance_percent=100\nlightning_interval_seconds=1\n'
        config += weather
        process = client = None
        env = os.environ.copy()
        for name in ['AETHERIS_UDP_BIND', 'AETHERIS_ADMIN_BIND', 'AETHERIS_WORLD_PATH', 'AETHERIS_ADMIN_TOKEN']:
            env.pop(name, None)
        env['RUST_LOG'] = 'info'
        with (path/'server.log').open('w+') as log:
            def launch(text):
                nonlocal process, client
                (path/'server.toml').write_text(text)
                process = subprocess.Popen([str(binary), '--config', str(path/'server.toml')], stdin=subprocess.PIPE, stdout=log, stderr=log, env=env, cwd=ROOT, text=True)
                wait_ready(process, admin)
                client = connect(udp, root)
            def shutdown():
                nonlocal process, client
                if client:
                    client.socket.close(); client = None
                if process:
                    process.send_signal(signal.SIGTERM)
                    assert process.wait(timeout=15) == 0
                    process.stdin.close(); process = None
            def command(line, expected):
                time.sleep(.55)
                marker = len(client.records)
                client.application(chat('/'+line))
                client.until(lambda: any(expected in p[4:].decode() for p in client.records[marker:] if p[:2] == b'\x07\x00'))
                return marker
            try:
                launch(config)
                client.until(lambda: 3003 in weather_events(client.records) and 3004 in weather_events(client.records))
                marker = command('weather rain 60', 'Sem permissão')
                assert 3001 not in weather_events(client.records[marker:])
                process.stdin.write('op ClienteBR\n'); process.stdin.flush()
                marker = command('weather rain 60', 'Clima atualizado')
                client.until(lambda: weather_events(client.records[marker:])[-2:] == [3001, 3004])
                propose(client, (290, 1, 0), slot=9); barrier(client)
                held = equip(client, 9); marker = len(client.records); use(client, 2, 3, 2, held); barrier(client)
                client.until(lambda: changed(client, marker, 2, 3, 2, 60, 7))
                marker = command('weather storm 60', 'Clima atualizado')
                client.until(lambda: 3002 in weather_events(client.records[marker:]))
                client.until(lambda: any(p[0] == 0x0b and p[9:13] == struct.pack('>I', 93) for p in client.records[marker:]), seconds=10)
                flash = next(p for p in client.records[marker:] if p[0] == 0x0b and p[9:13] == struct.pack('>I', 93))
                eid = flash[1:9]
                client.until(lambda: any(len(p) == 21 and p[0] == 0x15 and p[-4:] == bytes(4) for p in client.records[marker:]))
                client.until(lambda: b'\x0c'+eid in client.records[marker:])
                marker = command('weather clear 60', 'Clima atualizado')
                client.until(lambda: weather_events(client.records[marker:])[-2:] == [3003, 3004])
                marker = command('weather thunder 60', 'Clima atualizado')
                client.until(lambda: weather_events(client.records[marker:])[-2:] == [3003, 3002])
                command('weather storm 60', 'Clima atualizado')
                shutdown()
                saved = snapshot(path)
                assert saved['weather'] == {'kind': 2, 'remaining_ticks': 1200}
                assert not (path/'world/pending.aetx').exists()
                launch(config)
                client.until(lambda: 3001 in weather_events(client.records) and 3002 in weather_events(client.records))
                command('weather query', 'storm; 1200 ticks; cycle=false')
                # Veto real do novo evento: ator zero, payload de 15 bytes, mesmo mundo.
                shutdown()
                manifest = path/'weather-veto.toml'
                manifest.write_text('name="WeatherVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veto climático"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                module = path/'weather-veto.wat'
                module.write_text('(module (import "aetheris" "subscribe_event" (func $s(param i32 i32)(result i32))) (import "aetheris" "event_read" (func $r(param i32 i32)(result i32))) (memory(export "memory")1) (func(export "on_load")) (func(export "on_enable")i32.const 9 i32.const 0 call $s drop) (func(export "on_disable")) (func(export "on_unload")) (func(export "on_error")) (func(export "on_event")(param $kind i32)(param $actor i64)(result i32) local.get $actor i64.eqz i32.eqz if unreachable end i32.const 0 i32.const 15 call $r i32.const 15 i32.ne if unreachable end i32.const 9 i32.load8_u i32.eqz))')
                guarded = config+'\n[[plugins]]\nmanifest="'+str(manifest)+'"\nmodule="'+str(module)+'"\n'
                launch(guarded)
                marker = command('weather clear 60', 'cancelada por plugin')
                assert 3003 not in weather_events(client.records[marker:])
                command('weather query', 'storm; 1200 ticks; cycle=false')
                assert b'aetheris_plugin_errors_total 0' in http(admin, '/metrics')[1]
                shutdown()
                # Retoma o mesmo estado; um segundo restante força a primeira transição natural.
                natural = config.replace('cycle=false', 'cycle=true')
                launch(natural)
                command('weather clear 1', 'Clima atualizado')
                marker = len(client.records)
                client.until(lambda: 3001 in weather_events(client.records[marker:]) and 3002 in weather_events(client.records[marker:]), seconds=5)
                marker = len(client.records)
                client.until(lambda: 3003 in weather_events(client.records[marker:]) and 3004 in weather_events(client.records[marker:]), seconds=5)
                shutdown()
                return {'result': 'PASS', 'protocol': 84, 'legacy_weather_packets': 'PASS', 'permissions': 'PASS', 'rain_hydrates_real_farmland': 'PASS', 'four_states': 'PASS', 'finite_lightning_entity_and_sound': 'PASS', 'journal_restart_and_join_sync': 'PASS', 'wasm_weather_veto': 'PASS', 'natural_storm_clear_cycle': 'PASS', 'original_iphone': 'NOT VERIFIED'}
            except Exception:
                log.seek(0); print(log.read()); raise
            finally:
                if client: client.socket.close()
                if process and process.poll() is None:
                    process.kill(); process.wait(timeout=5)
                if process and process.stdin: process.stdin.close()


if __name__ == '__main__':
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    a = p.parse_args()
    print(json.dumps(run(a.binary.resolve()), ensure_ascii=False, indent=2))
