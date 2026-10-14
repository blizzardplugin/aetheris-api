#!/usr/bin/env python3
"""Testes do coletor e relay; nenhum teste representa um cliente MCPE original."""
import json
import os
from pathlib import Path
import socket
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

from compatibility_capture import MAX_BATCH, InvalidPacket, Observer, inflate, report


def frame(payload, sequence=0, mode=3, split=None):
    flags = (mode << 5) | (16 if split else 0)
    header = bytes([0x84]) + sequence.to_bytes(3, "little") + bytes([flags]) + struct.pack(">H", len(payload) * 8)
    if mode in (2, 3, 4):
        header += sequence.to_bytes(3, "little")
    if mode in (1, 4):
        header += sequence.to_bytes(3, "little")
    if mode in (1, 3, 4):
        header += bytes(4)
    if split:
        header += struct.pack(">IHI", *split)
    return header + payload


class ObserverTests(unittest.TestCase):
    def test_login_never_persists_token_skin_or_identity(self):
        secret = b"NomePrivado eyJhbGciOiJFUzM4NCJ9.secret.signature SkinData 00112233-4455-4677-8899-aabbccddeeff"
        login = b"\x01" + struct.pack(">II", 84, len(secret)) + secret
        rows = Observer().observe("client", frame(b"\xfe" + login), 0)
        text = json.dumps(rows)
        for private in ("NomePrivado", "eyJhbGci", "signature", "SkinData", "00112233"):
            self.assertNotIn(private, text)
        self.assertTrue(rows[-1]["protocol_84"])

    def test_modes_and_duplicate_retransmission(self):
        for mode in range(5):
            observer = Observer()
            raw = frame(b"\x13" + bytes(93), mode=mode)
            rows = observer.observe("client", raw, 0)
            self.assertEqual(rows[-1]["name"], "client_handshake")
            self.assertTrue(observer.observe("client", raw, 1)[0]["duplicate"])

    def test_split_reassembly_and_stale_expiration(self):
        observer = Observer()
        payload = b"\xfe\x02\x00\x00\x00\x03"
        first = frame(payload[:3], sequence=0, split=(2, 3, 0))
        last = frame(payload[3:], sequence=1, split=(2, 3, 1))
        self.assertEqual(len(observer.observe("server", first, 0)), 2)
        self.assertEqual(observer.observe("server", last, 1)[-1]["status"], "player_spawn")
        self.assertEqual(observer.fragment_bytes, 0)
        observer.observe("server", frame(payload[:3], sequence=2, split=(2, 4, 0)), 2)
        observer.observe("server", frame(payload[:3], sequence=3, split=(2, 5, 0)), 12)
        self.assertEqual(len(observer.fragments), 1)

    def test_limits_reject_fragment_count_and_modes_without_receipts(self):
        for count in (0, 129):
            with self.assertRaises(InvalidPacket):
                Observer().observe("server", frame(b"x", split=(count, 1, 0)), 0)
        for mode in (5, 6, 7):
            with self.assertRaises(InvalidPacket):
                Observer().observe("server", frame(b"x", mode=mode), 0)

    def test_fifth_split_and_mismatched_duplicate_do_not_grow_memory(self):
        observer = Observer()
        for number in range(4):
            observer.observe("server", frame(b"a", sequence=number, split=(2, number, 0)), 0)
        with self.assertRaises(InvalidPacket):
            observer.observe("server", frame(b"a", sequence=4, split=(2, 4, 0)), 0)
        with self.assertRaises(InvalidPacket):
            observer.observe("server", frame(b"b", sequence=5, split=(2, 0, 0)), 0)
        self.assertEqual(observer.fragment_bytes, 4)

    def test_batch_enumerates_packets_and_rejects_nested_trailing_bombs(self):
        inner = b"\x02\x00\x00\x00\x03"
        compressed = zlib.compress(struct.pack(">I", len(inner)) + inner)
        packet = b"\x06" + struct.pack(">I", len(compressed)) + compressed
        rows = Observer().application(packet)
        self.assertEqual(rows[-1]["status"], "player_spawn")
        nested = zlib.compress(struct.pack(">I", len(packet)) + packet)
        with self.assertRaises(InvalidPacket):
            Observer().application(b"\x06" + struct.pack(">I", len(nested)) + nested)
        with self.assertRaises(InvalidPacket):
            inflate(zlib.compress(bytes(MAX_BATCH + 1)))
        with self.assertRaises(InvalidPacket):
            inflate(zlib.compress(b"a") + b"trailing")

    def test_columns_summary_has_no_coordinates(self):
        packet = b"\x34" + struct.pack(">iiBI", 12345, -12345, 0, 83204) + bytes(83204)
        row = Observer().application(packet)[0]
        self.assertTrue(row["columns_128"])
        self.assertEqual(set(row), {"layer", "id", "name", "bytes", "columns_128"})

    def test_truncations_fail_without_returning_payload(self):
        packet = frame(b"\xfe\x02\x00\x00\x00\x03")
        for n in range(4, len(packet)):
            with self.assertRaises(InvalidPacket):
                Observer().observe("server", packet[:n], 0)

    def test_manual_original_declaration_never_sets_verified(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.jsonl"
            rows = [{"type": "header", "schema": "aetheris-sanitized-udp-v1", "client_declared": "original"}, {"type": "packet", "direction": "server", "layer": "application", "id": 2, "status": "player_spawn"}, {"type": "footer"}]
            path.write_text("\n".join(json.dumps(row) for row in rows) + "\n")
            evidence = report(path)
            self.assertTrue(evidence["observed"]["spawn_status"])
            self.assertEqual(evidence["real_client_compatibility"], "NOT VERIFIED")

    def test_report_rejects_non_object_records(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "capture.jsonl"
            path.write_text("[]\n")
            with self.assertRaises(SystemExit):
                report(path)

    def test_actual_udp_forwarding_and_private_file(self):
        with tempfile.TemporaryDirectory() as directory, socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as target, socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as client:
            target.bind(("127.0.0.1", 0))
            target.settimeout(3)
            client.bind(("127.0.0.1", 0))
            client.settimeout(3)
            with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as reservation:
                reservation.bind(("127.0.0.1", 0))
                relay_port = reservation.getsockname()[1]
            path = Path(directory) / "capture.jsonl"
            script = Path(__file__).with_name("compatibility_capture.py")
            process = subprocess.Popen([sys.executable, str(script), "capture", "--listen", f"127.0.0.1:{relay_port}", "--server", f"127.0.0.1:{target.getsockname()[1]}", "--duration", "1", "--output", str(path)], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
            try:
                self.assertIn("Relay ativo", process.stdout.readline())
                secret = b"segredo-token-identidade"
                raw = frame(b"\xfe\x01" + struct.pack(">II", 84, len(secret)) + secret)
                client.sendto(raw, ("127.0.0.1", relay_port))
                forwarded, address = target.recvfrom(2048)
                self.assertEqual(forwarded, raw)
                target.sendto(forwarded, address)
                self.assertEqual(client.recv(2048), raw)
                stdout, stderr = process.communicate(timeout=5)
                self.assertEqual(process.returncode, 0, stderr)
                self.assertNotIn(secret.decode(), path.read_text() + stdout + stderr)
                self.assertNotIn("127.0.0.1", path.read_text())
                self.assertTrue(report(path)["capture_complete"])
                if os.name == "posix":
                    self.assertEqual(path.stat().st_mode & 0o777, 0o600)
            finally:
                if process.poll() is None:
                    process.kill()
                    process.communicate(timeout=5)


if __name__ == "__main__":
    unittest.main()
