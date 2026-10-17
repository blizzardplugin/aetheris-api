#!/usr/bin/env python3
"""Transmissão de lagos/ruínas derivados por landscape_probe, incluindo materiais e persistência."""
import argparse
import hashlib
import json
from pathlib import Path
import socket
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import chunks,public,start,stop,wait_ready
from inventory_crafting_smoke import connect
from smoke import ROOT,free_port

# Derivados de cargo run --release -p aetheris-world --example landscape_probe, seed 12345.
FIXTURES=[('spawn',0,0,None),('lake',-1429,-809,62),('ruin',-1499,-964,60)]
GOLDEN_COLUMNS={'spawn':'5ee675e536218d67ba6b723c9eb02eb337130b54b8877c378262991f37a9c14e','lake':'09086ba72afed7bebf4afaaf5b08d63433c69aac900c9f296ff1dae5b605ad90','ruin':'a7140245b2a6de911f7ddfe5718f902d73682b623fd730040ddabeef3a6a0954'}


def run(binary):
    results=[]
    for kind,x,z,level in FIXTURES:
        root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
        with tempfile.TemporaryDirectory(prefix='aetheris-landscape-') as directory:
            path=Path(directory);config=(ROOT/'config/landscape.toml').read_text()
            config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
            config=config.replace('../data/world-landscape',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
            config=config.replace('spawn = [0.5, 4.0, 0.5]',f'spawn = [{x+0.5},4.0,{z+0.5}]')
            config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
            process=None;client=None
            with (path/'server.log').open('w+') as log:
                try:
                    process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                    terrain=chunks(client);assert len(terrain)==25
                    data=terrain[(x//16,z//16)];at=(x%16<<11)|(z%16<<7)
                    if level is None:level=data[81920+(z%16)*16+x%16]
                    assert data[at]==7 and data[81920+(z%16)*16+x%16]==level
                    if kind=='lake':assert data[at+level]==9 and data[at+level-4]==82 and data[at+level+1]==0
                    elif kind=='ruin':assert data[at+level]==98 and data[at+level+1]==0
                    digest=hashlib.sha256(b''.join(terrain[pos] for pos in sorted(terrain))).hexdigest()
                    reference=zlib.decompress((ROOT/'scripts/fixtures'/f'landscape-{kind}.columns.zlib').read_bytes())
                    assert hashlib.sha256(reference).hexdigest()==GOLDEN_COLUMNS[kind], 'fixture não corresponde ao golden histórico'
                    assert len(reference)==25*83204
                    for i,pos in enumerate(sorted(terrain)):
                        expected=reference[i*83204:(i+1)*83204]
                        actual=terrain[pos]
                        assert actual[:49152]+actual[81920:]==expected[:49152]+expected[81920:], 'terreno/metadata/biomas alterados sem nova identidade'
                    client.close();client=None;stop(process)
                    process=start(binary,config,path,log);wait_ready(process,port);client=connect(udp,root)
                    restored=chunks(client)
                    assert restored.keys()==terrain.keys()
                    for pos,actual in restored.items():
                        assert actual[:49152]+actual[81920:]==terrain[pos][:49152]+terrain[pos][81920:]
                    client.close();client=None;stop(process)
                    results.append({'kind':kind,'result':'PASS','center':[x,z],'level':level,'chunks':25,'columns_sha256':digest,'restart_terrain_identical':'PASS'})
                except Exception:
                    log.seek(0);print(log.read());raise
                finally:
                    if client:client.socket.close()
                    if process and process.poll() is None:process.kill();process.wait(timeout=5)
    return {'result':'PASS','fixtures':results,'vanilla_structures_loot_and_entities':'NOT IMPLEMENTED','original_ios':'NOT VERIFIED'}

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
