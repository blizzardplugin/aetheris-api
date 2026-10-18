#!/usr/bin/env python3
"""UDP/protocolo 84: baú com altura fracionária, PvP/armadura, veto WASM, sopa e journal.

Os snapshots de necessidades são preparados somente em fixture parada e com CRC válido.
"""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import time
import uuid
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import public, start, stop, wait_ready, movement
from inventory_crafting_smoke import connect, read_item
from inventory_events_smoke import snapshot
from catalog_smoke import confirmed, propose, item_bytes
from containers_survival_smoke import use

A_UUID='00112233-4455-4677-8899-aabbccddeeff'
B_UUID='11112233-4455-4677-8899-aabbccddeeff'
SWORD=(268,1,0)
HELMET=(310,1,0)
SOUP=(282,1,0)


def attribute(client,name):
    packets=[p for p in client.records if p[:1]==b'\x1d' and p[25:]==name.encode()]
    return struct.unpack_from('>f',packets[-1],19)[0] if packets else None


def read_vitals(path):
    raw=path.read_bytes();assert zlib.crc32(raw[:-4])==struct.unpack('>I',raw[-4:])[0]
    version=int(raw[:8][-4:]);assert raw[:4]==b'AEIN' and 2<=version<=9
    stride={2:5,3:30,4:62,5:66,6:363,7:877,8:893,9:893}[version]
    offset=25+40*stride+10+int(version>=3)
    health=raw[offset]
    debt=struct.unpack_from('>H',raw,offset+6)[0] if version==9 else 0
    return health-debt/10000.0


def armor(client):
    packet=next(p for p in reversed(client.records) if p[:9]==b'\x1c'+bytes(8))
    at=9;result=[]
    for _ in range(4):
        item,at=read_item(packet,at);result.append(item)
    return result


def peer(client,name):
    for packet in reversed(client.records):
        if packet[:1]!=b'\x0a':continue
        size=struct.unpack_from('>H',packet,17)[0]
        if packet[19:19+size].decode()==name:return struct.unpack_from('>Q',packet,19+size)[0]
    return None


def strike(client,target):client.application(b'\x21\x02'+struct.pack('>Q',target))


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);admin=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-survival-progress-') as directory:
        path=Path(directory);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace('pvp = false','pvp = true')
        survival=config.replace('[gameplay]','[gameplay]\ngame_mode = "survival"')
        a=b=process=None
        with (path/'server.log').open('w+') as log:
            def launch(settings):
                process=start(binary,settings,path,log);wait_ready(process,admin);return process
            def close_clients():
                nonlocal a,b
                for client in [a,b]:
                    if client:client.close()
                a=b=None
            def joined_pair():
                nonlocal a,b
                a=connect(udp,root,name='AtaqueBR',identity=A_UUID)
                b=connect(udp,root,name='DefesaBR',identity=B_UUID)
                a.until(lambda:peer(a,'DefesaBR') is not None)
                return peer(a,'DefesaBR')
            try:
                process=launch(config);joined_pair()
                confirmed(a,(54,1,0));use(a,2,3,0,(54,1,0));snapshot(a)
                marker=len(a.records)
                a.application(movement(1.3,5.2+1.62,0.5));a.application(movement(2.5,4.9475+1.62,0.5));snapshot(a)
                assert not any(p[:1]==b'\x10' and p[1:9]==bytes(8) and p[33]==1 for p in a.records[marker:]),'contato com tampa fracionária recebeu correção'
                confirmed(a,SWORD);propose(a,SOUP,slot=1);snapshot(a)
                propose(b,HELMET,window=0x78);snapshot(b)
                assert armor(b)[0]==HELMET
                close_clients();stop(process);process=None
                # Veto somente do lote de armadura (segundo participante) deve anular toda a agressão.
                manifest=path/'guard.toml';manifest.write_text('''name="CombatGuard"
version="1.0.0"
author="Testes Aetheris"
description="Cancela desgaste de armadura no combate"
api_version=1
runtime="wasm"
[permissions]
events=true
[limits]
memory_mb=2
execution_fuel=100000
''')
                wat=path/'guard.wat';wat.write_text('''(module
(import "aetheris" "subscribe_event" (func $sub (param i32 i32) (result i32)))
(import "aetheris" "event_read" (func $read (param i32 i32) (result i32)))
(memory (export "memory") 1)
(func (export "on_load"))
(func (export "on_enable") i32.const 6 i32.const 0 call $sub drop)
(func (export "on_event") (param i32 i64) (result i32)
 i32.const 0 i32.const 256 call $read drop
 i32.const 0 i32.load8_u i32.const 7 i32.eq
 i32.const 2 i32.load8_u i32.const 1 i32.eq i32.and)
(func (export "on_disable")) (func (export "on_unload")) (func (export "on_error")))''')
                guarded=survival+f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{wat}"\n'
                process=launch(guarded);target=joined_pair();strike(a,target);assert snapshot(a)[0][0]==SWORD;snapshot(b)
                assert armor(b)[0]==HELMET and attribute(b,'generic.health')==20
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                close_clients();stop(process);process=None
                # Fome é preparada em um arquivo da fixture parada, respeitando AEIN0002 e CRC.
                player=path/'world/players'/('01'+uuid.UUID(A_UUID).hex+'.aein')
                data=bytearray(player.read_bytes());assert data[:8]==b'AEIN0002' and len(data)==245
                data[236]=8;data[237:241]=bytes(4);data[-4:]=struct.pack('>I',zlib.crc32(data[:-4]));player.write_bytes(data)
                process=launch(survival);target=joined_pair();strike(a,target);strike(a,target)
                b.until(lambda:abs(attribute(b,'generic.health')-15.6)<0.0001)
                assert snapshot(a)[0][0]==(268,1,1)
                b.until(lambda:armor(b)[0]==(310,1,1))
                assert abs(attribute(b,'generic.health')-15.6)<0.0001,'burst de ataques ultrapassou cooldown'
                a.application(b'\x1b'+bytes(8)+item_bytes(SOUP)+bytes([10,1]));snapshot(a)
                packet=b'\x1f'+struct.pack('>iiiB',0,0,0,255)+struct.pack('>ffffffi',0.5,1,0.5,0.5,4,0.5,1)+item_bytes(SOUP)
                # Confirma processamento ordenado de StartUse antes de contar os 1600 ms.
                # Sem barreira, atraso de rede/scheduling reduz o tempo observado pelo servidor.
                a.application(packet);snapshot(a);time.sleep(1.7);a.application(b'\x18'+bytes(8)+b'\x09')
                a.until(lambda:attribute(a,'player.hunger')==14)
                expected=snapshot(a);assert expected[0][1]==(281,1,0)
                close_clients();stop(process);process=None
                victim=path/'world/players'/('01'+uuid.UUID(B_UUID).hex+'.aein')
                saved_health=read_vitals(victim)
                # A regeneração pode ocorrer durante os 1600 ms de consumo da sopa.
                assert 15.5999<=saved_health<20 and abs(saved_health%1-0.6)<0.0001,saved_health
                process=launch(survival);joined_pair()
                assert snapshot(a)==expected
                assert abs(attribute(b,'generic.health')-saved_health)<0.0001 and armor(b)[0]==(310,1,1)
                close_clients();stop(process);process=None
                assert not (path/'world/pending.aetx').exists()
                return {'result':'PASS','fractional_chest_top_without_server_correction':'PASS','historical_interact_fixed_be64':'PASS','wasm_second_participant_veto_preserves_health_and_both_inventories':'PASS','melee_damage_weapon_and_armor_wear':'PASS','attack_burst_rate_limited':'PASS','soup_consumed_and_bowl_returned':'PASS','joint_restart_health_armor_weapon_food':'PASS','original_iphone_ui':'NOT VERIFIED','full_survival':'PARTIAL'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                for client in [a,b]:
                    if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
