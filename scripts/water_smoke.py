#!/usr/bin/env python3
"""Baldes e propagação reais via UDP: fonte, níveis, queda, coleta e restart."""
import argparse
from pathlib import Path
import json
import socket
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import chunks,public,start,stop,wait_ready
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed,propose,item_bytes
from gameplay_latency import place,update
from smoke import ROOT,free_port,http


def use(client,x,y,z,item):client.application(place(x,y,z)[:-7]+item_bytes(item))


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-water-') as directory:
        path=Path(directory);config=(ROOT/'config/server.toml').read_text()
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
        config=config.replace('../data/world',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        process=None;client=None
        with (path/'server.log').open('w+') as log:
            try:
                process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                full=(325,1,8);empty=(325,1,0);confirmed(client,full)
                marker=len(client.records);use(client,2,3,0,full)
                client.until(lambda:any(update(p,2,4,0,8) and p[-1]&15==0 for p in client.records[marker:]))
                client.until(lambda:any(update(p,3,4,0,8) and p[-1]&15==1 for p in client.records[marker:]))
                marker=len(client.records);use(client,4,7,0,full)
                client.until(lambda:any(update(p,4,6,0,8) and p[-1]&15==8 for p in client.records[marker:]))
                confirmed(client,empty);marker=len(client.records);use(client,4,7,0,empty)
                client.until(lambda:any(update(p,4,7,0,0) for p in client.records[marker:]))
                client.until(lambda:any(update(p,4,6,0,0) for p in client.records[marker:]),seconds=12)
                marker=len(client.records);propose(client,(510,1,0))
                expected=b'\x2c\x00\x00\x00\xff\xff'+item_bytes(full)
                client.until(lambda:expected in client.records[marker:])
                metrics=http(port,'/metrics')[1].decode()
                values={line.split()[0]:float(line.split()[1]) for line in metrics.splitlines() if line and line[0]!='#'}
                assert values['aetheris_water_updates_total']>0 and values['aetheris_water_pending_updates']<=8192
                client.close();client=None;stop(process)
                process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                terrain=chunks(client);data=terrain[(0,0)];index=(2<<11)|4
                assert data[index]==8  # Fonte persistida; o worker reativa a água sem gerar chunks extras.
                client.close();client=None;stop(process)
                return {'result':'PASS','bucket_source_and_horizontal_level':'PASS','falling_level_8':'PASS','source_collection_and_retraction':'PASS','collected_bucket_authoritative':'PASS','restart_source_persistence':'PASS','water_updates_observed':values['aetheris_water_updates_total'],'pending_within_quota':True,'lava_swimming_and_infinite_sources':'EXERCISED BY DEDICATED PHYSICS TESTS','survival_breath':'NOT EXERCISED BY THIS TEST','original_ios':'NOT VERIFIED'}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
