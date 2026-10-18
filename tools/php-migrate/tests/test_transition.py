import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch

from aetheris_php.source import InputError
from aetheris_php.transition import prepare_transition, _run

EXAMPLES = Path(__file__).resolve().parents[1] / "examples"


class TransitionTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="cliente com espaços ")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.world = self.root / "source"; self.world.mkdir()
        self.plugins = self.root / "plugins"; self.plugins.mkdir()
        self.players = self.root / "players"; self.players.mkdir()
        self.out = self.root / "prepared"
        self.calls = []

    def run_native(self, command, output, stem, timeout, **kwargs):
        self.calls.append((command, stem))
        if stem == "configuration-check":
            return None
        published = stem == "world-conversion"
        if published:
            (output / "migration/world").mkdir(parents=True)
        return {"published": published, "self_contained": True, "seed": 42,
                "generator": "imported-v1", "spawn": [0.5, 4.0, 0.5], "archive": []}

    def prepare(self, **extra):
        kwargs = dict(client_id="cliente_01", format="anvil", plugins=self.plugins, players=self.players,
                      cli=sys.executable, server=sys.executable)
        kwargs.update(extra)
        return prepare_transition(self.world, self.out, **kwargs)

    def hello(self):
        shutil.copytree(EXAMPLES / "HelloBR", self.plugins / "HelloBR")

    def test_reusable_package_relative_config_and_explicit_identities(self):
        self.hello()
        identities = self.root / "identities.json"
        identities.write_text(json.dumps({"Brasil": "01" + "00112233445546778899aabbccddeeff"}))
        original = identities.read_bytes()
        with patch("aetheris_php.transition._run", side_effect=self.run_native):
            report, status = self.prepare(identities=identities)
        self.assertEqual(status, 0, report)
        self.assertEqual(report["status"], "prepared")
        self.assertFalse(report["production_ready"])
        self.assertFalse(report["plugin_runtime_checked"])
        self.assertEqual(report["customer_acceptance"], "PENDING")
        self.assertTrue(report["configuration_checked"])
        config = tomllib.loads((self.out / "server-candidate.toml").read_text())
        self.assertEqual(config["world"]["path"], "migration/world")
        self.assertEqual(config["world"]["generator"], "imported")
        self.assertEqual(config["network"]["bind"], "127.0.0.1:19132")
        self.assertEqual(config["authentication"]["mode"], "trusted")
        for p in config["plugins"]:
            self.assertFalse(Path(p["module"]).is_absolute())
            self.assertTrue((self.out / p["module"]).is_file())
        self.assertEqual(identities.read_bytes(), original)
        self.assertEqual((self.out / "identities.json").read_bytes(), original)
        self.assertEqual([stem for _, stem in self.calls], ["world-preview", "world-conversion", "configuration-check"])
        for command, stem in self.calls[:2]:
            self.assertIn(str(self.out / "identities.json"), command)
            self.assertEqual("--check" in command, stem == "world-preview")
        self.assertFalse((self.out / "INCOMPLETE").exists())

    def test_additional_realms_stay_portable_and_each_configuration_is_checked(self):
        def native(command, output, stem, timeout, **kwargs):
            if stem.startswith("configuration-"):
                self.calls.append((command, stem))
                return None
            result = self.run_native(command, output, stem, timeout, **kwargs)
            if stem == "world-conversion":
                (output / "migration/worlds/nether").mkdir(parents=True)
            result["dimensions"] = [{"name": "nether", "source_id": "-1", "seed": 19, "spawn": [0.5, 4., 0.5]}]
            return result
        with patch("aetheris_php.transition._run", side_effect=native):
            report, code = self.prepare()
        self.assertEqual(code, 0, report)
        self.assertTrue(report["configuration_checked"])
        relocated = self.root / "relocated"
        self.out.rename(relocated)
        managed = json.loads((relocated / "aetheris.yml").read_text())
        filename = managed["worlds"]["nether"]["config"]
        child = tomllib.loads((relocated / filename).read_text())
        self.assertEqual(child["world"]["path"], "migration/worlds/nether")
        self.assertEqual(child["world"]["seed"], 19)
        self.assertEqual(child["plugins"], [])
        self.assertTrue((relocated / child["world"]["path"]).is_dir())
        self.assertTrue(any(stem == "configuration-world-nether" for _, stem in self.calls))

    def test_leveldb_nether_configuration_uses_explicit_network_dimension(self):
        def native(command, output, stem, timeout, **kwargs):
            if stem.startswith("configuration-"):
                self.calls.append((command, stem))
                return None
            result = self.run_native(command, output, stem, timeout, **kwargs)
            if stem == "world-conversion":
                (output / "migration/worlds/nether").mkdir(parents=True)
            result["format"] = "leveldb"
            result["dimensions"] = [{"name": "nether", "source_id": "1", "network_dimension": 1, "seed": 19, "spawn": [0.5, 4., 0.5]}]
            return result
        with patch("aetheris_php.transition._run", side_effect=native):
            report, code = self.prepare(format="leveldb")
        self.assertEqual(code, 0, report)
        main = tomllib.loads((self.out / "server-candidate.toml").read_text())
        child = tomllib.loads((self.out / "world-nether.toml").read_text())
        self.assertEqual(main["world"]["portal_target"], "nether")
        self.assertEqual(child["world"]["dimension"], "nether")
        self.assertEqual(child["world"]["portal_target"], "default")

    def test_blocked_plugin_retains_sources_and_generates_adaptation_tasks_without_config(self):
        self.hello()
        (self.plugins / "broken.phar").write_bytes(b"not executable PHP")
        with patch("aetheris_php.transition._run", side_effect=self.run_native):
            report, status = self.prepare()
        self.assertEqual(status, 2)
        self.assertTrue(report["world_prepared"])
        self.assertFalse((self.out / "server-candidate.toml").exists())
        tasks = json.loads((self.out / "adaptation-tasks.json").read_text())
        self.assertEqual(len(tasks), 1)
        self.assertEqual(tasks[0]["source"], "plugins/originals/broken.phar")
        self.assertTrue(tasks[0]["diagnostics"])
        self.assertEqual((self.out / tasks[0]["source"]).read_bytes(), b"not executable PHP")
        self.assertIn("needs_adaptation", (self.out / "transition-report.json").read_text())

    def test_empty_plugin_installation_is_a_valid_world_only_transition(self):
        with patch("aetheris_php.transition._run", side_effect=self.run_native):
            report, status = self.prepare(plugins=None, players=None)
        self.assertEqual(status, 0, report)
        self.assertEqual(report["plugins"], {"discovered": 0, "converted": 0, "blocked": 0})
        self.assertEqual(tomllib.loads((self.out / "server-candidate.toml").read_text())["plugins"], [])

    def test_profiles_inside_the_world_are_not_supplied_as_a_duplicate_source(self):
        (self.world / "players").mkdir()
        with patch("aetheris_php.transition._run", side_effect=self.run_native):
            report, status = self.prepare(players=None)
        self.assertEqual(status, 0, report)
        self.assertTrue(all("--players" not in command for command, stem in self.calls[:2]))

    def test_unidentified_data_folder_requires_adaptation_and_preserves_every_byte(self):
        self.hello()
        (self.plugins / "Unknown").mkdir()
        (self.plugins / "Unknown/accounts.db").write_bytes(bytes(range(256)))
        with patch("aetheris_php.transition._run", side_effect=self.run_native):
            report, status = self.prepare()
        self.assertEqual(status, 2)
        self.assertEqual(report["unidentified_plugin_entries"], ["Unknown"])
        self.assertEqual((self.out / "plugins/originals/Unknown/accounts.db").read_bytes(), bytes(range(256)))
        self.assertFalse((self.out / "server-candidate.toml").exists())

    def test_world_refusal_or_timeout_is_reported_without_activation(self):
        for error in (InputError("world-preview falhou"), subprocess.TimeoutExpired(["cli"], 1)):
            with self.subTest(error=error), patch("aetheris_php.transition._run", side_effect=error):
                self.out = self.root / ("out" + str(len(list(self.root.iterdir()))))
                report, status = self.prepare()
                self.assertEqual(status, 2)
                self.assertFalse(report["world_prepared"])
                self.assertFalse((self.out / "server-candidate.toml").exists())
                self.assertTrue((self.out / "NEXT-STEPS.md").is_file())

    def test_changed_source_between_preview_and_conversion_is_not_ready(self):
        def changed(*args, **kwargs):
            result = self.run_native(*args, **kwargs)
            if args[2] == "world-conversion":
                result["archive"] = [{"path": "changed", "bytes": 1, "crc32": 1}]
            return result
        with patch("aetheris_php.transition._run", side_effect=changed):
            report, status = self.prepare()
        self.assertEqual(status, 2)
        self.assertTrue(report["world_prepared"])
        self.assertFalse((self.out / "server-candidate.toml").exists())
        self.assertIn("origem mudou", report["blockers"][0])

    def test_configuration_failure_removes_activation_files(self):
        def invalid(*args, **kwargs):
            if args[2] == "configuration-check":
                raise InputError("configuration-check falhou")
            return self.run_native(*args, **kwargs)
        with patch("aetheris_php.transition._run", side_effect=invalid):
            report, status = self.prepare()
        self.assertEqual(status, 2)
        self.assertFalse(report["configuration_checked"])
        self.assertFalse((self.out / "server-candidate.toml").exists())
        self.assertFalse((self.out / "server-fragment.toml").exists())

    def test_existing_nested_and_symlink_outputs_never_change_customer_files(self):
        self.out.mkdir(); marker = self.out / "keep"; marker.write_bytes(b"keep")
        for path in (self.out, self.world / "out", self.plugins / "out", self.players / "out"):
            self.out = path
            with self.assertRaises(InputError):
                self.prepare()
        self.assertEqual(marker.read_bytes(), b"keep")
        link = self.root / "linked"; link.symlink_to(self.world, target_is_directory=True)
        with self.assertRaises(InputError):
            prepare_transition(link, self.root / "other", client_id="c1", format="anvil")

    def test_failed_preparation_keeps_incomplete_marker_and_failure_report(self):
        with patch("aetheris_php.transition.convert_installation", side_effect=InputError("bad snapshot")):
            with self.assertRaises(InputError):
                self.prepare()
        self.assertTrue((self.out / "INCOMPLETE").is_file())
        report = json.loads((self.out / "transition-report.json").read_text())
        self.assertEqual(report["status"], "failed")

    def test_identifiers_and_missing_tools_are_rejected_before_creating_output(self):
        for extra in ({"client_id": "../bad"}, {"cli": self.root / "missing"},
                      {"timeout": 0}, {"format": "auto"}):
            with self.subTest(extra=extra), self.assertRaises(InputError):
                self.prepare(**extra)
        self.assertFalse(self.out.exists())

    def test_native_check_cannot_be_redirected_by_runtime_world_or_bind_overrides(self):
        names = ["AETHERIS_WORLD_PATH", "AETHERIS_UDP_BIND", "AETHERIS_ADMIN_BIND"]
        code = "import json,os; print(json.dumps({n:n in os.environ for n in " + repr(names) + "}))"
        with patch.dict(os.environ, {name: "test-value" for name in names}):
            result = _run([sys.executable, "-c", code], self.root, "env-check", 10)
        self.assertEqual(result, dict.fromkeys(names, False))

    def test_native_nonzero_exit_keeps_the_actual_stderr_and_exit_code(self):
        code = "import sys; sys.stderr.write('invalid fixture'); sys.exit(9)"
        with self.assertRaisesRegex(InputError, "código 9"):
            _run([sys.executable, "-c", code], self.root, "bad-native", 10)
        self.assertEqual((self.root / "bad-native.stderr.txt").read_text(), "invalid fixture")
