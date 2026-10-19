#!/usr/bin/env python3
"""Verifica o artefato Mach-O real; nao substitui carregamento no iOS."""
import hashlib
import json
import struct
from pathlib import Path

root = Path(__file__).resolve().parent
source_hashes = {}
for line in (root / "build/SOURCE-SHA256SUMS").read_text().splitlines():
    digest, name = line.split("  ", 1)
    source_hashes[name] = digest
assert set(source_hashes) == {"diagnostics.rs", "ui_layout.rs", "runtime_catalog.rs", "build.sh"}
for name, digest in source_hashes.items():
    assert hashlib.sha256((root / name).read_bytes()).hexdigest() == digest, f"Fonte alterada apos build: {name}"
path = root / "build/BeatballDiagnostics.dylib"
data = path.read_bytes()
header = struct.unpack_from("<8I", data)
assert header[0] == 0xFEEDFACF and header[1] == 0x100000C and header[3] == 6
assert header[6] & 4, "MH_DYLDLINK ausente"
assert header[5] + 32 <= len(data)
pos = 32
symtab = None
platform = None
sections = []
install_name = None
for _ in range(header[4]):
    cmd, size = struct.unpack_from("<II", data, pos)
    assert size >= 8 and pos + size <= 32 + header[5]
    if cmd == 2:
        symtab = struct.unpack_from("<4I", data, pos + 8)
    if cmd == 0x32:
        platform = struct.unpack_from("<4I", data, pos + 8)
    if cmd == 0xD:
        name_offset = struct.unpack_from("<I", data, pos + 8)[0]
        install_name = data[pos + name_offset:pos + size].split(b"\0", 1)[0].decode()
    if cmd == 0x19:
        count = struct.unpack_from("<I", data, pos + 64)[0]
        assert 72 + count * 80 <= size
        for i in range(count):
            start = pos + 72 + 80 * i
            name, segment, address, length, offset = struct.unpack_from("<16s16sQQI", data, start)
            flags = struct.unpack_from("<I", data, start + 64)[0]
            sections.append({"name": name.rstrip(b"\0").decode(),
                             "segment": segment.rstrip(b"\0").decode(),
                             "address": address, "size": length, "offset": offset,
                             "type": flags & 0xFF})
    pos += size

assert platform and platform[0] == 2, "Destino precisa ser iOS, nao simulador/macOS"
assert platform[1] == 14 << 16
assert install_name == "@rpath/BeatballDiagnostics.dylib"
assert symtab
symoff, nsyms, stroff, strsize = symtab
assert symoff + nsyms * 16 <= len(data) and stroff + strsize <= len(data)
strings = data[stroff:stroff + strsize]
imports = []
definitions = {}
for i in range(nsyms):
    strx, typ, sect, desc, value = struct.unpack_from("<IBBHQ", data, symoff + i * 16)
    assert strx < len(strings)
    name = strings[strx:strings.index(0, strx)].decode()
    if not typ & 0xE0 and typ & 0xE == 0 and typ & 1 and value == 0:
        assert desc >> 8 == 0xFE, f"Import nao usa dynamic_lookup: {name}"
        imports.append(name)
    if not typ & 0xE0 and typ & 0xE == 0xE:
        definitions[name] = value

allowed = {
    "_abort", "_bzero", "_class_addMethod", "_class_copyMethodList",
    "_class_getImageName", "_class_getName", "_dispatch_after_f", "_dispatch_time",
    "_free", "_malloc", "_memcpy", "_memmove", "_memset", "_bcmp", "_memcmp", "_strlen",
    "_method_getName", "_method_getTypeEncoding", "_class_copyIvarList", "_ivar_getName",
    "_ivar_getTypeEncoding", "_ivar_getOffset", "_objc_allocateClassPair", "_objc_autoreleasePoolPop",
    "_objc_autoreleasePoolPush", "_objc_copyClassList", "_objc_getClass",
    "_objc_msgSend", "_objc_registerClassPair", "_object_getClass", "_sel_getName",
    "_sel_registerName", "__dispatch_main_q", "__dyld_get_image_name",
    "__dyld_image_count", "dyld_stub_binder",
}
unexpected = sorted(set(imports) - allowed)
assert not unexpected, f"Imports desconhecidos: {unexpected}"

# LLD moderno converte __mod_init_func em offsets de 32 bits para dyld.
initializers = [s for s in sections if s["name"] in ("__mod_init_func", "__init_offsets")]
assert len(initializers) == 1
init = initializers[0]
if init["name"] == "__init_offsets":
    assert init["type"] == 0x16 and init["size"] == 4
    entry = struct.unpack_from("<I", data, init["offset"])[0]
else:
    assert init["type"] == 0x9 and init["size"] == 8
    entry = struct.unpack_from("<Q", data, init["offset"])[0]
assert entry == definitions["_BTDiagnosticsInitialize"], "Inicializador nao aponta para entrada"
assert any(s["name"] == "__text" and s["address"] <= entry < s["address"] + s["size"] for s in sections)

report = {
    "format": "Mach-O 64-bit dylib", "architecture": "arm64", "platform": "iOS",
    "minimum_ios": "14.0", "install_name": install_name,
    "initializer": "verified against BTDiagnosticsInitialize",
    "initializer_section": init["name"], "bytes": len(data),
    "sha256": hashlib.sha256(data).hexdigest(),
    "source_hashes": source_hashes,
    "undefined_imports": imports, "unexpected_imports": unexpected,
    "import_resolution": "dynamic_lookup; host resolution NOT TESTED", "runtime_test": "NOT RUN",
    "esign_signature_test": "NOT RUN",
}
(root / "build/MACHO-VALIDATION.json").write_text(json.dumps(report, indent=2) + "\n")
print(json.dumps(report, indent=2))
