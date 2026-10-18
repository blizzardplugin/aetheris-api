#!/usr/bin/env python3
"""Imagem real: usuário, limite de recursos, Lua/WASM, UDP, persistência e SIGTERM."""
import argparse
import json
import os
from pathlib import Path
import secrets
import socket
import subprocess
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import ROOT, free_port, http
from mcpe_smoke import public
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed
from survival_systems_smoke import barrier, content


def docker(*args, environment=None):
    return subprocess.check_output(['docker', *args], text=True, env=environment).strip()


def run(image):
    inspected = json.loads(docker('image', 'inspect', image))[0]
    assert inspected['Config']['User'] == 'aetheris:aetheris'
    assert inspected['Architecture'] == 'amd64' and inspected['Os'] == 'linux'
    labels = inspected['Config']['Labels']
    assert labels['org.opencontainers.image.revision'] and labels['io.aetheris.source-fingerprint'] != 'unknown'
    authority = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    name = 'aetheris-release-test-'+secrets.token_hex(6)
    environment = os.environ.copy()
    environment['AETHERIS_ADMIN_TOKEN'] = secrets.token_urlsafe(32)
    client = None
    created = False
    with tempfile.TemporaryDirectory(prefix='aetheris-image-release-') as directory:
        try:
            docker('create', '--name', name, '--memory', '512m', '--cpus', '2',
                   '-p', f'127.0.0.1:{udp}:{udp}/udp', '-p', f'127.0.0.1:{admin}:9090',
                   '-e', 'AETHERIS_ADMIN_TOKEN', '-e', f'AETHERIS_UDP_BIND=0.0.0.0:{udp}',
                   '-e', 'AETHERIS_ADMIN_BIND=0.0.0.0:9090', image, environment=environment)
            created = True
            limits = docker('inspect', '--format', '{{.HostConfig.Memory}} {{.HostConfig.NanoCpus}}', name)
            assert limits == f'{512 * 1024 * 1024} 2000000000', limits
            config = (ROOT/'config/server.toml').read_text()
            config = '# RELEASE CONFIG SENTINEL\n'+config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(authority)+'"]')
            config = config.replace('mob_spawning = true', 'mob_spawning = false')
            config += '\n[[lua_plugins]]\nmanifest="../plugins/lua-hello-world/plugin.toml"\nmodule="../plugins/lua-hello-world/plugin.lua"\n'
            file = Path(directory)/'server.toml'
            file.write_text(config)
            file.chmod(0o644)
            docker('cp', str(file), name+':/srv/aetheris/config/server.toml')
            for iteration in range(2):
                docker('start', name)
                deadline = time.monotonic()+25
                while True:
                    assert docker('inspect', '--format', '{{.State.Running}}', name) == 'true'
                    try:
                        if http(admin, '/ready')[0] == 200:
                            break
                    except OSError:
                        pass
                    assert time.monotonic() < deadline, docker('logs', name)
                    time.sleep(.1)
                assert http(admin, '/api/v1/status')[0] == 401
                docker('exec', name, 'test', '-r', '/usr/share/doc/aetheris/LICENSE')
                docker('exec', name, 'test', '-f', '/usr/share/doc/aetheris/THIRD_PARTY.json')
                assert docker('exec', name, 'find', '/usr/share/doc/aetheris/licenses', '-path', '*/luajit2/COPYRIGHT')
                health = inspected['Config']['Healthcheck']['Test']
                assert health[0] == 'CMD-SHELL'
                docker('exec', name, '/bin/sh', '-c', health[1])
                status = json.loads(http(admin, '/api/v1/status', environment['AETHERIS_ADMIN_TOKEN'])[1])
                assert status['ready_for_login'] and status['plugins_active'] == 9, status
                client = connect(udp, authority, ack_interval=.02)
                if iteration == 0:
                    confirmed(client, (264, 9, 0))
                    barrier(client)
                else:
                    assert content(client)[0][:3] == (264, 9, 0)
                client.close()
                client = None
                docker('stop', '--time', '25', name)
                assert docker('inspect', '--format', '{{.State.ExitCode}}', name) == '0'
                copied = Path(directory)/f'saved-{iteration}.toml'
                docker('cp', name+':/srv/aetheris/config/server.toml', str(copied))
                assert copied.read_bytes() == file.read_bytes()
            return {'result': 'PASS', 'image_id': inspected['Id'], 'labels': labels,
                    'non_root_and_512mb_2cpu': 'PASS', 'signed_udp_spawn': 'PASS',
                    'wasm_and_sandboxed_lua': 'PASS', 'http_authentication': 'PASS',
                    'sigterm_and_inventory_restart': 'PASS', 'configuration_preserved': 'PASS',
                    'image_healthcheck_command': 'PASS'}
        except Exception:
            if created:
                print(docker('logs', name))
            raise
        finally:
            if client:
                client.socket.close()
            if created:
                subprocess.run(['docker', 'rm', '-f', '-v', name], check=True, stdout=subprocess.DEVNULL)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--image', required=True)
    print(json.dumps(run(parser.parse_args().image), ensure_ascii=False, indent=2))
