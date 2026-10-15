#!/usr/bin/env python3
"""Verifica relevo por seed, spawn, blocos e recuperação real em processo UDP."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import socket
import struct
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client,chunks,login,public,start,stop,wait_ready,movement
from gameplay_latency import place,remove,update
from smoke import ROOT,free_port,http

# Colunas de 25 chunks, seed 12345, ordenadas por (x,z), sem compressão.
# terrain foi capturado também no binário publicado 191f1cc antes desta mudança.
GOLDEN_COLUMNS = {
    "terrain": "e19423ac20deb17bcb0228d079e76dfedea01bff3389b3c7ef2aaa0b8f8d10fc",
    "biomes": "7452ac8ee66ac9e30e0051e8ee6b457db44cd1c9bc41b87d432e4c86831569dc",
    "underground": "15b456c590c1ea2ab5c9ac5e0f1f85072e1a138649700f126eefcd83e78e7b15",
    "nature": "5ee675e536218d67ba6b723c9eb02eb337130b54b8877c378262991f37a9c14e",
}

ORE_HEIGHTS = {56:(5,15),21:(5,31),14:(5,31),73:(5,15),15:(5,63),16:(5,96)}


def underground_content(terrain):
    counts={ore:0 for ore in ORE_HEIGHTS};caves=0
    for data in terrain.values():
        for x in range(16):
            for z in range(16):
                top=data[81920+z*16+x]
                for y in range(top+1):
                    block=data[(x<<11)|(z<<7)|y]
                    if block in ORE_HEIGHTS:
                        minimum,maximum=ORE_HEIGHTS[block]
                        assert minimum<=y<=maximum and top-y>=8
                        counts[block]+=1
                    if block==0:
                        assert 5<=y<=96 and top-y>=8
                        # O teto é opaco: nenhuma luz solar ou de bloco no subsolo inicial.
                        at=(x<<11)|(z<<7)|y;shift=4*(at%2)
                        assert (data[49152+at//2]>>shift)&15==0
                        assert (data[65536+at//2]>>shift)&15==0
                        caves+=1
    assert caves>100 and all(counts.values())
    return {"cave_blocks":caves,"ore_counts":counts}


def mine_underground(client,terrain):
    data=terrain[(0,0)];candidates=[]
    for x in range(1,15):
        for z in range(1,15):
            sx,sz=x-1,z
            if (sx,sz) in ((0,0),(2,0),(2,1)):continue
            top=data[81920+sz*16+sx]
            for y in range(5,min(top-8,96)+1):
                ore=data[(x<<11)|(z<<7)|y]
                if ore in ORE_HEIGHTS:candidates.append((top-y,sx+sz,y,x,z,ore,sx,sz,top))
    assert candidates,"fixture precisa de minério no chunk inicial"
    _,_,y,x,z,ore,sx,sz,top=min(candidates)
    def travel(start,end):
        steps=max(1,math.ceil(max(abs(b-a) for a,b in zip(start,end))))
        for step in range(1,steps+1):
            px,py,pz=(a+(b-a)*step/steps for a,b in zip(start,end))
            client.application(movement(px,py+1.62,pz));time.sleep(0.06)
            client.receive()
    # Voo acima da maior superfície do chunk, sem teleporte nem atravessar paredes.
    flight=max(data[81920:82176])+3
    travel((0.5,data[81920]+1,0.5),(0.5,flight,0.5))
    travel((0.5,flight,0.5),(sx+0.5,flight,sz+0.5))
    travel((sx+0.5,flight,sz+0.5),(sx+0.5,top+1,sz+0.5))
    # Descer pelo próprio poço mantém cada quebra dentro do alcance autoritativo.
    for level in range(top,y-1,-1):
        if data[(sx<<11)|(sz<<7)|level]!=0:
            marker=len(client.records);client.application(remove(sx,level,sz))
            client.until(lambda:any(update(p,sx,level,sz,0) for p in client.records[marker:]))
        client.application(movement(sx+0.5,level+1.62,sz+0.5));time.sleep(0.055)
        client.receive()
    marker=len(client.records);client.application(remove(x,y,z))
    expected=b"\x16"+struct.pack(">Hfffi",2001,x+0.5,y+0.5,z+0.5,ore)
    client.until(lambda:any(update(p,x,y,z,0) for p in client.records[marker:]) and expected in client.records[marker:])
    assert not any(p[0]==0x10 and p[33]==1 for p in client.records),"descida válida recebeu correção"
    return {"ore_block_id":ore,"position":[x,y,z],"shaft_xz":[sx,sz],"shaft_min_y":y,"shaft_max_y":top,"break_effect":"PASS","movement_without_correction":"PASS"}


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
                content=underground_content(terrain) if generator=="underground" else None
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
                mined=mine_underground(client,terrain) if generator=="underground" else None
                if mined:
                    assert b"aetheris_movement_corrections_total 0" in http(port,"/metrics")[1]
                client.close();stop(process)
                process=start(binary,config,path,output);processes.append(process);wait_ready(process,port)
                again,reloaded=joined()
                assert reloaded[(0,0)][(tx<<11)|(tz<<7)|(target_top+1)]==1
                assert reloaded[(0,0)][(bx<<11)|(bz<<7)|broken_top]==0
                assert hashlib.sha256(reloaded[(-1,-1)]).hexdigest()==untouched
                if mined:
                    x,y,z=mined["position"]
                    assert reloaded[(0,0)][(x<<11)|(z<<7)|y]==0
                    sx,sz=mined["shaft_xz"]
                    assert all(reloaded[(0,0)][(sx<<11)|(sz<<7)|level]==0 for level in range(mined["shaft_min_y"],mined["shaft_max_y"]+1))
                again.close();stop(process)
                return {"result":"PASS","generator":generator,"terrain_25_chunks":"PASS","initial_25_chunk_columns_sha256":initial_hash,"biome_ids_observed":sorted(biome_ids),"surface_spawn":"PASS","block_overlay_restart":"PASS","untouched_seed_regeneration":"PASS","underground_content":content,"underground_mining_restart":mined,"original_iphone_terrain":"NOT VERIFIED"}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                for process in processes:
                    if process.poll() is None:process.kill();process.wait(timeout=5)
                for client in clients:client.socket.close()


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("--binary",type=Path,default=ROOT/"target/release/aetheris-server")
    parser.add_argument("--generator",choices=("terrain","biomes","underground","all"),default="all")
    args=parser.parse_args();generators=("terrain","biomes","underground") if args.generator=="all" else (args.generator,)
    print(json.dumps([run(args.binary.resolve(),generator) for generator in generators],ensure_ascii=False,indent=2))
