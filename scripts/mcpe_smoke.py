#!/usr/bin/env python3
"""Cliente sintético independente MCPE 84: JWT, mundo, movimento, blocos e persistência.

Não é o cliente original Android/iOS, portanto não comprova compatibilidade retail.
As chaves de teste são geradas em memória; nenhuma chave privada entra na configuração.
"""
import argparse
import base64
from collections import defaultdict
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import tempfile
import time
import urllib.error
import zlib
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, utils
from smoke import ROOT, MAGIC, free_port, http, address


def b64url(data):
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode()


def public(key):
    der = key.public_key().public_bytes(serialization.Encoding.DER, serialization.PublicFormat.SubjectPublicKeyInfo)
    return base64.b64encode(der).decode()


def jwt(key, claims):
    header = b64url(json.dumps({"alg": "ES384", "x5u": public(key)}, separators=(",", ":")).encode())
    payload = b64url(json.dumps(claims, separators=(",", ":")).encode())
    data = (header + "." + payload).encode()
    r, s = utils.decode_dss_signature(key.sign(data, ec.ECDSA(hashes.SHA384())))
    return data.decode() + "." + b64url(r.to_bytes(48, "big") + s.to_bytes(48, "big"))


def login(root, name="ClienteBR", identity="00112233-4455-4677-8899-aabbccddeeff", tampered=False, issued_at=None):
    client = ec.generate_private_key(ec.SECP384R1())
    now = int(time.time()) if issued_at is None else issued_at
    chain = json.dumps({"chain": [jwt(root, {"nbf": now - 10, "exp": now + 3600, "identityPublicKey": public(client), "extraData": {"displayName": name, "identity": identity}})]}).encode()
    skin = jwt(client, {"ClientRandomId": 123, "SkinId": "Standard_Custom", "SkinData": base64.b64encode(bytes([0, 200, 60, 255]) * 2048).decode()}).encode()
    if tampered:
        skin = skin[:-2] + (b"A" if skin[-2:-1] != b"A" else b"B") + skin[-1:]
    payload = struct.pack("<I", len(chain)) + chain + struct.pack("<I", len(skin)) + skin
    compressed = zlib.compress(payload)
    return b"\x01" + struct.pack(">II", 84, len(compressed)) + compressed


class Client:
    def __init__(self, port, raknet_protocol=6, ack_interval=0.0):
        if not 0.0 <= ack_interval <= 0.05:
            raise ValueError("intervalo de ACK fora de 0..50 ms")
        self.ack_interval = ack_interval
        self.pending_acks = set()
        self.last_ack = time.monotonic()
        self.raknet_protocol = raknet_protocol
        self.socket = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        self.socket.bind(("127.0.0.1", 0))
        self.socket.settimeout(0.05)
        self.endpoint = ("127.0.0.1", port)
        self.sequence = self.message = self.order = 0
        self.seen = set()
        self.fragments = defaultdict(dict)
        self.records = []
        self.next_received = 0
        self.incoming_order = 0
        self.ordered_payloads = {}
        self.nacks_sent = 0
        self.unacked = {}

    def raw(self, data):
        self.socket.sendto(data, self.endpoint)

    def connected(self, payload):
        maximum = 1140
        parts = [payload[i:i + maximum] for i in range(0, len(payload), maximum)]
        split_id = self.order & 65535
        for index, part in enumerate(parts):
            flags = 0x60 | (0x10 if len(parts) > 1 else 0)
            packet = b"\x84" + self.sequence.to_bytes(3, "little") + bytes([flags]) + struct.pack(">H", len(part) * 8)
            packet += self.message.to_bytes(3, "little") + self.order.to_bytes(3, "little") + b"\x00"
            if len(parts) > 1:
                packet += struct.pack(">IHI", len(parts), split_id, index)
            wire = packet + part
            if len(self.unacked) >= 256:
                raise AssertionError("fila confiável do cliente sintético excedeu 256 datagramas")
            self.unacked[self.sequence] = (time.monotonic(), 0, wire)
            self.raw(wire)
            self.sequence += 1
            self.message += 1
        self.order += 1

    def application(self, packet):
        self.connected(b"\xfe" + packet)

    def retransmit(self, requested=None):
        now = time.monotonic()
        for seq, (sent, retries, wire) in list(self.unacked.items()):
            due = now - sent >= (0.05 if requested is not None and seq in requested else 0.3)
            if not due:
                continue
            if retries >= 16:
                raise AssertionError("ACK ausente após retransmissões limitadas do cliente sintético")
            self.unacked[seq] = (now, retries + 1, wire)
            self.raw(wire)

    def control(self, data):
        if len(data) < 3:
            return
        count = struct.unpack_from(">H", data, 1)[0]
        if count > 256:
            return
        at = 3
        records = set()
        for _ in range(count):
            if at >= len(data) or data[at] not in (0, 1):
                return
            single = data[at] == 1
            at += 1
            size = 3 if single else 6
            if at + size > len(data):
                return
            first = int.from_bytes(data[at:at + 3], "little")
            last = first if single else int.from_bytes(data[at + 3:at + 6], "little")
            at += size
            if last < first or last - first >= 256:
                return
            records.update(range(first, last + 1))
            if len(records) > 256:
                return
        if at != len(data):
            return
        if data[0] == 0xc0:
            for seq in records:
                self.unacked.pop(seq, None)
        else:
            self.retransmit(records)

    def flush_acks(self, force=False):
        if not self.pending_acks or (not force and time.monotonic()-self.last_ack < self.ack_interval):
            return
        records = sorted(self.pending_acks)
        self.raw(b"\xc0" + struct.pack(">H", len(records)) + b"".join(b"\x01"+seq.to_bytes(3,"little") for seq in records))
        self.pending_acks.clear()
        self.last_ack = time.monotonic()

    def acknowledge(self, sequence):
        if self.ack_interval == 0:
            self.raw(b"\xc0\x00\x01\x01" + sequence.to_bytes(3,"little"))
            return
        self.pending_acks.add(sequence)
        self.flush_acks(force=len(self.pending_acks) >= 64)

    def receive(self):
        self.flush_acks()
        self.retransmit()
        try:
            data, _ = self.socket.recvfrom(2048)
        except socket.timeout:
            self.flush_acks(force=True)
            return
        if data[0] in (0xC0, 0xA0):
            self.control(data)
            return
        if not 0x80 <= data[0] <= 0x8F:
            return
        sequence = int.from_bytes(data[1:4], "little")
        self.acknowledge(sequence)
        if sequence in self.seen:
            return
        self.seen.add(sequence)
        ahead = (sequence - self.next_received) & 0xffffff
        if ahead < 256:
            if ahead:
                missing = [(self.next_received + i) & 0xffffff for i in range(ahead)]
                self.raw(b"\xa0" + struct.pack(">H", len(missing)) + b"".join(b"\x01" + value.to_bytes(3, "little") for value in missing))
                self.nacks_sent += 1
            self.next_received = (sequence + 1) & 0xffffff
        offset = 4
        while offset < len(data):
            flags = data[offset]
            reliability = flags >> 5
            length = struct.unpack_from(">H", data, offset + 1)[0] // 8
            offset += 3
            if reliability >= 2:
                offset += 3
            order = 0
            if reliability in (1, 3, 4):
                order = int.from_bytes(data[offset:offset + 3], "little")
                offset += 4
            split = None
            if flags & 16:
                count, split_id, index = struct.unpack_from(">IHI", data, offset)
                offset += 10
                split = (count, split_id, index)
            assert offset + length <= len(data), "frame do servidor truncado"
            payload = data[offset:offset + length]
            offset += length
            if split:
                count, split_id, index = split
                parts = self.fragments[(split_id, order)]
                parts[index] = payload
                if len(parts) != count:
                    continue
                payload = b"".join(parts[i] for i in range(count))
                del self.fragments[(split_id, order)]
            if reliability == 3:
                if order != self.incoming_order:
                    ahead = (order - self.incoming_order) & 0xffffff
                    if ahead < 0x800000:
                        assert ahead < 256 and len(self.ordered_payloads) < 128
                        self.ordered_payloads[order] = payload
                    continue
                self.deliver(payload)
                self.incoming_order = (self.incoming_order + 1) & 0xffffff
                while self.incoming_order in self.ordered_payloads:
                    self.deliver(self.ordered_payloads.pop(self.incoming_order))
                    self.incoming_order = (self.incoming_order + 1) & 0xffffff
            else:
                self.deliver(payload)

    def deliver(self, payload):
        if payload[0] != 0xFE:
            return
        packet = payload[1:]
        if packet[0] == 6:
            n = struct.unpack_from(">I", packet, 1)[0]
            assert len(packet) == n + 5
            raw = zlib.decompress(packet[5:])
            pos = 0
            while pos < len(raw):
                n = struct.unpack_from(">I", raw, pos)[0]
                pos += 4
                assert n > 0 and pos + n <= len(raw)
                self.records.append(raw[pos:pos + n])
                pos += n
        else:
            self.records.append(packet)

    def until(self, predicate, seconds=8):
        deadline = time.monotonic() + seconds
        while time.monotonic() < deadline:
            if predicate():
                return
            self.receive()
        raise AssertionError("prazo excedido no cliente sintético; IDs recebidos: " + str([p[0] for p in self.records]))

    def handshake(self):
        self.raw(b"\x01" + struct.pack(">Q", 123) + MAGIC)
        self.socket.settimeout(2)
        data, _ = self.socket.recvfrom(2048)
        assert data[0] == 0x1C and b";84;0.15.10;" in data
        self.raw((b"\x05" + MAGIC + bytes([self.raknet_protocol])).ljust(1200, b"\x00"))
        assert self.socket.recvfrom(2048)[0][0] == 6
        self.raw(b"\x07" + MAGIC + address("127.0.0.1", self.endpoint[1]) + struct.pack(">HQ", 1200, 456))
        assert self.socket.recvfrom(2048)[0][0] == 8
        self.socket.settimeout(0.05)
        self.connected(b"\x09" + struct.pack(">QQB", 456, 123, 0))
        # Server handshake é frame unreliable, separado de mensagens de aplicação.
        for _ in range(3):
            self.receive()
        self.connected(b"\x13" + address("127.0.0.1", self.endpoint[1]) + address("0.0.0.0", 0) * 10 + bytes(16))

    def close(self):
        self.flush_acks(force=True)
        self.connected(b"\x15")
        self.socket.close()


def inventory_sync(client, standing_y=4.0):
    # Reproduz IDs/tamanhos observados no iPhone: oito slots air, mão air, armadura air.
    client.application(movement(0.5, standing_y + 1.62, 0.5))
    for slot in range(8):
        client.application(b"\x2c\x00" + struct.pack(">HHH", slot, 65535, 0))
    client.application(b"\x1b" + bytes(8) + b"\x00\x00\xff\x00")
    client.application(b"\x1c" + bytes(16))
    # Restaura stone por proposta criativa permitida, com mapeamento wire 9 -> slot real 0.
    stone = struct.pack(">HBH", 1, 64, 0) + b"\x00\x00"
    client.application(b"\x2c\x00" + struct.pack(">HH", 0, 65535) + stone)
    client.application(b"\x1b" + bytes(8) + stone + b"\x09\x00")
    # A correção confirma que o primeiro burst foi processado antes da segunda fixture.
    unknown_item = struct.pack(">HBH", 510, 1, 0) + b"\x00\x00"
    client.application(b"\x2c\x00" + struct.pack(">HH", 0, 65535) + unknown_item)
    correction = lambda p: p[:6] == b"\x2c\x00\x00\x00\xff\xff" and p[6:] == stone
    client.until(lambda: any(correction(p) for p in client.records))
    marker = len(client.records)
    # O slot 3 não muda na nova captura; restaura somente o estado da fixture anterior.
    planks = struct.pack(">HBH", 5, 64, 0) + b"\x00\x00"
    client.application(b"\x2c\x00" + struct.pack(">HH", 3, 0) + planks)
    # Captura posterior: slots não vazios na janela principal e espelhos na janela 122.
    creative_ids = [1, 3, 4, 5, 7, 12, 20, 45, 2]
    for slot in (1, 2, 4, 5, 6, 7, 8):
        item = struct.pack(">HBH", creative_ids[slot], 64, 0) + b"\x00\x00"
        client.application(b"\x2c\x00" + struct.pack(">HH", slot, 0) + item)
    for hint in range(1, 9):
        item = struct.pack(">HBH", creative_ids[hint], 64, 0) + b"\x00\x00"
        client.application(b"\x2c\x7a" + struct.pack(">HH", hint + 9, hint) + item)
    client.application(b"\x1c" + bytes(16))
    # Um item fora do catálogo deve ser corrigido, sem conceder o item nem derrubar a sessão.
    client.application(b"\x2c\x00" + struct.pack(">HH", 0, 65535) + unknown_item)
    client.until(lambda: any(correction(p) for p in client.records[marker:]))
    assert not any(p[0] == 0x2e for p in client.records[marker:]), "espelho válido de hotbar provocou ressincronização"


def chat(text):
    data = text.encode()
    return b"\x07\x01\x00\x00" + struct.pack(">H", len(data)) + data


def movement(x, y, z):
    return b"\x10" + bytes(8) + struct.pack(">ffffffBB", x, y, z, 0, 0, 0, 0, 1)


def messages(client):
    return [p[4:].decode() for p in client.records if p[0] == 7 and p[1] == 0]


def chunks(client):
    result = {}
    for packet in client.records:
        if packet[0] != 0x34:
            continue
        x, z, order, n = struct.unpack_from(">iiBI", packet, 1)
        assert order == 0 and n == 83204 and len(packet) == n + 14
        result[(x, z)] = packet[14:]
    return result


def start(binary, config, path, output):
    (path / "server.toml").write_text(config)
    environment = os.environ.copy()
    for key in ["AETHERIS_UDP_BIND","AETHERIS_ADMIN_BIND","AETHERIS_WORLD_PATH"]: environment.pop(key,None)
    environment.pop("AETHERIS_ADMIN_TOKEN", None)
    environment["RUST_LOG"] = "info"
    process = subprocess.Popen([str(binary), "--config", str(path / "server.toml"), "--no-console"], cwd=ROOT, env=environment, stdout=output, stderr=output)
    return process


def wait_ready(process, port):
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        assert process.poll() is None, "servidor encerrou no startup"
        try:
            if http(port, "/ready")[0] == 200:
                return
        except (OSError, urllib.error.URLError):
            pass
        time.sleep(0.05)
    raise AssertionError("readiness operacional não alcançada")


def stop(process):
    process.send_signal(signal.SIGTERM)
    assert process.wait(timeout=15) == 0, "shutdown não foi limpo"


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp = free_port(socket.SOCK_DGRAM)
    port = free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-mcpe-") as directory:
        path = Path(directory)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{port}")
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('path = "../data/world"', 'path = "' + (path / "world").as_posix() + '"')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        processes = []
        clients = []
        with (path / "server.log").open("w+") as output:
            try:
                process = start(binary, config, path, output)
                processes.append(process)
                wait_ready(process, port)
                bad = Client(udp); clients.append(bad); bad.handshake(); bad.application(login(root, tampered=True))
                bad.until(lambda: any(p[0] == 5 for p in bad.records))
                assert not any(p[0] == 9 for p in bad.records), "login inválido recebeu StartGame"
                bad.close()
                client = Client(udp, raknet_protocol=8); clients.append(client); client.handshake(); client.application(login(root)); client.application(b"\x3d" + struct.pack(">i", 2))
                client.until(lambda: any(p == b"\x02\x00\x00\x00\x03" for p in client.records))
                assert any(p[0] == 9 and len(p) == 51 for p in client.records)
                terrain = chunks(client)
                assert len(terrain) == 25 and (0, 0) in terrain
                assert terrain[(0, 0)][:4] == bytes([7, 3, 3, 2])
                assert terrain[(0, 0)][81920] == 3
                state = json.loads(http(port, "/api/v1/status")[1])
                assert state["players_online"] == 1 and state["ready_for_login"]
                assert not state["client_compatibility_verified"]
                inventory_sync(client)
                client.application(chat("Brasil online"))
                client.until(lambda: any("<ClienteBR> Brasil online" == message for message in messages(client)))
                time.sleep(0.55)
                client.application(chat("/ola"))
                client.until(lambda: any("Olá do plugin" in message for message in messages(client)))
                client.application(movement(0.9, 5.62, 0.5))
                # Movimento aceito é evidenciado pela posição usada na correção subsequente.
                client.application(movement(1000, 5.62, 1000))
                client.until(lambda: any(p[0] == 0x10 and p[33] == 1 for p in client.records))
                correction = next(p for p in client.records if p[0] == 0x10 and p[33] == 1)
                assert abs(struct.unpack_from(">f", correction, 9)[0] - 0.9) < 0.001
                client.application(b"\x12" + bytes(8) + struct.pack(">iiB", 0, 0, 3))
                client.until(lambda: any(p[0] == 0x13 and p[9:11] == b"\x03\x00" for p in client.records))
                # LevelEvent 2001 BE fixo: centro do bloco removido e material grass (2).
                expected_effect = b"\x16" + struct.pack(">Hfffi", 2001, 0.5, 3.5, 0.5, 2)
                client.until(lambda: expected_effect in client.records)
                # Coloca stone acima de grass ao lado do jogador, sem modificar o stack autoritativo.
                use = b"\x1f" + struct.pack(">iiiB", 2, 3, 0, 1) + struct.pack(">ffffffi", 0.5, 1, 0.5, 0.9, 4, 0.5, 0)
                use += struct.pack(">HBH", 1, 64, 0) + b"\x00\x00"
                client.application(use)
                client.until(lambda: any(p[0] == 0x13 and struct.unpack_from(">i", p, 1)[0] == 2 and p[9:11] == b"\x04\x01" for p in client.records))
                client.close()
                deadline = time.monotonic() + 5
                while json.loads(http(port, "/api/v1/status")[1])["players_online"] != 0:
                    assert time.monotonic() < deadline
                    time.sleep(0.05)
                stop(process)
                # Nova instância e novo transporte devem recuperar o terreno gravado.
                process = start(binary, config, path, output); processes.append(process); wait_ready(process, port)
                again = Client(udp); clients.append(again); again.handshake(); again.application(login(root)); again.application(b"\x3d" + struct.pack(">i", 1))
                again.until(lambda: any(p == b"\x02\x00\x00\x00\x03" for p in again.records))
                terrain = chunks(again)[(0, 0)]
                assert terrain[3] == 0, "quebra não persistiu"
                assert terrain[(2 << 11) | 4] == 1, "colocação não persistiu"
                again.close(); stop(process)
                return {"result": "PASS", "signed_login": "PASS", "invalid_signature_rejected": "PASS", "world_spawn_25_chunks": "PASS", "legacy_inventory_sync": "PASS", "catalog_item_correction": "PASS", "chat_and_wasm_command": "PASS", "movement_authority": "PASS", "block_break_place": "PASS", "block_break_effect": "PASS", "persistence_after_restart": "PASS", "real_mcpe_0_15_10_client": "NOT VERIFIED"}
            except Exception:
                output.seek(0); print(output.read())
                raise
            finally:
                for process in processes:
                    if process.poll() is None:
                        process.kill(); process.wait(timeout=5)
                for client in clients:
                    client.socket.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), ensure_ascii=False, indent=2))
