#!/usr/bin/env python3
"""Create an installable iOS profile containing only an existing public test CA."""
import argparse
import hashlib
from pathlib import Path
import plistlib
import ssl
import subprocess
import sys
import uuid


def make_profile(certificate):
    data = Path(certificate).read_bytes()
    if not data or len(data) > 128 * 1024:
        raise ValueError('Certificado vazio ou maior que 128 KiB.')
    if b'PRIVATE KEY' in data:
        raise ValueError('Use somente control.crt, nunca a chave privada.')
    if b'-----BEGIN CERTIFICATE-----' in data:
        if data.count(b'-----BEGIN CERTIFICATE-----') != 1:
            raise ValueError('Use um único certificado público autoassinado de teste.')
        data = ssl.PEM_cert_to_DER_cert(data.decode('ascii').strip())
    result = subprocess.run(['openssl', 'x509', '-inform', 'DER', '-outform', 'DER'],
                            input=data, capture_output=True, check=False)
    if result.returncode or result.stdout != data:
        raise ValueError('Certificado X.509 inválido. Use o control.crt original da VPS.')
    constraint = subprocess.run(['openssl', 'x509', '-inform', 'DER', '-noout', '-ext', 'basicConstraints'],
                                input=data, capture_output=True, check=False)
    if constraint.returncode or b'CA:TRUE' not in constraint.stdout:
        raise ValueError('Este perfil exige uma CA de teste (CA:TRUE); não altere a chave/token para corrigir a cópia do arquivo.')
    expiry = subprocess.run(['openssl', 'x509', '-inform', 'DER', '-noout', '-checkend', '0'],
                           input=data, capture_output=True, check=False)
    if expiry.returncode:
        raise ValueError('O certificado está expirado; renove-o no agente antes de criar um novo perfil.')
    digest = hashlib.sha256(data).hexdigest()
    identifier = 'br.aetheris.test-control.trust.' + digest[:24]
    content = {
        'PayloadType': 'com.apple.security.root',
        'PayloadVersion': 1,
        'PayloadIdentifier': identifier + '.certificate',
        'PayloadUUID': str(uuid.uuid5(uuid.NAMESPACE_URL, identifier + '.certificate')).upper(),
        'PayloadDisplayName': 'Certificado Aetheris Control',
        'PayloadCertificateFileName': 'control.cer',
        'PayloadContent': data,
    }
    profile = {
        'PayloadType': 'Configuration',
        'PayloadVersion': 1,
        'PayloadIdentifier': identifier,
        'PayloadUUID': str(uuid.uuid5(uuid.NAMESPACE_URL, identifier)).upper(),
        'PayloadDisplayName': 'Aetheris Control — teste',
        'PayloadDescription': 'Instala somente o certificado público da sua conexão HTTPS de teste. Não contém chave privada, token, VPN ou DNS.',
        'PayloadOrganization': 'Aetheris',
        'PayloadRemovalDisallowed': False,
        'PayloadContent': [content],
    }
    return plistlib.dumps(profile, fmt=plistlib.FMT_XML), digest


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--certificate', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    if args.output.exists():
        raise ValueError('O destino já existe. Escolha outro nome para preservar o arquivo anterior.')
    profile, digest = make_profile(args.certificate)
    # Exclusive creation: never overwrite the certificate, key or an operator's file.
    with args.output.open('xb') as destination:
        destination.write(profile)
    print('Perfil criado:', args.output)
    print('SHA-256 do certificado (o mesmo usado no painel):', digest)
    print('Transfira o .mobileconfig ao iPhone e confira que contém somente um certificado Aetheris.')


if __name__ == '__main__':
    try:
        main()
    except (OSError, ValueError, UnicodeError) as error:
        print('Não foi possível criar o perfil:', error, file=sys.stderr)
        sys.exit(1)
