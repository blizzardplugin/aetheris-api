#!/usr/bin/env python3
"""Control boundary and child lifecycle tests, including real TLS requests."""
import hashlib
import http.client
import io
import importlib.util
import json
import os
from pathlib import Path
import plistlib
import shutil
import ssl
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import patch
import zipfile
import workspace_fs as fs
import ios_profile

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location('ios_control_agent', HERE / 'agent.py')
agent = importlib.util.module_from_spec(spec)
spec.loader.exec_module(agent)


class ChildFixture(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='aetheris-ios-control-')
        self.addCleanup(temporary.cleanup)
        self.base = Path(temporary.name)
        self.child = self.base / 'child.py'
        self.child.write_text(
            "import pathlib,sys\n"
            "p=pathlib.Path('starts')\n"
            "p.write_text(str(int(p.read_text())+1) if p.exists() else '1')\n"
            "for line in sys.stdin:\n"
            " if line.strip()=='stop':\n"
            "  pathlib.Path('saved').write_text('clean')\n"
            "  break\n"
        )
        self.control = agent.Controller([sys.executable, str(self.child)], self.base, self.base/'child.log', 2)
        self.addCleanup(self.control.close)

    def wait_file(self, name):
        deadline = time.monotonic() + 3
        while not (self.base / name).exists():
            if time.monotonic() >= deadline:
                self.fail(f'missing child output: {name}')
            time.sleep(0.01)


class ControllerTests(ChildFixture):
    def test_console_admission_and_injection_rejection(self):
        with self.assertRaisesRegex(agent.ControlError, 'server_not_running'):
            self.control.command_line('status')
        self.control.execute('start')
        self.assertEqual(self.control.command_line('hello players', chat=True), {'queued': True})
        for line in ('status\nstop', 'say hi\rstop', 'x\0y', '', 'x' * 256, '\x1b[31m'):
            with self.assertRaises(agent.ControlError):
                self.control.command_line(line)
        with self.assertRaisesRegex(agent.ControlError, 'console_queue_busy'):
            self.control.command_line('status')

    def test_file_changes_are_guarded_by_process_state(self):
        self.control.execute('start')
        with self.assertRaisesRegex(agent.ControlError, 'stop_server_before_changing_files'):
            self.control.guarded(lambda: self.fail('must not write while running'), stopped=True)
        self.control.execute('stop')
        self.assertTrue(self.control.guarded(lambda: True, stopped=True))

    def test_log_cursor_separates_accepted_public_chat_and_console(self):
        events = [
            {'target': 'aetheris_chat', 'fields': {'message': 'player_chat', 'chat_player': 'Ana', 'chat_world': 'default', 'chat_message': 'Olá'}},
            {'fields': {'message': 'command_result', 'command_message': 'Jogadores (1): Ana'}},
            {'fields': {'message': 'other_event', 'token': 'must-not-be-in-output'}},
            {'fields': {'message': 'command_failed', 'error': 'Sem permissão'}},
        ]
        self.control.log.write_bytes(b''.join(json.dumps(item).encode() + b'\n' for item in events) + b'{partial')
        result = self.control.log_records(0)
        self.assertEqual([r['kind'] for r in result['records']], ['chat', 'console', 'console'])
        self.assertNotIn('must-not-be-in-output', json.dumps(result))
        self.assertEqual(result['records'][0]['message'], 'Olá')
        self.assertEqual(self.control.log_records(result['offset'])['records'], [])
        self.assertTrue(self.control.log_records(999999)['reset'])

    def test_start_is_idempotent_restart_waits_for_clean_shutdown(self):
        self.assertEqual(self.control.execute('status')['state'], 'stopped')
        first = self.control.execute('start')
        self.wait_file('starts')
        self.assertEqual(first['pid'], self.control.execute('start')['pid'])
        self.assertIsNone(first['ready_for_login'])
        second = self.control.execute('restart')
        self.assertNotEqual(first['pid'], second['pid'])
        self.assertEqual((self.base/'saved').read_text(), 'clean')
        self.assertEqual(self.control.execute('stop')['state'], 'stopped')
        self.assertEqual(self.control.execute('stop')['state'], 'stopped')
        self.assertEqual((self.base/'starts').read_text(), '2')

    def test_occupied_controller_rejects_other_actions(self):
        with self.control.lock:
            for action in ('start', 'stop', 'restart', 'status'):
                with self.assertRaisesRegex(agent.ControlError, 'action_in_progress'):
                    self.control.execute(action)

    def test_no_remote_shell_or_args(self):
        for action in ('shell', 'start --config other', 'reload', '../start'):
            with self.assertRaisesRegex(agent.ControlError, 'unknown_action'):
                self.control.execute(action)
        self.assertIsNone(self.control.process)

    def test_timeout_preserves_process_and_prevents_restart(self):
        self.child.write_text('import time\ntime.sleep(60)\n')
        self.control.stop_timeout = 0.05
        first = self.control.execute('start')
        try:
            with self.assertRaisesRegex(agent.ControlError, 'shutdown_timeout_process_preserved'):
                self.control.execute('restart')
            self.assertIsNone(self.control.process.poll())
            self.assertEqual(self.control.execute('start')['pid'], first['pid'])
        finally:
            # This is a disposable test child, never an actual world.
            self.control.process.terminate()
            self.control.process.wait(timeout=3)

    def test_close_saves_child_and_refuses_later_start(self):
        self.control.execute('start')
        self.control.close()
        self.assertEqual((self.base/'saved').read_text(), 'clean')
        with self.assertRaisesRegex(agent.ControlError, 'agent_stopping'):
            self.control.execute('start')

    def test_command_failure_and_invalid_config(self):
        bad = agent.Controller([str(self.base/'missing')], self.base, self.base/'failed.log')
        with self.assertRaisesRegex(agent.ControlError, 'start_failed'):
            bad.execute('start')
        for command in ([], 'sh -c something', ['program', '--no-console'], ['bad\0arg']):
            with self.assertRaises(ValueError):
                agent.Controller(command, self.base, self.base/'bad.log')
        with self.assertRaises(ValueError):
            agent.Controller(['program'], self.base, self.base/'bad.log', ready_url='http://example.com/ready')

    def test_closed_child_can_be_started_again(self):
        self.control.execute('start')
        self.control.execute('stop')
        self.control.execute('start')
        self.control.execute('stop')
        self.assertEqual((self.base/'starts').read_text(), '2')


@unittest.skipUnless(shutil.which('openssl'), 'OpenSSL needed for temporary TLS certificate')
class HTTPTests(ChildFixture):
    @classmethod
    def setUpClass(cls):
        cls.certs = tempfile.TemporaryDirectory(prefix='aetheris-control-tls-')
        cls.cert = Path(cls.certs.name)/'cert.pem'
        cls.key = Path(cls.certs.name)/'key.pem'
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-sha256', '-nodes',
                        '-days', '1', '-subj', '/CN=localhost', '-addext', 'subjectAltName=DNS:localhost',
                        '-keyout', str(cls.key), '-out', str(cls.cert)],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    @classmethod
    def tearDownClass(cls):
        cls.certs.cleanup()

    def setUp(self):
        super().setUp()
        self.token = 'temporary-test-only-token-0123456789'
        self.server = agent.ControlServer(('127.0.0.1', 0), self.control, self.token,
                                         agent.tls_context(self.cert, self.key))
        thread = threading.Thread(target=self.server.serve_forever, kwargs={'poll_interval': 0.02}, daemon=True)
        thread.start()
        self.addCleanup(self.stop_server, thread)
        self.context = ssl.create_default_context(cafile=str(self.cert))

    def stop_server(self, thread):
        self.server.shutdown()
        self.server.server_close()
        thread.join(timeout=3)

    def request(self, method, path, token=None, body=None, extra=None, raw=False):
        connection = http.client.HTTPSConnection('localhost', self.server.server_port, context=self.context, timeout=4)
        self.addCleanup(connection.close)
        headers = {'Authorization': 'Bearer ' + (self.token if token is None else token)}
        headers.update(extra or {})
        connection.request(method, path, body=body, headers=headers)
        response = connection.getresponse()
        data = response.read()
        return response.status, data if raw else json.loads(data)

    def test_offline_files_over_tls_and_chat_console_admission(self):
        self.server.folders = fs.Folders({'plugins': self.base/'plugins'})
        self.assertEqual(self.request('GET', '/v1/folders')[1]['folders'], ['plugins'])
        self.assertEqual(self.request('PUT', '/v1/file?root=plugins&path=hello.lua', body=b'hello')[0], 200)
        self.assertEqual(self.request('GET', '/v1/file?root=plugins&path=hello.lua', raw=True), (200, b'hello'))
        self.assertEqual(self.request('GET', '/v1/files?root=plugins')[1]['entries'][0]['name'], 'hello.lua')
        self.control.execute('start')
        self.assertEqual(self.request('PUT', '/v1/file?root=plugins&path=other.lua', body=b'blocked')[0], 409)
        self.assertFalse((self.base/'plugins/other.lua').exists())
        payload = json.dumps({'message': 'Hello players'}).encode()
        self.assertEqual(self.request('POST', '/v1/chat', body=payload, extra={'Content-Type': 'application/json'})[1], {'queued': True})
        self.assertEqual(self.request('POST', '/v1/console', body=b'{"line":"stop\\nstatus"}', extra={'Content-Type': 'application/json'})[0], 409)
        self.assertEqual(self.request('GET', '/v1/files?root=plugins&path=../outside')[0], 409)
        self.assertEqual(self.request('GET', '/v1/files?root=plugins&root=other')[0], 400)

    def test_tls_auth_and_fixed_routes(self):
        self.assertEqual(self.request('POST', '/v1/start', token='wrong')[0], 401)
        self.assertIsNone(self.control.process)
        for method, path in [('GET', '/v1/start'), ('POST', '/v1/status'), ('POST', '/v1/command'),
                             ('POST', '/v1/start?args=bad'), ('POST', '/v1/../start')]:
            self.assertEqual(self.request(method, path)[0], 404)
        self.assertIsNone(self.control.process)
        self.assertEqual(self.request('POST', '/v1/start')[1]['state'], 'running')
        self.assertEqual(self.request('GET', '/v1/status')[1]['state'], 'running')
        self.assertEqual(self.request('POST', '/v1/restart')[1]['state'], 'running')
        self.assertEqual(self.request('POST', '/v1/stop')[1]['state'], 'stopped')

    def test_body_browser_and_duplicate_authorization_are_rejected(self):
        for body, headers in [(b'{}', {}), (None, {'Origin': 'https://example.com'}),
                              (None, {'Transfer-Encoding': 'chunked'})]:
            self.assertEqual(self.request('POST', '/v1/start', body=body, extra=headers)[0], 400)
        connection = http.client.HTTPSConnection('localhost', self.server.server_port, context=self.context, timeout=4)
        self.addCleanup(connection.close)
        connection.putrequest('POST', '/v1/start')
        connection.putheader('Authorization', 'Bearer ' + self.token)
        connection.putheader('Authorization', 'Bearer ' + self.token)
        connection.endheaders()
        response = connection.getresponse()
        self.assertEqual(response.status, 401)
        response.read()
        self.assertIsNone(self.control.process)

    def test_an_untrusted_certificate_is_not_accepted(self):
        connection = http.client.HTTPSConnection('localhost', self.server.server_port, timeout=4)
        self.addCleanup(connection.close)
        with self.assertRaises(ssl.SSLCertVerificationError):
            connection.request('GET', '/v1/status')

    def test_fingerprint_matches_the_leaf_certificate(self):
        actual = subprocess.check_output([sys.executable, str(HERE/'agent.py'), '--fingerprint', str(self.cert)], text=True).strip()
        expected = hashlib.sha256(ssl.PEM_cert_to_DER_cert(self.cert.read_text())).hexdigest()
        self.assertEqual(actual, expected)

    def test_ios_profile_contains_only_the_existing_public_certificate(self):
        data, digest = ios_profile.make_profile(self.cert)
        profile = plistlib.loads(data)
        self.assertEqual(profile['PayloadType'], 'Configuration')
        self.assertFalse(profile['PayloadRemovalDisallowed'])
        self.assertEqual(len(profile['PayloadContent']), 1)
        payload = profile['PayloadContent'][0]
        self.assertEqual(payload['PayloadType'], 'com.apple.security.root')
        der = ssl.PEM_cert_to_DER_cert(self.cert.read_text())
        self.assertEqual(payload['PayloadContent'], der)
        self.assertEqual(digest, hashlib.sha256(der).hexdigest())
        self.assertNotIn(b'PRIVATE KEY', data)
        self.assertEqual(ios_profile.make_profile(self.cert), (data, digest))
        output = self.base/'control.mobileconfig'
        result = subprocess.run([sys.executable, str(HERE/'ios_profile.py'), '--certificate', str(self.cert),
                                 '--output', str(output)], capture_output=True, check=True)
        self.assertEqual(output.read_bytes(), data)
        self.assertIn(digest.encode(), result.stdout)

    def test_ios_profile_rejects_corrupt_certificate_and_private_key(self):
        broken = self.base/'broken.crt'
        for content in (b'not a certificate', b'-----BEGIN CERTIFICATE-----\nbroken\n-----END CERTIFICATE-----'):
            broken.write_bytes(content)
            with self.assertRaises(ValueError):
                ios_profile.make_profile(broken)
        with self.assertRaisesRegex(ValueError, 'chave privada'):
            ios_profile.make_profile(self.key)

    def test_ios_profile_cli_does_not_overwrite_existing_files(self):
        output = self.base/'control.mobileconfig'
        output.write_bytes(b'operator file')
        result = subprocess.run([sys.executable, str(HERE/'ios_profile.py'), '--certificate', str(self.cert),
                                 '--output', str(output)], capture_output=True)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(output.read_bytes(), b'operator file')


class FolderTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory(prefix='aetheris-control-folders-')
        self.addCleanup(temporary.cleanup)
        self.base = Path(temporary.name)
        self.folders = fs.Folders({'worlds': self.base/'worlds', 'plugins': self.base/'plugins'})

    @staticmethod
    def archive(entries):
        data = io.BytesIO()
        with zipfile.ZipFile(data, 'w') as archive:
            for name, payload in entries:
                archive.writestr(name, payload)
        return data.getvalue()

    def test_upload_compare_and_swap_rename_and_nonrecursive_remove(self):
        self.folders.mkdir('plugins', 'hello')
        first = self.folders.upload('plugins', 'hello/plugin.lua', b'old')
        with self.assertRaisesRegex(fs.FolderError, 'destination_exists'):
            self.folders.upload('plugins', 'hello/plugin.lua', b'oops')
        self.folders.upload('plugins', 'hello/plugin.lua', b'new', first['sha256'])
        with self.assertRaisesRegex(fs.FolderError, 'file_changed'):
            self.folders.upload('plugins', 'hello/plugin.lua', b'stale', first['sha256'])
        with self.assertRaises(OSError):
            self.folders.remove('plugins', 'hello', None)
        self.folders.rename('plugins', 'hello/plugin.lua', 'hello/renamed.lua')
        data, digest = self.folders.read('plugins', 'hello/renamed.lua')
        self.assertEqual(data, b'new')
        with self.assertRaisesRegex(fs.FolderError, 'file_changed'):
            self.folders.remove('plugins', 'hello/renamed.lua', first['sha256'])
        self.folders.remove('plugins', 'hello/renamed.lua', digest)
        self.folders.remove('plugins', 'hello', None)
        self.assertEqual(self.folders.listing('plugins')['entries'], [])

    def test_paths_cannot_escape_roots_or_use_windows_special_names(self):
        for path in ('../outside', '/absolute', 'C:/absolute', 'a/../b', 'a\\b', 'a//b', '.', '',
                     'CON.txt', 'nul', 'COM1.lua', 'trailing.', 'space ', 'x\0y', '.ae-hidden', 'a/../../out'):
            with self.assertRaises(fs.FolderError, msg=repr(path)):
                self.folders.upload('worlds', path, b'blocked')
        self.assertFalse((self.base/'outside').exists())
        with self.assertRaises(fs.FolderError):
            self.folders.mkdir('missing', 'x')
        with self.assertRaises(fs.FolderError):
            self.folders.remove('worlds', '', None)

    @unittest.skipIf(sys.platform == 'win32', 'links require local Windows privileges')
    def test_symlink_and_hardlink_access_is_refused(self):
        self.folders.mkdir('worlds', 'test')
        secret = self.base/'secret'
        secret.write_bytes(b'private')
        (self.base/'worlds/link').symlink_to(self.base, target_is_directory=True)
        os.link(secret, self.base/'worlds/test/linked')
        for path in ('link/secret', 'test/linked'):
            with self.assertRaisesRegex(fs.FolderError, 'links_not_allowed'):
                self.folders.read('worlds', path)
        self.assertEqual(self.folders.listing('worlds', 'test')['entries'], [])

    def test_roots_must_not_include_agent_secrets_or_overlap(self):
        secret = self.base/'agent/token'
        for roots in ({'bad': self.base}, {'a': self.base/'a', 'b': self.base/'a/nested'}):
            with self.assertRaises(ValueError):
                fs.Folders(roots, protected=[secret])

    def test_zip_import_is_staged_and_rejects_unsafe_or_partial_data(self):
        good = self.archive([('region/test.aech', b'world'), ('metadata.json', b'{}')])
        self.folders.extract('worlds', 'imported', good)
        self.assertEqual(self.folders.read('worlds', 'imported/region/test.aech')[0], b'world')
        for entries in ([('../outside', b'escape')], [('A', b'1'), ('a', b'2')],
                        [('valid', b'ok'), ('x/../../out', b'escape')]):
            with self.assertRaises(fs.FolderError):
                self.folders.extract('worlds', 'bad', self.archive(entries))
            self.assertFalse((self.base/'worlds/bad').exists())
        with self.assertRaisesRegex(fs.FolderError, 'invalid_or_unsupported_zip'):
            self.folders.extract('worlds', 'broken', b'not a zip')
        self.assertEqual(self.folders.read('worlds', 'imported/metadata.json')[0], b'{}')
        self.assertFalse(any(p.name.startswith('.ae-') for p in (self.base/'worlds').iterdir()))

    def test_zip_symlink_and_expansion_bomb_are_rejected(self):
        info = zipfile.ZipInfo('link')
        info.create_system = 3
        info.external_attr = 0o120777 << 16
        with self.assertRaises(fs.FolderError):
            self.folders.extract('worlds', 'links', self.archive([(info, b'../outside')]))
        with patch.object(fs, 'MAX_EXPANDED', 4):
            with self.assertRaisesRegex(fs.FolderError, 'archive_limit_exceeded'):
                self.folders.extract('worlds', 'bomb', self.archive([('large', b'12345')]))
        self.assertFalse((self.base/'worlds/bomb').exists())


if __name__ == '__main__':
    unittest.main(verbosity=2)
