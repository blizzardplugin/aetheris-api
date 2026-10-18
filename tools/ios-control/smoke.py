#!/usr/bin/env python3
"""Exercise the HTTPS agent CLI against a real native Aetheris in a temporary world."""
import argparse
import hashlib
import http.client
import io
import json
import os
from pathlib import Path
import signal
import socket
import ssl
import subprocess
import sys
import tempfile
import time
import zipfile
from urllib.request import urlopen

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(ROOT/'scripts'))
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client, login, public, chat, messages


def free_port(kind):
    with socket.socket(socket.AF_INET, kind) as probe:
        probe.bind(('127.0.0.1', 0))
        return probe.getsockname()[1]


def run(binary):
    with tempfile.TemporaryDirectory(prefix='aetheris-ios-control-smoke-') as temporary:
        base = Path(temporary)
        udp = free_port(socket.SOCK_DGRAM)
        admin, control = free_port(socket.SOCK_STREAM), free_port(socket.SOCK_STREAM)
        # Avoid an occasional duplicate reservation when ephemeral ports are reused.
        while control == admin:
            control = free_port(socket.SOCK_STREAM)
        identity = ec.generate_private_key(ec.SECP384R1())
        config = (ROOT/'config/server.toml').read_text()
        config = config.replace('0.0.0.0:19132', f'127.0.0.1:{udp}')
        config = config.replace('127.0.0.1:9090', f'127.0.0.1:{admin}')
        config = config.replace('path = "../data/world"', f'path = "{base}/world"')
        config = config.replace('../plugins/', str(ROOT/'plugins') + '/')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(identity) + '"]')
        config += (f'\n[[plugins]]\nmanifest="{ROOT}/plugins/example-events/plugin.toml"\n'
                   f'module="{ROOT}/plugins/example-events/plugin.wat"\n')
        (base/'instance-config').mkdir()
        (base/'instance-config/server.toml').write_text(config)
        token = 'disposable-local-smoke-token-0123456789'
        (base/'control.token').write_text(token)
        subprocess.run(['openssl', 'req', '-x509', '-newkey', 'rsa:2048', '-sha256', '-nodes',
                        '-days', '1', '-subj', '/CN=localhost', '-addext', 'subjectAltName=DNS:localhost',
                        '-keyout', str(base/'control.key'), '-out', str(base/'control.crt')],
                       check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        configuration = dict(listen='127.0.0.1', port=control, certificate='control.crt',
                             private_key='control.key', token_file='control.token', cwd='.',
                             command=[str(binary.resolve()), '--config', str(base/'instance-config/server.toml'), '--console-chat'],
                             log='server.log', stop_timeout=15,
                             ready_url=f'http://127.0.0.1:{admin}/ready',
                             folders={'config': 'instance-config', 'plugins': 'test-plugins', 'worlds': 'imports'})
        (base/'control.json').write_text(json.dumps(configuration))
        environment = {key: value for key, value in os.environ.items()
                       if key not in ('AETHERIS_UDP_BIND', 'AETHERIS_ADMIN_BIND',
                                      'AETHERIS_WORLD_PATH', 'AETHERIS_ADMIN_TOKEN')}
        environment['RUST_LOG'] = 'info'
        context = ssl.create_default_context(cafile=str(base/'control.crt'))

        def request(action, payload=None, method=None, body=None, raw=False, extra=None, expected=200):
            connection = http.client.HTTPSConnection('localhost', control, context=context, timeout=20)
            try:
                headers = {'Authorization': 'Bearer ' + token}
                if payload is not None:
                    body = json.dumps(payload).encode()
                    headers['Content-Type'] = 'application/json'
                headers.update(extra or {})
                if method is None:
                    method = 'GET' if payload is None and action.split('?')[0] in ('status', 'folders', 'files', 'file', 'console') else 'POST'
                connection.request(method, '/v1/' + action, body=body, headers=headers)
                response = connection.getresponse()
                data = response.read()
                result = data if raw else json.loads(data)
                assert response.status == expected, (response.status, result)
                return result
            finally:
                connection.close()

        def ready():
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                state = request('status')
                assert state['state'] == 'running', state
                if state['ready_for_login']:
                    return state
                time.sleep(0.1)
            raise AssertionError('server did not become ready')

        def wait_log(predicate):
            deadline = time.monotonic() + 8
            while time.monotonic() < deadline:
                records = request('console?offset=0')['records']
                if predicate(records):
                    return records
                time.sleep(0.1)
            raise AssertionError('console/chat record missing')

        with (base/'agent.log').open('wb') as output:
            process = subprocess.Popen([sys.executable, str(HERE/'agent.py'), '--config', str(base/'control.json')],
                                       stdout=output, stderr=output, env=environment)
            child_pid = None
            client = None
            try:
                deadline = time.monotonic() + 10
                while True:
                    assert process.poll() is None, 'agent exited during startup'
                    try:
                        assert request('status')['state'] == 'stopped'
                        break
                    except OSError:
                        assert time.monotonic() < deadline, 'agent did not start'
                        time.sleep(0.05)
                assert request('folders')['folders'] == ['config', 'plugins', 'worlds']
                request('files/mkdir', {'root': 'plugins', 'path': 'demo'})
                request('file?root=plugins&path=demo/plugin.lua', method='PUT', body=b'-- operator test')
                assert request('file?root=plugins&path=demo/plugin.lua', raw=True) == b'-- operator test'
                request('file?root=plugins&path=demo/plugin.lua', method='PUT', body=b'-- edited',
                        extra={'If-Match': hashlib.sha256(b'-- operator test').hexdigest()})
                archive = io.BytesIO()
                with zipfile.ZipFile(archive, 'w') as zip_output:
                    zip_output.writestr('metadata.json', '{}')
                request('archive?root=worlds&path=imported', method='PUT', body=archive.getvalue())
                assert request('file?root=worlds&path=imported/metadata.json', raw=True) == b'{}'
                child_pid = request('start')['pid']
                ready()
                assert request('start')['pid'] == child_pid
                request('file?root=plugins&path=blocked.lua', method='PUT', body=b'blocked', expected=409)
                assert not (base/'test-plugins/blocked.lua').exists()
                client = Client(udp)
                client.handshake()
                client.application(login(identity))
                client.until(lambda: any(packet == b'\x02\0\0\0\x03' for packet in client.records))
                client.application(chat('Chat pelo painel iOS'))
                client.until(lambda: any('Chat pelo painel iOS' in text for text in messages(client)))
                wait_log(lambda records: any(r['kind'] == 'chat' and r['message'] == 'Chat pelo painel iOS' for r in records))
                time.sleep(0.6)
                client.application(chat('bloquear: não deve aparecer no painel'))
                time.sleep(0.2)
                request('chat', {'message': 'Resposta do painel'})
                client.until(lambda: any('Resposta do painel' in text for text in messages(client)))
                time.sleep(0.15)
                request('console', {'line': 'status'})
                records = wait_log(lambda records: any(r['kind'] == 'console' and 'players=1' in r['message'] for r in records))
                assert any(r['kind'] == 'chat' and 'Resposta do painel' in r['message'] for r in records)
                assert not any('não deve aparecer' in r['message'] for r in records)
                client.close()
                client.socket.close()
                client = None
                restarted = request('restart')
                assert restarted['pid'] != child_pid
                child_pid = restarted['pid']
                ready()
                stopped = request('stop')
                assert stopped['state'] == 'stopped' and stopped['exit_code'] == 0, stopped
                assert (base/'world').is_dir()
                child_pid = request('start')['pid']
                ready()
                # Shutting down the supervisor must also save/stop its child.
                process.send_signal(signal.SIGTERM)
                assert process.wait(timeout=25) == 0
                assert not (base/'control.lock').exists()
                try:
                    urlopen(f'http://127.0.0.1:{admin}/ready', timeout=1).close()
                    raise AssertionError('native server still running after agent shutdown')
                except OSError:
                    pass
                return dict(result='PASS', actual_native_server=True, https_auth=True,
                            idempotent_start=True, start_stop_restart=True,
                            login_readiness=True, agent_exit_stops_child=True,
                            named_folders_upload_download_cas=True, zip_import=True,
                            writes_denied_while_running=True, synthetic_mcpe_protocol84_client=True,
                            player_to_panel_chat=True, panel_to_player_chat=True,
                            console_response=True, cancelled_chat_not_logged=True)
            except BaseException:
                print((base/'agent.log').read_text(errors='replace'), file=sys.stderr)
                if (base/'server.log').exists():
                    print((base/'server.log').read_text(errors='replace')[-8000:], file=sys.stderr)
                raise
            finally:
                if client is not None:
                    client.socket.close()
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=25)
                    except subprocess.TimeoutExpired:
                        process.kill()
                        process.wait(timeout=3)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary', type=Path, default=ROOT/'target/release/aetheris-server')
    print(json.dumps(run(parser.parse_args().binary), indent=2))
