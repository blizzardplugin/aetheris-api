#!/usr/bin/env python3
"""Keep intact arm64 slices when a universal framework has corrupt arm64e metadata.

This selects existing bytes. It does not decrypt, modify game logic, change
entitlements, inject code or sign the output. CLI input is pinned to the IPA
supplied for this incident; signing and device validation remain separate.
"""
from __future__ import annotations

import argparse
import copy
import hashlib
import json
from pathlib import Path, PurePosixPath
import struct
import tempfile
import zipfile

SOURCE_SHA256 = "ecb66934b063bbc694cef4e9dd5013966475d2980e67d5c2108a1f98e273bf6c"
ARM64 = 0x0100000C
ARM64E = 2
FAT32 = b"\xca\xfe\xba\xbe"
FAT64 = b"\xca\xfe\xba\xbf"
MACH64 = b"\xcf\xfa\xed\xfe"


class InvalidBinary(ValueError):
    pass


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def file_sha(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def macho(data: bytes) -> dict:
    """Validate header/load commands and relative Objective-C method sections."""
    if len(data) < 32 or data[:4] != MACH64:
        raise InvalidBinary("Expected a little-endian Mach-O 64-bit slice")
    _, cpu, subtype, kind, count, command_size, _, _ = struct.unpack_from("<8I", data)
    if count > 4096 or command_size > len(data) - 32:
        raise InvalidBinary("Load-command table exceeds slice")
    sections = []
    encryption = []
    cursor = 32
    for _ in range(count):
        if cursor + 8 > 32 + command_size:
            raise InvalidBinary("Truncated load command")
        cmd, size = struct.unpack_from("<II", data, cursor)
        if size < 8 or cursor + size > 32 + command_size:
            raise InvalidBinary("Invalid load-command size")
        if cmd == 0x19:
            if size < 72:
                raise InvalidBinary("Truncated segment")
            segment_name = data[cursor+8:cursor+24].split(b"\0")[0].decode("ascii")
            _, _, fileoff, filesize = struct.unpack_from("<QQQQ", data, cursor+24)
            if fileoff + filesize > len(data):
                raise InvalidBinary("Segment exceeds slice")
            nsects = struct.unpack_from("<I", data, cursor+64)[0]
            if 72 + nsects * 80 > size:
                raise InvalidBinary("Section table exceeds command")
            for n in range(nsects):
                p = cursor + 72 + n*80
                name = data[p:p+16].split(b"\0")[0].decode("ascii")
                address, length, offset = struct.unpack_from("<QQI", data, p+32)
                flags = struct.unpack_from("<I", data, p+64)[0]
                if flags & 255 not in (1, 12, 18) and offset + length > len(data):
                    raise InvalidBinary("Section exceeds slice")
                sections.append({"name": name, "segment": segment_name,
                                 "address": address, "size": length, "offset": offset})
        elif cmd == 0x2C:
            if size < 24:
                raise InvalidBinary("Truncated encryption command")
            encryption.append(struct.unpack_from("<III", data, cursor+8)[2])
        cursor += size
    if cursor != 32 + command_size:
        raise InvalidBinary("Load-command count/size mismatch")
    if any(encryption):
        raise InvalidBinary("Slice still declares encryption")
    selrefs = [s for s in sections if s["name"] == "__objc_selrefs"]
    lists = entries = 0
    for section in sections:
        if section["name"] != "__objc_methlist":
            continue
        p, end = section["offset"], section["offset"] + section["size"]
        while p < end:
            if p + 4 > end:
                raise InvalidBinary("Truncated method-list padding")
            flags = struct.unpack_from("<I", data, p)[0]
            if flags == 0:  # Linkers may align consecutive lists to 4 or 8 bytes.
                p += 4
                continue
            if p + 8 > end:
                raise InvalidBinary("Truncated method-list header")
            num = struct.unpack_from("<I", data, p+4)[0]
            entry = flags & 0xFFFC
            if entry not in (12, 24) or num > (end-p-8)//entry:
                raise InvalidBinary(f"Malformed Objective-C method list at 0x{p:x}: "
                                    f"flags=0x{flags:08x}, count={num}")
            if bool(flags & 0x80000000) != (entry == 12):
                raise InvalidBinary("Inconsistent relative method-list size")
            if flags & 0x60000000:
                raise InvalidBinary("Unexpected shared-cache method offsets")
            if entry == 12:
                for index in range(num):
                    pos = p + 8 + index*12
                    delta = struct.unpack_from("<i", data, pos)[0]
                    target = section["address"] + pos-section["offset"] + delta
                    if not any(s["address"] <= target and target+8 <= s["address"]+s["size"] for s in selrefs):
                        raise InvalidBinary("Relative selector reference outside __objc_selrefs")
            lists += 1
            entries += num
            p += 8 + num*entry
    return {"cpu": cpu, "subtype": subtype, "filetype": kind,
            "method_lists_in_text": lists, "relative_section_methods": entries}


def fat_slices(data: bytes) -> list[dict]:
    if len(data) < 8 or data[:4] not in (FAT32, FAT64):
        raise InvalidBinary("Expected a universal Mach-O")
    count = struct.unpack_from(">I", data, 4)[0]
    stride = 20 if data[:4] == FAT32 else 32
    table_end = 8 + count*stride
    if not 1 <= count <= 64 or table_end > len(data):
        raise InvalidBinary("Invalid universal architecture table")
    result = []
    for i in range(count):
        if stride == 20:
            cpu, subtype, offset, size, align = struct.unpack_from(">5I", data, 8+i*stride)
        else:
            cpu, subtype, offset, size, align, _ = struct.unpack_from(">IIQQII", data, 8+i*stride)
        if align > 31 or offset < table_end or not size or offset+size > len(data):
            raise InvalidBinary("Architecture slice exceeds archive member")
        if offset % (1 << align):
            raise InvalidBinary("Architecture slice is misaligned")
        if any(offset < old["offset"]+old["size"] and old["offset"] < offset+size for old in result):
            raise InvalidBinary("Architecture slices overlap")
        result.append({"cpu": cpu, "subtype": subtype, "offset": offset, "size": size})
    return result


def repaired_framework(data: bytes) -> tuple[bytes, dict | None]:
    slices = fat_slices(data)
    normal = [s for s in slices if s["cpu"] == ARM64 and s["subtype"] == 0]
    variants = [s for s in slices if s["cpu"] == ARM64 and s["subtype"] & 0xFFFFFF == ARM64E]
    if len(normal) != 1 or not variants:
        return data, None
    selected = normal[0]
    content = data[selected["offset"]:selected["offset"]+selected["size"]]
    validation = macho(content)  # Never substitute an invalid fallback.
    if validation["cpu"] != ARM64 or validation["subtype"] != 0:
        raise InvalidBinary("Slice header disagrees with universal table")
    invalid = []
    for other in variants:
        try:
            macho(data[other["offset"]:other["offset"]+other["size"]])
        except InvalidBinary as error:
            invalid.append({"subtype": hex(other["subtype"]), "issue": str(error)})
    if not invalid:
        return data, None
    if len(invalid) != len(variants):
        raise InvalidBinary("Mixed valid and invalid arm64e slices; manual review required")
    return content, {"original_size": len(data), "output_size": len(content),
                     "original_sha256": sha(data), "selected_sha256": sha(content),
                     "discarded": invalid, "selected_validation": validation}


def repair_archive(source: Path, output: Path, expected_sha256: str | None = None) -> dict:
    if source.resolve() == output.resolve() or output.exists():
        raise ValueError("Output must be a new file, separate from the source")
    source_hash = file_sha(source)
    if expected_sha256 and source_hash != expected_sha256:
        raise ValueError("Input SHA-256 does not match the reviewed IPA")
    changes = []
    hashes = {}
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(dir=output.parent, prefix="ipa-repair-", suffix=".tmp", delete=False) as temp:
        temporary = Path(temp.name)
    try:
        with zipfile.ZipFile(source) as src, zipfile.ZipFile(temporary, "w", allowZip64=True) as dst:
            infos = src.infolist()
            if len(infos) > 50000 or len({i.filename for i in infos}) != len(infos):
                raise ValueError("Duplicate or excessive ZIP entries")
            if sum(i.file_size for i in infos) > 4*1024**3:
                raise ValueError("Unpacked size exceeds inspection limit")
            for info in infos:
                path = PurePosixPath(info.filename)
                if path.is_absolute() or ".." in path.parts or "\\" in info.filename:
                    raise ValueError("Unsafe ZIP member name")
                if info.file_size > 512*1024**2:
                    raise ValueError("Oversized ZIP member")
                content = src.read(info)
                if content[:4] in (FAT32, FAT64) and ".framework/" in info.filename:
                    content, change = repaired_framework(content)
                    if change:
                        changes.append({"member": info.filename, **change})
                hashes[info.filename] = sha(content)
                dst.writestr(copy.copy(info), content)
        if not changes:
            raise ValueError("No reviewed malformed arm64e slice found; no output produced")
        with zipfile.ZipFile(temporary) as check:
            if check.testzip() is not None:
                raise ValueError("Output ZIP CRC verification failed")
            if set(check.namelist()) != set(hashes):
                raise ValueError("Output member list changed unexpectedly")
            for name, expected in hashes.items():
                if sha(check.read(name)) != expected:
                    raise ValueError("Output member content mismatch")
        temporary.replace(output)
    finally:
        temporary.unlink(missing_ok=True)
    return {"source_sha256": source_hash, "output_sha256": file_sha(output),
            "output_size": output.stat().st_size, "members": len(hashes), "changes": changes,
            "zip_crc": "PASS", "all_member_hashes": "PASS",
            "unmodified_members": len(hashes)-len(changes),
            "signature": "Must be re-signed with all frameworks before device installation",
            "device_runtime": "NOT TESTED; user must test IPA without client first"}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--report", required=True, type=Path)
    args = parser.parse_args()
    if args.report.resolve() in (args.source.resolve(), args.output.resolve()):
        parser.error("Report must be separate from both source and output IPA")
    report = repair_archive(args.source, args.output, SOURCE_SHA256)
    args.report.write_text(json.dumps(report, indent=2)+"\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
