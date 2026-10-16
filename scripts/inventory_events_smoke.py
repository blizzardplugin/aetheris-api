#!/usr/bin/env python3
"""Plugin Rust/SDK compilado decide transações pelo WASM antes do commit; traps não concedem itens."""
import argparse
import json
from pathlib import Path
import socket
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from catalog_smoke import confirmed,propose,item_bytes
from gameplay_latency import place,update
from inventory_crafting_smoke import book,connect,craft,inventory
from mcpe_smoke import public,start,stop,wait_ready,chat,messages
from smoke import ROOT,free_port,http


def snapshot(client):
    marker=len(client.records);client.application(b'\x2b\x00')
    client.until(lambda:b'\x2b\x00' in client.records[marker:])
    return inventory(next(p for p in reversed(client.records[marker:]) if p[:2]==b'\x2e\x00'))


def barrier(client,expected,marker):
    propose(client,(510,1,0))
    raw=b'\x2c\x00\x00\x00\xff\xff'+(bytes(2) if expected[0]==0 else item_bytes(expected))
    client.until(lambda:raw in client.records[marker:])


def run(binary):
    sdk=ROOT/'plugins/sdk-example/target/wasm32-unknown-unknown/release/aetheris_sdk_example.wasm'
    assert sdk.is_file(),'compile o exemplo SDK para wasm32 antes do teste'
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-inventory-events-') as directory:
        path=Path(directory);base=(ROOT/'config/server.toml').read_text()
        base=base.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
        base=base.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        base=base.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=base+f'\n[[plugins]]\nmanifest="{ROOT}/plugins/sdk-example/plugin.toml"\nmodule="{sdk}"\n'
        access=path/'world.administration'
        access.mkdir();(access/'access.json').write_text(json.dumps({'operators':['clientebr']}))
        process=None;client=None
        with (path/'server.log').open('w+') as log:
            try:
                process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                before=snapshot(client);time.sleep(0.55);marker=len(client.records)
                client.application(chat('/give ClienteBR 264 3'))
                client.until(lambda:any('cancelada por plugin' in p[4:].decode() for p in client.records[marker:] if p[:2]==b'\x07\x00'))
                assert snapshot(client)==before
                marker=len(client.records);propose(client,(264,23,0));barrier(client,(1,64,0),marker)
                confirmed(client,(35,64,14))
                marker=len(client.records);propose(client,(310,1,0),window=0x78)
                client.until(lambda:b'\x1c'+bytes(16) in client.records[marker:])
                marker=len(client.records);propose(client,(313,1,0),window=0x78,slot=3)
                boots=b'\x1c'+bytes(8)+bytes(6)+item_bytes((313,1,0))
                client.until(lambda:boots in client.records[marker:])
                confirmed(client,(17,2,0));before=snapshot(client)
                recipe=book(next(p for p in client.records if p[0]==0x2f))[0]
                assert craft(client,recipe)==before
                full=(325,1,8);empty=(325,1,0);confirmed(client,full);marker=len(client.records)
                client.application(place(2,3,0)[:-7]+item_bytes(full))
                client.until(lambda:any(update(p,2,4,0,8) and p[-1]&15==0 for p in client.records[marker:]))
                confirmed(client,empty);marker=len(client.records)
                client.application(place(2,4,0)[:-7]+item_bytes(empty))
                client.until(lambda:any(update(p,2,4,0,8) and p[-1]&15==0 for p in client.records[marker:]))
                barrier(client,empty,marker);expected=snapshot(client)
                assert http(port,'/ready')[0]==200 and b'aetheris_plugin_errors_total 0' in http(port,'/metrics')[1]
                client.close();client=None;stop(process)
                process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                assert inventory(next(p for p in client.records if p[:2]==b'\x2e\x00'))==expected
                assert boots in client.records
                client.close();client=None;stop(process)
                trap=path/'trap.wat';trap.write_text('''(module
                  (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32)))
                  (memory (export "memory") 1)
                  (func (export "on_load"))
                  (func (export "on_enable") i32.const 6 i32.const 0 call $sub drop)
                  (func (export "on_event") (param i32 i64) (result i32) unreachable)
                  (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))''')
                manifest=path/'trap.toml';manifest.write_text('''name="FalhaInventario"
version="1.0.0"
author="Testes Aetheris"
description="Falha deliberada para validar ausência de commit"
api_version=1
runtime="wasm"
[permissions]
events=true
[limits]
memory_mb=2
execution_fuel=10000
''')
                config=base+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{trap}"\n'
                process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                marker=len(client.records);propose(client,(35,64,14));barrier(client,empty,marker)
                assert b'aetheris_plugin_errors_total 1' in http(port,'/metrics')[1]
                assert http(port,'/ready')[0]==200
                confirmed(client,(35,64,14))  # Trap desativou somente o módulo; não há proteção implícita permanente.
                client.close();client=None;stop(process)
                return {'result':'PASS','compiled_sdk_transaction_decoder':'PASS','creative_item_policy_and_allowed_variant':'PASS','armor_policy_and_allowed_boots':'PASS','whole_craft_cancelled_without_consumption':'PASS','bucket_cancel_preserves_source_and_item':'PASS','persist_only_confirmed_inventory':'PASS','wasm_trap_no_commit_and_server_alive':'PASS','failed_plugin_removed_future_actions_continue':'PASS','original_ios':'NOT VERIFIED','survival_containers':'NOT EXERCISED BY THIS TEST'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
