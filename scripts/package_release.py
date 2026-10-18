#!/usr/bin/env python3
"""Empacota executáveis já compilados; não publica nem inclui dados de clientes."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tarfile
import tempfile
import time
import tomllib
import zipfile
import sys
sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'deploy/release'))
from release_installer import TARGETS, VERSION, sha256, verify


def binary_arch(path, target):
    with path.open('rb') as stream:
        header = stream.read(64)
        if target.endswith('linux-gnu'):
            if header[:6] != b'\x7fELF\x02\x01' or header[18:20] != b'\x3e\x00':
                raise ValueError(f'ELF x86_64 obrigatório: {path.name}')
            requirements = subprocess.check_output(['readelf', '--version-info', str(path)], text=True)
            import re
            if any(tuple(map(int, v.split('.'))) > (2, 36) for v in re.findall(r'GLIBC_([0-9.]+)', requirements)):
                raise ValueError(f'{path.name} exige glibc posterior a 2.36; compile em bookworm')
        else:
            if header[:2] != b'MZ' or len(header) < 64:
                raise ValueError(f'PE obrigatório: {path.name}')
            stream.seek(struct.unpack_from('<I', header, 60)[0])
            if stream.read(6) != b'PE\x00\x00\x64\x86':
                raise ValueError(f'PE x86_64 obrigatório: {path.name}')


def notices(destination, target):
    metadata = json.loads(subprocess.check_output(
        ['cargo', 'metadata', '--locked', '--format-version', '1', '--filter-platform', target], cwd=ROOT))
    inventory = []
    for package in sorted(metadata['packages'], key=lambda p: (p['name'], p['version'])):
        if package['source'] is None:
            continue
        base = Path(package['manifest_path']).parent
        found = set()
        for candidate in base.rglob('*'):
            if candidate.is_file() and candidate.name.upper().startswith(('LICENSE', 'COPYING', 'NOTICE', 'UNLICENSE', 'COPYRIGHT')):
                found.add(candidate)
        if package.get('license_file'):
            candidate = Path(package['license_file'])
            if not candidate.is_absolute():
                candidate = base / candidate
            if candidate.is_file():
                found.add(candidate)
        copied = []
        for index, candidate in enumerate(sorted(found)):
            local = candidate.relative_to(base) if candidate.is_relative_to(base) else Path(f'external-{index}-{candidate.name}')
            relative = f"licenses/{package['name']}-{package['version']}/{local.as_posix()}"
            path = destination / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(candidate, path)
            copied.append(relative)
        inventory.append({k: package.get(k) for k in ('name', 'version', 'license', 'repository')} | {'notices': copied})
    # Reference formulation adapted in the native Nether generator (MIT).
    glowstone_notices = []
    for name in ('LICENSE', 'NOTICE.md'):
        relative = 'licenses/glowstone-nether/' + name
        path = destination / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(ROOT / 'third_party/glowstone' / name, path)
        glowstone_notices.append(relative)
    inventory.append({'name': 'glowstone-nether-reference', 'version': 'e9aeaa46330326f0d3917dce8f9bc4cdd1e434bd',
                      'license': 'MIT', 'repository': 'https://github.com/GlowstoneMC/Glowstone',
                      'notices': glowstone_notices})
    (destination / 'THIRD_PARTY.json').write_text(json.dumps(inventory, indent=2)+'\n', encoding='utf-8')
    sysroot = Path(subprocess.check_output(['rustc', '--print', 'sysroot'], text=True).strip())
    rust_notices = sysroot/'share/doc/rust'
    if not (rust_notices/'COPYRIGHT-library.html').is_file() or not (rust_notices/'licenses').is_dir():
        raise ValueError('avisos de licença da biblioteca Rust não encontrados na toolchain')
    shutil.copytree(rust_notices/'licenses', destination/'licenses/rust')
    shutil.copyfile(rust_notices/'COPYRIGHT-library.html', destination/'licenses/rust/COPYRIGHT-library.html')


def package(binary_dir, target, version, output, require_clean=False):
    if not VERSION.fullmatch(version) or target not in TARGETS:
        raise ValueError('versão/plataforma inválida')
    root_version = tomllib.loads((ROOT/'Cargo.toml').read_text())['workspace']['package']['version']
    if version.split('-')[0] != root_version:
        raise ValueError('a versão deve corresponder ao Cargo.toml; prerelease é permitida')
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    dirty = bool(subprocess.check_output(['git', 'status', '--porcelain', '--untracked-files=normal'], cwd=ROOT, text=True).strip())
    if require_clean and dirty:
        raise ValueError('release publicável requer checkout limpo')
    epoch = int(os.environ.get('SOURCE_DATE_EPOCH') or subprocess.check_output(['git', 'show', '-s', '--format=%ct', 'HEAD'], cwd=ROOT))
    if not 315532800 <= epoch <= 4354819199:
        raise ValueError('SOURCE_DATE_EPOCH fora do intervalo ZIP')
    output = output.resolve()
    if output.exists() and any(output.iterdir()):
        raise ValueError('use um diretório de saída vazio')
    output.mkdir(parents=True, exist_ok=True)
    stem = f'aetheris-{version}-{target}'
    artifacts = [output/(stem+'.zip')]
    if target.endswith('linux-gnu'):
        artifacts.append(output/(stem+'.tar.gz'))
    if any(path.exists() for path in artifacts):
        raise ValueError('artefato já existe; escolha um diretório de saída novo')
    with tempfile.TemporaryDirectory(prefix='aetheris-package-') as temporary:
        tree = Path(temporary)
        ext = '.exe' if target.endswith('msvc') else ''
        for name in ('aetheris-server', 'aetheris-cli', 'aetheris-lua-worker'):
            source = binary_dir/(name+ext)
            binary_arch(source, target)
            shutil.copyfile(source, tree/source.name)
            (tree/source.name).chmod(0o755)
        for source in sorted((ROOT/'config').iterdir()):
            if source.suffix in ('.toml', '.yml'):
                dest = tree/'defaults/config'/source.name
                dest.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(source, dest)
        for name in ('hello-world', 'example-events', 'lua-hello-world', 'admin-bridge'):
            for source in sorted((ROOT/'plugins'/name).iterdir()):
                if source.suffix in ('.toml', '.wat', '.lua'):
                    dest = tree/'defaults/plugins'/name/source.name
                    dest.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(source, dest)
        for source, destination in [('LICENSE', 'LICENSE'), ('deploy/release/release_installer.py', 'release_installer.py'),
                                    ('deploy/multicraft/aetheris.py', 'aetheris.py'), ('docs/hosting/RELEASES.md', 'RELEASES.md'),
                                    ('docs/hosting/PANELS.md', 'PANELS.md')]:
            shutil.copyfile(ROOT/source, tree/destination)
        shutil.copytree(ROOT/'deploy/amp', tree/'integrations/amp')
        shutil.copyfile(ROOT/'deploy/multicraft/aetheris.conf', tree/'integrations/aetheris.conf')
        # Keep the panel guide's evidence links available in offline packages.
        for name in ('PANELS.md', 'RELEASES.md', 'PANEL_HOMOLOGATION.md'):
            destination = tree/'docs/hosting'/name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT/'docs/hosting'/name, destination)
        destination = tree / 'docs/world/NETHER_GENERATION.md'
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text((ROOT/'docs/world/NETHER_GENERATION.md').read_text(encoding='utf-8').replace(
            '(../gameplay/DIMENSIONS_AND_PORTALS.md)',
            '(https://github.com/blizzardplugin/aetheris-api/blob/main/docs/gameplay/DIMENSIONS_AND_PORTALS.md)'), encoding='utf-8')
        for name in ('hosting-release.json', 'panel-ui-readiness.json'):
            destination = tree/'docs/validation'/name
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(ROOT/'docs/validation'/name, destination)
        panel_evidence = json.loads((ROOT/'docs/validation/panel-ui-readiness.json').read_text())
        for name in panel_evidence['evidence']:
            source = (ROOT/name).resolve(strict=True)
            if not source.is_relative_to((ROOT/'docs/validation/panel-ui').resolve()):
                raise ValueError('evidência de painel fora do diretório permitido')
            destination = tree/source.relative_to(ROOT)
            destination.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, destination)
        panel_guide = tree/'PANELS.md'
        panel_guide.write_text(panel_guide.read_text().replace(
            '(PANEL_HOMOLOGATION.md)', '(docs/hosting/PANEL_HOMOLOGATION.md)'), encoding='utf-8')
        notices(tree, target)
        entries = []
        for path in sorted(tree.rglob('*')):
            if path.is_file():
                mode = 0o755 if path.name in ('aetheris-server', 'aetheris-cli', 'aetheris-lua-worker') else 0o644
                path.chmod(mode)
                entries.append({'path': path.relative_to(tree).as_posix(), 'size': path.stat().st_size,
                                'sha256': sha256(path), 'mode': mode})
        manifest = {'schema_version': 1, 'version': version, 'target': target, 'source_revision': revision,
                    'source_dirty': dirty, 'source_date_epoch': epoch,
                    'minimum_runtime': 'glibc 2.36; Linux x86_64' if not ext else 'Windows 10/Server 2019+ x86_64; Visual C++ x64 runtime; Lua uses AppContainer/Job Object',
                    'files': entries}
        (tree/'release.json').write_text(json.dumps(manifest, sort_keys=True, indent=2)+'\n', encoding='utf-8')
        verify(tree)
        paths = sorted(p for p in tree.rglob('*') if p.is_file())
        with zipfile.ZipFile(artifacts[0], 'w', compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
            for path in paths:
                info = zipfile.ZipInfo(path.relative_to(tree).as_posix(), time.gmtime(epoch)[:6])
                info.create_system = 3
                info.external_attr = (0o100000 | (path.stat().st_mode & 0o777)) << 16
                info.compress_type = zipfile.ZIP_DEFLATED
                archive.writestr(info, path.read_bytes(), compresslevel=9)
        if len(artifacts) > 1:
            with artifacts[1].open('wb') as raw, gzip.GzipFile(fileobj=raw, mode='wb', mtime=0, filename='') as compressed:
                with tarfile.open(fileobj=compressed, mode='w') as archive:
                    for path in paths:
                        info = tarfile.TarInfo(path.relative_to(tree).as_posix())
                        info.size = path.stat().st_size
                        info.mode = path.stat().st_mode & 0o777
                        info.mtime = epoch
                        with path.open('rb') as stream:
                            archive.addfile(info, stream)
    for path in artifacts:
        (output/(path.name+'.sha256')).write_text(f'{sha256(path)}  {path.name}\n', encoding='ascii')
    return [str(p) for p in artifacts]


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--binary-dir', type=Path, required=True)
    parser.add_argument('--target', choices=TARGETS, required=True)
    parser.add_argument('--version', required=True)
    parser.add_argument('--out', type=Path, default=ROOT/'dist')
    parser.add_argument('--require-clean', action='store_true')
    args = parser.parse_args()
    try:
        print(json.dumps({'artifacts': package(args.binary_dir, args.target, args.version, args.out, args.require_clean)}))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f'Empacotamento recusado: {error}\n')
