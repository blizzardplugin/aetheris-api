#!/usr/bin/env python3
"""Mundo histórico → CLI real → servidor UDP 84 → restart sem acesso à origem.

Fixtures Python independentes; não substituem um mundo real nem o cliente original.
"""
import gzip
import hashlib
import json
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from historical_world_smoke import make_anvil, make_leveldb, log_records, length
from mcpe_smoke import Client, chunks, login, public, start, stop, wait_ready
from smoke import ROOT, free_port


def tag(kind, name, payload, le=False):
    name = name.encode()
    return bytes([kind])+struct.pack('<H' if le else '>H', len(name))+name+payload


def integer(name, number, le=False):
    return tag(3, name, struct.pack('<i' if le else '>i', number), le)


def text(name, value, le=False):
    value = value.encode()
    return tag(8, name, struct.pack('<H' if le else '>H', len(value))+value, le)


def compound(fields):
    return b'\x0a\0\0'+fields+b'\0'


def history(le):
    order = '<' if le else '>'
    position = tag(9, 'Pos', b'\x06'+struct.pack(order+'i3d', 3, 5.5, 4, 5.5), le)
    entity = text('id', 'Sheep', le)+position+tag(2, 'Health', struct.pack(order+'h', 8), le)
    entity += integer('Age', -2000, le)+tag(1, 'Color', b'\x06', le)+tag(1, 'Sheared', b'\x01', le)+b'\0'
    item = tag(1, 'Slot', b'\x03', le)+tag(2, 'id', struct.pack(order+'h', 264), le)
    item += tag(1, 'Count', b'\x02', le)+tag(2, 'Damage', bytes(2), le)+b'\0'
    chest = text('id', 'Chest', le)+b''.join(integer(k, n, le) for k, n in zip(('x', 'y', 'z'), (2, 4, 2)))
    chest += tag(9, 'Items', b'\x0a'+struct.pack(order+'i', 1)+item, le)+b'\0'
    sign = text('id', 'Sign', le)+b''.join(integer(k, n, le) for k, n in zip(('x', 'y', 'z'), (3, 4, 2)))
    sign += text('Text1', 'Mundo brasileiro migrado', le)+b'\0'
    tick = b''.join(integer(k, n, le) for k, n in [('x', 8), ('y', 4), ('z', 8), ('i', 8), ('t', 2000)])+b'\0'
    return entity, chest, sign, tick


def level_metadata(root, le):
    order = '<' if le else '>'
    value = tag(4, 'RandomSeed', struct.pack(order+'q', 0), le)
    value += b''.join(integer(k, n, le) for k, n in [('SpawnX', 0), ('SpawnY', 4), ('SpawnZ', 0), ('Time', 6000)])
    raw = compound(value) if le else compound(tag(10, 'Data', value+b'\0'))
    (root/'level.dat').write_bytes(struct.pack('<II', 3, len(raw))+raw if le else gzip.compress(raw))


def prepare(root, name):
    folder = root/('region' if name == 'anvil' else 'db')
    folder.mkdir()
    (make_anvil if name == 'anvil' else make_leveldb)(folder)
    level_metadata(root, name == 'leveldb')
    entity, chest, sign, tick = history(name == 'leveldb')
    if name == 'anvil':
        path = folder/'r.0.0.mca'
        data = bytearray(path.read_bytes())
        location = struct.unpack_from('>I', data, 0)[0]
        offset, reserved = (location >> 8)*4096, (location & 255)*4096
        count = struct.unpack_from('>I', data, offset)[0]
        raw = bytearray(zlib.decompress(data[offset+5:offset+4+count]))
        at = raw.index(b'\x07\0\x06Blocks')+13
        for x, y, z, ident in [(2, 4, 2, 54), (3, 4, 2, 63), (8, 4, 8, 8)]:
            raw[at+(y << 8)+(z << 4)+x] = ident
        records = tag(9, 'Entities', b'\x0a'+struct.pack('>i', 1)+entity)
        records += tag(9, 'TileEntities', b'\x0a'+struct.pack('>i', 2)+chest+sign)
        records += tag(9, 'TileTicks', b'\x0a'+struct.pack('>i', 1)+tick)
        compressed = zlib.compress(raw[:-2]+records+raw[-2:])
        packet = struct.pack('>I', len(compressed)+1)+b'\x02'+compressed
        assert len(packet) <= reserved
        data[offset:offset+reserved] = packet+bytes(reserved-len(packet))
        path.write_bytes(data)
    else:
        # PMMP 2.x LevelDB.php: tiles='1', entities='2', ticks='3'.
        terrain = bytearray(83200)
        for x in range(16):
            for z in range(16):
                at = (x << 11)+(z << 7)
                terrain[at:at+4] = bytes([7, 3, 3, 1])
        terrain[49152:65536] = b'\xff'*16384
        terrain[81920:82176] = bytes([4])*256
        terrain[82176:] = struct.pack('>I', 0x01020304)*256
        for x, y, z, ident in [(2, 4, 2, 54), (3, 4, 2, 63), (8, 4, 8, 8)]:
            terrain[(x << 11)+(z << 7)+y] = ident
        values = [(b'0', terrain), (b'1', b'\x0a\0\0'+chest+b'\x0a\0\0'+sign),
                  (b'2', b'\x0a\0\0'+entity), (b'3', b'\x0a\0\0'+tick)]
        body = b''.join(b'\x01'+length(bytes(8)+key)+length(value) for key, value in values)
        # Novo WAL vivo. O leitor segue o manifesto e as sequências sem escrever na fonte.
        (folder/'000002.log').write_bytes(log_records([struct.pack('<QI', 100, len(values))+body]))


def digests(path):
    return {str(p.relative_to(path)): hashlib.sha256(p.read_bytes()).hexdigest()
            for p in path.rglob('*') if p.is_file()}


def migrate(cli, source, dest, name, check=False):
    command = [str(cli), 'world', 'migrate', '--format', name, '--source', str(source), '--destination', str(dest), '--json']
    if check:
        command.append('--check')
    result = subprocess.run(command, capture_output=True, text=True, timeout=90, check=True)
    return json.loads(result.stdout)


def run(binary, cli):
    results = {}
    for name in ['anvil', 'leveldb']:
        with tempfile.TemporaryDirectory(prefix='aetheris-migration-udp-') as directory:
            path = Path(directory)
            source = path/'source'
            source.mkdir()
            prepare(source, name)
            before = digests(source)
            dest = path/'converted'
            preview = migrate(cli, source, dest, name, True)
            assert not preview['published'] and not dest.exists()
            report = migrate(cli, source, dest, name)
            assert report['chunks'] == 25 and report['entities'] == 1 and report['containers'] == 1
            assert report['ticks'] == 1 and report['signs'] == 1
            assert before == digests(source) == digests(dest/'archive')
            # O servidor não deve consultar nem mesmo a cópia histórica arquivada.
            source.rename(path/'source-offline')
            (dest/'archive').rename(path/'archive-offline')
            root = ec.generate_private_key(ec.SECP384R1())
            udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
            config = (ROOT/'config/server.toml').read_text()
            config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
            config = config.replace('../data/world', (dest/'world').as_posix()).replace('../plugins/', (ROOT/'plugins').as_posix()+'/')
            config = config.replace('generator = "flat"', 'generator = "imported"')
            config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
            config = config.replace('mob_spawning = true', 'mob_spawning = false')
            with (path/'server.log').open('w+') as log:
                for iteration in range(2):
                    process = client = None
                    try:
                        process = start(binary, config, path, log)
                        wait_ready(process, admin)
                        client = Client(udp)
                        client.handshake()
                        client.application(login(root))
                        client.application(b'\x3d'+struct.pack('>i', 2))
                        client.until(lambda: any(p == b'\x02\0\0\0\x03' for p in client.records))
                        terrain = chunks(client)
                        assert len(terrain) == 25 and terrain[(0, 0)][(2 << 11)+(2 << 7)+4] == 54
                        client.until(lambda: any(p[0] == 0x32 and b'Mundo brasileiro migrado' in p for p in client.records))
                    except Exception:
                        log.seek(0)
                        print(log.read())
                        raise
                    finally:
                        if client:
                            client.close()
                        if process and process.poll() is None:
                            stop(process)
                    state_file = dest/'world/simulation.aesm'
                    raw = state_file.read_bytes()
                    assert raw[:8] == b'AESM0010'
                    assert zlib.crc32(raw[:-4]) == struct.unpack('>I', raw[-4:])[0]
                    state = json.loads(raw[12:-4])
                    assert state['signs'][0]['lines'][0] == 'Mundo brasileiro migrado'
                    assert 0 < state['scheduled_ticks'][0]['ticks'] <= 2000
                    assert any(e['kind'] == 13 and e['mob']['fleece']['color'] == 6 for e in state['entities'])
            results[name] = {'source_unchanged': 'PASS', '25_chunks_udp': 'PASS', 'entities_containers_signs_timers_restart': 'PASS', 'source_and_archive_offline': 'PASS'}
    return {'result': 'PASS', 'formats': results, 'original_client': 'NOT VERIFIED', 'fixture_origin': 'Python independente, layout PMMP 2.x'}


if __name__ == '__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server', ROOT/'target/release/aetheris-cli'), ensure_ascii=False, indent=2))
