#!/usr/bin/env python3
"""Livros pelo chat 84, mapas nativos, molduras, propriedades, WASM e reinício reais."""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import time
import zlib
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port
from mcpe_smoke import start, stop, wait_ready, public, chat, messages
from inventory_crafting_smoke import connect
from survival_systems_smoke import content, equip, use, slot, raw, read, barrier, AIR, open_window, close as close_window
from gameplay_latency import update


def nbt(data):
    at = 0
    def take(n):
        nonlocal at
        assert n >= 0 and at+n <= len(data)
        b = data[at:at+n]; at += n; return b
    def number(kind):
        return struct.unpack('<'+{1:'b',2:'h',3:'i',4:'q'}[kind], take({1:1,2:2,3:4,4:8}[kind]))[0]
    def text():
        n = struct.unpack('<H', take(2))[0]; return take(n).decode()
    def payload(kind, depth=0):
        assert depth <= 8
        if kind in (1,2,3,4): return number(kind)
        if kind == 8: return text()
        if kind == 9:
            child = take(1)[0]; count = number(3); assert 0 <= count <= 32
            return [payload(child, depth+1) for _ in range(count)]
        assert kind == 10
        result = {}
        while True:
            child = take(1)[0]
            if child == 0: return result
            key = text(); assert key not in result; result[key] = payload(child, depth+1)
    assert take(1) == b'\x0a'; assert text() == ''
    result = payload(10); assert at == len(data); return result


def tile(client, position):
    prefix = b'\x32'+struct.pack('>iii', *position)
    packet = next((p for p in reversed(client.records) if p[:13] == prefix), None)
    return nbt(packet[13:]) if packet else None


def map_rect(packet):
    assert packet[0] == 0x3b
    ident, flags = struct.unpack_from('>QI', packet, 1); assert ident > 0 and flags == 6
    scale, count = struct.unpack_from('>BI', packet, 13); assert scale <= 4 and count in (0,1)
    at = 18+count*4
    width, height, x, z = struct.unpack_from('>iiii', packet, at); at += 16
    assert width == 128 and height == 8 and x == 0 and 0 <= z <= 120
    assert len(packet)-at == width*height*4
    pixels = struct.unpack_from('>'+str(width*height)+'I', packet, at)
    return ident, scale, z, pixels


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-books-maps-') as directory:
        path = Path(directory)
        config = (ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}')
        config = config.replace('../data/world', str(path/'world')).replace('../plugins/', str(ROOT/'plugins')+'/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config = config.replace('mob_spawning = true', 'mob_spawning = false')
        config += '\n[[plugins]]\nmanifest="'+str(ROOT/'plugins/survival-observer/plugin.toml')+'"\nmodule="'+str(ROOT/'plugins/survival-observer/target/wasm32-unknown-unknown/release/aetheris_survival_observer.wasm')+'"\n'
        access = path/'world.administration'; access.mkdir(); (access/'access.json').write_text(json.dumps({'operators':['clientebr']}))
        process = client = None
        with (path/'server.log').open('w+') as log:
            def launch():
                nonlocal process, client
                process = start(binary, config, path, log); wait_ready(process, admin)
                client = connect(udp, root, ack_interval=0.05)
            def shutdown():
                nonlocal process, client
                if client: client.close(); client = None
                if process: stop(process); process = None
            def command(line, expected):
                time.sleep(.55)
                marker = len(client.records); client.application(chat('/'+line))
                client.until(lambda:any(expected in p[4:].decode() for p in client.records[marker:] if p[:2] == b'\x07\x00'))
            def find(ident, predicate=lambda i: True):
                return next(i for i,item in enumerate(content(client)) if item[0] == ident and predicate(item))
            def state():
                data = (path/'world/simulation.aesm').read_bytes()
                assert data[:8] == b'AESM0014' and zlib.crc32(data[:-4]) == struct.unpack_from('>I',data,len(data)-4)[0]
                return json.loads(data[12:-4])
            try:
                launch(); command('clear ClienteBR','Inventário limpo')
                command('give ClienteBR 340 2','Item entregue'); equip(client,0)
                command('book new','criado'); tags = nbt(content(client)[0][3]); assert tags['aetherisBookRevision'] == 1
                command('book page 1 Engenharia brasileira 🇧🇷','Livro salvo')
                command('book add Segunda página','Livro salvo'); command('book sign Diário da API','Livro salvo')
                command('book read 1','Engenharia brasileira 🇧🇷'); command('book copy','Cópia')
                command('book page 1 fraude','livro assinado')
                original = content(client)[0]; tags = nbt(original[3]); assert tags['display']['Name'] == 'Diário da API' and tags['aetherisBookRevision'] == 4
                books = [i for i in content(client) if i[0] == 340]; assert len(books) == 2 and len({nbt(i[3])['aetherisBook'] for i in books}) == 2
                command('give ClienteBR 299 1','Item entregue'); coat_slot = find(299); equip(client,coat_slot)
                command('itemproperty color 123456','Propriedade salva'); command('itemproperty lore Brasil\\nAPI 84','Propriedade salva'); command('itemproperty unbreakable true','Propriedade salva')
                coat = content(client)[coat_slot]; props = nbt(coat[3]); assert props['customColor'] == 0x123456 and props['Unbreakable'] == 1 and props['display']['Lore'] == ['Brasil','API 84']
                command('give ClienteBR 54 1','Item entregue'); equip(client,find(54)); marker = len(client.records); use(client,2,3,2,content(client)[find(54)])
                client.until(lambda:any(update(p,2,4,2,54) for p in client.records[marker:]))
                window = open_window(client,(2,4,2),0,27)
                slot(client,0,0,AIR); slot(client,window,0,original); client.until(lambda:content(client,window)[0] == original)
                slot(client,0,coat_slot,AIR); slot(client,window,1,coat); client.until(lambda:content(client,window)[1] == coat); close_window(client,window)
                command('give ClienteBR 395 1','Item entregue'); equip(client,find(395)); command('map create','Mapa')
                map_slot = find(358); map_item = equip(client,map_slot); first_map = int(nbt(map_item[3])['map_uuid'])
                marker = len(client.records); client.application(b'\x3c'+struct.pack('>Q', first_map))
                client.until(lambda:any(p[0] == 0x3b and map_rect(p)[0] == first_map and any(map_rect(p)[3]) for p in client.records[marker:]),seconds=10)
                command('give ClienteBR 395 1','Item entregue'); command('map copy','Mapa copiado')
                copy_slot = next(i for i,item in enumerate(content(client)) if i != map_slot and item[0] == 358 and nbt(item[3])['map_uuid'] == str(first_map))
                command('give ClienteBR 339 8','Item entregue'); command('map zoom','ampliado'); second_map = int(nbt(content(client)[map_slot][3])['map_uuid']); assert first_map != second_map
                command('map info','escala 1')
                command('give ClienteBR 1 1','Item entregue'); stone_slot = find(1); equip(client,stone_slot); marker = len(client.records); use(client,3,3,2,content(client)[stone_slot])
                client.until(lambda:any(update(p,3,4,2,1) for p in client.records[marker:]))
                command('give ClienteBR 389 1','Item entregue'); frame_slot = find(389); equip(client,frame_slot); marker = len(client.records); use(client,3,4,2,content(client)[frame_slot],3)
                client.until(lambda:any(update(p,3,4,3,199) for p in client.records[marker:]))
                frame_pos = (3,4,3); framed = equip(client,copy_slot); use(client,*frame_pos,framed,2)
                client.until(lambda:tile(client,frame_pos) is not None and tile(client,frame_pos).get('Item',{}).get('id') == 358)
                assert tile(client,frame_pos)['Item']['tag']['map_uuid'] == str(first_map); assert content(client)[copy_slot] == AIR
                # The sole copy of this UUID is now in the visible frame, proving frame authorization.
                time.sleep(1.1); marker = len(client.records); client.application(b'\x3c'+struct.pack('>Q', first_map))
                client.until(lambda:any(p[0] == 0x3b and map_rect(p)[0] == first_map for p in client.records[marker:]))
                equip(client,map_slot); use(client,*frame_pos,content(client)[map_slot],2); client.until(lambda:tile(client,frame_pos)['ItemRotation'] == 1)
                client.application(b'\x3f'+struct.pack('>iii',*frame_pos)+raw((264,1,0,b''))); barrier(client); assert tile(client,frame_pos)['Item']['id'] == 358
                marker = len(client.records); client.application(b'\x3f'+struct.pack('>iii',*frame_pos)+raw(framed))
                client.until(lambda:tile(client,frame_pos)['Item']['id'] == 0 and any(p[0] == 0x0d and b'map_uuid' in p for p in client.records[marker:]))
                expected = content(client); shutdown(); before = state()
                assert len(before['documents']['books']) == 2 and before['documents']['books'][0]['pages'][0] == 'Engenharia brasileira 🇧🇷'
                assert len(before['documents']['maps']) == 2 and any(before['documents']['maps'][0]['pixels'])
                assert all(m['dimension'] == 0 for m in before['documents']['maps'])
                assert any(e['item'].get('properties') for e in before['entities'] if e['kind'] == 0 and e['item']['id'] == 358)
                assert any(f.read_bytes()[:8] == b'AEIN0006' for f in (path/'world/players').glob('*.aein'))
                launch(); assert content(client) == expected
                window = open_window(client,(2,4,2),0,27); assert content(client,window)[:2] == [original,coat]; close_window(client,window)
                # Move the signed book back without dropping NBT and read its stored text after restart.
                window = open_window(client,(2,4,2),0,27); target = next(i for i,item in enumerate(content(client)) if item == AIR)
                slot(client,window,0,AIR); slot(client,0,target,original); client.until(lambda:content(client)[target] == original); close_window(client,window); equip(client,target)
                command('book read 1','Engenharia brasileira 🇧🇷'); shutdown()
                after = state(); assert after['documents']['books'] == before['documents']['books']
                assert not (path/'world/pending.aetx').exists()
                log.flush(); text = (path/'server.log').read_text(); assert 'SDK item properties parsed' in text and 'SDK world properties parsed' in text
                assert 'fuel exhausted' not in text and 'wasm trap' not in text
                print(json.dumps({'status':'PASS','protocol':84,'books':'write/read/sign/copy/restart','maps':'native RGBA/UUID/copy/zoom/frame','properties':'lore/color/unbreakable/chest','wasm':'SDK inventory/world records','publication':False}))
            except Exception:
                log.flush(); print((path/'server.log').read_text()[-14000:]); raise
            finally:
                shutdown()


if __name__ == '__main__':
    parser = argparse.ArgumentParser(); parser.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server'); args=parser.parse_args(); run(args.binary.resolve())
