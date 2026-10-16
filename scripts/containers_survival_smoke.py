#!/usr/bin/env python3
"""Protocolo 84 real por UDP: baú duplo, conservação, fornalha, survival e reinício.

Cliente sintético independente; não certifica interface/gestos do iPhone original.
"""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import public, start, stop, wait_ready
from inventory_crafting_smoke import connect, inventory, read_item
from catalog_smoke import confirmed, propose, item_bytes
from gameplay_latency import place, update, remove
from smoke import ROOT, free_port

AIR = (0, 0, 0)
def raw(item): return bytes(2) if item == AIR else item_bytes(item)
def slot(client, window, index, item):
    client.application(b'\x2c' + bytes([window]) + struct.pack('>HH', index, 65535) + raw(item))
def contents(packet):
    n = struct.unpack_from('>H', packet, 2)[0]; at = 4; items = []
    for _ in range(n):
        item, at = read_item(packet, at); items.append(item)
    assert packet[at:] == bytes(2)
    return items

def last_inventory(client):
    return inventory(next(p for p in reversed(client.records) if p[:2] == b'\x2e\x00'))[0]
def last_contents(client, window):
    packets = [p for p in client.records if p[:2] == b'\x2e' + bytes([window])]
    return contents(packets[-1]) if packets else None

def use(client, x, y, z, held):
    client.application(place(x, y, z)[:-7] + raw(held))
def open_window(client, x, y, z, held, kind, size):
    marker = len(client.records); use(client, x, y, z, held)
    client.until(lambda: any(p[0] == 0x2a for p in client.records[marker:]))
    packet = next(p for p in client.records[marker:] if p[0] == 0x2a)
    assert len(packet) == 25 and packet[2] == kind and struct.unpack_from('>H', packet, 3)[0] == size
    window = packet[1]; client.until(lambda: last_contents(client, window) is not None)
    return window

def close_window(client, window):
    marker = len(client.records); client.application(bytes([0x2b, window]))
    client.until(lambda: bytes([0x2b, window]) in client.records[marker:])

def deposit(client, window, backpack, remaining, target, amount):
    marker = len(client.records)
    slot(client, window, target, amount); slot(client, 0, backpack, remaining)
    client.until(lambda: any(p[:2] == b'\x2e\x00' for p in client.records[marker:]) and last_inventory(client)[backpack] == remaining)
    assert any(p[:2] == b'\x2e' + bytes([window]) and contents(p)[target] == amount for p in client.records[marker:])

def mine(client, x, y, z, delay):
    client.application(b'\x20' + bytes(8) + struct.pack('>iiiii', 0, x, y, z, 1))
    deadline = time.monotonic() + delay
    while time.monotonic() < deadline: client.receive()
    marker = len(client.records); client.application(remove(x, y, z))
    client.until(lambda: any(update(p, x, y, z, 0) for p in client.records[marker:]))
    client.until(lambda: any(p[:1] == b'\x0d' for p in client.records[marker:]))

def collect_drop(client,x,y,z,item_id,total):
    from mcpe_smoke import movement
    # These fixtures mine near the login spawn; step through the same valid corridor.
    client.application(movement(x+0.5,y+1.62,z+0.5))
    client.until(lambda:sum(n for i,n,d in last_inventory(client) if i==item_id)==total,seconds=4)
    client.application(movement(0.5,y+1.62,0.5))

def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-containers-') as directory:
        path = Path(directory); config = (ROOT / 'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{port}')
        config = config.replace('../data/world', (path / 'world').as_posix()).replace('../plugins/', (ROOT / 'plugins').as_posix() + '/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        client = process = None
        with (path / 'server.log').open('w+') as log:
            try:
                process = start(binary, config, path, log); wait_ready(process, port); client = connect(udp, root)
                chest = (54, 1, 0); confirmed(client, chest); propose(client, (264, 10, 0), slot=10)
                for x in [2, 3]:
                    marker = len(client.records); use(client, x, 3, 2, chest)
                    client.until(lambda: any(update(p, x, 4, 2, 54) for p in client.records[marker:]))
                window = open_window(client, 2, 4, 2, chest, 0, 54)
                assert any(p[0] == 0x32 and b'pairx' in p for p in client.records)
                deposit(client, window, 10, (264, 4, 0), 53, (264, 6, 0))
                marker = len(client.records); slot(client, window, 0, (264, 64, 0))
                client.until(lambda: any(p[:2] == b'\x2e' + bytes([window]) for p in client.records[marker:]), seconds=4)
                assert last_contents(client, window)[0] == AIR and last_contents(client, window)[53] == (264, 6, 0)
                close_window(client, window)
                furnace = (61, 1, 0); confirmed(client, furnace)
                marker = len(client.records); use(client, 4, 3, 2, furnace)
                client.until(lambda: any(update(p, 4, 4, 2, 61) for p in client.records[marker:]))
                propose(client, (15, 1, 0), slot=11); propose(client, (263, 1, 0), slot=12)
                window = open_window(client, 4, 4, 2, furnace, 2, 3)
                deposit(client, window, 11, AIR, 0, (15, 1, 0))
                deposit(client, window, 12, AIR, 1, (263, 1, 0))
                client.until(lambda: last_contents(client, window)[2] == (265, 1, 0), seconds=14)
                assert last_contents(client, window)[0] == AIR and last_contents(client, window)[1] == AIR
                assert any(p[:2] == bytes([0x2d, window]) and p[2:4] == b'\x00\x01' and p[4:6] != bytes(2) for p in client.records)
                close_window(client, window)
                confirmed(client, (5, 2, 0)); propose(client, (270, 1, 59), slot=13)
                # Pedra para mineração: fornecida no criativo antes de ativar survival.
                propose(client, (1, 1, 0), slot=1)
                client.application(b'\x1b' + bytes(8) + item_bytes((1, 1, 0)) + bytes([10, 0]))
                marker = len(client.records); use(client, 2, 3, 0, (1, 1, 0))
                client.until(lambda: any(update(p, 2, 4, 0, 1) for p in client.records[marker:]))
                client.application(b'\x1b' + bytes(8) + item_bytes((5, 2, 0)) + bytes([9, 0]))
                close_window(client, 0)  # Barreira confirma a seleção antes do Disconnect de transporte.
                client.close(); client = None; stop(process); process = None
                # Alteração administrativa explícita; não é um comando de jogador.
                survival = config.replace('[gameplay]', '[gameplay]\ngame_mode = "survival"')
                process = start(binary, survival, path, log); wait_ready(process, port); client = connect(udp, root)
                start_packet = next(p for p in client.records if p[0] == 9)
                assert struct.unpack_from('>i', start_packet, 10)[0] == 0
                assert not any(p[:2] == b'\x2e\x79' for p in client.records)
                settings = next(p for p in client.records if p[0] == 0x31)
                assert struct.unpack_from('>I', settings, 1)[0] == 0x6e
                assert any(p[0] == 0x1d and p[23:] == b'\x00\x0dplayer.hunger' for p in client.records)
                assert any(p[0] == 0x1d and p[23:] == b'\x00\x0egeneric.health' for p in client.records)
                assert last_inventory(client)[0] == (5, 2, 0)
                marker = len(client.records); use(client, 1, 3, 2, (5, 2, 0))
                client.until(lambda: any(update(p, 1, 4, 2, 5) for p in client.records[marker:]))
                client.until(lambda: last_inventory(client)[0] == (5, 1, 0))
                marker = len(client.records); slot(client, 0, 0, (264, 64, 0))
                client.until(lambda: any(p[:2] == b'\x2e\x00' for p in client.records[marker:]), seconds=4)
                assert last_inventory(client)[0] == (5, 1, 0)
                client.application(b'\x1b' + bytes(8) + item_bytes((270, 1, 59)) + bytes([22, 0]))
                mine(client, 2, 4, 0, 1.4)
                assert last_inventory(client)[13] == AIR  # Durabilidade esgotada.
                collect_drop(client,2,4,0,4,65)
                assert sum(n for i, n, d in last_inventory(client) if (i, d) == (4, 0)) == 65
                # Volta à mão de madeira e verifica ambos recipientes após restart.
                client.application(b'\x1b' + bytes(8) + item_bytes((5, 1, 0)) + bytes([9, 0]))
                window = open_window(client, 2, 4, 2, (5, 1, 0), 0, 54)
                assert last_contents(client, window)[53] == (264, 6, 0); close_window(client, window)
                window = open_window(client, 4, 4, 2, (5, 1, 0), 2, 3)
                assert last_contents(client, window)[2] == (265, 1, 0); close_window(client, window)
                client.close(); client = None; stop(process); process = None
                saved = next((path / 'world/players').glob('*.aein')).read_bytes()
                assert saved[:8] == b'AEIN0002' and len(saved) == 245
                # Novo jogador inicia sem recursos; não herda o kit criativo.
                process = start(binary, survival, path, log); wait_ready(process, port)
                client = connect(udp, root, name='NovoBR', identity='11112233-4455-4677-8899-aabbccddeeff')
                assert last_inventory(client) == [AIR] * 36
                client.close(); client = None; stop(process); process = None
                assert not (path / 'world/pending.aetx').exists()
                return {'result': 'PASS', 'double_chest_54_slots_and_pair_metadata': 'PASS', 'split_deposit_and_forged_creation_denied': 'PASS', 'furnace_fuel_smelt_and_progress': 'PASS', 'restart_container_and_player_consistency': 'PASS', 'survival_mode_without_creative_catalog': 'PASS', 'survival_place_consumes_one': 'PASS', 'survival_mining_tool_break_and_drop': 'PASS', 'v1_to_v2_vitals_migration': 'PASS', 'new_survival_player_empty_inventory': 'PASS', 'original_ios_ui': 'NOT VERIFIED', 'full_survival_and_all_containers': 'PARTIAL'}
            except Exception:
                log.seek(0); print(log.read());
                if client:
                    print("disconnects:", [p[3:].decode("utf-8", errors="replace") for p in client.records if p[0] == 5])
                raise
            finally:
                if client: client.socket.close()
                if process and process.poll() is None: process.kill(); process.wait(timeout=5)

def run_landscape(binary):
    """Jogador novo sem kit pode obter o primeiro recurso no gerador procedural."""
    from mcpe_smoke import chunks
    root = ec.generate_private_key(ec.SECP384R1())
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix='aetheris-survival-landscape-') as directory:
        path = Path(directory); config = (ROOT / 'config/survival.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}').replace('127.0.0.1:9090', f'127.0.0.1:{port}')
        config = config.replace('../data/world-survival', (path / 'world').as_posix()).replace('../plugins/', (ROOT / 'plugins').as_posix() + '/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        client = process = None
        with (path / 'server.log').open('w+') as log:
            try:
                process = start(binary, config, path, log); wait_ready(process, port); client = connect(udp, root)
                assert last_inventory(client) == [AIR] * 36
                packet = next(p for p in client.records if p[0] == 9)
                assert struct.unpack_from('>i', packet, 10)[0] == 0
                terrain = chunks(client)[(0, 0)]
                assert struct.unpack_from('>f', packet, 38)[0] == terrain[81920] + 1
                x = 3; y = terrain[81920 + x]
                assert terrain[(x << 11) | y] == 2
                mine(client, x, y, 0, 0.95)
                collect_drop(client,x,y+1,0,3,1)
                assert last_inventory(client)[0] == (3, 1, 0)
                client.close(); client = None; stop(process); process = None
                return {'result': 'PASS', 'landscape_surface_spawn': 'PASS', 'first_resource_from_empty_inventory': 'PASS', 'original_ios': 'NOT VERIFIED'}
            except Exception:
                log.seek(0); print(log.read()); raise
            finally:
                if client: client.socket.close()
                if process and process.poll() is None: process.kill(); process.wait(timeout=5)

if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT / 'target/release/aetheris-server')
    binary = parser.parse_args().binary.resolve()
    result = run(binary); result['landscape_survival'] = run_landscape(binary)
    print(json.dumps(result, ensure_ascii=False, indent=2))
