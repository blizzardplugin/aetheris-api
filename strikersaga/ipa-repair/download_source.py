#!/usr/bin/env python3
"""Fetch the user-provided source through Google's public download form.

The reviewed file ID and SHA-256 are fixed; no Google account or credentials
are used. TLS verification remains enabled. No third-party download mirror.
"""
import argparse
import hashlib
from html.parser import HTMLParser
from pathlib import Path
import tempfile
from urllib.parse import urlencode, urlparse
from urllib.request import HTTPCookieProcessor, build_opener
from http.cookiejar import CookieJar

from repair_ipa import SOURCE_SHA256

FILE_ID = '1WKZF9UJ98_ul59SS9ppRFd9perIEHWfP'
MAX_BYTES = 512*1024**2


class DownloadForm(HTMLParser):
    def __init__(self):
        super().__init__()
        self.action = None
        self.fields = {}

    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if tag == 'form':
            self.action = values.get('action')
        if tag == 'input' and values.get('name'):
            self.fields[values['name']] = values.get('value', '')


def download(output: Path):
    if output.exists():
        raise ValueError('Output already exists')
    opener = build_opener(HTTPCookieProcessor(CookieJar()))
    url = 'https://drive.google.com/uc?' + urlencode({'export': 'download', 'id': FILE_ID})
    output.parent.mkdir(parents=True, exist_ok=True)
    temporary = None
    try:
        for attempt in range(2):
            with opener.open(url, timeout=90) as response:
                if response.headers.get_content_type() == 'text/html':
                    if attempt:
                        raise ValueError('Drive did not return the file after confirmation')
                    form = DownloadForm()
                    form.feed(response.read(262145).decode('utf-8', errors='replace'))
                    parsed = urlparse(form.action or '')
                    if parsed.scheme != 'https' or parsed.hostname != 'drive.usercontent.google.com':
                        raise ValueError('Missing official Drive confirmation form')
                    if form.fields.get('id') != FILE_ID:
                        raise ValueError('Confirmation form refers to a different file')
                    url = form.action + '?' + urlencode(form.fields)
                    continue
                digest = hashlib.sha256()
                total = 0
                with tempfile.NamedTemporaryFile(dir=output.parent, delete=False) as stream:
                    temporary = Path(stream.name)
                    while chunk := response.read(1024*1024):
                        total += len(chunk)
                        if total > MAX_BYTES:
                            raise ValueError('Download exceeds source size limit')
                        digest.update(chunk)
                        stream.write(chunk)
                if digest.hexdigest() != SOURCE_SHA256:
                    raise ValueError('Source checksum does not match the reviewed IPA')
                temporary.replace(output)
                print(f'Source downloaded and SHA-256 verified: {total} bytes')
                return
        raise ValueError('Download did not complete')
    finally:
        if temporary:
            temporary.unlink(missing_ok=True)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    download(parser.parse_args().output)
