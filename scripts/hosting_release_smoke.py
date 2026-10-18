#!/usr/bin/env python3
"""Executa os comandos dos templates contra o servidor real de um pacote isolado."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from configparser import RawConfigParser
from cryptography.hazmat.primitives.asymmetric import ec
from smoke import free_port
from mcpe_smoke import public, wait_ready
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed
from survival_systems_smoke import barrier, content


def kvp(path):
    result = {}
    for line in path.read_text(encoding='utf-8').splitlines():
        if not line or line.startswith('#'):
            continue
        key, value = line.split('=', 1)
        assert key not in result, key
        result[key] = value
    return result


def render(value, settings):
    for key, replacement in settings.items():
        value = value.replace('{{'+key+'}}', str(replacement))
    assert '{{' not in value, value
    return value


def exercise(package, kind, base):
    manifest = json.loads((package/'release.json').read_text())
    version = manifest['version']
    root = base/(kind+' customer instance')
    root.mkdir()
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    authority = ec.generate_private_key(ec.SECP384R1())
    amp = kvp(package/'integrations/amp/aetheris.kvp')
    multi = RawConfigParser()
    multi.read(package/'integrations/aetheris.conf', encoding='utf-8')
    settings = {'ReleaseVersion': version, 'PackagePath': package.as_posix(), '$FullBaseDir': root.as_posix()+'/',
                '$ApplicationIPBinding': '127.0.0.1', '$GamePort': udp, '$HealthPort': admin}
    ext = '.exe' if sys.platform == 'win32' else ''

    def update(source, selected):
        if kind == 'amp':
            values = settings | {'ReleaseVersion': selected, 'PackagePath': source.as_posix()}
            stages = json.loads((package/'integrations/amp/aetherisupdates.json').read_text())
            stage = next(s for s in stages if s['UpdateSourcePlatform'] == ('Windows' if ext else 'Linux'))
            assert stage['UpdateSource'] == 'Executable' and not stage['SkipOnFailure']
            args = shlex.split(render(stage['UpdateSourceArgs'], values))
            subprocess.run([sys.executable, *args], check=True, capture_output=True, text=True)
        else:
            # Bootstrap uses the actual launcher and native --check; subsequent
            # launches repeat its verification with the same immutable package.
            subprocess.run([sys.executable, str(source/'aetheris.py'), '--root', str(root),
                            '--host', '127.0.0.1', '--port', str(udp), '--admin-port', str(admin), '--check'],
                           check=True, capture_output=True, text=True)

    update(package, version)
    config_file = root/'config/server.toml'
    config = '# CUSTOMER SENTINEL\n'+config_file.read_text(encoding='utf-8')
    config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["'+public(authority)+'"]')
    config = config.replace('mob_spawning = true', 'mob_spawning = false')
    config_file.write_text(config, encoding='utf-8')
    original = config_file.read_bytes()
    marker = root/'plugins/customer-owned.txt'
    marker.write_bytes(b'preserve existing customer file')
    process = client = None
    try:
        for iteration, selected in enumerate((version, version, version+'.next', version)):
            source = package
            if selected != version:
                source = base/'next package'
                if not source.exists():
                    shutil.copytree(package, source)
                    changed = dict(manifest, version=selected)
                    (source/'release.json').write_text(json.dumps(changed), encoding='utf-8')
            update(source, selected)
            assert config_file.read_bytes() == original
            environment = os.environ.copy()
            if kind == 'amp':
                values = settings | {'ReleaseVersion': selected}
                executable = render(amp['App.ExecutableWin' if ext else 'App.ExecutableLinux'], values)
                args = [str(root/executable), *shlex.split(render(amp['App.CommandLineArgs'], values))]
                environment.update({k: render(v, values) for k, v in json.loads(amp['App.EnvironmentVariables']).items()})
                stop = amp['App.ExitString']
                ready_regex = re.compile(amp['Console.AppReadyRegex'])
            else:
                template = multi['start']['command']
                # Multicraft substitutes JAR/IP/PORT; its configured executable
                # is Python 3.11+, verified by the environment running this test.
                template = template.replace('/usr/bin/python3', shlex.quote(sys.executable), 1)
                template = template.replace('{JAR}', str(source/'aetheris.py')).replace('{IP}', '127.0.0.1').replace('{PORT}', str(udp))
                args = shlex.split(template)+['--admin-port', str(admin)]
                stop = multi['commands']['stop']
                ready_regex = re.compile(multi['parse_startup']['start'])
            with (base/f'{kind}-{iteration}.log').open('w+', encoding='utf-8') as log:
                process = subprocess.Popen(args, cwd=root, env=environment, stdin=subprocess.PIPE,
                                           stdout=log, stderr=subprocess.STDOUT, text=True, encoding='utf-8')
                wait_ready(process, admin)
                client = connect(udp, authority, ack_interval=.02)
                if iteration == 0:
                    confirmed(client, (264, 7, 0))
                    barrier(client)
                else:
                    assert content(client)[0][:3] == (264, 7, 0), content(client)[0]
                process.stdin.write('list\nsave-all\n')
                process.stdin.flush()
                deadline = time.monotonic()+10
                while True:
                    log.flush()
                    text = (base/f'{kind}-{iteration}.log').read_text(encoding='utf-8')
                    if 'Jogadores (1): ClienteBR' in text:
                        break
                    assert time.monotonic() < deadline, text
                    client.receive()
                lines = text.splitlines()
                if kind == 'multicraft':
                    parser = re.compile(multi['parse_log']['start'])
                    parsed = [m.group('line') for line in lines if (m := parser.fullmatch(line))]
                    assert any(ready_regex.fullmatch(line) for line in parsed), text
                    listing = re.compile(multi['parse_players']['start'])
                    assert any((m := listing.fullmatch(line)) and m.group('v_listStr_append') == 'ClienteBR' for line in parsed), text
                else:
                    assert any(ready_regex.fullmatch(line) for line in lines), text
                client.close()
                client = None
                process.communicate(stop+'\n', timeout=25)
                assert process.returncode == 0
                process = None
            assert not (root/'data/world/pending.aetx').exists()
            assert config_file.read_bytes() == original
            assert marker.read_bytes() == b'preserve existing customer file'
        assert (root/'versions'/version).is_dir() and (root/'versions'/(version+'.next')).is_dir()
        command = [str(root/'versions'/version/('aetheris-cli'+ext)), 'license', 'init', '--data', str(root/'data/license-fixture'), '--json']
        result = json.loads(subprocess.check_output(command, text=True))
        assert not result['server_policy_applied']
        return {'result': 'PASS', 'adapter': kind, 'template_commands': 'PASS', 'real_signed_udp_spawn': 'PASS',
                'ready_regex_and_console_stop': 'PASS', 'inventory_restart_upgrade_rollback': 'PASS',
                'customer_configuration_and_plugins_preserved': 'PASS', 'native_cli': 'PASS',
                'commercial_panel_ui': 'NOT VERIFIED'}
    finally:
        if client:
            client.socket.close()
        if process and process.poll() is None:
            process.kill()
            process.wait(timeout=5)


def run(package, amp_only=False):
    with tempfile.TemporaryDirectory(prefix='aetheris-hosting-release-') as directory:
        base = Path(directory)
        results = [exercise(package, 'amp', base)]
        if not amp_only:
            results.append(exercise(package, 'multicraft', base))
        return {'result': 'PASS', 'platform': sys.platform, 'scenarios': results,
                'server_sha256': hashlib.sha256((package/('aetheris-server.exe' if sys.platform=='win32' else 'aetheris-server')).read_bytes()).hexdigest()}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--package', type=Path, required=True)
    parser.add_argument('--amp-only', action='store_true')
    args = parser.parse_args()
    print(json.dumps(run(args.package.resolve(), args.amp_only), ensure_ascii=False, indent=2))
