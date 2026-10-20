import hashlib
from pathlib import Path
import struct
import tempfile
import unittest
import zipfile

from repair_ipa import ARM64, InvalidBinary, fat_slices, macho, repair_archive, repaired_framework


def thin(subtype=0, malformed=False):
    if not malformed:
        return struct.pack('<8I', 0xfeedfacf, ARM64, subtype, 6, 0, 0, 0, 0)
    command_size = 152
    offset = 32 + command_size
    content = struct.pack('<II', 0x8000000c, 999)
    header = struct.pack('<8I', 0xfeedfacf, ARM64, subtype, 6, 1, command_size, 0, 0)
    segment = struct.pack('<II16sQQQQIIII', 0x19, command_size, b'__TEXT',
                          0, offset+len(content), 0, offset+len(content), 5, 5, 1, 0)
    section = struct.pack('<16s16sQQIIIIIIII', b'__objc_methlist', b'__TEXT',
                          offset, len(content), offset, 2, 0, 0, 0, 0, 0, 0)
    return header + segment + section + content


def fat(first=None, second=None):
    first = thin() if first is None else first
    second = thin(0x80000002, True) if second is None else second
    start = 48
    next_offset = (start+len(first)+15)&~15
    table = struct.pack('>II', 0xcafebabe, 2)
    table += struct.pack('>5I', ARM64, 0, start, len(first), 4)
    table += struct.pack('>5I', ARM64, 0x80000002, next_offset, len(second), 4)
    return table + first + bytes(next_offset-start-len(first)) + second


class RepairTests(unittest.TestCase):
    def test_keep_exact_existing_arm64_bytes(self):
        expected = thin()
        result, report = repaired_framework(fat())
        self.assertEqual(result, expected)
        self.assertEqual(report['selected_sha256'], hashlib.sha256(expected).hexdigest())
        self.assertIn('Malformed Objective-C', report['discarded'][0]['issue'])

    def test_valid_arm64e_is_not_removed(self):
        source = fat(second=thin(0x80000002))
        self.assertEqual(repaired_framework(source), (source, None))

    def test_invalid_fallback_is_rejected(self):
        with self.assertRaises(InvalidBinary):
            repaired_framework(fat(first=thin(0, True)))

    def test_overlapping_and_truncated_slices_are_rejected(self):
        source = bytearray(fat())
        struct.pack_into('>I', source, 36, 48)
        with self.assertRaises(InvalidBinary):
            fat_slices(source)
        with self.assertRaises(InvalidBinary):
            fat_slices(fat()[:-1])

    def test_malformed_method_count_is_rejected(self):
        with self.assertRaisesRegex(InvalidBinary, 'Malformed Objective-C'):
            macho(thin(0x80000002, True))

    def test_archive_preserves_every_other_member(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source, output = root/'input.ipa', root/'output.ipa'
            framework = 'Payload/Runner.app/Frameworks/Test.framework/Test'
            with zipfile.ZipFile(source, 'w') as z:
                z.writestr(framework, fat())
                z.writestr('Payload/Runner.app/Info.plist', b'original plist bytes')
                z.writestr('Payload/Runner.app/unchanged.asset', b'\0\1\2')
            report = repair_archive(source, output)
            self.assertEqual(len(report['changes']), 1)
            self.assertEqual(report['unmodified_members'], 2)
            with zipfile.ZipFile(output) as z:
                self.assertEqual(z.read(framework), thin())
                self.assertEqual(z.read('Payload/Runner.app/Info.plist'), b'original plist bytes')
                self.assertEqual(z.read('Payload/Runner.app/unchanged.asset'), b'\0\1\2')
            with self.assertRaises(ValueError):
                repair_archive(source, source)
            with self.assertRaises(ValueError):
                repair_archive(source, output)

    def test_hash_mismatch_leaves_no_output(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = Path(tmp)/'input.ipa', Path(tmp)/'output.ipa'
            source.write_bytes(b'not the reviewed IPA')
            with self.assertRaisesRegex(ValueError, 'SHA-256'):
                repair_archive(source, output, '0'*64)
            self.assertFalse(output.exists())

    def test_failed_repair_is_atomic(self):
        with tempfile.TemporaryDirectory() as tmp:
            source, output = Path(tmp)/'input.ipa', Path(tmp)/'output.ipa'
            with zipfile.ZipFile(source, 'w') as z:
                z.writestr('Payload/Runner.app/Frameworks/Test.framework/Test', fat(second=thin(0x80000002)))
            with self.assertRaisesRegex(ValueError, 'No reviewed malformed'):
                repair_archive(source, output)
            self.assertFalse(output.exists())
            self.assertFalse(list(Path(tmp).glob('ipa-repair-*.tmp')))


if __name__ == '__main__':
    unittest.main()
