#!/usr/bin/env python3
"""Fixture própria parada → dois clientes UDP → Sharpness fracionário/armadura → restart."""
import json
from pathlib import Path
import socket
import struct
import tempfile
import uuid
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT,free_port,http
from mcpe_smoke import start,stop,wait_ready,public
from inventory_crafting_smoke import connect
from survival_progress_smoke import attribute,peer,strike,read_vitals

A='00000000-0000-4000-8000-000000006201'
B='00000000-0000-4000-8000-000000006202'

def seed(path,identity,attacker):
    # Layout documentado AEIN0009, sem PHP, credenciais nem arquivos do operador.
    key=b'\x01'+uuid.UUID(identity).bytes
    data=bytearray(b'AEIN0009'+key)
    for slot in range(40):
        ident=268 if attacker and slot==0 else (310+slot-36 if not attacker and slot>=36 else 0)
        data.extend(struct.pack('>HBH',ident,int(ident!=0),0))
        powers=bytearray(25)
        if attacker and slot==0:powers[9]=1
        data.extend(powers+bytes(32+4+827))
    data.extend(bytes([0])+bytes([255])*8+b'\0\x01')
    data.extend(struct.pack('>BBHHH',20,16,500,0,0 if attacker else 625))
    data.extend(struct.pack('>I',zlib.crc32(data)))
    path.mkdir(exist_ok=True)
    file=path/(key.hex()+'.aein');file.write_bytes(data)
    return file

def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp,admin=free_port(socket.SOCK_DGRAM),free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-precision-') as directory:
        path=Path(directory)
        config=(ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config=config.replace('../data/world',str(path/'world')).replace('../plugins/',str(ROOT/'plugins')+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys=["'+public(root)+'"]')
        config=config.replace('mob_spawning = true','mob_spawning = false').replace('pvp = false','pvp = true')
        config=config.replace('[gameplay]','[gameplay]\ngame_mode="survival"')
        process=a=b=None
        with (path/'server.log').open('w+') as output:
            try:
                process=start(binary,config,path,output);wait_ready(process,admin);stop(process);process=None
                seed(path/'world/players',A,True);victim=seed(path/'world/players',B,False)
                process=start(binary,config,path,output);wait_ready(process,admin)
                a=connect(udp,root,name='AtacanteBR',identity=A,ack_interval=.02)
                b=connect(udp,root,name='VitimaBR',identity=B,ack_interval=.02)
                assert attribute(b,'generic.health')==19.9375
                a.until(lambda:peer(a,'VitimaBR') is not None)
                strike(a,peer(a,'VitimaBR'))
                b.until(lambda:attribute(b,'generic.health')==18.6875)
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                a.close();b.close();a=b=None;stop(process);process=None
                assert read_vitals(victim)==18.6875
                process=start(binary,config,path,output);wait_ready(process,admin)
                b=connect(udp,root,name='VitimaBR',identity=B,ack_interval=.02)
                assert attribute(b,'generic.health')==18.6875
                b.close();b=None;stop(process);process=None
                assert not (path/'world/pending.aetx').exists()
                return {'result':'PASS','protocol':84,'fractional_login_health':19.9375,'sharpness_I_plus_wood_sword':6.25,'diamond_armor_damage':1.25,'network_and_restart_health':18.6875,'original_client':'NOT VERIFIED'}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                for client in [a,b]:
                    if client:client.socket.close()
                if process and process.poll() is None:process.terminate();process.wait(timeout=15)

if __name__=='__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server'),ensure_ascii=False,indent=2))
