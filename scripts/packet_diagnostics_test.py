#!/usr/bin/env python3
"""Testes de IDs de aplicação, direções, limites e ausência de conteúdo no diagnóstico."""
import json
import struct
import unittest

from compatibility_capture_test import frame
from packet_diagnostics import PacketDiagnostics


def ipv4(payload, source=12345, destination=19132):
    packet = bytearray(28 + len(payload))
    packet[0], packet[9] = 0x45, 17
    packet[2:4] = len(packet).to_bytes(2, "big")
    packet[12:16], packet[16:20] = bytes([127, 0, 0, 1]), bytes([127, 0, 0, 1])
    struct.pack_into(">HHH", packet, 20, source, destination, 8 + len(payload))
    packet[28:] = payload
    return bytes(packet)


class PacketDiagnosticsTests(unittest.TestCase):
    def test_riding_packet_names_never_expose_vehicle_coordinates_or_identity(self):
        for code,name in [(0x0f,"move_entity"),(0x11,"rider_jump"),(0x24,"entity_link")]:
            diagnostic=PacketDiagnostics()
            secret=b"CoordenadaPrivada IdentidadeSecreta"
            rows=diagnostic.observe(ipv4(frame(b"\xfe"+bytes([code])+secret)),19132,0)
            self.assertEqual(rows[0]["name"],name)
            self.assertEqual(rows[0]["bytes"],len(secret)+1)
            self.assertNotIn("CoordenadaPrivada",json.dumps(rows))
            self.assertNotIn("IdentidadeSecreta",json.dumps(diagnostic.summary()))

    def test_movement_mode_is_reported_without_position_or_rotation(self):
        from mcpe_smoke import movement
        diagnostic=PacketDiagnostics()
        packet=bytearray(movement(12345,5.62,0.5));packet[33]=1
        rows=diagnostic.observe(ipv4(frame(b"\xfe"+bytes(packet))),19132,0)
        self.assertEqual(rows[0]["movement_mode"],1)
        self.assertNotIn("12345",json.dumps(rows))
    def test_unknown_application_id_and_disconnect_are_reported_without_body(self):
        diagnostic = PacketDiagnostics()
        secret = b"NomePrivado TokenSecreto SkinData UUIDPrivado"
        rows = diagnostic.observe(ipv4(frame(b"\xfe\x04" + secret)), 19132, 0)
        self.assertEqual(rows[0]["id"], "0x04")
        self.assertEqual(rows[0]["bytes"], len(secret) + 1)
        self.assertNotIn(secret.decode(), json.dumps(rows))
        diagnostic.observe(ipv4(frame(b"\xfe\x05\x00\x00"), source=19132, destination=12345), 19132, 1)
        self.assertTrue(diagnostic.summary()["disconnect_observed"])
        self.assertEqual(diagnostic.summary()["last_client_packets"][0]["id"], "0x04")

    def test_server_login_and_spawn_status_are_not_original_acceptance(self):
        diagnostic = PacketDiagnostics()
        for sequence, status in enumerate((0, 3)):
            packet = b"\xfe\x02" + status.to_bytes(4, "big")
            diagnostic.observe(ipv4(frame(packet, sequence=sequence), source=19132, destination=12345), 19132, 0)
        summary = diagnostic.summary()
        self.assertTrue(summary["login_success_observed"])
        self.assertTrue(summary["spawn_status_observed"])
        self.assertEqual(summary["original_world_entry"], "NOT VERIFIED")

    def test_fragmented_login_never_outputs_token_or_identity(self):
        diagnostic = PacketDiagnostics()
        secret = b"NomePrivado TokenSecreto SkinData UUIDPrivado"
        message = b"\xfe\x01" + struct.pack(">II", 84, len(secret)) + secret
        parts = [message[:15], message[15:]]
        output = []
        for index, part in enumerate(parts):
            output.extend(diagnostic.observe(ipv4(frame(part, sequence=index, split=(2, 7, index))), 19132, 0))
        self.assertEqual(output[0]["id"], "0x01")
        rendered = json.dumps(output) + json.dumps(diagnostic.summary())
        for value in ("NomePrivado", "TokenSecreto", "SkinData", "UUIDPrivado", "127.0.0.1"):
            self.assertNotIn(value, rendered)

    def test_peers_and_output_history_are_bounded(self):
        diagnostic = PacketDiagnostics()
        for index in range(40):
            diagnostic.observe(ipv4(frame(b"\xfe\x04", sequence=index), source=12345 + index), 19132, 0)
        self.assertEqual(len(diagnostic.peers), 4)
        self.assertEqual(len(diagnostic.summary()["last_client_packets"]), 32)

    def test_malformed_and_other_port_do_not_leak_data(self):
        diagnostic = PacketDiagnostics()
        self.assertEqual(diagnostic.observe(ipv4(b"\x84Private"), 19132, 0), [])
        self.assertEqual(diagnostic.parser_errors, 1)
        self.assertEqual(diagnostic.observe(ipv4(b"secret", destination=12346), 19132, 0), [])
        self.assertNotIn("Private", json.dumps(diagnostic.summary()))

    def test_reserved_input_bits_and_action_code_are_visible_without_coordinates(self):
        diagnostic = PacketDiagnostics()
        action = b"\xfe\x20" + bytes(8) + struct.pack(">iiiii", 17, 123456, 70, -123456, 1)
        row = diagnostic.observe(ipv4(frame(action)), 19132, 0)[0]
        self.assertEqual(row["action_code"], 17)
        self.assertTrue(row["entity_is_zero"])
        self.assertNotIn("123456", json.dumps(row))
        row = diagnostic.observe(ipv4(frame(b"\xfe\x33" + bytes(8) + b"\x01", sequence=1)), 19132, 0)[0]
        self.assertEqual(row["input_flags"], 1)
        row = diagnostic.observe(ipv4(frame(b"\xfe\x2c\x00\x00\x07\xff\xff\x00\x00", sequence=2)), 19132, 0)[0]
        self.assertEqual((row["name"], row["window_id"], row["slot_index"], row["hotbar_hint"]), ("container_set_slot", 0, 7, 65535))

    def test_equipment_reports_selection_without_exposing_entity_id(self):
        diagnostic = PacketDiagnostics()
        payload = b"\xfe\x1b" + bytes.fromhex("1122334455667788") + b"\x00\x00\xff\x08"
        row = diagnostic.observe(ipv4(frame(payload)), 19132, 0)[0]
        self.assertEqual((row["equipment_slot"], row["selected_hotbar"]), (255, 8))
        self.assertTrue(row["item_is_air"])
        self.assertFalse(row["entity_is_zero"])
        self.assertNotIn(str(0x1122334455667788), json.dumps(row))


if __name__ == "__main__":
    unittest.main()
