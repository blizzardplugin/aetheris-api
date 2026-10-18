#!/usr/bin/env python3
"""Instala releases verificadas em versões imutáveis; configurações só são semeadas."""
import argparse
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import platform
import re
import shutil
import stat
import sys
import tempfile

VERSION = re.compile(r'[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?')
TARGETS = {'x86_64-unknown-linux-gnu': 'linux', 'x86_64-pc-windows-msvc': 'win32'}


def sha256(path):
    digest = hashlib.sha256()
    with path.open('rb') as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b''):
            digest.update(chunk)
    return digest.hexdigest()


def is_link(path):
    try:
        info = path.lstat()
    except FileNotFoundError:
        return False
    return stat.S_ISLNK(info.st_mode) or bool(getattr(info, 'st_file_attributes', 0) & 0x400)


def safe_path(value):
    if not isinstance(value, str) or not value or '\\' in value or ':' in value:
        raise ValueError('caminho inválido no manifesto')
    path = PurePosixPath(value)
    if path.is_absolute() or any(p in ('', '.', '..') for p in value.split('/')):
        raise ValueError('caminho fora do pacote')
    if any(p.endswith((' ', '.')) or p.split('.')[0].upper() in
           {'CON', 'PRN', 'AUX', 'NUL', *(f'COM{i}' for i in range(10)), *(f'LPT{i}' for i in range(10))}
           for p in path.parts):
        raise ValueError('caminho não portável')
    return path


def regular(root, relative):
    path = root
    for part in safe_path(relative).parts:
        path /= part
        if is_link(path):
            raise ValueError(f'link recusado: {relative}')
    if not path.is_file():
        raise ValueError(f'arquivo ausente: {relative}')
    return path


def verify(package):
    package = Path(package).resolve(strict=True)
    file = regular(package, 'release.json')
    if file.stat().st_size > 8 * 1024 * 1024:
        raise ValueError('manifesto excessivo')
    manifest = json.loads(file.read_text(encoding='utf-8'))
    if (manifest.get('schema_version') != 1 or not VERSION.fullmatch(manifest.get('version', ''))
            or manifest.get('target') not in TARGETS):
        raise ValueError('versão/plataforma inválida')
    entries = manifest.get('files')
    if not isinstance(entries, list) or not 3 <= len(entries) <= 10000:
        raise ValueError('inventário inválido')
    seen = set()
    total = 0
    for entry in entries:
        name = str(safe_path(entry['path']))
        folded = name.casefold()
        if folded in seen or name == 'release.json':
            raise ValueError('caminho duplicado no manifesto')
        seen.add(folded)
        size = entry['size']
        total += size
        if (type(size) is not int or not 0 <= size <= 512 * 1024 * 1024
                or total > 2 * 1024**3 or entry['mode'] not in (0o644, 0o755)
                or not re.fullmatch('[0-9a-f]{64}', entry['sha256'])):
            raise ValueError('limites inválidos no manifesto')
        path = regular(package, name)
        if path.stat().st_size != size or sha256(path) != entry['sha256']:
            raise ValueError(f'checksum inválido: {name}')
    ext = '.exe' if manifest['target'].endswith('msvc') else ''
    for binary in ('aetheris-server', 'aetheris-cli', 'aetheris-lua-worker'):
        if (binary + ext).casefold() not in seen:
            raise ValueError(f'binário obrigatório ausente: {binary}')
    if 'defaults/config/server.toml' not in seen:
        raise ValueError('configuração inicial ausente')
    actual = set()
    for path in package.rglob('*'):
        if is_link(path):
            raise ValueError('link extra no pacote')
        if path.is_file():
            actual.add(path.relative_to(package).as_posix())
    if actual != {entry['path'] for entry in entries} | {'release.json'}:
        raise ValueError('arquivos não inventariados no pacote')
    return manifest


def directory(path):
    if is_link(path):
        raise ValueError(f'diretório é link: {path}')
    path.mkdir(exist_ok=True)
    if not path.is_dir():
        raise ValueError(f'caminho não é diretório: {path}')


def parents(root, relative):
    path = root
    for part in safe_path(relative).parts[:-1]:
        path /= part
        directory(path)
    return path / PurePosixPath(relative).name


def seed(source, destination, mode):
    # O_EXCL preserves even empty operator files. Never follow symlink targets.
    if is_link(destination):
        raise ValueError(f'link de destino recusado: {destination}')
    try:
        fd = os.open(destination, os.O_WRONLY | os.O_CREAT | os.O_EXCL, mode)
    except FileExistsError:
        if not destination.is_file():
            raise ValueError(f'destino não é arquivo: {destination}') from None
        return
    try:
        with os.fdopen(fd, 'wb') as stream, source.open('rb') as data:
            shutil.copyfileobj(data, stream)
            stream.flush()
            os.fsync(stream.fileno())
    except BaseException:
        destination.unlink(missing_ok=True)
        raise


def install(package, destination, require_version=None):
    package = Path(package).resolve(strict=True)
    manifest = verify(package)
    if require_version is not None and manifest['version'] != require_version:
        raise ValueError('a versão do painel difere da versão do pacote')
    if TARGETS[manifest['target']] != sys.platform or platform.machine().lower() not in ('x86_64', 'amd64'):
        raise ValueError('o pacote não corresponde à plataforma desta máquina')
    root = Path(destination).absolute()
    if not root.parent.is_dir():
        raise ValueError('o pai do destino deve existir')
    directory(root)
    versions = root / 'versions'
    directory(versions)
    target = versions / manifest['version']
    if target.exists() or is_link(target):
        if is_link(target) or verify(target) != manifest:
            raise ValueError('a versão já instalada difere do pacote; use outra versão')
    else:
        with tempfile.TemporaryDirectory(prefix='.install-', dir=versions) as temporary:
            staged = Path(temporary) / 'payload'
            staged.mkdir()
            for entry in manifest['files']:
                to = parents(staged, entry['path'])
                shutil.copyfile(regular(package, entry['path']), to)
                to.chmod(entry['mode'])
            shutil.copyfile(package / 'release.json', staged / 'release.json')
            verify(staged)
            # Another installer must not replace an existing immutable version.
            if target.exists():
                raise ValueError('instalação concorrente; tente novamente')
            staged.rename(target)
    for entry in manifest['files']:
        if entry['path'].startswith('defaults/'):
            relative = entry['path'][len('defaults/'):]
            seed(regular(target, entry['path']), parents(root, relative), entry['mode'])
    directory(root / 'data')
    return {'result': 'PASS', 'version': manifest['version'], 'target': manifest['target'],
            'runtime': str(target), 'configuration': 'existing files preserved'}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=('verify', 'install'))
    parser.add_argument('--package', type=Path, default=Path(__file__).resolve().parent)
    parser.add_argument('--destination', type=Path)
    parser.add_argument('--require-version')
    args = parser.parse_args()
    try:
        if args.action == 'install':
            if args.destination is None:
                parser.error('install requer --destination')
            result = install(args.package, args.destination, args.require_version)
        else:
            result = verify(args.package)
            result = {'result': 'PASS', 'version': result['version'], 'target': result['target'], 'files': len(result['files'])}
        print(json.dumps(result, ensure_ascii=False))
    except (ValueError, KeyError, TypeError, OSError) as error:
        parser.exit(1, f'Instalação recusada: {error}\n')


if __name__ == '__main__':
    main()
