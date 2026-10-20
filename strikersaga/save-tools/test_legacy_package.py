import copy
import gzip
import hashlib
import json
import unittest

import legacy_package as package


def fixture():
    tables = {t: [] for t in package.SCHEMA}
    tables["save_entries"] = [{
        "namespace": "player_box", "key": "current_player", "updated_at": 1,
        "value": json.dumps({"id": "test-player", "name": "Teste ç ⚽",
                             "stats": {k: 100 for k in package.ATTRIBUTES}}),
    }]
    return {"metadata": {"careerDefinitionPresent": False}, "tables": tables}


class PackageTests(unittest.TestCase):
    def test_gzip_envelope_checksum_covers_exact_utf8_payload(self):
        data = package.encode(fixture())
        envelope = json.loads(gzip.decompress(data))
        self.assertEqual(envelope["format"], "striker-saga-career")
        self.assertEqual(envelope["version"], 3)
        self.assertIsInstance(envelope["payload"], str)
        self.assertEqual(envelope["sha256"], hashlib.sha256(envelope["payload"].encode("utf-8")).hexdigest())
        self.assertEqual(package.decode(data), fixture())

    def test_modified_payload_rejected_without_matching_checksum(self):
        envelope = json.loads(gzip.decompress(package.encode(fixture())))
        envelope["payload"] = envelope["payload"].replace("Teste", "Outro")
        with self.assertRaisesRegex(ValueError, "checksum"):
            package.decode(gzip.compress(json.dumps(envelope).encode()))

    def test_slot_scoped_keys_and_duplicate_players_rejected(self):
        value = fixture()
        value["tables"]["save_entries"][0]["key"] = "save_slot_4:current_player"
        with self.assertRaisesRegex(ValueError, "Disallowed"):
            package.validate_projection(value)
        value = fixture()
        value["tables"]["save_entries"].append(copy.deepcopy(value["tables"]["save_entries"][0]))
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            package.validate_projection(value)

    def test_pending_transaction_and_new_storage_version_require_real_migration(self):
        value = fixture()
        value["tables"]["save_entries"].append({"namespace": "_meta", "key": "pending_match_result_v1", "value": "{}", "updated_at": 1})
        with self.assertRaisesRegex(ValueError, "Pending"):
            package.validate_projection(value)
        value = fixture()
        value["tables"]["save_entries"].append({"namespace": "settings_box", "key": "save_version", "value": "3", "updated_at": 1})
        with self.assertRaisesRegex(ValueError, "storage version"):
            package.validate_projection(value)

    def test_boolean_is_not_a_sqlite_integer_field(self):
        value = fixture()
        value["tables"]["save_entries"][0]["updated_at"] = True
        with self.assertRaisesRegex(ValueError, "int64"):
            package.validate_projection(value)


if __name__ == "__main__":
    unittest.main()
