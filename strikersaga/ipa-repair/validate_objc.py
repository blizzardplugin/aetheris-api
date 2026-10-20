"""Read-only inspection of referenced Objective-C metadata in thin arm64 images.

Run on the repaired IPA; universal images must be reviewed/thinned separately.
No device execution, decryption or signature validation is performed.
"""
import argparse
import json
from pathlib import Path
from repair_ipa import macho
import struct
import zipfile
from collections import Counter


class MachO:
    def __init__(self, b):
        self.b = b
        self.segments = []
        self.sections = {}
        self.fixups = {}
        self.formats = Counter()
        self.base = None
        self.chain = None
        p = 32
        for _ in range(self.u32(16)):
            cmd, size = struct.unpack_from('<II', b, p)
            if cmd == 0x19:
                name = b[p+8:p+24].split(b'\0')[0].decode()
                va, vs, fo, fs = struct.unpack_from('<QQQQ', b, p+24)
                self.segments.append((name, va, vs, fo, fs))
                if name == '__TEXT':
                    self.base = va
                for n in range(self.u32(p+64)):
                    q = p+72+n*80
                    sn = b[q:q+16].split(b'\0')[0].decode()
                    sa, ss, so = struct.unpack_from('<QQI', b, q+32)
                    self.sections[sn] = (sa, ss, so)
            elif cmd == 0x80000034:
                self.chain = struct.unpack_from('<II', b, p+8)
            p += size
        if self.chain:
            self.decode_chains()

    def u32(self, p):
        return struct.unpack_from('<I', self.b, p)[0]

    def u64(self, p):
        return struct.unpack_from('<Q', self.b, p)[0]

    def file_offset(self, va):
        for _, addr, _, fo, fs in self.segments:
            if addr <= va < addr + fs:
                return va - addr + fo
        raise ValueError('Unmapped address ' + hex(va))

    def decode_chains(self):
        start, _ = self.chain
        version, so, io, sy, count, fmt, sfmt = struct.unpack_from('<7I', self.b, start)
        assert version == 0
        table = start + so
        for seg in range(self.u32(table)):
            rel = self.u32(table+4+seg*4)
            if not rel:
                continue
            p = table + rel
            size, page, ptr_fmt, seg_off, max_valid, pages = struct.unpack_from('<IHHQIH', self.b, p)
            self.formats[ptr_fmt] += 1
            for j in range(pages):
                entry = struct.unpack_from('<H', self.b, p+22+j*2)[0]
                if entry == 0xffff:
                    continue
                if entry & 0x8000:
                    raise ValueError('Multiple starts not implemented')
                va = self.base+seg_off+j*page+entry
                for limit in range(page):
                    off = self.file_offset(va)
                    raw = self.u64(off)
                    if ptr_fmt in (2, 6):
                        nxt = (raw >> 51) & 4095
                        if raw >> 63:
                            target = None
                        else:
                            target = raw & ((1 << 36)-1)
                            if ptr_fmt == 6:
                                target += self.base
                            target |= ((raw >> 36) & 255) << 56
                        stride = 4
                    elif ptr_fmt in (1, 9, 12):
                        nxt = (raw >> 51) & 2047
                        if (raw >> 62) & 1:
                            target = None
                        elif raw >> 63:
                            target = self.base+(raw & 0xffffffff)
                        else:
                            target = raw & ((1 << 43)-1)
                            if ptr_fmt in (9, 12):
                                target += self.base
                            target |= ((raw >> 43) & 255) << 56
                        stride = 8
                    else:
                        raise ValueError('Unsupported chain format ' + str(ptr_fmt))
                    self.fixups[off] = target
                    if not nxt:
                        break
                    va += nxt*stride
                else:
                    raise ValueError('Chain exceeded page')

    def pointer(self, va):
        p = self.file_offset(va)
        return self.fixups.get(p, self.u64(p))

    def methods(self):
        seen = set()
        methods = set()
        failures = []
        def add_class(va):
            if not va or va in seen:
                return
            seen.add(va)
            try:
                data = self.pointer(va+32)
                if not data:
                    return
                ro = data & 0x00007ffffffffff8
                ml = self.pointer(ro+32)
                if ml:
                    methods.add(ml)
                add_class(self.pointer(va))
            except (ValueError, struct.error) as e:
                failures.append(('class', hex(va), str(e)))
        for name in ('__objc_classlist', '__objc_nlclslist'):
            if name not in self.sections:
                continue
            addr, size, off = self.sections[name]
            for i in range(0, size, 8):
                add_class(self.pointer(addr+i))
        for name in ('__objc_catlist', '__objc_nlcatlist'):
            if name not in self.sections:
                continue
            addr, size, off = self.sections[name]
            for i in range(0, size, 8):
                try:
                    cat = self.pointer(addr+i)
                    for j in (16, 24):
                        ml = self.pointer(cat+j)
                        if ml:
                            methods.add(ml)
                except (ValueError, TypeError, struct.error) as e:
                    failures.append(('category', str(e)))
        entries = 0
        for va in methods:
            try:
                off = self.file_offset(va)
                flags, count = struct.unpack_from('<II', self.b, off)
                entry = flags & 0xfffc
                if entry not in (12, 24) or count > 100000:
                    raise ValueError(f'Bad method list header {hex(flags)} {count}')
                for i in range(count):
                    p = va+8+i*entry
                    if flags & 0x80000000:
                        delta = struct.unpack_from('<i', self.b, self.file_offset(p))[0]
                        target = p+delta
                        if flags & 0x40000000:
                            raise ValueError('Unexpected cache-relative selector')
                        name = self.pointer(target)
                    else:
                        name = self.pointer(p)
                    if name is None:
                        raise ValueError('Bound selector')
                    so = self.file_offset(name)
                    end = self.b.find(b'\0', so, so+4096)
                    if end < 0 or not self.b[so:end]:
                        raise ValueError('Invalid selector string')
                    entries += 1
            except (ValueError, struct.error) as e:
                failures.append(('method', hex(va), str(e)))
        return len(seen), len(methods), entries, failures


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('ipa', type=Path)
    parser.add_argument('--report', required=True, type=Path)
    args = parser.parse_args()
    reports = []
    with zipfile.ZipFile(args.ipa) as archive:
        for info in archive.infolist():
            if info.file_size < 32:
                continue
            with archive.open(info) as stream:
                magic = stream.read(4)
            if magic in (b'\xca\xfe\xba\xbe', b'\xca\xfe\xba\xbf'):
                raise ValueError('Universal image still present: ' + info.filename)
            if magic != b'\xcf\xfa\xed\xfe':
                continue
            data = archive.read(info)
            macho(data)
            obj = MachO(data)
            if '__objc_classlist' not in obj.sections:
                continue
            classes, lists, entries, issues = obj.methods()
            reports.append({'member': info.filename, 'classes': classes,
                            'method_lists': lists, 'method_entries': entries, 'issues': issues})
    issues = [issue for image in reports for issue in image['issues']]
    report = {'scope': 'Referenced Objective-C classes, metaclasses, categories and selectors in repaired IPA',
              'images_examined': len(reports), 'method_entries': sum(r['method_entries'] for r in reports),
              'issues': issues, 'images': reports, 'device_runtime': 'NOT TESTED'}
    args.report.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({k: v for k, v in report.items() if k != 'images'}, indent=2))
    if issues:
        raise SystemExit(1)
