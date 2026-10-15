#!/usr/bin/env python3
"""Mede gameplay UDP real e uma perda controlada; cliente sintético com ordenação/NACK."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import socket
import struct
import tempfile
import threading
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client, login, public, movement, start, stop, wait_ready
from smoke import ROOT, free_port, http
from benchmark import scalar, bucket_bound


class LossProxy:
    def __init__(self, port):
        self.server=("127.0.0.1",port);self.client=None
        self.socket=socket.socket(socket.AF_INET,socket.SOCK_DGRAM)
        self.socket.bind(("127.0.0.2",port));self.socket.settimeout(0.05)
        self.armed=threading.Event();self.stopping=threading.Event()
        self.dropped=0;self.errors=[]
        self.thread=threading.Thread(target=self.run,daemon=True)
    def __enter__(self):self.thread.start();return self
    def __exit__(self,*_):
        self.stopping.set();self.thread.join(timeout=2);self.socket.close()
        assert not self.thread.is_alive() and not self.errors, "relay UDP falhou"
    def run(self):
        while not self.stopping.is_set():
            try:
                data,peer=self.socket.recvfrom(2048)
                if peer==self.server:
                    if self.armed.is_set() and data and 0x80<=data[0]<=0x8f:
                        self.armed.clear();self.dropped+=1;continue
                    if self.client:self.socket.sendto(data,self.client)
                else:
                    if self.client is None:self.client=peer
                    if peer==self.client:self.socket.sendto(data,self.server)
            except socket.timeout:continue
            except OSError as error:
                self.errors.append(type(error).__name__);break


def update(packet,x,y,z,block):
    return len(packet)==12 and packet[0]==0x13 and struct.unpack_from(">ii",packet,1)==(x,z) and packet[9:11]==bytes([y,block])


def remove(x,y,z):return b"\x12"+bytes(8)+struct.pack(">iiB",x,z,y)


def place(x,y,z):
    return b"\x1f"+struct.pack(">iiiB",x,y,z,1)+struct.pack(">ffffffi",0.5,1,0.5,0.5,4,0.5,0)+struct.pack(">HBH",1,64,0)+bytes(2)


def run(binary,template,samples,verify):
    root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);port=free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-gameplay-latency-") as directory:
        path=Path(directory);config=template.read_text()
        config=config.replace("0.0.0.0:19132",f"127.0.0.1:{udp}").replace("127.0.0.1:9090",f"127.0.0.1:{port}")
        config=config.replace("../plugins/",(ROOT/"plugins").as_posix()+"/")
        config=config.replace('path = "../data/world"',f'path = "{(path/"world").as_posix()}"')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config=config.replace("packets_per_second = 100","packets_per_second = 500")
        client=None
        with (path/"server.log").open("w+") as output:
            process=start(binary,config,path,output)
            try:
                wait_ready(process,port)
                with LossProxy(udp) as proxy:
                    client=Client(udp,raknet_protocol=8);client.endpoint=("127.0.0.2",udp)
                    client.handshake();client.application(login(root))
                    client.until(lambda:b"\x02\x00\x00\x00\x03" in client.records)
                    def barrier():
                        marker=len(client.records)
                        client.application(b"\x2c\x00\x00\x00\xff\xff"+struct.pack(">HBH",264,1,0)+bytes(2))
                        client.until(lambda:any(p[0]==0x2c for p in client.records[marker:]))
                    def correction_count(marker):return sum(p[0]==0x10 and p[33]==1 for p in client.records[marker:])
                    marker=len(client.records)
                    for x in (1.2,1.9,2.6,3.3):client.application(movement(x,5.62,0.5))
                    barrier();walking=correction_count(marker)
                    time.sleep(0.15);client.application(movement(0.5,5.62,0.5));barrier()
                    marker=len(client.records)
                    for y in (6.62,7.62,8.62):client.application(movement(0.5,y,0.5))
                    barrier();flying=correction_count(marker)
                    time.sleep(0.15);client.application(movement(0.5,5.62,0.5));barrier()
                    marker=len(client.records);proxy.armed.set();began=time.monotonic()
                    client.application(remove(2,3,2));client.application(remove(3,3,2))
                    effect=b"\x16"+struct.pack(">Hfffi",2001,2.5,3.5,2.5,2)
                    client.until(lambda:effect in client.records[marker:] and any(update(p,2,3,2,0) for p in client.records[marker:]))
                    recovery=time.monotonic()-began
                    assert proxy.dropped==1 and client.nacks_sent>=1
                    placements=[];effects=[]
                    for _ in range(samples):
                        time.sleep(0.15);marker=len(client.records);began=time.monotonic()
                        client.application(place(2,3,0))
                        client.until(lambda:any(update(p,2,4,0,1) for p in client.records[marker:]))
                        placements.append(time.monotonic()-began)
                        marker=len(client.records);began=time.monotonic();client.application(remove(2,4,0))
                        effect=b"\x16"+struct.pack(">Hfffi",2001,2.5,4.5,0.5,1)
                        client.until(lambda:effect in client.records[marker:])
                        effects.append(time.monotonic()-began)
                    marker=len(client.records);client.application(movement(1000,5.62,1000))
                    client.until(lambda:correction_count(marker)>0)
                    metrics=http(port,"/metrics")[1].decode()
                    if verify:assert walking==0 and flying==0,"movimento legítimo recebeu correção"
                    nacks=client.nacks_sent
                    client.close();client=None
                stop(process)
                def distribution(values):
                    ordered=sorted(values)
                    return {"samples":values,"p50":ordered[math.ceil(len(ordered)*0.50)-1],"p95":ordered[math.ceil(len(ordered)*0.95)-1]}
                return {"result":"PASS" if verify else "MEASURED","walking_burst_corrections":walking,"flying_burst_corrections":flying,
                    "loss_recovery_seconds":recovery,"nacks_sent":nacks,
                    "place_seconds":distribution(placements),"break_effect_seconds":distribution(effects),
                    "illegal_teleport_corrected":True,"tick_p95_bucket_seconds":bucket_bound(metrics,0.95),
                    "tick_overruns_lifetime":scalar(metrics,"aetheris_tick_overruns_total"),"tick_skipped_lifetime":scalar(metrics,"aetheris_tick_skipped_total"),
                    "rss_bytes":scalar(metrics,"aetheris_memory_bytes"),
                    "conditions":{"clients":1,"transport":"RakNet 8 / loopback UDP relay","dropped_server_datagrams":1,"packet_rate_limit_per_ip":500,"world":"flat","view_distance":2,"sample_count":samples,"platform":platform.platform(),"cpu_count":os.cpu_count()},
                    "binary_sha256":hashlib.sha256(binary.read_bytes()).hexdigest(),"config_template_sha256":hashlib.sha256(template.read_bytes()).hexdigest(),
                    "original_iphone_after_change":"NOT VERIFIED","density":"NOT MEASURED"}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                if client:client.socket.close()
                if process.poll() is None:process.kill();process.wait(timeout=5)


if __name__=="__main__":
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary",type=Path,default=ROOT/"target/release/aetheris-server")
    parser.add_argument("--config-template",type=Path,default=ROOT/"config/server.toml")
    parser.add_argument("--samples",type=int,default=3)
    parser.add_argument("--verify",action="store_true")
    args=parser.parse_args()
    if not 1<=args.samples<=20:parser.error("samples deve ser 1..20")
    print(json.dumps(run(args.binary.resolve(),args.config_template,args.samples,args.verify),ensure_ascii=False,indent=2))
