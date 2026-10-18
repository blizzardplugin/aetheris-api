#!/usr/bin/env python3
"""PMMP API 2/Slapper fixtures → CLI → protocolo 84 → restart sem fonte/arquivo.

Fixtures independentes em Python, sem executar PHP ou usar dados do operador.
"""
import gzip
import json
from pathlib import Path
import socket
import struct
import subprocess
import tempfile
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from migration_smoke import prepare, history, tag, text, integer, compound, digests
from historical_world_smoke import log_records, length
from mcpe_smoke import Client, login, public, start, stop, wait_ready, chunks, chat, messages
from survival_systems_smoke import content, move_item
from smoke import ROOT, free_port, http


def records(le):
    order = '<' if le else '>'
    def listing(name, kind, count, values):
        return tag(9, name, bytes([kind])+struct.pack(order+'i', count)+values, le)
    npc = text('id', 'SlapperHuman', le)
    npc += listing('Pos', 6, 3, struct.pack(order+'3d', 2.5, 4., 0.5))
    npc += listing('Rotation', 5, 2, struct.pack(order+'2f', 90., 15.))
    npc += text('CustomName', 'Olá {player}', le)+integer('NameVisibility', 2, le)
    npc += tag(10, 'Commands', text('0', 'rca {player} /status', le)+b'\0', le)
    # Human::saveNBT uses binary TAG_String rather than TAG_Byte_Array.
    skin = text('Name', 'Standard_Custom', le)+tag(8, 'Data', struct.pack(order+'H', 8192)+bytes([128])*8192, le)
    npc += tag(10, 'Skin', skin+b'\0', le)+b'\0'
    spawner = text('id', 'MobSpawner', le)
    for key, value in [('x', 3), ('y', 4), ('z', 3), ('EntityId', 13), ('Delay', 1),
                       ('MinSpawnDelay', 20), ('MaxSpawnDelay', 20), ('SpawnCount', 1),
                       ('MaxNearbyEntities', 2), ('SpawnRange', 1)]:
        spawner += integer(key, value, le)
    return npc, spawner+b'\0'


def extra_tiles(le):
    order = '<' if le else '>'
    out = []
    for x, block, name, fields in [
        (6, 199, 'ItemFrame', tag(10, 'Item', tag(2, 'id', struct.pack(order+'h',264),le)+tag(2,'Damage',bytes(2),le)+tag(1,'Count',b'\x01',le)+b'\0',le)+tag(1,'ItemRotation',b'\x07',le)+tag(5,'ItemDropChance',struct.pack(order+'f',0.),le)),
        (7, 140, 'FlowerPot', tag(2,'item',struct.pack(order+'h',38),le)+integer('mData',4,le)),
        (8, 144, 'Skull', tag(1,'SkullType',b'\x03',le)+tag(1,'Rot',b'\x0c',le)),
        (9, 118, 'Cauldron',tag(2,'PotionId',struct.pack(order+'h',5),le)+tag(1,'SplashPotion',b'\x01',le)+integer('CustomColor',0x123456,le)),
        (10,151,'DLDetector',b''),
        (11,116,'EnchantTable',text('CustomName','Mesa histórica',le)),
    ]:
        out.append((x,block,text('id',name,le)+integer('x',x,le)+integer('y',4,le)+integer('z',2,le)+fields+b'\0'))
    return out


def fixture(source, name, players, plugins):
    prepare(source, name)
    le = name == 'leveldb'
    entity, chest, sign, tick = history(le)
    npc, spawner = records(le)
    tiles = extra_tiles(le)
    if not le:
        path = source/'region/r.0.0.mca'
        data = bytearray(path.read_bytes())
        loc = struct.unpack_from('>I', data)[0]
        at, reserved = (loc >> 8)*4096, (loc & 255)*4096
        size = struct.unpack_from('>I', data, at)[0]
        raw = bytearray(zlib.decompress(data[at+5:at+4+size]))
        blocks = raw.index(b'\x07\0\x06Blocks')+13
        raw[blocks+(4 << 8)+(3 << 4)+3] = 52
        raw[blocks+(4 << 8)+(1 << 4)+6] = 1
        for x, block, _ in tiles:
            raw[blocks+(4 << 8)+(2 << 4)+x] = block
        old = tag(9, 'Entities', b'\x0a'+struct.pack('>i', 1)+entity)
        new = tag(9, 'Entities', b'\x0a'+struct.pack('>i', 2)+entity+npc)
        raw = raw.replace(old, new)
        old = tag(9, 'TileEntities', b'\x0a'+struct.pack('>i', 2)+chest+sign)
        new = tag(9, 'TileEntities', b'\x0a'+struct.pack('>i', 3+len(tiles))+chest+sign+spawner+b''.join(tile for _,_,tile in tiles))
        assert old in raw
        compressed = zlib.compress(raw.replace(old, new))
        packet = struct.pack('>I', len(compressed)+1)+b'\x02'+compressed
        assert len(packet) <= reserved
        data[at:at+reserved] = packet+bytes(reserved-len(packet))
        path.write_bytes(data)
    else:
        terrain = bytearray(83200)
        for x in range(16):
            for z in range(16):
                at = (x << 11)+(z << 7)
                terrain[at:at+4] = bytes([7, 3, 3, 1])
        terrain[49152:65536] = b'\xff'*16384
        terrain[81920:82176] = bytes([4])*256
        terrain[82176:] = struct.pack('>I', 0x01020304)*256
        for x, y, z, ident in [(2, 4, 2, 54), (3, 4, 2, 63), (8, 4, 8, 8), (3, 4, 3, 52)]:
            terrain[(x << 11)+(z << 7)+y] = ident
        terrain[(6 << 11)+(1 << 7)+4] = 1
        for x,block,_ in tiles:
            terrain[(x << 11)+(2 << 7)+4] = block
        values = [(b'0', terrain), (b'1', compound(chest[:-1])+compound(sign[:-1])+compound(spawner[:-1])+b''.join(compound(tile[:-1]) for _,_,tile in tiles)),
                  (b'2', compound(entity[:-1])+compound(npc[:-1])), (b'3', compound(tick[:-1]))]
        body = b''.join(b'\x01'+length(bytes(8)+key)+length(value) for key, value in values)
        (source/'db/000002.log').write_bytes(log_records([struct.pack('<QI', 100, len(values))+body]))
    # Real PHP profiles are zlib-compressed big-endian NBT; inventory mirror duplicates no items.
    extra = integer('RepairCost', 7)+text('PluginOwner', 'Brasil')+text('PluginPayload', 'abcdef'*4000)
    extra += tag(10, 'display', text('Name', 'Espada histórica')+integer('PluginColor', 9)+b'\0')
    def item(slot, ident, nbt=b'', mirror=False):
        out = tag(1, 'Slot', bytes([slot]))+tag(2, 'id', struct.pack('>h', ident))
        out += tag(1, 'Count', b'\x01')+tag(2, 'Damage', bytes(2))
        if nbt:
            out += tag(10, 'tag', nbt+b'\0')
        if mirror:
            out += tag(1, 'TrueSlot', b'\0')
        return out+b'\0'
    book = text('author', 'ClienteBR')+text('title', 'Memórias')+integer('generation', 1)
    page = 'Página histórica'.encode()
    book += tag(9, 'pages', b'\x08'+struct.pack('>iH', 1, len(page))+page)
    inventory = item(0, 267, extra, True)+item(9, 267, extra)+item(10, 387, book)+item(11, 358)+item(100, 310)
    profile = tag(9, 'Inventory', b'\x0a'+struct.pack('>i', 5)+inventory)
    profile += integer('XpTotal', 5000)+integer('XpLevel', 2)+tag(5, 'XpP', struct.pack('>f', 0.5))+integer('XpSeed', -12345)+tag(2, 'Health', struct.pack('>h', 17))
    players.mkdir()
    (players/'clientebr.dat').write_bytes(zlib.compress(compound(profile)))
    (plugins/'Slapper').mkdir(parents=True)
    (plugins/'Slapper/config.yml').write_bytes(b'cooldown: 1\n')
    data = source/'data'
    data.mkdir()
    colors = bytes([0x12, 0x34, 0x56, 0xff])*16384
    mapping = integer('xCenter', 32)+integer('zCenter', 48)+tag(1, 'scale', b'\x01')
    mapping += tag(7, 'colors', struct.pack('>i', len(colors))+colors)
    (data/'map_0.dat').write_bytes(gzip.compress(compound(tag(10, 'data', mapping+b'\0'))))


def state(dest):
    raw = (dest/'world/simulation.aesm').read_bytes()
    assert raw[:8] == b'AESM0012'
    assert zlib.crc32(raw[:-4]) == struct.unpack('>I', raw[-4:])[0]
    return json.loads(raw[12:-4])


def run(binary, cli):
    results = {}
    for name in ['anvil', 'leveldb']:
        with tempfile.TemporaryDirectory(prefix='aetheris-full-migration-') as directory:
            path = Path(directory)
            source = path/'source'
            source.mkdir()
            players, plugins, dest = path/'players', path/'plugins', path/'converted'
            fixture(source, name, players, plugins)
            before = [digests(p) for p in [source, players, plugins]]
            identities = path/'identities.json'
            identities.write_text(json.dumps({'ClienteBR': '01'+'00112233445546778899aabbccddeeff'}))
            command = [str(cli), 'world', 'migrate', '--format', name, '--source', str(source),
                       '--destination', str(dest), '--players', str(players), '--plugins-data', str(plugins),
                       '--identities', str(identities), '--json']
            preview = json.loads(subprocess.run(command+['--check'], check=True, capture_output=True, text=True, timeout=90).stdout)
            assert not preview['published'] and not dest.exists()
            report = json.loads(subprocess.run(command, check=True, capture_output=True, text=True, timeout=90).stdout)
            assert (report['players'], report['npcs'], report['spawners'], report['plugin_files']) == (1, 1, 1, 1)
            assert (report['historical_tiles'],report['item_nbt_documents']) == (6,1)
            assert before == [digests(p) for p in [source, players, plugins]]
            assert (dest/'archive/players/clientebr.dat').read_bytes() == (players/'clientebr.dat').read_bytes()
            initial = state(dest)
            npc_id = initial['legacy']['npcs'][0]['id']
            assert initial['legacy']['plugins'][0]['bytes'] == list(b'cooldown: 1\n')
            assert initial['documents']['books'][0]['pages'] == ['Página histórica']
            assert initial['documents']['maps'][0]['pixels'][0] == 0x123456ff
            assert initial['players'][0]['experience'] == 22
            assert initial['players'][0]['enchanting_seed'] == (1 << 32)-12345
            for p in [source, players, plugins, dest/'archive']:
                p.rename(p.with_name(p.name+'-offline'))
            key = ec.generate_private_key(ec.SECP384R1())
            udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
            config = (ROOT/'config/server.toml').read_text()
            config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
            config = config.replace('../data/world', (dest/'world').as_posix()).replace('../plugins/', (ROOT/'plugins').as_posix()+'/')
            config = config.replace('generator = "flat"', 'generator = "imported"').replace('mob_spawning = true', 'mob_spawning = false')
            config = config.replace('[gameplay]', '[gameplay]\ngame_mode = "survival"')
            config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(key)+'"]')
            sdk = ROOT/'plugins/sdk-example/target/wasm32-unknown-unknown/release/aetheris_sdk_example.wasm'
            assert sdk.is_file(), 'compile o guest SDK antes do cenário'
            config += f'\n[[plugins]]\nmanifest="{ROOT}/plugins/sdk-example/plugin.toml"\nmodule="{sdk}"\n'
            lua_manifest = path/'lua.toml'
            lua_source = path/'lua.lua'
            lua_manifest.write_text('''name="Slapper"
version="1"
author="Brasil"
description="Dados migrados via Lua isolado"
api_version=1
runtime="lua"
[permissions]
commands=true
legacy_data=true
historical_nbt=true
[limits]
memory_mb=8
execution_fuel=100000
''')
            nbt = initial['legacy']['nbt_records'][0]
            config += f'\n[[lua_plugins]]\nmanifest="{lua_manifest}"\nmodule="{lua_source}"\n'
            first = None
            with (path/'server.log').open('w+') as log:
                for iteration in range(2):
                    process = client = None
                    try:
                        lua_source.write_text(f'''function on_load()
 assert(aetheris.legacy_data_read('config.yml',0,32)=='cooldown: 1\\n')
 assert(aetheris.historical_nbt_size({json.dumps(nbt['key'])})=={len(nbt['bytes'])})
 assert(#aetheris.historical_nbt_read({json.dumps(nbt['key'])},0,4096)=={min(len(nbt['bytes']),4096)})
 aetheris.legacy_data_write('lua.bin',string.char({iteration+1},0,255))
end
function on_enable() aetheris.register_command('historicolua') end
function on_command(_)
 assert(aetheris.legacy_data_read('lua.bin',0,3)==string.char({iteration+1},0,255))
 aetheris.legacy_data_write('command.bin','confirmado')
 aetheris.log('Dados históricos Lua confirmados')
end
function on_disable() aetheris.legacy_data_write('shutdown.bin','fim') end
function on_unload() end
''')
                        process = start(binary, config, path, log)
                        wait_ready(process, admin)
                        # Batch ACKs so 24 KiB item transfers do not flood the default 100 pps limit.
                        client = Client(udp, ack_interval=0.02)
                        client.handshake()
                        client.application(login(key))
                        client.application(b'\x3d'+struct.pack('>i', 2))
                        client.until(lambda: any(p == b'\x02\0\0\0\x03' for p in client.records))
                        assert len(chunks(client)) == 25
                        client.until(lambda: content(client) is not None and any(p[0] == 0x0a and struct.unpack_from('>Q', p, 19)[0] == npc_id for p in client.records))
                        client.until(lambda: all(any(p[0]==0x32 and name in p for p in client.records) for name in [b'FlowerPot',b'Skull',b'Cauldron',b'DLDetector',b'EnchantTable',b'ItemFrame']))
                        inv = content(client)
                        assert [i[0] for i in inv[:3]] == [267, 340, 358]
                        assert b'PluginOwner' in inv[0][3] and b'PluginColor' in inv[0][3] and b'Brasil' in inv[0][3]
                        assert b'abcdef'*4000 in inv[0][3] and len(inv[0][3]) > 24000
                        if first is None:
                            first = inv
                        assert inv == first
                        # Two real conservative proposals exercise the new opaque event identity.
                        move_item(client, 0, 0, 0, 4, 1)
                        client.until(lambda: content(client)[4] == inv[0])
                        move_item(client, 0, 4, 0, 0, 1)
                        client.until(lambda: content(client) == first)
                        import time
                        time.sleep(.55)
                        client.application(chat('/historicolua'))
                        client.until(lambda: 'Dados históricos Lua confirmados' in messages(client))
                        assert b'aetheris_plugin_errors_total 0' in http(admin, "/metrics")[1]
                        assert any(p[0] == 0x38 and bytes([128])*8192 in p for p in client.records)
                        client.until(lambda: any(p[0] == 0x22 and 'Olá ClienteBR'.encode() in p for p in client.records))
                        client.until(lambda: len({struct.unpack_from('>Q', p, 1)[0] for p in client.records if p[0] == 0x0b and struct.unpack_from('>i', p, 9)[0] == 13}) >= 2)
                        marker = len(client.records)
                        client.application(b'\x21\x01'+struct.pack('>Q', npc_id))
                        client.until(lambda: any(p[:2] == b'\x07\0' and b'players=1' in p for p in client.records[marker:]))
                        assert b'aetheris_rate_limited_packets_total 0\n' in http(admin, "/metrics")[1]
                    except Exception:
                        log.seek(0)
                        print(log.read())
                        raise
                    finally:
                        if client:
                            client.close()
                        if process and process.poll() is None:
                            stop(process)
                    saved = state(dest)
                    assert len(saved['legacy']['npcs']) == len(saved['legacy']['spawners']) == 1
                    assert saved['legacy']['npcs'][0]['skin'] == [128]*8192
                    expected = initial['legacy']['plugins'] + [
                        {'path':'Slapper/lua.bin','bytes':[iteration+1,0,255]},
                        {'path':'Slapper/command.bin','bytes':list(b'confirmado')},
                        {'path':'Slapper/shutdown.bin','bytes':list(b'fim')}]
                    assert sorted(saved['legacy']['plugins'],key=lambda f:f['path']) == sorted(expected,key=lambda f:f['path'])
                    assert any(e['kind'] == 13 for e in saved['entities'])
            results[name] = {'preview_no_destination': 'PASS', 'sources_unchanged': 'PASS',
                             'php_inventory_opaque_nbt_transfer_protocol_restart': 'PASS',
                             'slapper_skin_name_click_command_restart': 'PASS',
                             'compiled_wasm_sdk_opaque_transfers': 'PASS',
                             'lua_migrated_files_nbt_commands_shutdown_restart': 'PASS',
                             'large_nbt_24kb_protocol_sdk_transfer_restart': 'PASS',
                             'frames_and_passive_tiles_protocol_restart': 'PASS',
                             'books_maps_plugins_spawner_native_state': 'PASS',
                             'sources_and_archive_offline': 'PASS'}
    return {'result': 'PASS', 'formats': results, 'fixtures': 'Python independentes, PMMP API 2 / Slapper 1.3.0', 'original_client': 'NOT VERIFIED'}


if __name__ == '__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server', ROOT/'target/release/aetheris-cli'), ensure_ascii=False, indent=2))
