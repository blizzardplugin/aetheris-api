#!/usr/bin/env python3
"""Redstone real pelo protocolo 84: circuitos, diodos, pistão entre chunks, dispenser e restart.

Cliente sintético; não certifica animação/renderização do iPhone original.
"""
import argparse
import json
import os
import subprocess
from pathlib import Path
import socket
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import stop, wait_ready, public, chat, chunks
from inventory_crafting_smoke import connect
from catalog_smoke import propose
from survival_systems_smoke import content, equip, use, barrier, open_window, close, move_item, drain, pose
from agriculture_smoke import changed, saved_block


def snapshot(world):
    data=(world/'simulation.aesm').read_bytes()
    assert data[:8] in (b'AESM0004', b'AESM0005', b'AESM0008')
    assert struct.unpack_from('>I',data,8)[0]==len(data)-16
    assert zlib.crc32(data[:-4])==struct.unpack_from('>I',data,len(data)-4)[0]
    return json.loads(data[12:-4])


def tile(packet):
    """Independent bounded decoder for the flat legacy little-endian tile schema."""
    assert packet[0] == 0x32 and packet[13:16] == b'\x0a\0\0'
    at, result = 16, {}
    def read_string():
        nonlocal at
        length = struct.unpack_from('<H', packet, at)[0]; at += 2
        value = packet[at:at+length].decode(); at += length
        return value
    while packet[at]:
        kind = packet[at]; at += 1
        name = read_string()
        assert name not in result
        if kind == 8: value = read_string()
        elif kind == 1: value = packet[at]; at += 1
        elif kind in (3, 5): value = struct.unpack_from('<i' if kind == 3 else '<f', packet, at)[0]; at += 4
        elif kind == 9:
            subtype, length = struct.unpack_from('<Bi', packet, at); at += 5
            assert subtype == 3 and 0 <= length <= 39
            value = list(struct.unpack_from('<'+'i'*length, packet, at)); at += 4*length
        else: raise AssertionError(f'unexpected tile tag {kind}')
        result[name] = value
    assert at == len(packet)-1
    return result


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1())
    udp,admin=free_port(socket.SOCK_DGRAM),free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-redstone-') as folder:
        path=Path(folder)
        config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace('view_distance = 2','view_distance = 1').replace('mob_spawning = true','mob_spawning = false')
        manifest=path/'redstone-veto.toml'
        manifest.write_text('name="RedstoneVeto"\nversion="1.0.0"\nauthor="Aetheris Brasil"\ndescription="Veto de pistão por região"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
        module=path/'redstone-veto.wat'
        module.write_text('(module (import "aetheris" "subscribe_event"(func $s(param i32 i32)(result i32)))(import "aetheris" "event_read"(func $r(param i32 i32)(result i32)))(memory(export "memory")1)(func(export "on_load"))(func(export "on_enable")i32.const 8 i32.const 0 call $s drop)(func(export "on_disable"))(func(export "on_unload"))(func(export "on_error"))(func(export "on_event")(param i32 i64)(result i32)i32.const 0 i32.const 4096 call $r drop i32.const 0 i32.load8_u i32.const 14 i32.eq i32.const 3 i32.load i32.const 5 i32.eq i32.and))')
        config+='\n[[plugins]]\nmanifest="'+str(manifest)+'"\nmodule="'+str(module)+'"\n'
        process=client=None
        with (path/'server.log').open('w+') as log:
            def launch():
                nonlocal process,client
                (path/'server.toml').write_text(config)
                env=os.environ.copy()
                for name in ['AETHERIS_UDP_BIND','AETHERIS_ADMIN_BIND','AETHERIS_WORLD_PATH','AETHERIS_ADMIN_TOKEN']:env.pop(name,None)
                process=subprocess.Popen([str(binary),'--config',str(path/'server.toml')],stdin=subprocess.PIPE,stdout=log,stderr=log,cwd=ROOT,env=env,text=True)
                wait_ready(process,admin);client=connect(udp,root)
            def shutdown():
                nonlocal process,client
                if client:client.close();client=None
                if process:stop(process);process.stdin.close();process=None
            def place(index,p,ident,metadata=None):
                held=equip(client,index);marker=len(client.records);use(client,p[0],p[1]-1,p[2],held);barrier(client)
                client.until(lambda:changed(client,marker,*p,ident,metadata))
            def click(p):
                held=equip(client,0);marker=len(client.records);use(client,*p,held);barrier(client);return marker
            def remove(p):
                marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',p[0],p[2],p[1]));barrier(client)
                client.until(lambda:changed(client,marker,*p,0));return marker
            def command(line,expected):
                drain(client,.55);marker=len(client.records);client.application(chat('/'+line))
                client.until(lambda:any(expected in p[4:].decode() for p in client.records[marker:] if p[:2]==b'\x07\x00'))
            try:
                launch()
                for index,value in [(9,(331,16,0)),(10,(69,4,0)),(11,(356,2,0)),(12,(404,2,0)),(13,(29,2,0)),(14,(35,8,14)),(15,(152,8,0)),(16,(23,2,0)),(17,(325,1,8)),(18,(264,64,0)),(19,(123,2,0)),(20,(54,2,0)),(22,(1,16,0))]:
                    propose(client,value,slot=index);barrier(client)
                place(10,(1,4,1),69,5)
                for x in (2,3,4):place(9,(x,4,1),55,0)
                place(19,(5,4,1),123)
                marker=click((1,4,1))
                for x,level in [(2,15),(3,14),(4,13)]:client.until(lambda x=x,level=level:changed(client,marker,x,4,1,55,level))
                client.until(lambda:changed(client,marker,5,4,1,124))
                marker=click((1,4,1));client.until(lambda:changed(client,marker,5,4,1,123))
                for x in (2,3,4):assert changed(client,marker,x,4,1,55,0)
                place(11,(2,4,3),93,2);place(15,(2,4,4),152)
                client.until(lambda:changed(client,0,2,4,3,94,2))
                place(20,(4,4,4),54)
                window=open_window(client,(4,4,4),0,27);move_item(client,0,18,window,0,64);barrier(client);assert content(client,window)[0][:3]==(264,64,0);close(client,window)
                place(12,(4,4,3),149,2);client.until(lambda:changed(client,0,4,4,3,150,10))
                place(14,(4,4,-1),35,14);place(13,(4,4,0),29,2);marker=len(client.records);place(15,(3,4,0),152)
                client.until(lambda:changed(client,marker,4,4,-1,34,10));client.until(lambda:changed(client,marker,4,4,-2,35,14))
                client.until(lambda:any(p[0]==0x32 and b'PistonArm' in p and p[1:13]==struct.pack('>iii',4,4,0) for p in client.records[marker:]))
                records=client.records[marker:]
                assert changed(client,marker,4,4,-2,250,0)
                moving=[tile(p) for p in records if p[0]==0x32 and b'MovingBlock' in p]
                assert all(isinstance(t['movingBlockId'],float) and isinstance(t['movingBlockData'],float) for t in moving)
                assert any(t['movingBlockId']==35 and t['movingBlockData']==14 and [t['x'],t['y'],t['z']]==[4,4,-2] and [t['pistonPosX'],t['pistonPosY'],t['pistonPosZ']]==[4,4,0] for t in moving)
                arms=[tile(p) for p in records if p[0]==0x32 and b'PistonArm' in p]
                assert [0.0,0.5,1.0] == [t['Progress'] for t in arms[:3]]
                assert arms[0]['AttachedBlocks']==[4,4,-1] and arms[-1]['AttachedBlocks']==[]
                final=next(i for i,p in enumerate(records) if p[0]==0x13 and p[1:9]==struct.pack('>ii',4,-2) and p[10]==35)
                temporary=next(i for i,p in enumerate(records) if p[0]==0x13 and p[1:9]==struct.pack('>ii',4,-2) and p[10]==250)
                assert temporary<final

                marker=remove((3,4,0));client.until(lambda:changed(client,marker,4,4,-1,35,14));client.until(lambda:changed(client,marker,4,4,-2,0))
                for wall in [(-1,4,2),(1,4,2),(0,4,1)]:place(22,wall,1)
                place(16,(0,4,3),23,2);window=open_window(client,(0,4,3),6,9);move_item(client,0,17,window,0,1);barrier(client);close(client,window)
                marker=len(client.records);place(15,(1,4,3),152);client.until(lambda:changed(client,marker,0,4,2,8,0))
                window=open_window(client,(0,4,3),6,9);client.until(lambda:content(client,window)[0][:3]==(325,1,0));close(client,window)
                remove((1,4,3));place(15,(1,4,3),152)
                window=open_window(client,(0,4,3),6,9);client.until(lambda:content(client,window)[0][:3]==(325,1,8));drain(client,.6);assert content(client,window)[0][:3]==(325,1,8);close(client,window)
                # A real system-actor WASM veto keeps the complete protected piston intact.
                pose(client,1.5,4,.5);barrier(client)
                place(13,(5,4,3),29,2);place(14,(5,4,2),35,14);marker=len(client.records);place(15,(6,4,3),152);drain(client,.6)
                assert not changed(client,marker,5,4,2,34)
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                shutdown()
                state=snapshot(path/'world');assert next(c for c in state['circuits'] if c['position']==[4,4,3])['output']==1
                assert saved_block(path/'world',4,4,-1)==(35,14) and saved_block(path/'world',4,4,-2)==(0,0)
                assert saved_block(path/'world',5,4,2)==(35,14) and saved_block(path/'world',5,4,3)==(29,2)
                assert not (path/'world/pending.aetx').exists()
                launch();terrain=chunks(client)[(0,0)];assert terrain[(4<<11)|(3<<7)|4]==150
                client.until(lambda:any(p[0]==0x32 and b'PistonArm' in p for p in client.records))
                window=open_window(client,(0,4,3),6,9);assert content(client,window)[0][:3]==(325,1,8);close(client,window)
                window=open_window(client,(4,4,4),0,27);assert content(client,window)[0][:3]==(264,64,0);close(client,window)
                # Survival consumes actual redstone dust; native commands only switch the test mode.
                process.stdin.write('op ClienteBR\n');process.stdin.flush();command('gamemode 0','Gamemode = 0')
                before=content(client)[9][1];place(9,(2,4,0),55);assert content(client)[9][1]==before-1
                shutdown()
                return {'result':'PASS','protocol':84,'dust_strength_and_power_off':'PASS','repeater_and_container_comparator':'PASS','sticky_piston_negative_chunk_and_arm_tile':'PASS','moving_block_250_nbt_halfsteps_and_final_order':'PASS','dispenser_bucket_exchange_and_persistent_edge':'PASS','system_actor_wasm_veto':'PASS','joint_restart_and_container_contents':'PASS','survival_dust_consumption':'PASS','production_network_limit':100,'retail_iphone':'NOT VERIFIED'}
            except Exception:
                log.flush();log.seek(0);print(log.read()[-16000:]);raise
            finally:shutdown()


if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server');args=parser.parse_args()
    print(json.dumps(run(args.binary.resolve()),indent=2))
