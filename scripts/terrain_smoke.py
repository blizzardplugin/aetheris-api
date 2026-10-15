#!/usr/bin/env python3
"""Verifica relevo por seed, spawn, blocos e recuperação real em processo UDP."""
import argparse
import hashlib
import json
from pathlib import Path
import socket
import struct
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client,chunks,login,public,start,stop,wait_ready
from gameplay_latency import place,remove,update
from smoke import ROOT,free_port

# Colunas de 25 chunks, seed 12345, ordenadas por (x,z), sem compressão.
# terrain foi capturado também no binário publicado 191f1cc antes desta mudança.
GOLDEN_COLUMNS = {
    "terrain": "e19423ac20deb17bcb0228d079e76dfedea01bff3389b3c7ef2aaa0b8f8d10fc",
    "biomes": "7452ac8ee66ac9e30e0051e8ee6b457db44cd1c9bc41b87d432e4c86831569dc",
}


def run(binary, generator="terrain"):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-terrain-") as directory:
        path=Path(directory);config=(ROOT/f"config/{generator}.toml").read_text()
        config=config.replace("0.0.0.0:19132",f"127.0.0.1:{udp}").replace("127.0.0.1:9090",f"127.0.0.1:{port}")
        config=config.replace("../plugins/",(ROOT/"plugins").as_posix()+"/")
        config=config.replace(f'path = "../data/world-{generator}"',f'path = "{(path/"world").as_posix()}"')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        processes=[];clients=[]
        with (path/"server.log").open("w+") as output:
            try:
                process=start(binary,config,path,output);processes.append(process);wait_ready(process,port)
                def joined():
                    client=Client(udp,raknet_protocol=8);clients.append(client);client.handshake();client.application(login(root))
                    client.until(lambda:b"\x02\x00\x00\x00\x03" in client.records)
                    terrain=chunks(client);assert len(terrain)==25
                    return client,terrain
                client,terrain=joined();origin=terrain[(0,0)]
                initial_hash=hashlib.sha256(b"".join(terrain[pos] for pos in sorted(terrain))).hexdigest()
                assert initial_hash==GOLDEN_COLUMNS[generator], "algoritmo mudou sem atualizar identidade/fixture"
                heights=origin[81920:82176];assert len(set(heights))>1
                top=heights[0];assert origin[top] in (1,2,12) and origin[0]==7
                biome_ids=set(origin[82176:83200:4]);assert biome_ids <= {1,2,3,4}
                assert f'generator = "{generator}-v1"' in (path/"world/world.toml").read_text()
                start_packet=next(p for p in client.records if p[0]==9)
                assert struct.unpack_from(">f",start_packet,38)[0]==top+1
                tx,tz=2,0;target_top=heights[tz*16+tx]
                # UseItem.y vem da superfície real; player position no pacote é apenas auxiliar.
                client.application(place(tx,target_top,tz))
                client.until(lambda:any(update(p,tx,target_top+1,tz,1) for p in client.records))
                # Quebra numa coluna vizinha e verifica o overlay após shutdown.
                bx,bz=2,1;broken_top=heights[bz*16+bx]
                client.application(remove(bx,broken_top,bz))
                client.until(lambda:any(update(p,bx,broken_top,bz,0) for p in client.records))
                untouched=hashlib.sha256(terrain[(-1,-1)]).hexdigest()
                client.close();stop(process)
                process=start(binary,config,path,output);processes.append(process);wait_ready(process,port)
                again,reloaded=joined()
                assert reloaded[(0,0)][(tx<<11)|(tz<<7)|(target_top+1)]==1
                assert reloaded[(0,0)][(bx<<11)|(bz<<7)|broken_top]==0
                assert hashlib.sha256(reloaded[(-1,-1)]).hexdigest()==untouched
                again.close();stop(process)
                return {"result":"PASS","generator":generator,"terrain_25_chunks":"PASS","initial_25_chunk_columns_sha256":initial_hash,"biome_ids_observed":sorted(biome_ids),"surface_spawn":"PASS","block_overlay_restart":"PASS","untouched_seed_regeneration":"PASS","original_iphone_terrain":"NOT VERIFIED"}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                for process in processes:
                    if process.poll() is None:process.kill();process.wait(timeout=5)
                for client in clients:client.socket.close()


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("--binary",type=Path,default=ROOT/"target/release/aetheris-server")
    parser.add_argument("--generator",choices=("terrain","biomes","all"),default="all")
    args=parser.parse_args();generators=("terrain","biomes") if args.generator=="all" else (args.generator,)
    print(json.dumps([run(args.binary.resolve(),generator) for generator in generators],ensure_ascii=False,indent=2))
