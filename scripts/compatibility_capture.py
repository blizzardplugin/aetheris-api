#!/usr/bin/env python3
"""Captura sanitizada MCPE 84 via relay UDP; não aprova compatibilidade automaticamente."""
import argparse
from collections import Counter, OrderedDict
from datetime import datetime, timezone
import ipaddress
import json
import os
from pathlib import Path
import selectors
import socket
import struct
import time
import zlib

MAX_MESSAGE = 256 * 1024
MAX_BATCH = 1024 * 1024
MAX_RECORDS = 100_000
MAX_LOG_BYTES = 16 * 1024 * 1024
TRANSPORT = {0: "connected_ping", 1: "unconnected_ping", 2: "unconnected_ping_open", 3: "connected_pong", 5: "open_request_1", 6: "open_reply_1", 7: "open_request_2", 8: "open_reply_2", 9: "client_connect", 0x10: "server_handshake", 0x13: "client_handshake", 0x15: "disconnect", 0x1c: "unconnected_pong", 0xa0: "nack", 0xc0: "ack"}
APPLICATION = {1: "login", 2: "play_status", 5: "disconnect", 6: "batch", 7: "text", 9: "start_game", 0x0f: "move_entity", 0x10: "move_player", 0x11: "rider_jump", 0x12: "remove_block", 0x18: "entity_event", 0x1a: "block_event", 0x1b: "equipment", 0x1c: "armor_equipment", 0x1f: "use_item", 0x20: "player_action", 0x21: "interact", 0x22: "entity_data", 0x24: "entity_link", 0x27: "animate", 0x28: "respawn", 0x2a: "container_open", 0x2b: "container_close", 0x2c: "container_set_slot", 0x2d: "container_data", 0x2e: "container_content", 0x2f: "crafting_data", 0x30: "crafting_event", 0x32: "block_entity_data", 0x33: "player_input", 0x34: "full_chunk", 0x38: "player_list", 0x3d: "request_radius", 0x3e: "updated_radius"}


class InvalidPacket(Exception):
    """Erro categórico; nunca inclui bytes ou identidade do jogador."""


def require(condition):
    if not condition:
        raise InvalidPacket()


def inflate(data):
    require(len(data) <= MAX_MESSAGE)
    decoder = zlib.decompressobj()
    try:
        result = decoder.decompress(data, MAX_BATCH + 1)
    except zlib.error as error:
        raise InvalidPacket() from error
    require(len(result) <= MAX_BATCH and decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail)
    return result


def ipv4_udp(packet, port):
    """Lê AF_PACKET/SOCK_DGRAM; endpoint privado serve só para separar observadores."""
    if len(packet) < 28 or packet[0] >> 4 != 4 or packet[9] != 17:
        return None
    header = (packet[0] & 15) * 4
    total = int.from_bytes(packet[2:4], "big")
    if header < 20 or total > len(packet) or total < header + 8 or int.from_bytes(packet[6:8], "big") & 0x3fff:
        return None
    source, destination, size = struct.unpack_from(">HHH", packet, header)
    if not 8 < size <= 1500 or header + size != total:
        return None
    if destination == port:
        direction, peer = "client", (packet[12:16], source)
    elif source == port:
        direction, peer = "server", (packet[16:20], destination)
    else:
        return None
    return direction, peer, packet[header + 8:total]


class Observer:
    """Inspeciona bytes em memória e entrega apenas campos explícitos sem conteúdo."""

    def __init__(self):
        self.fragments = OrderedDict()
        self.fragment_bytes = 0
        self.seen = {"client": OrderedDict(), "server": OrderedDict()}

    def _remove(self, key):
        entry = self.fragments.pop(key)
        self.fragment_bytes -= sum(len(part) for part in entry[2].values())

    def _split(self, direction, channel, order, count, split_id, index, payload, now):
        require(1 <= count <= 128 and index < count)
        for key, entry in list(self.fragments.items()):
            if now - entry[0] >= 10:
                self._remove(key)
        key = (direction, channel, order, split_id)
        if key not in self.fragments:
            require(len(self.fragments) < 4)
            self.fragments[key] = (now, count, {})
        entry = self.fragments[key]
        require(entry[1] == count)
        parts = entry[2]
        if index in parts:
            require(parts[index] == payload)
            return None
        require(self.fragment_bytes + len(payload) <= MAX_MESSAGE)
        parts[index] = payload
        self.fragment_bytes += len(payload)
        if len(parts) != count:
            return None
        result = b"".join(parts[i] for i in range(count))
        self._remove(key)
        return result

    def application(self, packet, nested=False):
        require(0 < len(packet) <= MAX_BATCH)
        packet_id = packet[0]
        row = {"layer": "application", "id": packet_id, "name": APPLICATION.get(packet_id, "unrecognized"), "bytes": len(packet)}
        if packet_id == 6:
            require(not nested and len(packet) >= 5)
            size = struct.unpack_from(">I", packet, 1)[0]
            require(size == len(packet) - 5)
            raw = inflate(packet[5:])
            rows, offset = [row], 0
            for _ in range(128):
                if offset == len(raw):
                    return rows
                require(offset + 4 <= len(raw))
                size = struct.unpack_from(">I", raw, offset)[0]
                offset += 4
                require(size > 0 and offset + size <= len(raw))
                rows.extend(self.application(raw[offset:offset + size], nested=True))
                offset += size
            require(offset == len(raw))
            return rows
        if packet_id == 1:
            require(len(packet) >= 9)
            row["protocol_84"] = struct.unpack_from(">I", packet, 1)[0] == 84
        elif packet_id == 2:
            require(len(packet) == 5)
            status = struct.unpack_from(">I", packet, 1)[0]
            row["status"] = {0: "login_success", 1: "outdated_client", 2: "outdated_server", 3: "player_spawn"}.get(status, "unrecognized")
        elif packet_id == 0x34:
            require(len(packet) >= 14)
            size = struct.unpack_from(">I", packet, 10)[0]
            require(size == len(packet) - 14)
            row["columns_128"] = packet[9] == 0 and size == 83204
        elif packet_id == 0x10 and len(packet) == 35:
            row["movement_mode"] = packet[33]
        elif packet_id == 0x20 and len(packet) == 29:
            row["action_code"] = struct.unpack_from(">i", packet, 9)[0]
            row["entity_is_zero"] = packet[1:9] == bytes(8)
        elif packet_id == 0x21:
            require(len(packet) == 10 and packet[1] in (1, 2, 3))
            row["interaction_action"] = packet[1]
            row["target_is_zero"] = packet[2:] == bytes(8)
        elif packet_id == 0x33 and len(packet) == 10:
            row["input_flags"] = packet[9]
        elif packet_id == 0x27 and len(packet) == 10:
            row["animation_code"] = packet[1]
            row["entity_is_zero"] = packet[2:10] == bytes(8)
        elif packet_id == 0x2c and len(packet) >= 8:
            row["window_id"] = packet[1]
            row["slot_index"], row["hotbar_hint"] = struct.unpack_from(">HH", packet, 2)
        elif packet_id == 0x1c and len(packet) >= 17:
            row["entity_is_zero"] = packet[1:9] == bytes(8)
        elif packet_id == 0x1b and len(packet) >= 13:
            row["entity_is_zero"] = packet[1:9] == bytes(8)
            row["item_is_air"] = packet[9:11] == bytes(2)
            row["equipment_slot"] = packet[-2]
            row["selected_hotbar"] = packet[-1]
        # Não inspeciona login comprimido, strings, coordinates, UUID, skin ou conteúdo de chat.
        return [row]

    def observe(self, direction, data, now):
        require(direction in ("client", "server") and 0 < len(data) <= 65507)
        packet_id = data[0]
        row = {"layer": "datagram", "id": packet_id, "name": TRANSPORT.get(packet_id, "unrecognized"), "bytes": len(data)}
        if not 0x80 <= packet_id <= 0x8f:
            return [row]
        require(len(data) >= 7)
        sequence = int.from_bytes(data[1:4], "little")
        row["name"] = "connected_datagram"
        row["sequence"] = sequence
        seen = self.seen[direction]
        row["duplicate"] = sequence in seen
        if row["duplicate"]:
            return [row]
        seen[sequence] = None
        if len(seen) > 4096:
            seen.popitem(last=False)
        rows, offset = [row], 4
        frames = 0
        while offset < len(data):
            frames += 1
            require(frames <= 128 and offset + 3 <= len(data))
            flags = data[offset]
            mode = flags >> 5
            require(mode <= 4 and flags & 15 == 0)
            bits = struct.unpack_from(">H", data, offset + 1)[0]
            length = (bits + 7) // 8
            offset += 3
            require(length > 0 and bits % 8 == 0)
            if mode in (2, 3, 4):
                require(offset + 3 <= len(data))
                offset += 3
            if mode in (1, 4):
                require(offset + 3 <= len(data))
                offset += 3
            order, channel = 0, 0
            if mode in (1, 3, 4):
                require(offset + 4 <= len(data))
                order = int.from_bytes(data[offset:offset + 3], "little")
                channel = data[offset + 3]
                require(channel < 32)
                offset += 4
            split = None
            if flags & 16:
                require(offset + 10 <= len(data))
                split = struct.unpack_from(">IHI", data, offset)
                offset += 10
            require(offset + length <= len(data))
            payload = data[offset:offset + length]
            offset += length
            rows.append({"layer": "frame", "reliability": mode, "channel": channel, "split": split is not None, "bytes": length})
            if split:
                payload = self._split(direction, channel, order, *split, payload, now)
                if payload is None:
                    continue
            if payload[0] == 0xfe:
                rows.extend(self.application(payload[1:]))
            else:
                rows.append({"layer": "control", "id": payload[0], "name": TRANSPORT.get(payload[0], "unrecognized"), "bytes": len(payload)})
        return rows


def endpoint(text):
    try:
        address, port = text.rsplit(":", 1)
        ipaddress.IPv4Address(address)
        port = int(port)
        if not 1 <= port <= 65535:
            raise ValueError()
        return address, port
    except ValueError as error:
        raise argparse.ArgumentTypeError("Use endereço IPv4 numérico:porta (1..65535).") from error


def capture(args):
    if args.listen == args.server:
        raise SystemExit("Relay e servidor precisam de endpoints distintos.")
    observer = Observer()
    started, totals = time.monotonic(), Counter()
    descriptors = os.O_WRONLY | os.O_CREAT | os.O_EXCL
    descriptor = os.open(args.output, descriptors, 0o600)
    with os.fdopen(descriptor, "w", encoding="utf-8") as output, socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as incoming, socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as outgoing, selectors.DefaultSelector() as selector:
        def write(record, force=False):
            text = json.dumps(record, separators=(",", ":"), ensure_ascii=False) + "\n"
            if not force and (totals["records"] >= MAX_RECORDS or totals["log_bytes"] + len(text.encode()) > MAX_LOG_BYTES):
                totals["records_dropped"] += 1
                return
            output.write(text)
            totals["records"] += 1
            totals["log_bytes"] += len(text.encode())

        write({"type": "header", "schema": "aetheris-sanitized-udp-v1", "started_utc": datetime.now(timezone.utc).isoformat(), "client_declared": args.client_kind, "target_version": "0.15.10", "real_client_compatibility": "NOT VERIFIED"})
        incoming.bind(args.listen)
        outgoing.connect(args.server)
        for sock, direction in [(incoming, "client"), (outgoing, "server")]:
            sock.setblocking(False)
            selector.register(sock, selectors.EVENT_READ, direction)
        client, rate_epoch, rate_count = None, started, 0
        print("Relay ativo; arquivo sanitizado aberto. Ctrl+C encerra sem aprovar compatibilidade.", flush=True)
        try:
            while time.monotonic() - started < args.duration:
                for key, _ in selector.select(0.1):
                    try:
                        data, sender = key.fileobj.recvfrom(65535)
                    except (BlockingIOError, ConnectionRefusedError):
                        continue
                    now = time.monotonic()
                    direction = key.data
                    if now - rate_epoch >= 1:
                        rate_epoch, rate_count = now, 0
                    rate_count += 1
                    if rate_count > 1000:
                        totals["rate_dropped"] += 1
                        continue
                    if direction == "client":
                        if client is None:
                            client = sender
                        if sender != client:
                            totals["other_peer_dropped"] += 1
                            continue
                        destination, address = outgoing, None
                    else:
                        if client is None:
                            continue
                        destination, address = incoming, client
                    try:
                        destination.send(data) if address is None else destination.sendto(data, address)
                    except (BlockingIOError, ConnectionRefusedError, OSError):
                        totals["forward_errors"] += 1
                        continue
                    totals[direction + "_datagrams"] += 1
                    try:
                        rows = observer.observe(direction, data, now)
                    except InvalidPacket:
                        rows = [{"layer": "parser", "name": "unrecognized_or_malformed", "bytes": len(data)}]
                    for row in rows:
                        write({"type": "packet", "time_ms": int((now - started) * 1000), "direction": direction, **row})
                output.flush()
        except KeyboardInterrupt:
            pass
        write({"type": "footer", "elapsed_seconds": round(time.monotonic() - started, 3), "counters": dict(totals), "real_client_compatibility": "NOT VERIFIED"}, force=True)
    print("Captura encerrada; execute report. Não há payloads nem aprovação automática.")


def report(path):
    counts, statuses, header, footer = Counter(), Counter(), None, None
    parser_errors = 0
    with path.open(encoding="utf-8") as source:
        for index, line in enumerate(source):
            if index > MAX_RECORDS + 2 or len(line) > 1024:
                raise SystemExit("Arquivo excede o limite do formato sanitizado.")
            try:
                row = json.loads(line)
            except json.JSONDecodeError as error:
                raise SystemExit("Registro JSON inválido; captura incompleta.") from error
            if not isinstance(row, dict):
                raise SystemExit("Registro fora do schema sanitizado.")
            if row.get("type") == "header":
                if header is not None or row.get("schema") != "aetheris-sanitized-udp-v1":
                    raise SystemExit("Cabeçalho inválido.")
                header = row
            elif row.get("type") == "footer":
                footer = row
            elif row.get("type") == "packet":
                direction, layer = row.get("direction"), row.get("layer")
                if direction not in ("client", "server") or layer not in ("application", "datagram", "control", "parser", "frame"):
                    raise SystemExit("Registro fora do schema sanitizado.")
                packet_id = row.get("id")
                if type(packet_id) is int and 0 <= packet_id <= 255:
                    counts[(direction, layer, packet_id)] += 1
                if layer == "parser":
                    parser_errors += 1
                if layer == "application" and row.get("status") in ("login_success", "outdated_client", "outdated_server", "player_spawn"):
                    statuses[(direction, row["status"])] += 1
    if header is None:
        raise SystemExit("Sem cabeçalho de captura.")
    raw_counters = footer.get("counters", {}) if footer else {}
    if not isinstance(raw_counters, dict):
        raw_counters = {}
    counters = {key: raw_counters[key] for key in ("client_datagrams", "server_datagrams", "records_dropped", "rate_dropped", "other_peer_dropped", "forward_errors") if type(raw_counters.get(key)) is int and raw_counters[key] >= 0}
    has = lambda direction, layer, packet_id: counts[(direction, layer, packet_id)] > 0
    return {"capture_complete": footer is not None and counters.get("records_dropped", 0) == 0, "real_client_compatibility": "NOT VERIFIED", "client_declared": header.get("client_declared") if header.get("client_declared") in ("unknown", "original", "synthetic") else "unknown", "parser_errors": parser_errors, "relay_counters": counters, "observed": {"discovery_reply": has("server", "datagram", 0x1c), "open_reply_1": has("server", "datagram", 6), "open_reply_2": has("server", "datagram", 8), "server_handshake": has("server", "control", 0x10), "client_handshake": has("client", "control", 0x13), "login": has("client", "application", 1), "login_success": statuses[("server", "login_success")] > 0, "start_game": has("server", "application", 9), "chunks": counts[("server", "application", 0x34)], "spawn_status": statuses[("server", "player_spawn")] > 0, "movement": has("client", "application", 0x10), "chat": has("client", "application", 7), "disconnect": has("server", "application", 5)}, "application_ids_client": {f"0x{packet_id:02x}": count for (direction, layer, packet_id), count in sorted(counts.items()) if direction == "client" and layer == "application"}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    collect = sub.add_parser("capture", help="Encaminha UDP e grava metadados sanitizados.")
    collect.add_argument("--listen", type=endpoint, default=("127.0.0.2", 19132))
    collect.add_argument("--server", type=endpoint, default=("127.0.0.1", 19132))
    collect.add_argument("--output", type=Path, required=True)
    collect.add_argument("--client-kind", choices=("unknown", "original", "synthetic"), default="unknown")
    collect.add_argument("--duration", type=int, default=300)
    inspect = sub.add_parser("report", help="Resume fases observadas; não declara cliente original validado.")
    inspect.add_argument("path", type=Path)
    args = parser.parse_args()
    if args.command == "capture":
        if not 1 <= args.duration <= 3600:
            parser.error("duration precisa estar entre 1 e 3600 segundos.")
        capture(args)
    else:
        print(json.dumps(report(args.path), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
