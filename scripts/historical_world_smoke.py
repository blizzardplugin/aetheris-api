#!/usr/bin/env python3
"""Fixtures independentes Anvil/LevelDB → servidor UDP real → overlay/reinício, fonte intacta."""
import hashlib
import json
from pathlib import Path
import struct
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import ROOT, Client, chunks, login, public, start, stop, wait_ready


def varint(value):
    result = bytearray()
    while value >= 128:
        result.append((value & 127) | 128); value >>= 7
    result.append(value)
    return bytes(result)


def length(value):
    return varint(len(value)) + value


def tag(kind, name, value):
    name = name.encode()
    return bytes([kind]) + struct.pack('>H', len(name)) + name + value


def array(name, value):
    return tag(7, name, struct.pack('>i', len(value)) + value)


def region_chunk(x, z):
    section = tag(1, 'Y', b'\0')
    section += array('Blocks', bytes([7])*256 + bytes([3])*512 + bytes([1])*256 + bytes(3072))
    section += array('Data', bytes(2048)) + array('SkyLight', b'\xff'*2048) + array('BlockLight', bytes(2048)) + b'\0'
    level = tag(3, 'xPos', struct.pack('>i', x)) + tag(3, 'zPos', struct.pack('>i', z))
    level += tag(9, 'Sections', b'\x0a'+struct.pack('>i', 1)+section)
    level += tag(11, 'HeightMap', struct.pack('>i', 256)+struct.pack('>i', 3)*256)
    level += tag(11, 'BiomeColors', struct.pack('>i', 256)+struct.pack('>I', 0x01020304)*256)
    level += tag(1, 'TerrainPopulated', b'\x01') + tag(1, 'TerrainGenerated', b'\x01') + b'\0'
    return zlib.compress(b'\x0a\0\0'+tag(10, 'Level', level)+b'\0')


def make_anvil(root):
    regions = {}
    for x in range(-2, 3):
        for z in range(-2, 3):
            key = (x//32, z//32)
            data = regions.setdefault(key, bytearray(8192))
            compressed = region_chunk(x, z)
            sectors = (len(compressed)+5+4095)//4096
            offset = len(data)//4096
            index = (z % 32)*32+(x % 32)
            struct.pack_into('>I', data, index*4, (offset<<8)|sectors)
            payload = struct.pack('>I', len(compressed)+1)+b'\x02'+compressed
            data.extend(payload+bytes(sectors*4096-len(payload)))
    for (x, z), data in regions.items():
        (root/f'r.{x}.{z}.mca').write_bytes(data)


CRC_TABLE = []
for byte in range(256):
    crc = byte
    for _ in range(8):
        crc = (crc >> 1) ^ (0x82f63b78 if crc & 1 else 0)
    CRC_TABLE.append(crc)


def masked_crc(data):
    crc = 0xffffffff
    for byte in data:
        crc = CRC_TABLE[(crc ^ byte) & 255] ^ (crc >> 8)
    crc ^= 0xffffffff
    return (((crc >> 15) | (crc << 17)) + 0xa282ead8) & 0xffffffff


def log_records(records):
    result = bytearray()
    for record in records:
        first = True
        while record:
            remaining = 32768 - len(result) % 32768
            if remaining < 7:
                result.extend(bytes(remaining)); remaining = 32768
            n = min(len(record), remaining - 7)
            last = n == len(record)
            kind = 1 if first and last else 2 if first else 4 if last else 3
            payload = record[:n]
            result.extend(struct.pack('<IHB', masked_crc(bytes([kind])+payload), n, kind)+payload)
            record = record[n:]; first = False
    return bytes(result)


def make_leveldb(root):
    terrain = bytearray(83200)
    for x in range(16):
        for z in range(16):
            i = (x<<11)|(z<<7)
            terrain[i:i+4] = bytes([7, 3, 3, 1])
    terrain[49152:65536] = b'\xff'*16384
    terrain[81920:82176] = bytes([3])*256
    terrain[82176:] = struct.pack('>I', 0x01020304)*256
    batches = []
    seq = 1
    for x in range(-2, 3):
        for z in range(-2, 3):
            prefix = struct.pack('<ii', x, z)
            body = b'\x01'+length(prefix+b'v')+length(b'\x02')
            body += b'\x01'+length(prefix+b'f')+length(b'\x03')
            body += b'\x01'+length(prefix+b'0')+length(terrain)
            batches.append(struct.pack('<QI', seq, 3)+body); seq += 3
    edit = b'\x01'+length(b'leveldb.BytewiseComparator')+b'\x02'+varint(1)+b'\x03'+varint(2)+b'\x04'+varint(seq-1)
    (root/'CURRENT').write_bytes(b'MANIFEST-000001\n')
    (root/'MANIFEST-000001').write_bytes(log_records([edit]))
    (root/'000001.log').write_bytes(log_records(batches))


def digest(root):
    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in root.iterdir()}


def run(binary):
    root_key = ec.generate_private_key(ec.SECP384R1())
    results = {}
    for index, (format_name, factory) in enumerate([('anvil', make_anvil), ('leveldb', make_leveldb)]):
        with tempfile.TemporaryDirectory(prefix='aetheris-historical-') as directory:
            path = Path(directory); source = path/'source'; source.mkdir(); factory(source); before = digest(source)
            udp, port = 19450+index, 9140+index
            config = (ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{port}')
            config = config.replace('../plugins/', (ROOT/'plugins').as_posix()+'/').replace('path = "../data/world"', f'path = "{path}/overlay"')
            config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root_key)+'"]')
            config += f'\n[world.source]\nformat = "{format_name}"\npath = "{source}"\n'
            processes, clients = [], []
            with (path/'server.log').open('w+') as output:
                try:
                    for iteration in range(2):
                        process = start(binary, config, path, output); processes.append(process); wait_ready(process, port)
                        client = Client(udp); clients.append(client); client.handshake(); client.application(login(root_key)); client.application(b'\x3d'+struct.pack('>i',2))
                        client.until(lambda: any(p==b'\x02\0\0\0\x03' for p in client.records))
                        terrain = chunks(client)
                        assert len(terrain)==25
                        assert terrain[(0,0)][3] == (1 if iteration==0 else 0)
                        assert terrain[(-1,-1)][3]==1
                        if iteration==0:
                            client.application(b'\x12'+bytes(8)+struct.pack('>iiB',0,0,3))
                            client.until(lambda:any(p[0]==0x13 and p[9:11]==b'\x03\0' for p in client.records))
                        client.close(); stop(process)
                        assert digest(source)==before, 'fonte histórica alterada'
                    results[format_name] = {'source_load_25_chunks':'PASS','overlay_restart':'PASS','source_unchanged':'PASS'}
                except Exception:
                    output.seek(0); print(output.read()); raise
                finally:
                    for client in clients: client.socket.close()
                    for process in processes:
                        if process.poll() is None: process.terminate(); process.wait(timeout=15)
    return {'result':'PASS','formats':results,'original_client':'NOT VERIFIED','fixtures':'independentes, geradas em Python'}


if __name__=='__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server'), ensure_ascii=False, indent=2))
