#!/usr/bin/env python3
"""Protocolo 84 real: alimentar/reproduzir/ordenhar, veto WASM e restart conjunto."""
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
from survival_systems_smoke import content, equip, use, stack, pose, barrier, entity_id, mob_position

def interact(client, eid):
    x,y,z=mob_position(client,eid)
    pose(client,x-1.0,y,z);barrier(client)
    client.application(b'\x21\x01'+struct.pack('>Q',eid));barrier(client)

def babies(client):
    return {entity_id(p) for p in client.records if len(p)==12 and p[0]==0x22 and p[9:]==bytes([14,1,0x7f])}

def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);admin=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-animals-') as directory:
        path=Path(directory);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace('mob_spawning = true','mob_spawning = false')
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
            try:
                launch(config)
                confirmed(client,(383,2,11))
                for x in [1,2]:
                    before=len(client.records);use(client,x,3,0,stack(383,2,11))
                    client.until(lambda:any(p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==11 for p in client.records[before:]))
                parents=sorted({entity_id(p) for p in client.records if p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==11})
                assert len(parents)==2
                for index,item in [(9,(296,4,0)),(10,(325,1,0)),(12,(325,1,0))]:propose(client,item,slot=index)
                barrier(client);shutdown()
                launch(survival);client.until(lambda:all(any(p[0]==0x0b and entity_id(p)==e for p in client.records) for e in parents))
                equip(client,9)
                for eid in parents:interact(client,eid)
                client.until(lambda:bool(babies(client)))
                newborn=next(iter(babies(client)))
                assert content(client)[9][:3]==(296,2,0)
                equip(client,10);interact(client,parents[0])
                assert content(client)[10][:3]==(325,1,1)
                shutdown()
                state=json.loads((path/'world/simulation.aesm').read_bytes()[12:-4])
                saved={e['id']:e for e in state['entities']}
                assert saved[newborn]['animal']['growth_ticks']>0
                assert all(saved[e]['animal']['breed_ticks']>0 for e in parents)
                manifest=path/'veto.toml';manifest.write_text('name="AnimalVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Valida veto de interação"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                module=path/'veto.wat';module.write_text('(module (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32))) (import "aetheris" "event_read" (func $read (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "on_load")) (func (export "on_enable") i32.const 6 i32.const 0 call $sub drop) (func (export "on_event") (param i32 i64) (result i32) i32.const 0 i32.const 1024 call $read drop i32.const 0 i32.load8_u i32.const 12 i32.eq) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))')
                launch(survival+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{module}"\n')
                client.until(lambda:newborn in babies(client))
                assert content(client)[9][:3]==(296,2,0) and content(client)[10][:3]==(325,1,1)
                equip(client,12);interact(client,parents[0])
                assert content(client)[12][:3]==(325,1,0)
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                shutdown()
                return {'result':'PASS','feeding_consumes_two_wheat':'PASS','single_baby_and_legacy_metadata':'PASS','milking_converts_real_bucket':'PASS','joint_parent_child_and_inventory_restart':'PASS','wasm_action_12_veto_no_consumption':'PASS','original_iphone_ui':'NOT VERIFIED','full_vanilla_survival':'PARTIAL'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
