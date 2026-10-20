#!/usr/bin/env python3
"""Experimental journey projection to .sssave; this is not a V2 world restore."""

import argparse
import base64
from datetime import datetime, timezone
import gzip
import hashlib
import json
from pathlib import Path
import re
import sqlite3
import tempfile
import zipfile

FORMAT = "striker-saga-career"
VERSION = 3
MAX_COMPRESSED = 128 * 1024 * 1024
MAX_DECOMPRESSED = 640 * 1024 * 1024
# Recovered from CareerSavePackage.validate's constant map in app 1.2.55.
SCHEMA = {
    "save_entries": {"namespace": "s", "key": "s", "value": "s", "updated_at": "i"},
    "world_player_chunks": {"slot_index": "i", "chunk_index": "i", "value": "b", "updated_at": "i"},
    "world_player_deltas": {"slot_index": "i", "player_id": "s", "patch": "s", "updated_at": "i"},
    "large_json_chunks": {"slot_index": "i", "collection": "s", "record_index": "i", "chunk_index": "i", "value": "s", "updated_at": "i"},
    "match_commit_snapshots": {"transaction_id": "s", "slot_index": "i", "namespace": "s", "key": "s", "value": "b", "updated_at": "i"},
    "match_commit_large_json_chunks": {"transaction_id": "s", "slot_index": "i", "collection": "s", "record_index": "i", "chunk_index": "i", "value": "s", "updated_at": "i"},
}
ATTRIBUTES = ("finishing", "passing", "dribbling", "pace", "stamina", "composure", "iq",
              "shotPower", "ballControl", "strength", "positioning", "vision", "aggression", "flair", "teamPlay")


def compact(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":"), allow_nan=False)


def require(condition, message):
    if not condition:
        raise ValueError(message)


def allowed_entry(namespace, key):
    if key.startswith("save_slot_"):
        return False
    if namespace in {"player_box", "league_box", "life_box"}:
        return True
    if namespace == "_meta":
        return key in {"pending_match_result_v1", "match_commit_journal_v1"} or key.startswith("match_result_receipt:")
    if namespace == "settings_box":
        return key in {"is_onboarded", "save_version", "world_league_system_version", "legacy_homeland_repaired"} or key.startswith("discovery_")
    return False


def validate_projection(payload):
    """Check recovered structural rules for this deliberately restricted projection.

    This is a Python check, not execution of the game's Dart validator.
    Pending transactions and unknown world projections are rejected. The
    reviewed domestic-world projection has a separate semantic validator.
    """
    require(type(payload) is dict and set(payload) == {"metadata", "tables"}, "Invalid payload")
    tables = payload["tables"]
    require(type(payload["metadata"]) is dict, "Invalid metadata")
    require(type(tables) is dict and set(tables) == set(SCHEMA), "Expected exactly six tables")
    for table, columns in SCHEMA.items():
        require(type(tables[table]) is list, "Invalid table row list")
        for row in tables[table]:
            require(type(row) is dict and set(row) == set(columns), "Invalid row columns: " + table)
            for key, kind in columns.items():
                value = row[key]
                if kind == "s":
                    require(type(value) is str, "Expected string: " + table + "." + key)
                elif kind == "i":
                    require(type(value) is int and -(2**63) <= value < 2**63, "Expected int64")
                else:
                    require(type(value) is dict and set(value) == {"base64"}
                            and type(value["base64"]) is str, "Invalid binary value")
                    base64.b64decode(value["base64"], validate=True)
            if "slot_index" in row:
                require(row["slot_index"] == 0, "Export slot indices must be normalized to zero")
            for index in ("chunk_index", "record_index"):
                if index in row:
                    require(row[index] >= 0, "Negative chunk/record index")
            if table == "save_entries":
                require(allowed_entry(row["namespace"], row["key"]), "Disallowed save entry")
    # The current backup has no packed legacy world or pending transactions.
    require(all(not tables[t] for t in SCHEMA if t not in {"save_entries", "large_json_chunks"}),
            "Packed player pools or pending snapshots require separate validation")
    keys = [(r["namespace"], r["key"]) for r in tables["save_entries"]]
    require(len(keys) == len(set(keys)), "Duplicate logical save entry")
    players = [r for r in tables["save_entries"] if (r["namespace"], r["key"]) == ("player_box", "current_player")]
    require(len(players) == 1, "Expected exactly one player profile")
    player = json.loads(players[0]["value"])
    require(type(player) is dict and type(player.get("id")) is str and bool(player["id"]), "Missing player identity")
    require(type(player.get("name")) is str and bool(player["name"].strip()), "Missing player name")
    require(all(player.get("stats", {}).get(k) == 100 for k in ATTRIBUTES), "Expected all 15 attributes at 100")
    require(not any(ns == "_meta" and k in {"pending_match_result_v1", "match_commit_journal_v1"} for ns, k in keys),
            "Pending transaction migration has not been implemented")
    require(not any(ns == "league_box" and k in {"career_definition_v1", "career_definition_receipt_v1", "world_leagues"} for ns, k in keys),
            "Legacy world/definition migration needs separate validation")
    require(payload["metadata"].get("careerDefinitionPresent") is False, "Unexpected legacy definition metadata")
    for row in tables["save_entries"]:
        if row["namespace"] == "settings_box" and row["key"] in {"save_version", "world_league_system_version"}:
            v = json.loads(row["value"])
            require(type(v) is int and 0 <= v <= 2,
                    "Unsupported legacy storage version")
    if tables["large_json_chunks"]:
        from legacy_world import validate_world_payload
        validate_world_payload(payload)
    return player


def encode(payload):
    text = compact(payload)
    envelope = {"format": FORMAT, "version": VERSION,
                "sha256": hashlib.sha256(text.encode()).hexdigest(), "payload": text}
    data = gzip.compress(compact(envelope).encode(), mtime=0)
    require(len(data) <= MAX_COMPRESSED, "Package exceeds compressed limit")
    return data


def decode(data):
    require(len(data) <= MAX_COMPRESSED, "Package exceeds compressed limit")
    # Bound decompression before JSON decoding, including concatenated gzip members.
    import io
    with gzip.GzipFile(fileobj=io.BytesIO(data)) as f:
        unpacked = f.read(MAX_DECOMPRESSED + 1)
    require(len(unpacked) <= MAX_DECOMPRESSED, "Package exceeds decompressed limit")
    envelope = json.loads(unpacked)
    require(type(envelope) is dict and envelope.get("format") == FORMAT
            and type(envelope.get("version")) is int and envelope["version"] in (1, 2, 3), "Invalid package envelope")
    text = envelope.get("payload")
    require(type(text) is str and hashlib.sha256(text.encode()).hexdigest() == envelope.get("sha256"), "Payload checksum mismatch")
    payload = json.loads(text)
    validate_projection(payload)
    return payload


def convert(source, output, report_path):
    require(not output.exists() and not report_path.exists(), "Output already exists")
    require(len({source.resolve(), output.resolve(), report_path.resolve()}) == 3, "Paths must be different")
    source_hash = hashlib.sha256(source.read_bytes()).hexdigest()
    with tempfile.TemporaryDirectory(prefix="striker-legacy-projection-") as tmp:
        root = Path(tmp)
        with zipfile.ZipFile(source) as archive:
            names = archive.namelist()
            require(len(names) == len(set(names)), "Duplicate archive entries")
            require(sum(x.file_size for x in archive.infolist()) <= 256 * 1024**2, "Archive too large")
            manifests = [n for n in names if n.endswith("/manifest.json") and not n.startswith("__MACOSX/")]
            require(len(manifests) == 1, "Ambiguous career manifest")
            manifest_name = manifests[0]
            prefix = manifest_name[:-len("manifest.json")]
            manifest = json.loads(archive.read(manifest_name))
            require(manifest.get("format") == "strikersaga.v2.support-export", "Expected V2 support export")
            missing = []
            for entry in manifest["files"]:
                if prefix + entry["name"] not in names:
                    missing.append(entry["name"])
                    continue
                value = archive.read(prefix + entry["name"])
                require(len(value) == entry["bytes"] and hashlib.sha256(value).hexdigest() == entry["sha256"], "Source manifest checksum mismatch")
            require(not set(missing) - {"presentation/pack.zip"}, "Required source files missing")
            diagnostics = json.loads(archive.read(prefix + "diagnostics.json"))
            for name in ("journey.sqlite", "journey.sqlite-wal"):
                if prefix + name in names:
                    (root / name).write_bytes(archive.read(prefix + name))
        db = sqlite3.connect((root / "journey.sqlite").as_uri() + "?mode=ro", uri=True)
        db.row_factory = sqlite3.Row
        try:
            db.execute("PRAGMA query_only=ON")
            db.execute("PRAGMA trusted_schema=OFF")
            require(tuple(db.execute("PRAGMA integrity_check").fetchone()) == ("ok",), "Source SQLite integrity error")
            current = db.execute("SELECT key FROM save_entries WHERE namespace='player_box' AND key LIKE '%:current_player'").fetchall()
            require(len(current) == 1, "Ambiguous player profile")
            match = re.fullmatch(r"save_slot_(\d+):current_player", current[0][0])
            require(match is not None, "Unknown bound slot key")
            bound_prefix = "save_slot_" + match[1] + ":"
            tables = {t: [] for t in SCHEMA}
            excluded = 0
            for row in db.execute("SELECT namespace,key,value,updated_at FROM save_entries ORDER BY namespace,key"):
                row = dict(row)
                if not row["key"].startswith(bound_prefix):
                    excluded += 1
                    continue
                row["key"] = row["key"][len(bound_prefix):]
                require(allowed_entry(row["namespace"], row["key"]), "Unmapped entry; refusing silent data loss")
                tables["save_entries"].append(row)
            for table in SCHEMA:
                if table != "save_entries":
                    require(db.execute('SELECT count(*) FROM "' + table + '"').fetchone()[0] == 0,
                            "Packed world or pending snapshots require a separate converter")
        finally:
            db.close()
    # Preserve the source storage versions: never lower them to bypass validation.
    payload = {"metadata": {
        "createdAt": datetime.now(timezone.utc).isoformat(),
        "appVersion": diagnostics["appVersion"], "sourceSlot": manifest["sourceSlot"],
        "careerDefinitionPresent": False,
    }, "tables": tables}
    validate_projection(payload)
    data = encode(payload)
    require(decode(data) == payload, "Codec round-trip failed")
    require(hashlib.sha256(source.read_bytes()).hexdigest() == source_hash, "Original changed")
    report = {
        "status": "experimental-journey-only-projection", "format": FORMAT, "version": VERSION,
        "source_sha256": source_hash, "output_sha256": hashlib.sha256(data).hexdigest(),
        "output_bytes": len(data), "envelope_gzip_json_sha256": "verified",
        "python_structural_checks": "passed", "original_dart_validator_executed": False,
        "rows_per_table": {k: len(v) for k, v in tables.items()},
        "other_slot_rows_excluded": excluded, "all_15_attributes": 100,
        "source_storage_versions_preserved": True, "original_preserved": True,
        "game_import_tested": False, "gameplay_tested": False,
        "full_v2_world_restored": False, "source_missing_files": missing,
        "unresolved": ["v2_state.sqlite is not represented by the legacy six-table format",
                       "The player retains a V2 club reference; legacy world compatibility is unverified",
                       "No iPhone import or career-open test has been performed"],
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    report_path.parent.mkdir(parents=True, exist_ok=True)
    with output.open("xb") as f:
        f.write(data)
    with report_path.open("x", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=2)
        f.write("\n")
    return report


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("source", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--report", type=Path, required=True)
    args = p.parse_args()
    print(json.dumps(convert(args.source, args.output, args.report), ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
