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


def run(binary):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-terrain-") as directory:
        path=Path(directory);config=(ROOT/"config/terrain.toml").read_text()
        config=config.replace("0.0.0.0:19132",f"127.0.0.1:{udp}").replace("127.0.0.1:9090",f"127.0.0.1:{port}")
        config=config.replace("../plugins/",(ROOT/"plugins").as_posix()+"/")
        config=config.replace('path = "../data/world-terrain"',f'path = "{(path/"world").as_posix()}"')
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
                heights=origin[81920:82176];assert len(set(heights))>1
                top=heights[0];assert origin[top]==2 and origin[0]==7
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
                return {"result":"PASS","terrain_25_chunks":"PASS","surface_spawn":"PASS","block_overlay_restart":"PASS","untouched_seed_regeneration":"PASS","original_iphone_terrain":"NOT VERIFIED"}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                for process in processes:
                    if process.poll() is None:process.kill();process.wait(timeout=5)
                for client in clients:client.socket.close()


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument("--binary",type=Path,default=ROOT/"target/release/aetheris-server")
    print(json.dumps(run(parser.parse_args().binary.resolve()),ensure_ascii=False,indent=2))
