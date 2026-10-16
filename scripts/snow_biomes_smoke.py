#!/usr/bin/env python3
"""Neve/biomas por UDP 84: dados reais de chunk, cultivo, ferramentas, veto WASM e restart.

A fixture usa AECH0001 validado e modifica apenas o mundo temporário, com servidor parado.
Não certifica o visual/áudio do cliente original.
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
from mcpe_smoke import public, wait_ready, chat, chunks
from inventory_crafting_smoke import connect
from catalog_smoke import propose
from survival_systems_smoke import content, equip, use, barrier
from agriculture_smoke import changed, saved_block
from gameplay_latency import update


def fixture(path):
    file = path/'world/chunk_0_0.aech'
    data = file.read_bytes()
    assert len(data) == 83228 and data[:8] == b'AECH0001'
    assert zlib.crc32(data[24:]) == struct.unpack_from('<I', data, 20)[0]
    raw = bytearray(data[24:])
    def put(x,y,z,ident,metadata=0):
        i=(x<<11)|(z<<7)|y;raw[i]=ident
        at=32768+i//2;shift=4*(i%2);raw[at]=(raw[at]&~(15<<shift))|(metadata<<shift)
    for x in range(16):
        for z in range(16):
            # ID no byte alto e RGB sem interpretação por heurística de cor.
            raw[82176+(z*16+x)*4] = 12 if x<5 else 2 if x<10 else 1
    for x in (1,7,11):put(x,3,13,60);put(x,4,13,59)
    put(4,3,3,9)
    put(3,8,3,1);put(0,8,0,20)  # teto de teste + spawn protegido de camadas altas
    for x in range(16):
        for z in range(16):
            raw[81920+z*16+x]=max(y for y in range(128) if raw[(x<<11)|(z<<7)|y])
            sky=15
            for y in reversed(range(128)):
                i=(x<<11)|(z<<7)|y;ident=raw[i]
                opacity=0 if ident in (0,20,59,78) else 2 if ident in (8,9,79) else 15
                sky=max(0,sky-opacity);at=49152+i//2;shift=4*(i%2)
                raw[at]=(raw[at]&~(15<<shift))|(sky<<shift)
    header=data[:20]+struct.pack('<I',zlib.crc32(raw))
    file.write_bytes(header+raw)


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);admin=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-snow-biomes-') as folder:
        path=Path(folder);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace('packets_per_second = 100','packets_per_second = 1000').replace('view_distance = 2','view_distance = 1').replace('mob_spawning = true','mob_spawning = false').replace('daylight_cycle = true','daylight_cycle = false')
        config=config.replace('[gameplay]','[gameplay]\nagriculture_random_tick_speed=4096')
        config+='\n[gameplay.weather]\ncycle=false\nsurface_random_tick_speed=16\nsnow_max_layers=3\nlightning_interval_seconds=0\n'
        manifest=path/'snow-veto.toml';manifest.write_text('name="SnowVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veto de neve por região"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
        module=path/'snow-veto.wat'
        module.write_text('(module (import "aetheris" "subscribe_event" (func $s(param i32 i32)(result i32))) (import "aetheris" "event_read" (func $r(param i32 i32)(result i32))) (memory(export "memory")1) (func(export "on_load")) (func(export "on_enable")i32.const 8 i32.const 0 call $s drop) (func(export "on_disable")) (func(export "on_unload")) (func(export "on_error")) (func(export "on_event")(param i32 i64)(result i32) i32.const 0 i32.const 4096 call $r drop i32.const 0 i32.load8_u i32.const 10 i32.eq i32.const 3 i32.load i32.const 2 i32.eq i32.and i32.const 11 i32.load i32.const 2 i32.eq i32.and))')
        config+='\n[[plugins]]\nmanifest="'+str(manifest)+'"\nmodule="'+str(module)+'"\n'
        process=client=None;env=os.environ.copy()
        for n in ['AETHERIS_UDP_BIND','AETHERIS_ADMIN_BIND','AETHERIS_WORLD_PATH','AETHERIS_ADMIN_TOKEN']:env.pop(n,None)
        env['RUST_LOG']='info'
        with (path/'server.log').open('w+') as log:
            def launch(join=True):
                nonlocal process,client
                (path/'server.toml').write_text(config)
                process=subprocess.Popen([str(binary),'--config',str(path/'server.toml')],stdin=subprocess.PIPE,stdout=log,stderr=log,env=env,cwd=ROOT,text=True)
                wait_ready(process,admin)
                if join:client=connect(udp,root)
            def shutdown():
                nonlocal process,client
                if client:client.socket.close();client=None
                if process:
                    process.send_signal(signal.SIGTERM);assert process.wait(timeout=15)==0
                    process.stdin.close();process=None
            def command(line,expected):
                deadline=time.monotonic()+.55
                while time.monotonic()<deadline:client.receive()
                marker=len(client.records);client.application(chat('/'+line))
                client.until(lambda:any(expected in p[4:].decode() for p in client.records[marker:] if p[:2]==b'\x07\x00'))
            try:
                launch(False)
                deadline=time.monotonic()+10
                while not (path/'world/chunk_0_0.aech').exists():
                    assert time.monotonic()<deadline;time.sleep(.05)
                shutdown();fixture(path);initial_fixture=(path/'world/chunk_0_0.aech').read_bytes();launch()
                terrain=chunks(client)[(0,0)]
                for x,ident in [(1,12),(7,2),(11,1)]:assert terrain[82176+(13*16+x)*4]==ident
                process.stdin.write('op ClienteBR\n');process.stdin.flush()
                command('weather rain 600','Clima atualizado')
                client.until(lambda:changed(client,0,2,4,1,78,2),seconds=15)
                client.until(lambda:changed(client,0,4,3,3,79),seconds=15)
                client.until(lambda:changed(client,0,11,3,13,60,7),seconds=15)
                assert not changed(client,0,7,3,13,60,7), 'deserto foi hidratado pela chuva'
                assert not changed(client,0,1,3,13,60,7), 'neve foi tratada como chuva líquida'
                assert not changed(client,0,7,4,7,78), 'neve no deserto'
                assert not changed(client,0,3,4,3,78), 'neve atravessou teto'
                assert not changed(client,0,2,4,2,78), 'veto WASM de deposição ignorado'
                for index,value in [(9,(78,8,0)),(10,(256,1,0)),(11,(257,1,0)),(12,(89,1,0))]:propose(client,value,slot=index);barrier(client)
                command('gamemode 0','Gamemode = 0')
                held=equip(client,9);marker=len(client.records);use(client,2,4,1,held);barrier(client)
                client.until(lambda:changed(client,marker,2,4,1,78,3));assert content(client)[9][:3]==(78,7,0)
                # Tentativa manual na região protegida não consome neve.
                held=equip(client,9);use(client,2,3,2,held);barrier(client);assert content(client)[9][:3]==(78,7,0)
                equip(client,10);client.application(b'\x20'+bytes(8)+struct.pack('>iiiii',0,2,4,1,1));barrier(client)
                deadline=time.monotonic()+.3
                while time.monotonic()<deadline:client.receive()
                marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',2,1,4))
                client.until(lambda:changed(client,marker,2,4,1,0))
                client.until(lambda:any(p[0]==0x0d and p[9:11]==struct.pack('>H',332) for p in client.records[marker:]))
                barrier(client);assert content(client)[10][:3]==(256,1,1)
                command('tp 2.5 5 1.5','Teleporte realizado')
                client.until(lambda:any(i[0]==332 and i[1]>=1 for i in content(client)),seconds=5)
                # Glowstone real, colocado pelo cliente, impede a redeposição e derrete neve vizinha.
                held=equip(client,12);marker=len(client.records);use(client,3,3,5,held);barrier(client)
                client.until(lambda:changed(client,marker,3,4,5,89))
                client.until(lambda:changed(client,marker,2,4,5,0),seconds=10)
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                shutdown()
                assert saved_block(path/'world',2,4,2)==(0,0)
                assert saved_block(path/'world',7,3,13)==(60,0)
                assert saved_block(path/'world',1,3,13)==(60,0)
                assert saved_block(path/'world',4,3,3)==(79,0)
                assert not (path/'world/pending.aetx').exists()
                launch();terrain=chunks(client)[(0,0)]
                assert terrain[82176+(13*16+1)*4]==12 and terrain[(4<<11)|(3<<7)|3]==79
                assert content(client)[9][:3]==(78,7,0) and content(client)[10][:3]==(256,1,1)
                assert any(i[0]==332 and i[1]>=1 for i in content(client))
                shutdown()
                # Também exercita os padrões de produção, sem a aceleração/cota maior da fixture.
                default_world=path/'default-world';default_world.mkdir();(default_world/'chunk_0_0.aech').write_bytes(initial_fixture)
                previous=config
                config=config.replace(str(path/'world'),str(default_world)).replace('surface_random_tick_speed=16','surface_random_tick_speed=1').replace('snow_max_layers=3','snow_max_layers=1').replace('packets_per_second = 1000','packets_per_second = 100')
                launch();process.stdin.write('weather rain 600\n');process.stdin.flush()
                client.until(lambda:any(len(p)==12 and p[0]==0x13 and p[-2]==78 for p in client.records if len(p)>=3),seconds=25)
                deadline=time.monotonic()+2
                while time.monotonic()<deadline:client.receive()
                assert json.loads(http(admin,'/api/v1/status')[1])['players_online']==1
                shutdown();config=previous
                # Instalação limpa do novo gerador: os mundos flat da fixture anterior ficam intactos.
                config=config.replace(str(path/'world'),str(path/'climate-world')).replace('generator = "flat"','generator = "climate"').replace('spawn_on_surface = false','spawn_on_surface = true')
                launch();client.until(lambda:len(chunks(client))==9)
                shutdown();assert 'climate-v1' in (path/'climate-world/world.toml').read_text()
                return {'result':'PASS','protocol':84,'biome_ids_and_rgb_in_full_chunks':'PASS','cold_snow_dry_desert_wet_farmland':'PASS','roof_and_wasm_veto':'PASS','source_water_freezing':'PASS','manual_layers_and_survival_consumption':'PASS','shovel_physical_snowball_and_pickup':'PASS','live_glowstone_melting':'PASS','joint_restart_biomes_snow_ice_inventory':'PASS','default_surface_speed_and_100_pps_session':'PASS','clean_climate_v1_install_and_spawn':'PASS','original_iphone':'NOT VERIFIED'}
            except Exception:
                if client:
                    print('diagnostic', {'application_ids': {str(n):sum(p[0]==n for p in client.records) for n in sorted(set(p[0] for p in client.records))}, 'disconnects': [p[1:].decode('utf-8',errors='replace') for p in client.records if p[0]==5], 'unacked':len(client.unacked),'received_datagrams':len(client.seen)})
                    print('status',http(admin,'/api/v1/status')[1].decode())
                    print('network_metrics',[line for line in http(admin,'/metrics')[1].decode().splitlines() if line.startswith(('aetheris_packets_rejected','aetheris_rate_limited','aetheris_plugin_errors','aetheris_players_online'))])
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)
                if process and process.stdin:process.stdin.close()


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
