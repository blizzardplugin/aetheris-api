"""PHAR nativo sem PHP/unserialize/extração: limites, CRC e assinatura de integridade."""
import bz2
import hashlib
import hmac
import re
import struct
import zlib


def read_phar(data, add, error, max_file, max_total, max_files):
    if len(data) > max_total:
        raise error('PHAR excede cota')
    if data.startswith(b'\x1f\x8b'):
        decoder = zlib.decompressobj(31)
        data = decoder.decompress(data, max_total + 1)
        if len(data) > max_total or not decoder.eof or decoder.unused_data:
            raise error('PHAR gzip truncado ou excede cota')
    if data.startswith(b'BZh'):
        decoder = bz2.BZ2Decompressor()
        data = decoder.decompress(data, max_length=max_total+1)
        if len(data)>max_total or not decoder.eof or decoder.unused_data:
            raise error('PHAR bzip2 externo truncado ou excede cota')
    if not data.startswith(b'<?php'):
        raise error('stub PHAR inválido; não é executado')
    matches = list(re.finditer(rb'__HALT_COMPILER\s*\(\s*\)\s*;', data[:min(len(data), 1048576)], re.I))
    candidates = []
    for match in matches:
        at = match.end()
        suffix = re.match(rb'[ \t]*\?>(?:\r\n|\n)?', data[at:at+32])
        if suffix:
            at += suffix.end()
        elif data[at:at+2] == b'\r\n':
            at += 2
        elif data[at:at+1] == b'\n':
            at += 1
        if at + 4 <= len(data):
            length = struct.unpack_from('<I', data, at)[0]
            if 18 <= length <= 4 * 1048576 and at + 4 + length <= len(data):
                candidates.append((at + 4, at + 4 + length))
    if len(candidates) != 1:
        raise error('manifesto PHAR ausente, ambíguo ou truncado')
    at, end = candidates[0]
    def take(size):
        nonlocal at
        if size < 0 or at + size > end:
            raise error('manifesto PHAR truncado')
        raw = data[at:at+size]; at += size
        return raw
    def u32(): return struct.unpack('<I', take(4))[0]
    def sized(): return take(u32())
    count = u32(); version = struct.unpack('<H', take(2))[0]; flags = u32()
    if not 1 <= count <= max_files or version not in (0x10, 0x11):
        raise error('versão/contagem PHAR não suportada')
    sized()  # alias e metadados serializados são bytes inertes, nunca desserializados.
    sized()
    entries = []; total = 0
    for _ in range(count):
        name = sized().decode('utf-8')
        raw, stamp, packed, crc, mode = struct.unpack('<5I', take(20))
        sized()
        if raw > max_file or packed > max_total or mode & 0x3000 == 0x3000:
            raise error('entrada PHAR excede cota ou compressão inválida')
        total += raw
        if total > max_total:
            raise error('PHAR descomprimido excede cota')
        entries.append((name, raw, packed, crc, mode))
    if at != end:
        raise error('manifesto PHAR tem bytes residuais')
    pos = end; pending = []
    for name, raw, packed, crc, mode in entries:
        if pos + packed > len(data):
            raise error('dados PHAR truncados')
        value = data[pos:pos+packed]; pos += packed
        if mode & 0x1000:
            decoder = zlib.decompressobj(-15)
            value = decoder.decompress(value, max_file + 1)
            if not decoder.eof or decoder.unused_data:
                raise error('deflate PHAR truncado/excessivo')
        elif mode & 0x2000:
            decoder = bz2.BZ2Decompressor()
            value = decoder.decompress(value, max_length=max_file + 1)
            if not decoder.eof or decoder.unused_data:
                raise error('bzip2 PHAR truncado/excessivo')
        if len(value) != raw or zlib.crc32(value) != crc:
            raise error('comprimento/CRC da entrada PHAR inválido')
        pending.append((name, value))
    if flags & 0x10000:
        if data[-4:] != b'GBMB' or len(data) - pos < 8:
            raise error('assinatura PHAR ausente')
        algorithm = struct.unpack_from('<I', data, len(data)-8)[0]
        names = {1:'md5', 2:'sha1', 3:'sha256', 4:'sha512'}
        if algorithm not in names:
            raise error('assinatura PHAR OpenSSL/desconhecida exige verificação externa')
        digest = hashlib.new(names[algorithm], data[:pos]).digest()
        if not hmac.compare_digest(data[pos:-8], digest):
            raise error('assinatura de integridade PHAR inválida')
    elif pos != len(data):
        raise error('PHAR sem assinatura contém bytes residuais')
    # Nenhum arquivo é adicionado antes da validação integral do arquivo.
    for name, value in pending:
        add(name, value)
