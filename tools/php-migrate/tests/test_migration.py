from contextlib import redirect_stdout
import copy
import io
import json
from pathlib import Path
import shutil
import tempfile
import tomllib
import unittest
import zipfile
import wasmtime
from aetheris_php.source import InputError, fingerprints, read_project
from aetheris_php.analyzer import analyze
from aetheris_php.emitter import emit, write_output
from aetheris_php.__main__ import run

EXAMPLE = Path(__file__).resolve().parents[1] / "examples/HelloBR"
MAIN = "src/Example/HelloBR.php"


class MigrationTests(unittest.TestCase):
    def setUp(self):
        self.files, self.manifest = read_project(EXAMPLE)

    def changed(self, old, new):
        files = dict(self.files)
        self.assertIn(old.encode(), files[MAIN])
        files[MAIN] = files[MAIN].replace(old.encode(), new.encode())
        return files

    def assert_blocked(self, files=None, manifest=None, code=None):
        report, program = analyze(files if files is not None else self.files, manifest if manifest is not None else self.manifest)
        self.assertIsNone(program)
        self.assertEqual(report["status"], "blocked")
        if code:
            self.assertEqual(report["diagnostics"][0]["code"], code)
        return report

    def test_ast_to_wasm_executes_messages_aliases_and_lifecycle(self):
        report, program = analyze(self.files, self.manifest)
        self.assertEqual(report["status"], "convertible")
        artifacts = emit(program)
        self.assertEqual(artifacts, emit(program))
        manifest = tomllib.loads(artifacts["plugin.toml"].decode())
        self.assertEqual(manifest["runtime"], "wasm")
        config = wasmtime.Config(); config.consume_fuel = True
        engine = wasmtime.Engine(config); store = wasmtime.Store(engine); store.set_fuel(100000)
        linker = wasmtime.Linker(engine)
        commands, messages = [], []
        def read(caller, start, size):
            return bytes(caller.get("memory").read(caller, start, start + size)).decode()
        def register(caller, start, size):
            commands.append(read(caller, start, size)); return len(commands) - 1
        def log(caller, start, size):
            messages.append(read(caller, start, size)); return 0
        signature = wasmtime.FuncType([wasmtime.ValType.i32(), wasmtime.ValType.i32()], [wasmtime.ValType.i32()])
        linker.define_func("aetheris", "register_command", signature, register, access_caller=True)
        linker.define_func("aetheris", "log", signature, log, access_caller=True)
        plugin = linker.instantiate(store, wasmtime.Module(engine, artifacts["plugin.wasm"])).exports(store)
        plugin["on_load"](store); plugin["on_enable"](store)
        self.assertEqual(commands, ["ola", "oi", "regras"])
        for index in range(3): plugin["on_command"](store, index)
        plugin["on_command"](store, 99); plugin["on_disable"](store); plugin["on_unload"](store)
        self.assertEqual(messages, ["HelloBR carregado.", "Olá, Brasil!", "Olá, Brasil!", "Respeite os demais jogadores.", "HelloBR desativado."])

    def test_php_is_never_executed_and_global_effects_are_blocked(self):
        with tempfile.TemporaryDirectory() as directory:
            marker = Path(directory) / "executed"
            files = self.changed("namespace Example;", f'namespace Example; file_put_contents("{marker}", "bad");')
            self.assert_blocked(files, code="top_level")
            self.assertFalse(marker.exists())

    def test_no_silent_drop_of_methods_state_or_statement(self):
        for old, new, code in [
            ("class HelloBR extends PluginBase {", "class HelloBR extends PluginBase { private $money = 1;", "class_state"),
            ("public function onEnable() {", "public function unknown() {} public function onEnable() {", "method"),
            ('$this->getLogger()->info("HelloBR carregado.");', '$this->getServer()->getPluginManager()->registerEvents($this, $this);', "lifecycle_call"),
            ('$sender->sendMessage("Olá, Brasil!");', '$sender->getInventory()->addItem($args[0]);', "command_call"),
            ("return true;", 'return true; $sender->sendMessage("after");', "command_return"),
        ]:
            with self.subTest(code=code): self.assert_blocked(self.changed(old, new), code=code)

    def test_dynamic_strings_and_expressions_are_not_guessed(self):
        for expression in ['"Olá $sender"', '"Olá" . " Brasil"', 'strtoupper("Olá")', '"\\n"', '""']:
            with self.subTest(expression=expression):
                self.assert_blocked(self.changed('"Olá, Brasil!"', expression))

    def test_literal_quotes_backslashes_and_utf8_remain_exact(self):
        files = self.changed('"Olá, Brasil!"', r'''"Olá \"Brasil\" \\!"''')
        report, program = analyze(files, self.manifest)
        self.assertIsNotNone(program, report)
        self.assertEqual(program.commands["ola"]["messages"], ['Olá "Brasil" \\!'])
        wasmtime.Module(wasmtime.Engine(), emit(program)["plugin.wasm"])

    def test_unknown_api_permissions_dependencies_and_alias_conflicts_block(self):
        for change in [
            {"api": ["3.0.0"]}, {"depend": ["OtherPlugin"]}, {"permissions": {"admin": True}},
            {"main": "Other\\Main"},
        ]:
            manifest = dict(self.manifest); manifest.update(change)
            with self.subTest(change=change): self.assert_blocked(manifest=manifest)
        for options in [{"permission": "admin"}, {"usage": "/ola <player>"}, {"aliases": ["regras"]}, {"aliases": ["oi", "oi"]}]:
            manifest = copy.deepcopy(self.manifest); manifest["commands"]["ola"].update(options)
            self.assert_blocked(manifest=manifest)

    def test_published_command_grammar_and_reserved_names_are_preserved(self):
        for name in ["foo-bar", "foo1", "status", "stop"]:
            manifest = copy.deepcopy(self.manifest)
            manifest["commands"]["ola"]["aliases"] = [name]
            self.assert_blocked(manifest=manifest, code="command_collision")

    def test_incomplete_switch_or_additional_files_cannot_emit_stub(self):
        manifest = copy.deepcopy(self.manifest); manifest["commands"]["missing"] = {}
        self.assert_blocked(manifest=manifest, code="command_coverage")
        files = dict(self.files); files["src/Extra.php"] = b"<?php class Extra {}"
        self.assert_blocked(files, code="php_source_scope")
        files = dict(self.files); files["config.yml"] = b"money: 3"
        self.assert_blocked(files, code="resource")

    def test_blocked_multifile_project_still_reports_manual_api_references(self):
        files = dict(self.files)
        files["src/Extra.php"] = b"<?php class Extra { function work($player, $server) { $player->getInventory()->addItem(1); $server->getScheduler()->scheduleDelayedTask($this, 10); } }"
        report = self.assert_blocked(files, code="php_source_scope")
        references = report["inventory"]["manual_api_references"]
        self.assertIn("inventory", [reference["area"] for reference in references])
        self.assertIn("scheduler", [reference["area"] for reference in references])
        self.assertEqual(len(report["inventory"]["classes"]), 2)

    def test_syntax_and_import_resolution_are_checked(self):
        self.assert_blocked(self.changed('return true;', 'return ???;'), code="php_syntax")
        self.assert_blocked(self.changed('pocketmine\\plugin\\PluginBase', 'foreign\\PluginBase'), code="php_import")
        self.assert_blocked(self.changed('CommandSender $sender', 'OtherSender $sender'), code="command_signature")

    def test_zip_and_directory_have_same_ir_and_artifacts(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "plugin.zip"
            with zipfile.ZipFile(path, "w") as archive:
                for name, data in self.files.items(): archive.writestr("HelloBR/" + name, data)
            files, manifest = read_project(path)
            self.assertEqual(files, self.files)
            self.assertEqual(emit(analyze(files, manifest)[1]), emit(analyze(self.files, self.manifest)[1]))

    def test_yaml_duplicates_aliases_and_deep_inputs_are_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory); (path / "plugin.yml").write_text("name: One\nname: Two\n")
            with self.assertRaises(InputError): read_project(path)
            (path / "plugin.yml").write_text("name: &a Hello\ncopy: *a\n")
            with self.assertRaises(InputError): read_project(path)
            (path / "plugin.yml").write_text("name: " + "[" * 40 + "x" + "]" * 40)
            with self.assertRaises(InputError): read_project(path)

    def test_zip_traversal_symlinks_duplicates_and_file_quota_are_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "bad.zip"
            for names in [["../plugin.yml"], ["/plugin.yml"], ["a/../plugin.yml"], ["plugin.yml", "PLUGIN.YML"], [str(i)+".php" for i in range(129)]]:
                with self.subTest(names=names[:3]):
                    with zipfile.ZipFile(path, "w") as archive:
                        for name in names: archive.writestr(name, "name: Bad")
                    with self.assertRaises(InputError): read_project(path)
            with zipfile.ZipFile(path, "w") as archive:
                entry = zipfile.ZipInfo("plugin.yml"); entry.create_system = 3; entry.external_attr = (0o120777 << 16)
                archive.writestr(entry, "/etc/passwd")
            with self.assertRaises(InputError): read_project(path)

    def test_cli_refuses_blocked_conversion_without_output(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory); source = path / "source"; shutil.copytree(EXAMPLE, source)
            (source / MAIN).write_bytes(self.changed('return true;', 'return ???;')[MAIN])
            with redirect_stdout(io.StringIO()) as stdout:
                result = run(["transpile", str(source), "--out", str(path / "out")])
            self.assertEqual(result, 2); self.assertEqual(json.loads(stdout.getvalue())["status"], "blocked"); self.assertFalse((path / "out").exists())

    def test_outputs_are_exclusive_and_sources_untouched(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory); source = path / "source"; shutil.copytree(EXAMPLE, source)
            (source / "LICENSE").write_text("Aviso e licença originais do autor.\n")
            before = fingerprints(read_project(source)[0])
            with redirect_stdout(io.StringIO()) as stdout:
                result = run(["transpile", str(source), "--out", str(path / "out")])
            self.assertEqual(result, 0, stdout.getvalue())
            for name in ["plugin.toml", "plugin.wat", "plugin.wasm", "conversion-report.json"]: self.assertTrue((path / "out" / name).is_file())
            report = json.loads(stdout.getvalue()); self.assertEqual(report["status"], "converted")
            self.assertEqual((path / "out" / "LICENSE").read_bytes(), (source / "LICENSE").read_bytes())
            self.assertEqual((path / "out" / "ORIGINAL.php.txt").read_bytes(), (source / MAIN).read_bytes())
            with zipfile.ZipFile(path / "out" / "ORIGINAL-source.zip") as archive:
                self.assertEqual(archive.read("LICENSE"), (source / "LICENSE").read_bytes())
                self.assertEqual(archive.read(MAIN), (source / MAIN).read_bytes())
            with self.assertRaises(ValueError): write_output(path / "out", {}, {}, source)
            with self.assertRaises(ValueError): write_output(source / "bad", {}, {}, source)
            self.assertEqual(before, fingerprints(read_project(source)[0]))

    def test_phar_is_refused_without_running_stub(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "plugin.phar"; path.write_text("<?php exit('executed'); __HALT_COMPILER();")
            with self.assertRaises(InputError): read_project(path)

    def test_source_symlink_and_oversize_are_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory); (path / "plugin.yml").symlink_to(EXAMPLE / "plugin.yml")
            with self.assertRaises(InputError): read_project(path)
            (path / "plugin.yml").unlink(); (path / "plugin.yml").write_bytes(b"x" * (65536+1))
            with self.assertRaises(InputError): read_project(path)


if __name__ == "__main__":
    unittest.main()
