#!/usr/bin/env python3
"""Constrói pacote e imagem Linux locais; não faz push nem publica release."""
import argparse
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile
from package_release import ROOT, package, sha256


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def source_fingerprint():
    names = subprocess.check_output(['git', 'ls-files', '-co', '--exclude-standard'], cwd=ROOT, text=True).splitlines()
    digest = hashlib.sha256()
    for name in sorted(set(names)):
        if name in ('Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml', 'deploy/docker/Dockerfile', 'scripts/pterodactyl.sh', 'scripts/package_release.py', 'deploy/release/release_installer.py') or name.startswith(('apps/', 'crates/', 'config/', 'plugins/')):
            digest.update(name.encode())
            digest.update((ROOT/name).read_bytes())
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--version', required=True)
    parser.add_argument('--out', type=Path, default=ROOT/'dist')
    parser.add_argument('--image')
    parser.add_argument('--build-ca', type=Path)
    parser.add_argument('--existing-image', action='store_true', help='usar uma imagem local já construída e rotulada')
    parser.add_argument('--require-clean', action='store_true')
    args = parser.parse_args()
    from release_installer import VERSION
    if not VERSION.fullmatch(args.version):
        parser.error('versão inválida')
    image = args.image or 'aetheris-enterprise:'+args.version
    if not re.fullmatch(r'[a-zA-Z0-9][a-zA-Z0-9._/:+-]*', image):
        parser.error('tag de imagem inválida')
    revision = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=ROOT, text=True).strip()
    defaults_changes = subprocess.check_output(
        ['git', 'status', '--porcelain', '--untracked-files=all', '--', 'config', 'plugins'], cwd=ROOT, text=True)
    if defaults_changes.strip():
        parser.error('config/plugins contém alterações locais; construa a API a partir dos modelos de distribuição, separados das instâncias de clientes')
    fingerprint = source_fingerprint()
    if args.require_clean and subprocess.check_output(['git', 'status', '--porcelain'], cwd=ROOT, text=True).strip():
        parser.error('release publicável requer checkout limpo')
    output = args.out.resolve()
    if output.exists() and any(output.iterdir()):
        parser.error('use um diretório de saída vazio')
    output.mkdir(parents=True, exist_ok=True)
    image_file = output/f'aetheris-{args.version}-linux-amd64-image.tar'
    # Never overwrite artifacts from an earlier release invocation.
    if image_file.exists() or (output/'SHA256SUMS').exists():
        parser.error('saída já contém uma release; use um diretório novo')
    if not args.existing_image:
        command = ['docker', 'build', '-f', 'deploy/docker/Dockerfile', '-t', image,
                   '--build-arg', 'RELEASE_VERSION='+args.version, '--build-arg', 'SOURCE_REVISION='+revision,
                   '--build-arg', 'SOURCE_FINGERPRINT='+fingerprint]
        if args.build_ca:
            command += ['--secret', 'id=build_ca,src='+str(args.build_ca.resolve(strict=True))]
        run(*command, '.', cwd=ROOT)
    inspected = json.loads(subprocess.check_output(['docker', 'image', 'inspect', image], text=True))[0]
    labels = inspected['Config'].get('Labels') or {}
    if (inspected['Architecture'] != 'amd64' or inspected['Os'] != 'linux'
            or labels.get('org.opencontainers.image.version') != args.version
            or labels.get('io.aetheris.source-fingerprint') != fingerprint
            or labels.get('org.opencontainers.image.revision') != revision):
        parser.error('a imagem não corresponde à plataforma, versão e revisão solicitadas')
    with tempfile.TemporaryDirectory(prefix='aetheris-release-binaries-') as temporary:
        binaries = Path(temporary)
        container = subprocess.check_output(['docker', 'create', '--entrypoint', '/bin/true', image], text=True).strip()
        try:
            for name in ('aetheris-server', 'aetheris-cli', 'aetheris-lua-worker'):
                run('docker', 'cp', container+':/usr/local/bin/'+name, str(binaries/name))
            artifacts = package(binaries, 'x86_64-unknown-linux-gnu', args.version, output, args.require_clean)
        finally:
            run('docker', 'rm', container, stdout=subprocess.DEVNULL)
    run('docker', 'save', '--output', str(image_file), image)
    (output/(image_file.name+'.sha256')).write_text(f'{sha256(image_file)}  {image_file.name}\n')
    catalog = {'schema_version': 1, 'version': args.version, 'source_revision': revision, 'source_fingerprint': fingerprint,
               'image': {'tag': image, 'id': inspected['Id'], 'os': 'linux', 'architecture': 'amd64'},
               'artifacts': [{'name': p.name, 'size': p.stat().st_size, 'sha256': sha256(p)}
                             for p in [*(Path(p) for p in artifacts), image_file]]}
    (output/'release-catalog.json').write_text(json.dumps(catalog, indent=2)+'\n')
    selected = sorted(p for p in output.iterdir() if p.is_file() and not p.name.endswith('.sha256'))
    (output/'SHA256SUMS').write_text(''.join(f'{sha256(p)}  {p.name}\n' for p in selected))
    print(json.dumps(catalog, indent=2))


if __name__ == '__main__':
    main()
