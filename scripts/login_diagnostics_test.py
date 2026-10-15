#!/usr/bin/env python3
"""Verifica diagnóstico de login com assinaturas reais e ausência de conteúdo sensível."""
import json
import struct
import unittest
import zlib

from cryptography.hazmat.primitives.asymmetric import ec

from compatibility_capture import InvalidPacket
from login_diagnostics import HISTORICAL_ROOT, LoginObserver, diagnose_login, public_key, token_summary, udp_payload
from mcpe_smoke import jwt, login, public


class LoginDiagnosticsTests(unittest.TestCase):
    def setUp(self):
        self.root = ec.generate_private_key(ec.SECP384R1())
        self.roots = [public_key(public(self.root))]

    def test_real_signature_and_skin_are_verified_without_exposing_values(self):
        from time import time
        packet = login(self.root, name="SegredoJogador")
        result = diagnose_login(packet, self.roots, int(time()))
        self.assertTrue(result["protocol_84"])
        self.assertTrue(result["chain_tokens"][0]["trusted_root_signature_valid"])
        self.assertTrue(result["chain_tokens"][0]["valid_time_window"])
        self.assertTrue(result["skin_token"]["signature_matches_chain_key"])
        rendered = json.dumps(result)
        for private in ("SegredoJogador", "00112233-4455-4677-8899-aabbccddeeff", public(self.root), "Standard_Custom"):
            self.assertNotIn(private, rendered)

    def test_self_signed_chain_is_distinct_from_trusted_signature(self):
        from time import time
        other = ec.generate_private_key(ec.SECP384R1())
        result = diagnose_login(login(other), self.roots, int(time()))
        self.assertFalse(result["chain_tokens"][0]["trusted_root_signature_valid"])
        self.assertTrue(result["chain_tokens"][0]["declared_key_signature_valid"])
        self.assertTrue(result["skin_token"]["signature_matches_chain_key"])

    def test_missing_time_fields_are_visible_without_printing_claims(self):
        token = jwt(self.root, {"identityPublicKey": public(self.root), "extraData": {"displayName": "NaoExpor"}})
        row, _ = token_summary(token, self.roots, 100)
        self.assertTrue(row["trusted_root_signature_valid"])
        self.assertFalse(row["nbf_present"])
        self.assertFalse(row["exp_present"])
        self.assertFalse(row["valid_time_window"])
        self.assertNotIn("NaoExpor", json.dumps(row))

    def test_invalid_token_does_not_echo_attacker_content(self):
        row, parts = token_summary("NaoExpor", self.roots, 100)
        self.assertEqual(row, {"parseable": False})
        self.assertIsNone(parts)

    def test_tampered_skin_signature_is_detected(self):
        from time import time
        result = diagnose_login(login(self.root, tampered=True), self.roots, int(time()))
        self.assertFalse(result["skin_token"]["signature_matches_chain_key"])

    def test_truncated_and_oversized_envelope_are_rejected(self):
        packet = login(self.root)
        for length in (0, 8, len(packet) - 1):
            with self.assertRaises(InvalidPacket):
                diagnose_login(packet[:length], self.roots, 100)
        invalid = b"\x01" + struct.pack(">II", 84, 10) + zlib.compress(b"x")
        with self.assertRaises(InvalidPacket):
            diagnose_login(invalid, self.roots, 100)

    def test_udp_decoder_rejects_other_ports_and_fragments(self):
        payload = b"\x01test"
        packet = bytearray(28 + len(payload))
        packet[0], packet[9] = 0x45, 17
        packet[2:4] = len(packet).to_bytes(2)
        struct.pack_into(">HHH", packet, 20, 12345, 19132, 8 + len(payload))
        packet[28:] = payload
        self.assertEqual(udp_payload(packet, 19132)[1], payload)
        self.assertIsNone(udp_payload(packet, 19133))
        packet[6] = 0x20
        self.assertIsNone(udp_payload(packet, 19132))

    def test_fragmented_login_reaches_observer(self):
        packet = b"\xfe" + login(self.root)
        parts = [packet[i:i + 200] for i in range(0, len(packet), 200)]
        observer = LoginObserver(self.roots)
        for index, part in reversed(list(enumerate(parts))):
            frame = b"\x70" + struct.pack(">H", len(part) * 8) + index.to_bytes(3, "little") + bytes(4)
            frame += struct.pack(">IHI", len(parts), 7, index) + part
            observer.observe("client", b"\x84" + index.to_bytes(3, "little") + frame, 100)
        self.assertIsNotNone(observer.result)
        self.assertTrue(observer.result["chain_tokens"][0]["trusted_root_signature_valid"])

    def test_historical_key_is_valid_p384(self):
        public_key(HISTORICAL_ROOT)


if __name__ == "__main__":
    unittest.main()
