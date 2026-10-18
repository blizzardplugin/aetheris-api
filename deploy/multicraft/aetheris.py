#!/usr/bin/env python3
"""Multicraft Linux: semeia configuração e substitui o launcher pelo servidor nativo."""
import argparse
import ipaddress
import os
from pathlib import Path
import sys
sys.dont_write_bytecode = True
# In a release this file and the installer live side by side.
sys.path.insert(0, str(Path(__file__).resolve().parent))
from release_installer import install


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, required=True)
    parser.add_argument('--host', default='0.0.0.0')
    parser.add_argument('--port', type=int, required=True)
    parser.add_argument('--admin-port', type=int)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    try:
        host = ipaddress.ip_address(args.host)
        admin = args.admin_port if args.admin_port is not None else args.port + 1
        if not 1 <= args.port <= 65535 or not 1 <= admin <= 65535:
            raise ValueError('porta fora de 1..65535; UDP 65535 requer --admin-port explícito')
        root = args.root.absolute()
        result = install(Path(__file__).resolve().parent, root)
        environment = os.environ.copy()
        environment['RUST_LOG'] = 'info'
        environment['AETHERIS_UDP_BIND'] = f'[{host}]:{args.port}' if host.version == 6 else f'{host}:{args.port}'
        environment['AETHERIS_ADMIN_BIND'] = f'127.0.0.1:{admin}'
        binary = Path(result['runtime']) / 'aetheris-server'
        os.chdir(root)
        command = [str(binary), '--config', 'config/server.toml']
        if args.check:
            command.append('--check')
        os.execve(binary, command, environment)
    except (ValueError, OSError) as error:
        parser.exit(1, f'Launcher recusado: {error}\n')


if __name__ == '__main__':
    main()
