#!/usr/bin/env python3
"""Transmite árvores e os dois tipos de ravina em fixtures derivadas do gerador."""
import argparse
import hashlib
import json
from pathlib import Path
import socket
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client,chunks,login,public,start,stop,wait_ready
from smoke import ROOT,free_port

# Localizadas por: cargo run --release -p aetheris-world --example nature_probe.
FIXTURES=[('spawn',0,0,None,None),('tree',-1019,-1013,65,72),('closed_ravine',-1024,898,59,63),('open_ravine',-849,-309,74,53)]

GOLDEN_CENTERS = {'spawn': '918d60c429a429a9f2c1fb97c0f7b0668c82f0d98ba950bb74d4f4e910d2a6fa', 'tree': 'c70f5c6196338e9198709355585d468dc58f7d29c8160042d2fa183acb40c5de', 'closed_ravine': '30bb2dc24a0e8618220c72ee7a523133a70f10b8b6e38f4f48a1a1833dcea5c6', 'open_ravine': 'cbefb8327d608f71d3c95bafc9c14f18afffd3fe0823f42761a454d51fee83dd'}

def run(binary):
    results=[]
    for kind,x,z,before,after in FIXTURES:
        root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
        with tempfile.TemporaryDirectory(prefix='aetheris-nature-') as directory:
            path=Path(directory);config=(ROOT/'config/nature.toml').read_text()
            config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
            config=config.replace('../data/world-nature',(path/'world').as_posix()).replace('../plugins/',(ROOT/'plugins').as_posix()+'/')
            config=config.replace('spawn = [0.5, 4.0, 0.5]',f'spawn = [{x+0.5},4.0,{z+0.5}]')
            config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
            process=None;client=None
            with (path/'server.log').open('w+') as output:
                try:
                    process=start(binary,config,path,output);wait_ready(process,port)
                    client=Client(udp,raknet_protocol=8);client.handshake();client.application(login(root))
                    client.until(lambda:b'\x02\x00\x00\x00\x03' in client.records)
                    terrain=chunks(client);assert len(terrain)==25
                    data=terrain[(x//16,z//16)];lx,lz=x%16,z%16;at=(lx<<11)|(lz<<7)
                    if after is None:after=data[81920+lz*16+lx]
                    # Keep the original full-column checksum anchored to immutable
                    # generator output; runtime sky/block light now evolves per tick.
                    reference=zlib.decompress((ROOT/'scripts/fixtures'/f'nature-{kind}.columns.zlib').read_bytes())
                    assert hashlib.sha256(reference).hexdigest()==GOLDEN_CENTERS[kind], "fixture não corresponde ao golden histórico"
                    assert data[:49152]+data[81920:]==reference[:49152]+reference[81920:], "terreno/metadata/biomas mudaram sem nova identidade"
                    assert data[81920+lz*16+lx]==after and data[at]==7
                    spawn=next(p for p in client.records if p[0]==9)
                    assert struct.unpack_from('>f',spawn,38)[0]==after+1
                    if kind=='tree':assert 17 in data[at+before+1:at+after+1] and data[at+after]==18
                    elif kind=='open_ravine':assert after<before and all(data[at+y]==0 for y in range(after+1,before+1))
                    elif kind=='closed_ravine':assert data[at+before]!=0 and any(data[at+y]==0 for y in range(5,before-10))
                    results.append({'kind':kind,'result':'PASS','world_xz':[x,z],'chunks':25,'height':after,'center_chunk_sha256':hashlib.sha256(data).hexdigest(),'all_25_columns_sha256':hashlib.sha256(b''.join(terrain[pos] for pos in sorted(terrain))).hexdigest()})
                    client.close();client=None;stop(process)
                except Exception:
                    output.seek(0);print(output.read());raise
                finally:
                    if client:client.socket.close()
                    if process and process.poll() is None:process.kill();process.wait(timeout=5)
    return {'result':'PASS','fixtures':results,'real_ios':'NOT VERIFIED'}

if __name__=='__main__':
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
