#!/usr/bin/env python3
"""Agricultura real por UDP/protocolo 84, survival, veto WASM e restart conjunto.

Somente a fixture usa agriculture_random_tick_speed=4096; o padrão de produção é 3.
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
from mcpe_smoke import public, start, stop, wait_ready, chunks
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed, propose
from survival_systems_smoke import content, equip, use, stack, barrier, pose
from gameplay_latency import update


def changed(client, marker, x, y, z, ident, metadata=None):
    return any(update(p,x,y,z,ident) and (metadata is None or p[-1]&15==metadata) for p in client.records[marker:])


def saved_block(path,x,y,z):
    data=(path/f'chunk_{x//16}_{z//16}.aech').read_bytes()
    assert len(data)==83228 and zlib.crc32(data[24:])==struct.unpack_from('<I',data,20)[0]
    i=((x%16)<<11)|((z%16)<<7)|y
    return data[24+i],(data[24+32768+i//2]>>(4*(i%2)))&15


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);admin=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-agriculture-') as folder:
        path=Path(folder);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace('[gameplay]','[gameplay]\nagriculture_random_tick_speed=4096').replace('mob_spawning = true','mob_spawning = false').replace('daylight_cycle = true','daylight_cycle = false')
        manifest=path/'farm-veto.toml';manifest.write_text('name="FarmVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veto agrícola real"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
        module=path/'farm-veto.wat';module.write_text('''(module
(import "aetheris" "subscribe_event" (func $subscribe (param i32 i32)(result i32)))
(import "aetheris" "event_read" (func $read (param i32 i32)(result i32)))
(memory(export "memory")1)
(func(export "on_load")) (func(export "on_enable") i32.const 8 i32.const 0 call $subscribe drop)
(func(export "on_disable")) (func(export "on_unload")) (func(export "on_error"))
(func(export "on_event")(param $kind i32)(param $actor i64)(result i32)
 i32.const 0 i32.const 4096 call $read drop
 i32.const 11 i32.load i32.const 2 i32.ne if i32.const 0 return end
 i32.const 3 i32.load i32.const 3 i32.eq i32.const 0 i32.load8_u i32.const 1 i32.eq i32.and
 i32.const 3 i32.load i32.const 2 i32.eq
 i32.const 0 i32.load8_u i32.const 3 i32.eq i32.const 0 i32.load8_u i32.const 4 i32.eq i32.or i32.and i32.or))''')
        config+=f'\n[[plugins]]\nmanifest="{manifest.as_posix()}"\nmodule="{module.as_posix()}"\n'
        survival=config.replace('[gameplay]','[gameplay]\ngame_mode="survival"')
        process=client=None
        with (path/'server.log').open('w+') as log:
            def launch(settings):
                nonlocal process,client
                process=start(binary,settings,path,log);wait_ready(process,admin);client=connect(udp,root)
            def shutdown():
                nonlocal process,client
                if client:client.close();client=None
                if process:stop(process);process=None
            def interact(index,position,ident,metadata=None):
                held=equip(client,index);marker=len(client.records);use(client,*position,held)
                client.until(lambda:changed(client,marker,position[0],position[1]+(1 if ident not in (60,) else 0),position[2],ident,metadata))
                return marker
            try:
                launch(config)
                marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',4,2,3))
                client.until(lambda:changed(client,marker,4,3,2,0))
                confirmed(client,(325,1,8));marker=len(client.records);use(client,4,3,2,stack(325,1,8))
                client.until(lambda:changed(client,marker,4,3,2,8,0))
                # Cacto com obstáculo alto: construção criativa válida, sem pilar junto à base.
                marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',4,0,3));client.until(lambda:changed(client,marker,4,3,0,0))
                confirmed(client,(12,8,0));marker=len(client.records);use(client,3,3,0,stack(12,8,0),face=5);client.until(lambda:changed(client,marker,4,3,0,12))
                confirmed(client,(1,8,0))
                for y in [3,4]:
                    marker=len(client.records);use(client,5,y,0,stack(1,8,0));client.until(lambda:changed(client,marker,5,y+1,0,1))
                marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',5,0,4));client.until(lambda:changed(client,marker,5,4,0,0))
                for slot,value in [(15,(81,8,0)),(9,(290,1,0)),(10,(295,8,0)),(11,(351,16,15)),(12,(391,8,0)),(13,(392,8,0)),(14,(458,8,0))]:
                    propose(client,value,slot=slot);barrier(client)
                shutdown();launch(survival)
                assert content(client)[10][:3]==(295,8,0)
                interact(15,(4,3,0),81)
                for x in [1,2,3]:interact(9,(x,3,2),60)
                assert content(client)[9][:3]==(290,1,3)
                for x in [1,2]:interact(10,(x,3,2),59)
                assert content(client)[10][:3]==(295,6,0)
                held=equip(client,10);marker=len(client.records);use(client,3,3,2,held);barrier(client)
                client.until(lambda:changed(client,marker,3,4,2,0))
                assert content(client)[10][:3]==(295,6,0),content(client)[10]
                held=equip(client,11);marker=len(client.records);use(client,2,4,2,held);barrier(client)
                assert content(client)[11][:3]==(351,16,15)
                client.until(lambda:any(update(p,1,4,2,59) and p[-1]&15==7 for p in client.records),seconds=15)
                assert not any(update(p,2,4,2,59) and p[-1]&15>0 for p in client.records)
                # Cada raiz alimentar tem ID/estágio histórico próprio e consumo real.
                for index,x,ident in [(12,1,141),(13,2,142),(14,3,244)]:
                    interact(9,(x,3,3),60);interact(index,(x,3,3),ident)
                    client.until(lambda:any(update(p,x,4,3,ident) and p[-1]&15==7 for p in client.records),seconds=15)
                    assert content(client)[index][1]==7
                equip(client,8);marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',1,2,4))
                client.until(lambda:changed(client,marker,1,4,2,0))
                client.until(lambda:any(p[0]==0x0d for p in client.records[marker:]))
                pose(client,1.5,3.9375,2.5);barrier(client)
                client.until(lambda:sum(i[1] for i in content(client) if i[0]==296)==1,seconds=5)
                shutdown()
                assert saved_block(path/'world',2,4,2)==(59,0)
                assert saved_block(path/'world',3,4,3)==(244,7)
                assert saved_block(path/'world',1,3,2)==(60,7)
                assert saved_block(path/'world',4,4,0)[0]==81
                simulation=json.loads((path/'world/simulation.aesm').read_bytes()[12:-4])
                assert any(e['kind']==0 and e['item']['id']==81 and e['item']['count']>0 for e in simulation['entities'])
                assert not (path/'world/pending.aetx').exists()
                launch(survival)
                terrain=chunks(client)[(0,0)];assert terrain[(3<<11)|(3<<7)|4]==244
                assert content(client)[9][:3]==(290,1,6)
                assert content(client)[10][1]>=6 and sum(i[1] for i in content(client) if i[0]==296)==1
                assert content(client)[11][:3]==(351,16,15)
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                shutdown()
                return {'result':'PASS','protocol':84,'base':'d278216','test_random_tick_speed':4096,'production_default':3,'survival_hoe_wear_and_seed_consumption':'PASS','natural_hydration_and_four_crop_maturation':'PASS','native_physical_harvest_and_pickup':'PASS','automatic_cactus_harvest_with_high_obstacle':'PASS','wasm_plant_growth_and_fertilizer_veto':'PASS','restart_soil_crop_tool_inventory_and_harvest':'PASS','pending_journal_after_shutdown':False,'original_iphone':'NOT VERIFIED'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server');a=p.parse_args();print(json.dumps(run(a.binary.resolve()),ensure_ascii=False,indent=2))
