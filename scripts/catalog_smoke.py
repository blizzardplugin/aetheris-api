#!/usr/bin/env python3
"""Audita todos os pares anunciados e interações reais pelo protocolo 84/RakNet 8."""
import argparse
import hashlib
import json
from pathlib import Path
import socket
import struct
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client,chat,login,public,start,stop,wait_ready,messages
from gameplay_latency import place,update
from smoke import ROOT,free_port

def item_bytes(item):return struct.pack(">HBH",*item)+bytes(2)
def propose(client,item,window=0,slot=0):client.application(b"\x2c"+bytes([window])+struct.pack(">HH",slot,65535)+item_bytes(item))
def confirmed(client,item):
    marker=len(client.records);propose(client,item);propose(client,(510,1,0))
    expected=b"\x2c\x00\x00\x00\xff\xff"+item_bytes(item)
    client.until(lambda:expected in client.records[marker:])

def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-catalog-") as directory:
        path=Path(directory);config=(ROOT/"config/server.toml").read_text()
        config=config.replace("0.0.0.0:19132",f"127.0.0.1:{udp}").replace("127.0.0.1:9090",f"127.0.0.1:{port}")
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        client=None;process=None
        with (path/'server.log').open('w+') as output:
            try:
                process=start(binary,config,path,output);wait_ready(process,port)
                client=Client(udp,raknet_protocol=8);client.handshake();client.application(login(root))
                client.until(lambda:b"\x02\x00\x00\x00\x03" in client.records)
                packet=next(p for p in client.records if p[:2]==b"\x2e\x79")
                count=struct.unpack_from('>H',packet,2)[0];assert count==577
                items=[];offset=4
                for _ in range(count):
                    item=struct.unpack_from('>HBH',packet,offset);assert packet[offset+5:offset+7]==bytes(2)
                    items.append(item);offset+=7
                assert packet[offset:]==bytes(2) and len(set((i,d) for i,n,d in items))==577
                for item in items:confirmed(client,item)
                confirmed(client,(35,64,14));marker=len(client.records)
                use=place(2,3,0);use=use[:-7]+item_bytes((35,64,14));client.application(use)
                client.until(lambda:any(update(p,2,4,0,35) and p[-1]&15==14 for p in client.records[marker:]))
                confirmed(client,(31,64,1));marker=len(client.records)
                client.application(place(3,3,0)[:-7]+item_bytes((31,64,1)))
                client.until(lambda:any(update(p,3,4,0,31) for p in client.records[marker:]))
                confirmed(client,(35,64,14));marker=len(client.records)
                client.application(place(3,4,0)[:-7]+item_bytes((35,64,14)))
                client.until(lambda:any(update(p,3,4,0,35) for p in client.records[marker:]))
                assert not any(update(p,3,5,0,35) for p in client.records[marker:])
                confirmed(client,(264,64,0));marker=len(client.records)
                use=place(2,3,2);client.application(use[:-7]+item_bytes((264,64,0)))
                client.until(lambda:any(update(p,2,4,2,0) for p in client.records[marker:]) and any('mecânica' in m for m in messages(client)))
                helmet=(310,1,0);marker=len(client.records);propose(client,helmet,0x78)
                armor=b"\x1c"+bytes(8)+item_bytes(helmet)+bytes(6)
                client.until(lambda:armor in client.records[marker:]);client.application(armor)
                marker=len(client.records);client.application(b"\x2c\x78\x00\x00\xff\xff\x00\x00")
                client.until(lambda:b"\x1c"+bytes(16) in client.records[marker:])
                marker=len(client.records);client.application(chat('/status'))
                client.until(lambda:any(p[0]==7 for p in client.records[marker:]))
                client.close();client=None;stop(process)
                return {'result':'PASS','announced_and_accepted_variants':577,'catalog_sha256':hashlib.sha256(packet).hexdigest(),'wool_metadata_place':'PASS','plant_replacement_same_cell':'PASS','non_block_not_truncated_or_placed':'PASS','pending_mechanic_explicit':'PASS','armor_equip_mirror_remove':'PASS','all_item_mechanics':'PARTIAL','real_ios':'NOT VERIFIED'}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
