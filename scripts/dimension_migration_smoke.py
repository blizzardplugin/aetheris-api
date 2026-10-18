#!/usr/bin/env python3
"""Independent Anvil/LevelDB fixtures: dimensions, global players, palette, mounts and restart."""
import gzip
import json
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import tempfile
import time
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from migration_smoke import prepare, history, tag, text, integer, compound, digests
from historical_world_smoke import log_records, length
from mcpe_smoke import chat, public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from survival_systems_smoke import content
from books_maps_smoke import nbt, tile, map_rect
from smoke import ROOT, free_port


def item(slot, ident, le):
    order = '<' if le else '>'
    return tag(1, 'Slot', bytes([slot]), le)+tag(2, 'id', struct.pack(order+'h', ident), le)+tag(1, 'Count', b'\x01', le)+tag(2, 'Damage', bytes(2), le)+b'\0'


def entities(le):
    order = '<' if le else '>'
    def listing(name, values):
        return tag(9, name, b'\x0a'+struct.pack(order+'i', len(values))+b''.join(values), le)
    def mob(name, ident, extra=b''):
        position = tag(9, 'Pos', b'\x06'+struct.pack(order+'i3d', 3, 5.5, 4., 5.5), le)
        return text('id', name, le)+position+tag(4, 'UniqueID', struct.pack(order+'q', ident), le)+tag(2, 'Health', struct.pack(order+'h', 10), le)+tag(1, 'Invulnerable', b'\x01', le)+extra+b'\0'
    boat = mob('Boat', 10, tag(1, 'woodID', b'\x05', le)+listing('Passengers', [mob('Cow', 20)]))
    horse = mob('Horse', 30, listing('Passengers', [mob('Skeleton', 40)]))
    rabbit = mob('Rabbit', 50, tag(1, 'RabbitType', b'\x05', le))
    villager = mob('Villager', 60, tag(1, 'Profession', b'\x04', le))
    return [boat, horse, rabbit, villager]


def frame(le):
    fields = text('id', 'ItemFrame', le)
    fields += b''.join(integer(k, n, le) for k, n in [('x', 6), ('y', 4), ('z', 2)])
    return fields+tag(10, 'Item', item(0, 358, le), le)+tag(1, 'ItemRotation', b'\x03', le)+b'\0'


def fixture(source, name):
    prepare(source, name)
    le = name == 'leveldb'
    dimension = -1  # Java palette maps use -1 even when the target database uses Nether=1
    data = source/'data'
    data.mkdir()
    colors = bytes([6])*16384  # grass, full brightness; exact vanilla palette conversion
    mapping = integer('dimension', dimension)+tag(1, 'scale', b'\0')
    mapping += tag(7, 'colors', struct.pack('>i', len(colors))+colors)
    (data/'map_0.dat').write_bytes(gzip.compress(compound(tag(10, 'data', mapping+b'\0'))))
    identities = {'ClienteBR': '01'+'00112233445546778899aabbccddeeff'}
    if not le:
        nether = source/'DIM-1'
        nether.mkdir()
        shutil.copytree(source/'region', nether/'region')
        shutil.copy2(source/'level.dat', nether/'level.dat')
        file = nether/'region/r.0.0.mca'
        region = bytearray(file.read_bytes())
        location = struct.unpack_from('>I', region)[0]
        at, reserved = (location >> 8)*4096, (location & 255)*4096
        size = struct.unpack_from('>I', region, at)[0]
        raw = bytearray(zlib.decompress(region[at+5:at+4+size]))
        blocks = raw.index(b'\x07\0\x06Blocks')+13
        raw[blocks+(4 << 8)+(2 << 4)+6] = 199
        raw[blocks+(4 << 8)+(1 << 4)+6] = 1
        old_entity, chest, sign, _ = history(False)
        old = tag(9, 'Entities', b'\x0a'+struct.pack('>i', 1)+old_entity)
        replacement = tag(9, 'Entities', b'\x0a'+struct.pack('>i', 4)+b''.join(entities(False)))
        assert old in raw
        raw = raw.replace(old, replacement)
        old = tag(9, 'TileEntities', b'\x0a'+struct.pack('>i', 2)+chest+sign)
        replacement = tag(9, 'TileEntities', b'\x0a'+struct.pack('>i', 3)+chest+sign+frame(False))
        assert old in raw
        compressed = zlib.compress(raw.replace(old, replacement))
        packet = struct.pack('>I', len(compressed)+1)+b'\x02'+compressed
        assert len(packet) <= reserved
        region[at:at+reserved] = packet+bytes(reserved-len(packet))
        file.write_bytes(region)
        (source/'players').mkdir()
        profile = tag(9, 'Inventory', b'\x0a'+struct.pack('>i', 1)+item(9, 358, False))
        (source/'players/clientebr.dat').write_bytes(zlib.compress(compound(profile)))
    else:
        terrain = bytearray(83200)
        for x in range(16):
            for z in range(16):
                at = (x << 11)+(z << 7)
                terrain[at:at+4] = bytes([7, 3, 3, 1])
        terrain[49152:65536] = b'\xff'*16384
        terrain[81920:82176] = bytes([4])*256
        terrain[82176:] = struct.pack('>I', 0x01020304)*256
        batches, sequence = [], 1000
        for x in range(-2, 3):
            for z in range(-2, 3):
                prefix = struct.pack('<iii', x, z, 1)
                columns = bytearray(terrain)
                records = [(prefix+b'v', b'\x02')]
                if x == z == 0:
                    columns[(6 << 11)+(2 << 7)+4] = 199
                    columns[(6 << 11)+(1 << 7)+4] = 1
                    records += [(prefix+b'1', compound(frame(True)[:-1])),
                                (prefix+b'2', b''.join(compound(e[:-1]) for e in entities(True)))]
                records.append((prefix+b'0', columns))
                body = b''.join(b'\x01'+length(key)+length(value) for key, value in records)
                batches.append(struct.pack('<QI', sequence, len(records))+body)
                sequence += len(records)
        profile = tag(9, 'Inventory', b'\x0a'+struct.pack('<i', 1)+item(0, 358, True), True)
        profile += integer('DimensionId', 0, True)+tag(4, 'UniqueID', struct.pack('<q', 123), True)
        profile += integer('PlayerLevel', 2, True)+tag(5, 'PlayerLevelProgress', struct.pack('<f', 0.5), True)
        record = compound(profile)
        batches.append(struct.pack('<QI', sequence, 1)+b'\x01'+length(b'~local_player')+length(record))
        (source/'db/000003.log').write_bytes(log_records(batches))
        identities = {'leveldb:~local_player': identities['ClienteBR']}
    return identities


def snapshot(world):
    raw = (world/'simulation.aesm').read_bytes()
    assert raw[:8] == b'AESM0013'
    assert zlib.crc32(raw[:-4]) == struct.unpack_from('>I', raw, len(raw)-4)[0]
    return json.loads(raw[12:-4])


def run(binary, cli):
    results = {}
    for name in ['anvil', 'leveldb']:
        with tempfile.TemporaryDirectory(prefix='aetheris-dimensions-') as directory:
            path = Path(directory)
            source, dest = path/'source', path/'converted'
            source.mkdir()
            identities = path/'identities.json'
            identities.write_text(json.dumps(fixture(source, name)))
            original = digests(source)
            command = [str(cli), 'world', 'migrate', '--format', name, '--source', str(source), '--destination', str(dest), '--identities', str(identities), '--json']
            preview = json.loads(subprocess.run(command+['--check'], capture_output=True, text=True, check=True, timeout=90).stdout)
            assert not preview['published'] and not dest.exists()
            report = json.loads(subprocess.run(command, capture_output=True, text=True, check=True, timeout=90).stdout)
            assert report['chunks'] == 50 and report['entities'] == 7 and report['players'] == 1
            assert len(report['dimensions']) == 1 and report['dimensions'][0]['name'] == 'nether'
            assert original == digests(source) == digests(dest/'archive')
            main = snapshot(dest/'world')
            extra = snapshot(dest/'worlds/nether')
            assert main['documents']['maps'][0]['locked']
            assert not extra['documents']['maps'][0].get('locked', False)
            assert main['documents']['maps'][0]['id'] != extra['documents']['maps'][0]['id']
            assert main['documents']['maps'][0]['pixels'][0] == extra['documents']['maps'][0]['pixels'][0] == 0x7fb238ff
            assert any(e.get('riding') for e in extra['legacy']['entities'])
            assert any(e.get('variant') == 4 for e in extra['legacy']['entities'])
            source.rename(path/'source-offline')
            (dest/'archive').rename(path/'archive-offline')
            key = ec.generate_private_key(ec.SECP384R1())
            udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
            config = (ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
            config = config.replace('../data/world', str(dest/'world')).replace('../plugins/', str(ROOT/'plugins')+'/')
            config = config.replace('generator = "flat"', 'generator = "imported"').replace('mob_spawning = true', 'mob_spawning = false')
            config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(key)+'"]')
            (path/'aetheris.yml').write_bytes((dest/'aetheris-worlds.yml').read_bytes())
            child = dest/'dimensions/nether.toml'
            child.write_text(child.read_text().replace('mob_spawning = true', 'mob_spawning = false'))
            access = dest/'world.administration'
            access.mkdir()
            (access/'access.json').write_text(json.dumps({'operators': ['clientebr']}))
            with (path/'server.log').open('w+') as log:
                for iteration in range(2):
                    process = client = None
                    try:
                        process = start(binary, config, path, log)
                        wait_ready(process, admin)
                        client = connect(udp, key, ack_interval=0.05)
                        root_inventory = content(client)
                        assert root_inventory[0][0] == 358
                        root_map = int(nbt(root_inventory[0][3])['map_uuid'])
                        marker = len(client.records)
                        client.application(b'\x3c'+struct.pack('>Q', root_map))
                        client.until(lambda: any(p[0] == 0x3b and map_rect(p)[0] == root_map and map_rect(p)[3][0] == 0x7fb238ff for p in client.records[marker:]))
                        def command(line, expected):
                            time.sleep(.55)
                            marker = len(client.records)
                            client.application(chat('/'+line))
                            client.until(lambda: any(p[:2] == b'\x07\0' and expected.encode() in p for p in client.records[marker:]))
                        command('worldload nether', 'Carregamento solicitado')
                        command('worldinfo nether', 'nether: seed=0')
                        def transfer(world):
                            time.sleep(.55)
                            marker = len(client.records)
                            client.application(chat('/worldtp '+world))
                            client.until(lambda: b'\x02\0\0\0\x03' in client.records[marker:] and any(p[:2] == bytes([0x36, 1 if world == "nether" else 0]) and len(p) == 15 and p[-1] == 0 for p in client.records[marker:]), seconds=15)
                        transfer('nether')
                        client.until(lambda: tile(client, (6, 4, 2)) is not None)
                        assert content(client) != root_inventory
                        native_map = int(tile(client, (6, 4, 2))['Item']['tag']['map_uuid'])
                        assert native_map != root_map
                        marker = len(client.records)
                        client.application(b'\x3c'+struct.pack('>Q', native_map))
                        client.until(lambda: any(p[0] == 0x3b and map_rect(p)[0] == native_map and map_rect(p)[3][0] == 0x7fb238ff for p in client.records[marker:]))
                        client.until(lambda: any(p[0] == 0x24 and p[-1] == 1 for p in client.records))
                        for index, variant in [(16, 4), (18, 5)]:
                            assert any(len(p) == 12 and p[0] == 0x22 and p[9:] == bytes([index, variant, 0x7f]) for p in client.records)
                        transfer('default')
                        assert content(client) == root_inventory
                    except Exception:
                        log.flush()
                        print((path/'server.log').read_text()[-16000:])
                        raise
                    finally:
                        if client:
                            client.close()
                        if process:
                            stop(process)
                    saved = snapshot(dest/'worlds/nether')
                    assert any(e.get('riding') for e in saved['legacy']['entities'])
                    assert saved['documents']['maps'][0]['id'] == extra['documents']['maps'][0]['id']
            results[name] = 'PASS: preview/archive/2 realms/palette/global inventory/links/variants/UDP/restart without source'
    return {'result': 'PASS', 'formats': results, 'original_client': 'NOT VERIFIED', 'git_publication': False}


if __name__ == '__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server', ROOT/'target/release/aetheris-cli'), ensure_ascii=False, indent=2))
