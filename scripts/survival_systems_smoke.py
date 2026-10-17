#!/usr/bin/env python3
"""Clientes assinados/protocolo 84: máquinas, encantamentos, entidades, efeitos e restart.

XP é preparado somente na fixture parada; nenhum arquivo do operador é usado.
"""
import argparse
import json
import math
from pathlib import Path
import socket
import struct
import tempfile
import time
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT,free_port,http
from mcpe_smoke import start,stop,wait_ready,public
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed,propose
from gameplay_latency import update

AIR=(0,0,0,b'')
def stack(ident,count=1,data=0):return (ident,count,data,b'')
def raw(item):
    return bytes(2) if item[0]==0 else struct.pack('>HBH',*item[:3])+struct.pack('<H',len(item[3]))+item[3]
def read(packet,at):
    ident=struct.unpack_from('>H',packet,at)[0]
    if ident==0:return AIR,at+2
    ident,count,data=struct.unpack_from('>HBH',packet,at);size=struct.unpack_from('<H',packet,at+5)[0]
    assert size<=65535 and at+7+size<=len(packet)
    return (ident,count,data,packet[at+7:at+7+size]),at+7+size

def content(client,window=0):
    packet=next((p for p in reversed(client.records) if p[:2]==b'\x2e'+bytes([window])),None)
    if packet is None:return None
    size=struct.unpack_from('>H',packet,2)[0];at=4;items=[]
    for _ in range(size):item,at=read(packet,at);items.append(item)
    return items[:36] if window==0 else items

def level(tags,ident):
    if not tags:return 0
    assert tags[:11]==bytes([10,0,0,9,4,0])+b'ench'+bytes([10])
    count=struct.unpack_from('<I',tags,11)[0];at=15
    for _ in range(count):
        assert tags[at:at+5]==bytes([2,2,0])+b'id';key=struct.unpack_from('<H',tags,at+5)[0]
        assert tags[at+7:at+13]==bytes([2,3,0])+b'lvl';value=struct.unpack_from('<H',tags,at+13)[0]
        if key==ident:return value
        at+=16
    return 0

def enchantment_offers(client):
    packet=next((p for p in reversed(client.records) if p[:9]==b'\x2f'+struct.pack('>II',1,4)),None)
    if packet is None:return []
    size=struct.unpack_from('>I',packet,9)[0]
    assert len(packet)==size+14 and packet[-1]==0
    count=packet[13];at=14;offers=[]
    assert count in (0,3)
    for _ in range(count):
        cost=struct.unpack_from('>I',packet,at)[0];at+=4
        n=packet[at];at+=1;assert 0<=n<=25
        entries=[]
        for _ in range(n):
            ident,power=struct.unpack_from('>II',packet,at);at+=8;entries.append((ident,power))
        size=struct.unpack_from('>H',packet,at)[0];at+=2+size
        offers.append((cost,entries))
    assert at==len(packet)-1
    return offers

def choose_enchantment(client,window,index=0,success=True):
    client.until(lambda:len(enchantment_offers(client))==3)
    offers=enchantment_offers(client)
    if not offers[index][1]: index=next(i for i,o in enumerate(offers) if o[1])
    _,entries=offers[index]
    current=content(client,window)[0]
    tags=bytes([10,0,0,9,4,0])+b'ench'+bytes([10])+struct.pack('<I',len(entries))
    for ident,power in sorted(entries):
        tags+=bytes([2,2,0])+b'id'+struct.pack('<H',ident)+bytes([2,3,0])+b'lvl'+struct.pack('<H',power)+bytes(1)
    tags+=bytes(1)
    proposed=(403 if current[0]==340 else current[0],1,current[2],tags)
    slot(client,window,0,proposed)
    if success:client.until(lambda:content(client,window)[0]==proposed)
    else:
        barrier(client)
        assert content(client,window)[0]==current
    return proposed

def confirm_anvil(client,window):
    # Historical anvil clients may send window 255 rather than the open window.
    output=content(client,window)[2]
    assert output[0]!=0
    client.application(b'\x30\xff'+struct.pack('>I',0)+bytes(16)+struct.pack('>II',0,1)+raw(output))
    client.until(lambda:output in content(client) and content(client,window)[2]==AIR)
    barrier(client)
    return output

def rename_anvil(client,window,text):
    original=content(client,window)[0]
    value=text.encode('utf-8');assert len(value)<=32
    cost_tag=bytes([3,10,0])+b'RepairCost'
    original_tags=original[3][:-1] if original[3] else bytes([10,0,0])
    prior=b''
    if cost_tag in original_tags:
        at=original_tags.index(cost_tag);prior=original_tags[at:];original_tags=original_tags[:at]
    tags=original_tags
    tags+=bytes([10,7,0])+b'display'+bytes([8,4,0])+b'Name'+struct.pack('<H',len(value))+value+bytes(1)+prior+bytes(1)
    named=(*original[:3],tags)
    # Client output must retain authoritative prior work; forged zero is rejected.
    if prior:
        forged=tags.replace(prior, cost_tag+bytes(4))
        slot_before=content(client,window)[0]
        client.application(b'\x30\xff'+struct.pack('>I',0)+bytes(16)+struct.pack('>II',0,1)+raw((*original[:3],forged)))
        barrier(client);assert content(client,window)[0]==slot_before
    client.application(b'\x30\xff'+struct.pack('>I',0)+bytes(16)+struct.pack('>II',0,1)+raw(named))
    client.until(lambda:named in content(client) and content(client,window)[0]==AIR)
    barrier(client)
    return named

def slot(client,window,index,item):client.application(b'\x2c'+bytes([window])+struct.pack('>HH',index,65535)+raw(item))
def barrier(client):
    marker=len(client.records);slot(client,0x7a,65535,AIR);client.until(lambda:any(p[:2]==b'\x2e\x00' for p in client.records[marker:]))
def equip(client,index):
    item=content(client)[index];client.application(b'\x1b'+bytes(8)+raw(item)+bytes([index+9,0]));barrier(client);return item

def use(client,x,y,z,item,face=1):
    packet=b'\x1f'+struct.pack('>iiiB',x,y,z,face)+struct.pack('>ffffffi',.5,1,.5,.5,4,.5,0)+raw(item)
    client.application(packet)
def action(client,code):client.application(b'\x20'+bytes(8)+struct.pack('>iiiii',code,0,0,0,0))
def pose(client,x,y,z,yaw=0,pitch=0):client.application(b'\x10'+bytes(8)+struct.pack('>ffffffBB',x,y+1.62,z,yaw,yaw,pitch,0,1))
def drain(client,seconds):
    until=time.monotonic()+seconds
    while time.monotonic()<until:client.receive()
def open_window(client,at,kind,size):
    held=equip(client,0);marker=len(client.records);use(client,*at,held)
    client.until(lambda:any(p[0]==0x2a for p in client.records[marker:]))
    packet=next(p for p in client.records[marker:] if p[0]==0x2a)
    assert packet[2]==kind and struct.unpack_from('>H',packet,3)[0]==size
    window=packet[1];client.until(lambda:content(client,window) is not None);return window

def close(client,window):
    marker=len(client.records);client.application(bytes([0x2b,window]));client.until(lambda:bytes([0x2b,window]) in client.records[marker:])
def move_item(client,src_window,src_slot,dst_window,dst_slot,count):
    source=content(client,src_window)[src_slot];dest=content(client,dst_window)[dst_slot]
    assert source[1]>=count and (dest==AIR or (source[0],source[2:])==(dest[0],dest[2:]))
    remainder=(source[0],source[1]-count,source[2],source[3]) if source[1]>count else AIR
    result=(source[0],dest[1]+count,source[2],source[3])
    slot(client,src_window,src_slot,remainder);slot(client,dst_window,dst_slot,result)
    client.until(lambda:content(client,src_window)[src_slot]==remainder)
    return result

def place(client,ident,x,y,z,face=1,block=None):
    confirmed(client,(ident,1,0));marker=len(client.records);use(client,x,y,z,stack(ident),face)
    dx,dy,dz=[(0,-1,0),(0,1,0),(0,0,-1),(0,0,1),(-1,0,0),(1,0,0)][face]
    try:client.until(lambda:any(update(p,x+dx,y+dy,z+dz,block or ident) for p in client.records[marker:]))
    except AssertionError as error:raise AssertionError(f"placement {ident} at {(x+dx,y+dy,z+dz)} failed") from error
def entity_id(packet):return struct.unpack_from('>Q',packet,1)[0]
def mob_position(client,ident):
    for packet in reversed(client.records):
        if packet[:1] in (b'\x0b',b'\x0f') and entity_id(packet)==ident:return struct.unpack_from('>fff',packet,13 if packet[0]==0x0b else 9)
    raise AssertionError('mob sem posição')

def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);admin=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-survival-systems-') as directory:
        path=Path(directory);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace('pvp = false','pvp = true').replace('mob_spawning = true','mob_spawning = false')
        observer=ROOT/'plugins/survival-observer/target/wasm32-unknown-unknown/release/aetheris_survival_observer.wasm';assert observer.is_file()
        config+=f'\n[[plugins]]\nmanifest="{ROOT / "plugins/survival-observer/plugin.toml"}"\nmodule="{observer}"\n'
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
                for ident,x,z in [(116,2,2),(145,4,2),(379,2,4),(54,4,4),(23,2,0),(125,4,0),(69,1,0),(69,5,0)]:place(client,ident,x,3,z,block=117 if ident==379 else None)
                action(client,11);place(client,410,4,4,4,face=4,block=154);place(client,54,3,4,4);action(client,12);barrier(client)
                initial={0:(267,1,100),1:(351,3,4),2:(373,1,4),3:(353,1,0),4:(264,5,0),5:(373,1,25),6:(325,1,1),7:(276,1,0),8:(261,1,0),9:(262,3,0),10:(265,4,0),11:(383,2,11)}
                for index,value in initial.items():propose(client,value,slot=index)
                barrier(client);shutdown()
                # Offline fixture only: seed XP with the actual AESM envelope and both length/CRC checks.
                statefile=path/'world/simulation.aesm';data=statefile.read_bytes();assert data[:8] in (b'AESM0003',b'AESM0004',b'AESM0005',b'AESM0007',b'AESM0008') and struct.unpack_from('>I',data,8)[0]==len(data)-16 and zlib.crc32(data[:-4])==struct.unpack_from('>I',data,len(data)-4)[0]
                state=json.loads(data[12:-4]);assert len(state['players'])==1;state['players'][0]['experience']=100
                payload=json.dumps(state,separators=(',',':')).encode();data=data[:8]+struct.pack('>I',len(payload))+payload;statefile.write_bytes(data+struct.pack('>I',zlib.crc32(data)))
                manifest=path/'guard.toml';manifest.write_text('name="WorldGuard"\nversion="1"\nauthor="Aetheris tests"\ndescription="Cancela automação sem falso jogador"\napi_version=1\nruntime="wasm"\n[permissions]\nevents=true\n[limits]\nmemory_mb=2\nexecution_fuel=100000\n')
                module=path/'guard.wat';module.write_text('(module (import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32))) (import "aetheris" "event_read" (func $read (param i32 i32) (result i32))) (memory (export "memory") 1) (func (export "on_load")) (func (export "on_enable") i32.const 6 i32.const 0 call $sub drop i32.const 7 i32.const 0 call $sub drop) (func (export "on_event") (param $kind i32) (param $actor i64) (result i32) local.get $kind i32.const 7 i32.eq if (result i32) local.get $actor i64.eqz if (result i32) i32.const 1 else unreachable end else local.get $actor i64.eqz if unreachable end i32.const 0 i32.const 1024 call $read drop i32.const 0 i32.load8_u i32.const 2 i32.eq end) (func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))')
                launch(survival+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{module}"\n')
                window=open_window(client,(2,4,2),3,2);move_item(client,0,0,window,0,1);move_item(client,0,1,window,1,1);drain(client,.2)
                assert level(content(client,window)[0][3],9)==0
                choose_enchantment(client,window,success=False)
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                close(client,window);shutdown();state=json.loads(statefile.read_bytes()[12:-4]);assert state['players'][0]['experience']==100
                launch(survival);window=open_window(client,(2,4,2),3,2)
                assert content(client,window)==[AIR,AIR]
                move_item(client,0,0,window,0,1);move_item(client,0,1,window,1,1)
                other=connect(udp,root,name='ObservadorBR',identity='00112233-4455-4677-8899-aabbccddef00')
                try:
                    other_window=open_window(other,(2,4,2),3,2)
                    assert content(other,other_window)==[AIR,AIR]
                    close(other,other_window);barrier(client)
                    assert content(client,window)[0][0]==267 and content(client,window)[1][0]==351
                finally:other.close()
                choose_enchantment(client,window)
                enchanted=move_item(client,window,0,0,0,1);assert enchanted[3] and any(level(enchanted[3],e)>0 for e in range(25));close(client,window)
                window=open_window(client,(4,4,2),5,3);move_item(client,0,0,window,0,1);move_item(client,0,10,window,1,2)
                client.until(lambda:content(client,window)[2][0]==267)
                repaired=confirm_anvil(client,window);assert repaired[2]==0 and repaired[3] and b'RepairCost' in repaired[3]
                move_item(client,0,0,window,0,1);renamed=rename_anvil(client,window,'Espada brasileira');close(client,window)
                assert renamed in content(client)
                equip(client,4);marker=len(client.records);client.application(b'\x29\x00'+raw(stack(264,2)))
                client.until(lambda:any(p[:1]==b'\x0d' for p in client.records[marker:]) and content(client)[4][1]==3)
                drop=next(p for p in client.records[marker:] if p[0]==0x0d);drop_id=entity_id(drop);shutdown();launch(survival)
                assert renamed in content(client)
                client.until(lambda:any(p[:1]==b'\x0d' and entity_id(p)==drop_id for p in client.records))
                packet=next(p for p in reversed(client.records) if p[0]==0x0d and entity_id(p)==drop_id);_,at=read(packet,9);x,y,z=struct.unpack_from('>fff',packet,at)
                pose(client,x,4,z);client.until(lambda:content(client)[4][1]==5,seconds=5);pose(client,.5,4,.5);barrier(client)
                assert any(p[0]==0x0e and entity_id(p)==drop_id for p in client.records)
                egg=equip(client,11);marker=len(client.records);use(client,0,3,4,egg)
                client.until(lambda:any(p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==11 for p in client.records[marker:]))
                cow=entity_id(next(p for p in client.records[marker:] if p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==11))
                equip(client,7);pose(client,.5,4,2.8);barrier(client)
                client.application(b'\x21\x02'+struct.pack('>Q',cow));drain(client,.6);client.application(b'\x21\x02'+struct.pack('>Q',cow))
                client.until(lambda:any(p[0]==0x0c and entity_id(p)==cow for p in client.records),seconds=4)
                client.until(lambda:any(p[0]==0x0d and read(p,9)[0][0]==363 for p in client.records))
                egg=equip(client,11);marker=len(client.records);use(client,0,3,4,egg)
                client.until(lambda:any(p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==11 for p in client.records[marker:]))
                cow=entity_id(next(p for p in client.records[marker:] if p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==11));pose(client,.5,4,1.5)
                bow=equip(client,8);use(client,0,0,0,bow,255);drain(client,1.1)
                mx,my,mz=mob_position(client,cow);dx,dz=mx-.5,mz-1.5;pose(client,.5,4,1.5,math.degrees(math.atan2(-dx,dz)),math.degrees(math.atan2(5.52-my-.7,math.hypot(dx,dz))))
                marker=len(client.records);action(client,5)
                client.until(lambda:any(p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==80 for p in client.records[marker:]))
                client.until(lambda:any(p[:1]==b'\x18' and entity_id(p)==cow and p[9]==2 for p in client.records[marker:]),seconds=4)
                assert content(client)[9][1]==2 and content(client)[8][2]==1
                pose(client,.5,4,.5);barrier(client)
                potion=equip(client,5);use(client,0,0,0,potion,255);drain(client,1.7);client.application(b'\x18'+bytes(8)+b'\x09')
                client.until(lambda:content(client)[5][0]==374)
                assert any(p[:1]==b'\x19' and p[9:11]==bytes([1,19]) for p in client.records)
                milk=equip(client,6);use(client,0,0,0,milk,255);drain(client,1.7);client.application(b'\x18'+bytes(8)+b'\x09');client.until(lambda:content(client)[6][:3]==(325,1,0))
                assert any(p[:1]==b'\x19' and p[9:11]==bytes([3,19]) for p in client.records)
                window=open_window(client,(2,4,4),4,4);move_item(client,0,2,window,0,1);move_item(client,0,3,window,3,1)
                client.until(lambda:content(client,window)[0][:3]==(373,1,14),seconds=25);assert content(client,window)[3]==AIR
                assert any(p[:2]==bytes([0x2d,window]) for p in client.records);close(client,window)
                window=open_window(client,(3,5,4),0,27);move_item(client,0,4,window,0,5);close(client,window)
                window=open_window(client,(4,4,4),0,27);client.until(lambda:content(client,window)[0][:3]==(264,5,0),seconds=5);close(client,window)
                window=open_window(client,(2,4,0),6,9);move_item(client,0,9,window,0,1);close(client,window);held=equip(client,0);marker=len(client.records);use(client,1,4,0,held)
                client.until(lambda:any(p[0]==0x0b and struct.unpack_from('>I',p,9)[0]==80 for p in client.records[marker:]))
                window=open_window(client,(4,4,0),7,9);move_item(client,0,9,window,0,1);close(client,window);marker=len(client.records);use(client,5,4,0,equip(client,0))
                client.until(lambda:any(p[0]==0x0d and read(p,9)[0][0]==262 for p in client.records[marker:]))
                expected=content(client)[0];shutdown();launch(survival);assert content(client)[0]==expected and b'RepairCost' in expected[3]
                shutdown();state=json.loads(statefile.read_bytes()[12:-4]);assert any(e['id']==cow and 0<e['health']<10 for e in state['entities']);assert not state['players'][0]['effects'];assert not (path/'world/pending.aetx').exists()
                log.flush();text=Path(log.name).read_text();assert 'SDK inventory enchantments parsed' in text and 'SDK world transaction parsed, actor zero' in text
                return {'result':'PASS','wasm_system_actor_zero_and_owned_station_veto_xp_conservation':'PASS','legacy_enchantment_offers_choice_and_veto':'PASS','two_clients_private_station_isolation':'PASS','private_stations_anvil_preview_rename_window_255_and_restart':'PASS','physical_drop_pickup_and_joint_restart':'PASS','spawn_egg_mob_combat_loot_xp':'PASS','charged_bow_authoritative_hit_and_ammo_consumption':'PASS','poison_potion_and_milk_residue':'PASS','brewing_400_ticks_and_progress':'PASS','hopper_chest_item_conservation':'PASS','dispenser_and_dropper_lever_activation':'PASS','original_iphone_ui':'NOT VERIFIED','vanilla_gameplay_parity':'NOT CERTIFIED'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
