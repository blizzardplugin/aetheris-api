import bz2, gzip, hashlib, struct, tempfile, unittest, zlib, zipfile
from pathlib import Path
from aetheris_php.source import read_project, InputError
from test_migration import EXAMPLE


def pack(files, compression=0, signed=True):
    manifest=struct.pack('<IHI',len(files),0x11,0x10000 if signed else 0)+bytes(8);payload=b''
    for name,value in files.items():
        if compression==0x1000:
            d=zlib.compressobj(wbits=-15);packed=d.compress(value)+d.flush()
        elif compression==0x2000:packed=bz2.compress(value)
        else:packed=value
        n=name.encode();manifest+=struct.pack('<I',len(n))+n+struct.pack('<6I',len(value),0,len(packed),zlib.crc32(value),compression|0o644,0);payload+=packed
    data=b'<?php /* Never execute this stub */ __HALT_COMPILER(); ?>\r\n'+struct.pack('<I',len(manifest))+manifest+payload
    return data+hashlib.sha256(data).digest()+struct.pack('<I',3)+b'GBMB' if signed else data

class PharTests(unittest.TestCase):
    def read(self,data):
        with tempfile.TemporaryDirectory() as folder:
            path=Path(folder)/'plugin.phar';path.write_bytes(data);return read_project(path)
    def test_native_phar_all_compression_and_outer_gzip_preserve_sources(self):
        expected,_=read_project(EXAMPLE)
        for compression in [0,0x1000,0x2000]:
            for wrapper in [lambda b:b,gzip.compress,bz2.compress]:
                with self.subTest(compression=compression,wrapper=wrapper):self.assertEqual(self.read(wrapper(pack(expected,compression)))[0],expected)
    def test_every_truncation_and_signature_tampering_fail(self):
        files,_=read_project(EXAMPLE);data=pack(files)
        for size in [0,5,48,len(data)-1,len(data)-8,len(data)-33]:
            with self.assertRaises(InputError):self.read(data[:size])
        changed=bytearray(data);changed[-10]^=1
        with self.assertRaises(InputError):self.read(changed)
    def test_crc_traversal_duplicate_and_bomb_fail(self):
        for files in [{'../plugin.yml':b'x'},{'plugin.yml':b'x','PLUGIN.yml':b'x'},{'plugin.yml':b'x'*(1048576+1)}]:
            with self.assertRaises(InputError):self.read(pack(files,0x1000))
        files,_=read_project(EXAMPLE);data=bytearray(pack(files,signed=False));data[-1]^=1
        with self.assertRaises(InputError):self.read(data)
    def test_unsigned_archive_is_inert_and_trailing_bytes_fail(self):
        files,_=read_project(EXAMPLE);data=pack(files,signed=False);self.assertEqual(self.read(data)[0],files)
        with self.assertRaises(InputError):self.read(data+b'extra')

    def test_zip_phar_metadata_and_named_compressed_archives(self):
        files,_=read_project(EXAMPLE)
        with tempfile.TemporaryDirectory() as folder:
            p=Path(folder)/'plugin.phar'
            with zipfile.ZipFile(p,'w') as z:
                for name,value in files.items():z.writestr(name,value)
                z.writestr('.phar/stub.php','<?php exit("never executed"); __HALT_COMPILER();')
            self.assertEqual(read_project(p)[0],files)
            for suffix,wrapper in [('.phar.gz',gzip.compress),('.phar.bz2',bz2.compress)]:
                p=Path(folder)/('plugin'+suffix);p.write_bytes(wrapper(pack(files)));self.assertEqual(read_project(p)[0],files)
