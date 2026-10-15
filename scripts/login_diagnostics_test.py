#!/usr/bin/env python3
"""Verifica diagnóstico de login com assinaturas reais e ausência de conteúdo sensível."""
import json
import struct
import unittest
import zlib

from cryptography.hazmat.primitives.asymmetric import ec

from compatibility_capture import InvalidPacket
from login_diagnostics import HISTORICAL_ROOT, LoginObserver, diagnose_login, diagnostic_policy, public_key, token_summary, udp_payload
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
        self.assertEqual(row["time_status"], "absent")
        self.assertNotIn("NaoExpor", json.dumps(row))

    def test_signed_time_failures_are_distinct_and_do_not_expose_claim_values(self):
        for claims, expected in (
            ({"nbf": 90000, "exp": 100000}, "expired"),
            ({"nbf": 200000, "exp": 300000}, "not_yet_valid"),
            ({"nbf": 90000, "exp": 90000}, "invalid_interval"),
            ({"exp": 200000}, "incomplete"),
            ({"nbf": False, "exp": 200000}, "invalid_type"),
            ({"nbf": -1, "exp": 200000}, "invalid_type"),
            ({"nbf": 0, "exp": 2**64}, "invalid_type"),
        ):
            with self.subTest(expected=expected, claims=claims):
                row, _ = token_summary(jwt(self.root, claims), self.roots, 123456)
                self.assertEqual(row["time_status"], expected)
                self.assertTrue(row["trusted_root_signature_valid"])
                self.assertFalse(row["valid_time_window"])
                for value in ("90000", "100000", "200000", "300000"):
                    self.assertNotIn(value, json.dumps(row))

    def test_configured_skew_matches_expiry_and_future_boundaries(self):
        token = jwt(self.root, {"nbf": 100, "exp": 200})
        for now, skew, expected in (
            (100, 0, "valid"), (200, 0, "expired"),
            (199, 0, "valid"), (229, 30, "valid"), (230, 30, "expired"),
            (69, 30, "not_yet_valid"), (70, 30, "valid"),
            (99, 0, "not_yet_valid"),
        ):
            with self.subTest(now=now, skew=skew):
                row, _ = token_summary(token, self.roots, now, skew)
                self.assertEqual(row["time_status"], expected)

    def test_config_allows_rootless_local_policy_and_rejects_invalid_limits(self):
        roots, skew, mode = diagnostic_policy({"authentication": {
            "mode": "self_signed", "trusted_keys": [], "clock_skew_seconds": 0}})
        self.assertEqual(roots, [])
        self.assertEqual(skew, 0)
        self.assertEqual(mode, "self_signed")
        self.assertEqual(diagnostic_policy({"authentication": {
            "mode": "legacy_local", "trusted_keys": []}}), ([], 30, "legacy_local"))
        for auth in (
            {"mode": "trusted", "trusted_keys": []},
            {"mode": "unknown"}, {"clock_skew_seconds": 121},
            {"clock_skew_seconds": True},
        ):
            with self.assertRaises(InvalidPacket):
                diagnostic_policy({"authentication": auth})

    def test_full_login_reports_observation_clock_without_skin_time_requirement(self):
        result = diagnose_login(login(self.root), self.roots, 123456, 0)
        self.assertEqual(result["diagnostic"], "login_metadata_v2")
        self.assertEqual(result["clock_skew_seconds"], 0)
        self.assertEqual(result["observed_at_utc"], "1970-01-02T10:17:36+00:00")
        self.assertEqual(result["skin_token"]["time_status"], "absent")
        self.assertTrue(result["skin_token"]["signature_matches_chain_key"])

    def test_legacy_policy_does_not_hide_actual_expiration_in_diagnostic(self):
        packet = login(self.root, issued_at=10000)
        result = diagnose_login(packet, [], 20000, 30, "legacy_local")
        self.assertEqual(result["chain_tokens"][0]["time_status"], "expired")
        self.assertFalse(result["chain_expiration_required"])
        self.assertEqual(result["configured_authentication_mode"], "legacy_local")
        self.assertTrue(result["skin_token"]["signature_matches_chain_key"])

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
