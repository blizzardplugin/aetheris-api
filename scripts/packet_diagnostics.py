#!/usr/bin/env python3
"""Observa IDs/tamanhos de pacotes em memória; sem login, chat ou skin em disco."""
import argparse
from collections import OrderedDict, deque
import json
import socket
import time

from compatibility_capture import InvalidPacket, Observer, ipv4_udp


class PacketDiagnostics:
    """Até quatro tentativas; cada observador mantém cotas de fragmentação próprias."""

    def __init__(self):
        self.peers = OrderedDict()
        self.client_packets = deque(maxlen=32)
        self.login_success = False
        self.spawn_status = False
        self.chunks = 0
        self.parser_errors = 0
        self.complete = False

    def observe(self, packet, port, now):
        parsed = ipv4_udp(packet, port)
        if parsed is None:
            return []
        direction, peer, payload = parsed
        if peer not in self.peers:
            if len(self.peers) >= 4:
                self.peers.popitem(last=False)
            self.peers[peer] = Observer()
        try:
            rows = self.peers[peer].observe(direction, payload, now)
        except (InvalidPacket, ValueError, TypeError, IndexError, KeyError):
            self.parser_errors += 1
            return []
        output = []
        for row in rows:
            if row["layer"] != "application" or row["id"] == 6:
                continue
            # Somente campos definidos pelo observador, sem conteúdo fornecido pelo jogador.
            safe = {"direction": direction, "id": f"0x{row['id']:02x}", "name": row["name"], "bytes": row["bytes"]}
            for field in ("movement_mode", "action_code", "input_flags", "animation_code", "entity_is_zero", "window_id", "slot_index", "hotbar_hint", "equipment_slot", "selected_hotbar", "item_is_air"):
                if field in row:
                    safe[field] = row[field]
            if direction == "client":
                self.client_packets.append(safe)
                output.append(safe)
            elif row["id"] == 2:
                safe["status"] = row.get("status", "unrecognized")
                self.login_success |= safe["status"] == "login_success"
                self.spawn_status |= safe["status"] == "player_spawn"
                output.append(safe)
            elif row["id"] == 0x34:
                self.chunks += 1
            elif row["id"] == 5:
                self.complete = True
                output.append(safe)
        return output

    def summary(self):
        return {"diagnostic": "packet_ids_v1", "login_success_observed": self.login_success,
                "spawn_status_observed": self.spawn_status, "chunks_observed": self.chunks,
                "disconnect_observed": self.complete, "parser_errors": self.parser_errors,
                "last_client_packets": list(self.client_packets), "original_world_entry": "NOT VERIFIED"}


def capture(args):
    diagnostic = PacketDiagnostics()
    count = 0
    # ETH_P_ALL inclui o tap de saída; IPv4/UDP é filtrado no parser limitado.
    with socket.socket(socket.AF_PACKET, socket.SOCK_DGRAM, socket.htons(0x0003)) as incoming:
        incoming.bind((args.interface, 0))
        incoming.settimeout(1)
        print("Aguardando conexão do iPhone; exibindo somente IDs/tamanhos, sem salvar conteúdo...", flush=True)
        deadline = time.monotonic() + args.duration
        while time.monotonic() < deadline and not diagnostic.complete:
            try:
                packet = incoming.recv(65535)
            except socket.timeout:
                continue
            for row in diagnostic.observe(packet, args.port, time.monotonic()):
                if count < 64:
                    print(json.dumps(row, ensure_ascii=False), flush=True)
                    count += 1
        print(json.dumps(diagnostic.summary(), ensure_ascii=False, indent=2), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--interface", default="eth0")
    parser.add_argument("--port", type=int, default=19132)
    parser.add_argument("--duration", type=int, default=120)
    args = parser.parse_args()
    if not 1 <= args.port <= 65535 or not 1 <= args.duration <= 300:
        parser.error("Porta ou duração fora do limite.")
    capture(args)


if __name__ == "__main__":
    try:
        main()
    except KeyboardInterrupt:
        pass
    except Exception:
        raise SystemExit("Diagnóstico não concluído: confira acesso à rede do container e NET_RAW.") from None
