#!/usr/bin/env python3
"""Expansão offline e UDP: cotas, quadrantes, reinício e preservação do terreno salvo."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import socket
import struct
import subprocess
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from gameplay_latency import place, update
from inventory_crafting_smoke import connect
from mcpe_smoke import chunks, public, start, stop, wait_ready
from smoke import ROOT, free_port, http


def terrain_digest(data):
    # Luz lateral muda legitimamente conforme vizinhos ficam residentes.
    return hashlib.sha256(data[:49152] + data[81920:]).hexdigest()


def saved_world(path):
    result = {}
    for file in path.glob('chunk_*.aech'):
        data = file.read_bytes()
        assert len(data) == 83228 and data[:8] == b'AECH0001'
        x, z, size, crc = struct.unpack_from('<iiII', data, 8)
        assert size == 83204 and file.name == f'chunk_{x}_{z}.aech'
        assert zlib.crc32(data[24:]) == crc
        result[file.name] = terrain_digest(data[24:])
    return result


def network(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    phases = [(-17.5, -16.5), (511.5, -513.5), (999950.5, -999950.5),
              (-999950.5, 999950.5), (0.5, 0.5), (-17.5, -16.5)]
    with tempfile.TemporaryDirectory(prefix='aetheris-growth-udp-') as directory:
        path = Path(directory)
        original = (ROOT/'config/climate.toml').read_text()
        original = original.replace('../data/world-climate', str(path/'world'))
        original = original.replace('../plugins/', str(ROOT/'plugins')+'/')
        original = original.replace('[gameplay]', '[gameplay]\nmob_spawning = false\nagriculture_random_tick_speed = 0')
        original = original.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        original = original.replace('cache_mb = 16', 'cache_mb = 8')
        baseline = {}
        placed = None
        samples = []
        for phase, (x, z) in enumerate(phases):
            udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
            config = original.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
            radius = 4 if phase == len(phases)-1 else 2
            cache_mb = 16 if radius == 4 else 8
            config = config.replace('view_distance = 2', f'view_distance = {radius}')
            config = config.replace('cache_mb = 8', f'cache_mb = {cache_mb}')
            config = config.replace('spawn = [0.5, 4.0, 0.5]', f'spawn = [{x}, 4.0, {z}]')
            process = client = None
            with (path/f'server-{phase}.log').open('w+') as log:
                try:
                    process = start(binary, config, path, log)
                    wait_ready(process, admin)
                    client = connect(udp, root, ack_interval=0.02)
                    terrain = chunks(client)
                    center = (int(x//16), int(z//16))
                    expected = {(center[0]+dx, center[1]+dz) for dx in range(-radius,radius+1) for dz in range(-radius,radius+1)}
                    assert terrain.keys() == expected, (phase, center, terrain.keys())
                    start_packet = next(p for p in client.records if p[0] == 9)
                    assert abs(struct.unpack_from('>f', start_packet, 34)[0] - x) < 0.1
                    if phase == 0:
                        player_y = struct.unpack_from('>f', start_packet, 38)[0]
                        for dx, dz in [(2,0),(-2,0),(1,1),(-1,-1)]:
                            bx, bz = int(x//1)+dx, int(z//1)+dz
                            data = terrain[(bx//16,bz//16)]
                            y = data[81920+(bz%16)*16+bx%16]
                            block = data[(bx%16<<11)|(bz%16<<7)|y]
                            if block in (1,2,3,7,12,13,17,18,79,82,98) and abs(y-player_y)<5:
                                placed = (bx,y+1,bz)
                                marker = len(client.records)
                                client.application(place(bx,y,bz))
                                client.until(lambda:any(update(p,bx,y+1,bz,1) for p in client.records[marker:]))
                                break
                        assert placed is not None, 'fixture sem apoio próximo'
                    if phase == len(phases)-1:
                        bx, y, bz = placed
                        data = terrain[(bx//16,bz//16)]
                        assert data[(bx%16<<11)|(bz%16<<7)|y] == 1
                    metrics = http(admin,'/metrics')[1].decode()
                    loaded = next(int(line.split()[1]) for line in metrics.splitlines() if line.startswith('aetheris_loaded_chunks '))
                    assert len(expected) <= loaded <= (84 if radius == 4 else 42), loaded
                    client.close(); client = None
                    stop(process); process = None
                    current = saved_world(path/'world')
                    assert all(current.get(name) == value for name,value in baseline.items()), 'expansão alterou terreno salvo'
                    baseline = current
                    samples.append({'center_chunk':center, 'received_chunks':len(terrain), 'resident_chunks':loaded, 'stored_chunks':len(current), 'view_distance':radius, 'cache_mb':cache_mb})
                except Exception:
                    log.seek(0)
                    print(log.read())
                    raise
                finally:
                    if client:
                        client.socket.close()
                    if process and process.poll() is None:
                        process.kill(); process.wait(timeout=5)
        assert len(baseline) >= 100
        return {'result':'PASS', 'generator':'climate-v1', 'phases':samples,
                'maximum_view_distance':4, 'existing_terrain_preserved':'PASS', 'block_mutation_restart':'PASS',
                'coordinate_quadrants_and_region_boundaries':'PASS', 'original_ios':'NOT VERIFIED'}


def run(args):
    profiles = []
    for kind in ('flat','terrain','biomes','underground','nature','landscape','climate'):
        command = [str(args.probe.resolve()), '--generator',kind, '--chunks',str(args.chunks),
                   '--cache-entries','8','--seed','12345']
        result = subprocess.run(command, capture_output=True, text=True, check=True, timeout=600)
        profiles.append(json.loads(result.stdout))
    if args.large_chunks:
        result = subprocess.run([str(args.probe.resolve()),'--generator','flat','--chunks',str(args.large_chunks),
                                 '--cache-entries','8','--seed','-2147483648'], capture_output=True,text=True,check=True,timeout=600)
        profiles.append(json.loads(result.stdout))
    cgroup = {}
    for filename in ('cpu.max','memory.max'):
        path = Path('/sys/fs/cgroup')/filename
        if path.exists():
            cgroup[filename] = path.read_text().strip()
    return {'result':'PASS', 'offline_profiles':profiles,
            'network':network(args.binary.resolve()) if not args.offline_only else 'NOT RUN (offline-only)',
            'conditions':{'platform':platform.platform(),'cpu_count':os.cpu_count(), 'cgroup':cgroup,
                          'concurrent_probes':1,'warmup_chunks':0,'filesystem':'diretório temporário do SO; fsync real',
                          'network_latency_or_commercial_density':'NOT MEASURED'},
            'vanilla_same_seed_chunks':'NOT IMPLEMENTED; geradores próprios, sem identidade com o executável vanilla', 'publication':False}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--probe',type=Path,default=ROOT/'target/release/examples/world_growth_probe')
    parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server')
    parser.add_argument('--chunks',type=int,default=32)
    parser.add_argument('--large-chunks',type=int,default=0)
    parser.add_argument('--offline-only',action='store_true')
    args = parser.parse_args()
    if not 16 <= args.chunks <= 16384 or args.large_chunks and not 16 <= args.large_chunks <= 16384:
        parser.error('chunks deve estar em 16..16384')
    print(json.dumps(run(args),ensure_ascii=False,indent=2))
