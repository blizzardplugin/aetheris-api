#!/usr/bin/env python3
"""Cliente UDP independente: crafting atômico, reconexão e inventário durável/corrompido."""
import argparse
from pathlib import Path
import json
import socket
import struct
import tempfile
import time
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client,login,public,start,stop,wait_ready,messages
from catalog_smoke import confirmed,propose,item_bytes
from gameplay_latency import place,update
from smoke import ROOT,free_port,http


def read_item(packet,at):
    ident=struct.unpack_from('>H',packet,at)[0]
    if ident==0:return (0,0,0),at+2
    ident,count,data=struct.unpack_from('>HBH',packet,at)
    length=struct.unpack_from("<H",packet,at+5)[0];assert length<=512 and at+7+length<=len(packet)
    return (ident,count,data),at+7+length


def inventory(packet):
    assert packet[:2]==b'\x2e\x00'
    size=struct.unpack_from('>H',packet,2)[0];assert size==45
    at=4;slots=[]
    for _ in range(size):
        item,at=read_item(packet,at);slots.append(item)
    count=struct.unpack_from('>H',packet,at)[0];assert count==9
    links=struct.unpack_from('>9i',packet,at+2)
    assert at+2+count*4==len(packet)
    return slots[:36],links


CRAFTING_COUNT = 469
FURNACE_COUNT = 27


def book_entries(packet):
    """Independent protocol-84 decoder, including returned containers and furnace types."""
    assert packet[0] == 0x2f and len(packet) <= 1_048_576
    count = struct.unpack_from('>I', packet, 1)[0]
    assert count <= 1024
    at = 5; crafting = []; furnaces = []
    for _ in range(count):
        kind, size = struct.unpack_from('>II', packet, at); at += 8; end = at + size
        assert end <= len(packet) - 1
        if kind in (2, 3):
            packed = struct.unpack_from('>I', packet, at)[0]; at += 4
            output, at = read_item(packet, at)
            assert at == end and output[1] == 1
            furnaces.append((packed if kind == 2 else packed >> 16,
                             None if kind == 2 else packed & 65535, output))
            continue
        if kind == 0:
            n = struct.unpack_from('>I', packet, at)[0]; at += 4; width = height = 0
        else:
            assert kind == 1
            width, height = struct.unpack_from('>II', packet, at); at += 8
            assert 1 <= width <= 3 and 1 <= height <= 3
            n = width * height
        assert 1 <= n <= 9
        inputs = []
        for _ in range(n):
            item, at = read_item(packet, at); inputs.append(item)
        n = struct.unpack_from('>I', packet, at)[0]; at += 4
        assert 1 <= n <= 4
        outputs = []
        for _ in range(n):
            item, at = read_item(packet, at); outputs.append(item)
        ident = packet[at:at+16]; at += 16
        assert at == end and len(ident) == 16
        crafting.append(dict(kind=kind, uuid=ident, inputs=inputs, outputs=outputs,
                             width=width, height=height))
    assert packet[at:] == b'\x01'
    assert len({r['uuid'] for r in crafting}) == len(crafting)
    return crafting, furnaces


def book(packet):
    crafting, _ = book_entries(packet)
    return [(r['kind'], r['uuid'], r['inputs'], r['outputs'][0], r['width'], r['height'])
            for r in crafting]


def craft(client,recipe,output=None,inputs=None):
    kind,ident,ingredients,result,_,_=recipe
    ingredients=ingredients if inputs is None else inputs
    result=result if output is None else output
    raw=lambda item:bytes(2) if item[0]==0 else item_bytes(item)
    packet=b'\x30\x00'+struct.pack('>I',kind)+ident+struct.pack('>I',len(ingredients))
    packet+=b''.join(raw(item) for item in ingredients)+struct.pack('>I',1)+raw(result)
    marker=len(client.records);client.application(packet)
    client.until(lambda:any(p[:2]==b'\x2e\x00' for p in client.records[marker:]))
    return inventory(next(p for p in reversed(client.records[marker:]) if p[:2]==b'\x2e\x00'))


def connect(port,root,name='ClienteBR',identity='00112233-4455-4677-8899-aabbccddeeff',ack_interval=0.0):
    client=Client(port,raknet_protocol=8,ack_interval=ack_interval);client.handshake();client.application(login(root,name=name,identity=identity))
    client.until(lambda:b'\x02\x00\x00\x00\x03' in client.records)
    return client


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-inventory-') as directory:
        path=Path(directory);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        process=None;client=None
        with (path/'server.log').open('w+') as log:
            try:
                process=start(binary,config,path,log);wait_ready(process,port)
                client=connect(udp,root)
                recipes=book(next(p for p in client.records if p[0]==0x2f));assert len(recipes)==CRAFTING_COUNT
                assert [recipe[3][0] for recipe in recipes[158:161]]==[395,395,389]
                recipe=recipes[0];assert recipe[2]==[(17,1,0)] and recipe[3]==(5,4,0)
                confirmed(client,(17,2,0))
                before=craft(client,recipe,output=(5,64,0))
                assert before[0][0]==(17,2,0) and any('Crafting recusado' in m for m in messages(client))
                first=craft(client,recipe);assert first[0][0]==(17,1,0)
                assert sum(n for i,n,d in first[0] if (i,d)==(5,0))==68
                second=craft(client,recipe);assert second[0][0]==(0,0,0)
                assert sum(n for i,n,d in second[0] if (i,d)==(5,0))==72
                assert craft(client,recipe)==second  # Repetição sem material não cria itens.
                table=next(r for r in recipes if r[3]==(58,1,0) and r[2]==[(5,1,0)]*4)
                result=craft(client,table);assert sum(n for i,n,d in result[0] if (i,d)==(5,0))==68 and (58,1,0) in result[0]
                pickaxe=next(r for r in recipes if r[3]==(270,1,0))
                assert craft(client,pickaxe)==result  # Sem bancada aberta e sem materiais: rollback.
                confirmed(client,(58,1,0));marker=len(client.records)
                client.application(place(2,3,0)[:-7]+item_bytes((58,1,0)))
                client.until(lambda:any(update(p,2,4,0,58) for p in client.records[marker:]))
                confirmed(client,(5,3,0));propose(client,(280,2,0),slot=1)
                client.application(place(2,4,0)[:-7]+item_bytes((5,3,0)))
                made=craft(client,pickaxe);assert (270,1,0) in made[0]
                confirmed(client,(5,3,0));propose(client,(280,2,0),slot=1)
                marker=len(client.records);client.application(b'\x2b\x00')
                client.until(lambda:b'\x2b\x00' in client.records[marker:])
                closed=inventory(next(p for p in reversed(client.records[marker:]) if p[:2]==b'\x2e\x00'))
                assert craft(client,pickaxe)==closed
                confirmed(client,(264,23,0));propose(client,(264,23,0),slot=20)
                marker=len(client.records);propose(client,(310,1,0),window=0x78)
                armor=b'\x1c'+bytes(8)+item_bytes((310,1,0))+bytes(6)
                client.until(lambda:armor in client.records[marker:])
                client.application(b'\x1b'+bytes(8)+item_bytes((264,23,0))+bytes([29,2]))
                # Close+snapshot seguido de login com outra conexão/chave/nome, mesma UUID.
                client.close();client=None
                deadline=time.monotonic()+4
                while time.monotonic()<deadline:
                    if b'aetheris_players_online 0' in http(port,'/metrics')[1]:break
                    time.sleep(.05)
                client=connect(udp,root,name='OutroNomeBR')
                inv=inventory(next(p for p in client.records if p[:2]==b'\x2e\x00'))
                assert inv[0][20]==(264,23,0) and inv[1][2]==29
                assert armor in client.records
                expected_equipment=b'\x1b'+bytes(8)+item_bytes((264,23,0))+bytes([20,2])
                assert expected_equipment in client.records
                client.close();client=None;stop(process)
                files=list((path/'world/players').glob('*.aein'));assert len(files)==1
                saved=files[0].read_bytes();assert len(saved)==239
                process=start(binary,config,path,log);wait_ready(process,port)
                client=connect(udp,root)
                assert inventory(next(p for p in client.records if p[:2]==b'\x2e\x00'))==inv
                assert armor in client.records;client.close();client=None;stop(process)
                corrupt=bytearray(saved);corrupt[40]^=1
                invalid_catalog=bytearray(saved);invalid_catalog[25:27]=struct.pack('>H',510)
                invalid_catalog[-4:]=struct.pack('>I',zlib.crc32(invalid_catalog[:-4]))
                for rejected_snapshot in (corrupt,invalid_catalog):
                    files[0].write_bytes(rejected_snapshot)
                    process=start(binary,config,path,log);wait_ready(process,port)
                    client=Client(udp,raknet_protocol=8);client.handshake();client.application(login(root))
                    client.until(lambda:any(p[0]==5 for p in client.records))
                    assert not any(p[0]==9 for p in client.records)
                    assert files[0].read_bytes()==rejected_snapshot
                    client.socket.close();client=None;stop(process)
                return {'result':'PASS','recipes_announced':len(recipes),'forged_output_rollback':'PASS','materials_consumed_and_result_inserted':'PASS','replay_without_materials_rejected':'PASS','table_requirement':'PASS','reconnect_uuid_and_authority_scoping':'PASS','restart_slots_armor_hotbar_selected':'PASS','corrupt_inventory_preserved_login_denied':'PASS','catalog_invalid_with_valid_crc_preserved':'PASS','original_ios_crafting':'NOT VERIFIED','survival':'NOT EXERCISED BY THIS TEST'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
