#!/usr/bin/env python3
"""Integridade, travessia, preservação e imutabilidade do instalador de releases."""
import copy
import hashlib
import importlib.util
import json
from pathlib import Path
import platform
from configparser import RawConfigParser
import re
import sys
import tempfile
import unittest
ROOT = Path(__file__).resolve().parents[1]
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location('release_installer', ROOT/'deploy/release/release_installer.py')
installer = importlib.util.module_from_spec(spec)
spec.loader.exec_module(installer)


class InstallationTests(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory(prefix='aetheris-release-tests-')
        self.addCleanup(self.temporary.cleanup)
        self.base = Path(self.temporary.name)
        self.package = self.base/'package'
        self.package.mkdir()
        self.destination = self.base/'instance'
        ext = '.exe' if sys.platform == 'win32' else ''
        files = {name+ext: b'binary fixture' for name in ('aetheris-server', 'aetheris-cli', 'aetheris-lua-worker')}
        files.update({'defaults/config/server.toml': b'# operator defaults\n', 'defaults/plugins/demo/plugin.toml': b'name="demo"\n'})
        self.entries = []
        for name, data in files.items():
            path = self.package/name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            self.entries.append(dict(path=name, size=len(data), sha256=hashlib.sha256(data).hexdigest(), mode=0o644))
        self.manifest = dict(schema_version=1, version='0.1.0-test', target='x86_64-pc-windows-msvc' if ext else 'x86_64-unknown-linux-gnu', files=self.entries)
        self.save()

    def save(self):
        (self.package/'release.json').write_text(json.dumps(self.manifest))

    def test_idempotent_install_and_new_version_preserve_empty_and_modified_operator_files(self):
        first = installer.install(self.package, self.destination)
        config = self.destination/'config/server.toml'
        config.write_bytes(b'')
        plugin = self.destination/'plugins/demo/plugin.toml'
        plugin.write_bytes(b'custom plugin')
        (self.destination/'data/world.aech').write_bytes(b'client world')
        installer.install(self.package, self.destination)
        self.manifest['version'] = '0.1.0-next'
        self.save()
        second = installer.install(self.package, self.destination)
        self.assertNotEqual(first['runtime'], second['runtime'])
        self.assertTrue(Path(first['runtime']).is_dir())
        self.assertEqual(config.read_bytes(), b'')
        self.assertEqual(plugin.read_bytes(), b'custom plugin')
        self.assertEqual((self.destination/'data/world.aech').read_bytes(), b'client world')

    def test_checksum_failure_happens_before_creating_destination(self):
        (self.package/self.entries[0]['path']).write_bytes(b'corrupt')
        with self.assertRaises(ValueError):
            installer.install(self.package, self.destination)
        self.assertFalse(self.destination.exists())

    def test_paths_duplicates_and_windows_device_names_are_rejected_before_write(self):
        original = copy.deepcopy(self.manifest)
        for path in ('../outside', '/absolute', 'C:/outside', 'a\\b', 'a/../outside', 'CON.txt', 'a//b', 'a./file'):
            self.manifest = copy.deepcopy(original)
            self.manifest['files'][0]['path'] = path
            self.save()
            with self.assertRaises(ValueError, msg=path):
                installer.install(self.package, self.destination)
        self.manifest = copy.deepcopy(original)
        self.manifest['files'].append(copy.deepcopy(self.entries[0]))
        self.save()
        with self.assertRaises(ValueError):
            installer.verify(self.package)
        self.assertFalse(self.destination.exists())

    def test_mismatched_panel_version_and_changed_existing_runtime_are_refused(self):
        with self.assertRaises(ValueError):
            installer.install(self.package, self.destination, '0.1.0-other')
        result = installer.install(self.package, self.destination)
        (Path(result['runtime'])/self.entries[0]['path']).write_bytes(b'changed')
        with self.assertRaises(ValueError):
            installer.install(self.package, self.destination)

    def test_unlisted_payload_is_rejected(self):
        (self.package/'unexpected.dll').write_bytes(b'untrusted')
        with self.assertRaises(ValueError):
            installer.verify(self.package)

    @unittest.skipIf(sys.platform == 'win32', 'symlinks require privileges on Windows; reparse points are also refused by the installer')
    def test_source_and_destination_links_cannot_escape_package_or_instance(self):
        outside = self.base/'outside'
        outside.mkdir()
        (self.package/'extra').symlink_to(outside, target_is_directory=True)
        with self.assertRaises(ValueError):
            installer.verify(self.package)
        (self.package/'extra').unlink()
        self.destination.mkdir()
        (self.destination/'config').symlink_to(outside, target_is_directory=True)
        with self.assertRaises(ValueError):
            installer.install(self.package, self.destination)
        self.assertEqual(list(outside.iterdir()), [])

    def test_other_platform_package_is_refused(self):
        self.manifest['target'] = 'not-a-platform'
        self.save()
        with self.assertRaises(ValueError):
            installer.install(self.package, self.destination)


class TemplateTests(unittest.TestCase):
    def test_multicraft_native_launcher_commands_and_json_parser(self):
        profile = RawConfigParser()
        profile.read(ROOT/'deploy/multicraft/aetheris.conf', encoding='utf-8')
        self.assertIn('{JAR}', profile['start']['command'])
        self.assertIn('{PORT}', profile['start']['command'])
        self.assertEqual(profile['commands']['stop'], 'stop')
        self.assertEqual(profile['config']['source'], '')
        line = json.dumps({'timestamp': '2026-10-18T00:00:00Z', 'level': 'INFO',
                           'fields': {'ready_for_login': True, 'message': 'ready'}, 'target': 'aetheris_server'}, separators=(',', ':'))
        parsed = re.fullmatch(profile['parse_log']['start'], line)
        self.assertIsNotNone(parsed)
        self.assertTrue(re.fullmatch(profile['parse_startup']['start'], parsed['line']))

    def test_amp_includes_resolve_ports_are_distinct_and_stops_use_stdin(self):
        folder = ROOT/'deploy/amp'
        profile = dict(line.split('=', 1) for line in (folder/'aetheris.kvp').read_text().splitlines() if line and not line.startswith('#'))
        # AMP 2.8.0.8 rejects the entire template when this native loader key is absent.
        self.assertTrue(profile.get('Meta.DisplayImageSource'))
        for value in profile.values():
            if value.startswith('@IncludeJson['):
                json.loads((folder/value[len('@IncludeJson['):-1]).read_text())
        for key in ('Meta.ConfigManifest', 'Meta.MetaConfigManifest'):
            json.loads((folder/profile[key]).read_text())
        ports = json.loads((folder/'aetherisports.json').read_text())
        self.assertEqual({p['Protocol'] for p in ports}, {'UDP', 'TCP'})
        self.assertEqual(len({p['Ref'] for p in ports}), len(ports))
        self.assertEqual(profile['App.ExitMethod'], 'String')
        self.assertEqual(profile['App.ExitString'], 'stop')
        self.assertNotIn('--no-console', profile['App.CommandLineArgs'])
        self.assertNotIn('python', profile['App.ExecutableLinux'])
        self.assertNotIn('python', profile['App.ExecutableWin'])
        for stage in json.loads((folder/'aetherisupdates.json').read_text()):
            self.assertEqual(stage['UpdateSource'], 'Executable')
            self.assertFalse(stage['SkipOnFailure'])
            self.assertIn('--require-version', stage['UpdateSourceArgs'])
            self.assertNotIn('http', stage['UpdateSourceArgs'])


if __name__ == '__main__':
    unittest.main(verbosity=2)
