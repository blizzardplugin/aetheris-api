#!/usr/bin/env python3
"""Edit a COPY of a V2 support export. This does not create an importable save."""

import argparse
import hashlib
import json
from pathlib import Path
import sqlite3
import tempfile
import zipfile


ATTRIBUTES = (
    "finishing", "passing", "dribbling", "pace", "stamina", "composure", "iq",
    "shotPower", "ballControl", "strength", "positioning", "vision",
    "aggression", "flair", "teamPlay",
)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def encoded(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def connect(path, readonly=False):
    # Do not use immutable=1: journey.sqlite contains committed data in its WAL.
    db = sqlite3.connect(path.as_uri() + ("?mode=ro" if readonly else "?mode=rw"), uri=True)
    db.execute("PRAGMA foreign_keys=ON")
    db.execute("PRAGMA trusted_schema=OFF")
    if readonly:
        db.execute("PRAGMA query_only=ON")
    return db


def validate(db):
    require(db.execute("PRAGMA integrity_check").fetchall() == [("ok",)],
            "SQLite integrity check failed")
    require(not db.execute("PRAGMA foreign_key_check").fetchall(),
            "SQLite foreign key check failed")


def edit(source, output, report_path, overall):
    require(1 <= overall <= 100, "Overall must be between 1 and 100")
    require(not output.exists() and not report_path.exists(), "Output already exists")
    require(source.resolve() not in (output.resolve(), report_path.resolve()),
            "The original must not be overwritten")
    require(output.resolve() != report_path.resolve(), "Outputs must be separate files")
    original_hash = sha(source.read_bytes())

    with tempfile.TemporaryDirectory(prefix="striker-career-edit-") as tmp:
        root = Path(tmp)
        with zipfile.ZipFile(source) as archive:
            names = archive.namelist()
            require(len(names) == len(set(names)), "Duplicate ZIP members")
            require(sum(x.file_size for x in archive.infolist()) <= 256 * 1024 * 1024,
                    "Archive exceeds the supported inspection size")
            manifests = [n for n in names if n.endswith("/manifest.json")
                         and not n.startswith("__MACOSX/")]
            require(len(manifests) == 1, "Expected one career manifest")
            manifest_name = manifests[0]
            prefix = manifest_name[:-len("manifest.json")]
            manifest = json.loads(archive.read(manifest_name))
            require(manifest.get("format") == "strikersaga.v2.support-export"
                    and manifest.get("formatVersion") == 1
                    and manifest.get("restorable") is False,
                    "Only non-restorable V2 support exports are supported")
            missing = []
            for entry in manifest["files"]:
                name = prefix + entry["name"]
                if name not in names:
                    missing.append(entry["name"])
                    continue
                data = archive.read(name)
                require(len(data) == entry["bytes"] and sha(data) == entry["sha256"],
                        "Manifest checksum mismatch: " + entry["name"])
            require(not set(missing) - {"presentation/pack.zip"},
                    "Required database or metadata files are missing")
            for name in ("v2_state.sqlite", "journey.sqlite", "journey.sqlite-wal"):
                if prefix + name in names:
                    (root / name).write_bytes(archive.read(prefix + name))

            world = connect(root / "v2_state.sqlite")
            try:
                validate(world)
                rows = world.execute(
                    "SELECT player_id,attributes_json,attribute_sum,level "
                    "FROM career_journey_character"
                ).fetchall()
                require(len(rows) == 1, "Expected exactly one controlled V2 character")
                player_id, raw_attributes, old_sum, level = rows[0]
                old_attributes = json.loads(raw_attributes)
                require(set(old_attributes) == set(ATTRIBUTES) | {"overall"},
                        "Unknown character attribute model")
                require(old_sum == sum(old_attributes[k] for k in ATTRIBUTES),
                        "Source character attribute sum mismatch")
                profile = json.loads(world.execute(
                    "SELECT value FROM meta WHERE key='playerCharacter'"
                ).fetchone()[0])
                require(profile["playerId"] == player_id, "Controlled player identity mismatch")
                skills_row = world.execute(
                    "SELECT attributes_json FROM player_skills WHERE player_id=?", (player_id,)
                ).fetchone()
                require(skills_row is not None, "Missing current player skills")
                skills = json.loads(skills_row[0])
                require(skills and all(type(v) is int and 0 <= v <= 10000
                                       for v in skills.values()), "Unknown skill scale")
                # Every attribute is set to the same maximum. No intermediate
                # weighted skill conversion formula is guessed here.
                require(overall == 100, "Only the verified maximum-all-attributes edit is supported")
                attributes = {k: 100 for k in old_attributes}
                with world:
                    world.execute(
                        "UPDATE players SET quality=10000,potential=max(potential,10000),"
                        "revision=revision+1 WHERE id=?", (player_id,))
                    world.execute(
                        "UPDATE career_journey_character SET attributes_json=?,"
                        "attribute_sum=1500,revision=revision+1 WHERE player_id=?",
                        (encoded(attributes).decode(), player_id))
                    world.execute(
                        "UPDATE player_skills SET attributes_json=?,revision=revision+1 WHERE player_id=?",
                        (encoded({k: 10000 for k in skills}).decode(), player_id))
                    revision = json.loads(world.execute(
                        "SELECT value FROM meta WHERE key='careerRevision'"
                    ).fetchone()[0])
                    require(type(revision) is int, "Unknown career revision format")
                    world.execute("UPDATE meta SET value=? WHERE key='careerRevision'",
                                  (str(revision + 1),))
                validate(world)
            finally:
                world.close()

            # Backup reads committed WAL records, producing one standalone DB.
            # Never retain the old WAL beside a modified database.
            original_journey = connect(root / "journey.sqlite", readonly=True)
            journey = sqlite3.connect(root / "journey-consolidated.sqlite")
            try:
                validate(original_journey)
                original_journey.backup(journey)
            finally:
                original_journey.close()
            try:
                journey.execute("PRAGMA foreign_keys=ON")
                journey.execute("PRAGMA trusted_schema=OFF")
                journey.execute("PRAGMA journal_mode=DELETE")
                candidates = []
                for ns, key, value in journey.execute(
                    "SELECT namespace,key,value FROM save_entries "
                    "WHERE namespace='player_box' AND key LIKE '%:current_player'"
                ):
                    current = json.loads(value)
                    if (current.get("name") == profile["draft"]["name"]
                            and all(current.get("stats", {}).get(k) == old_attributes[k]
                                    for k in ATTRIBUTES)
                            and current.get("progression", {}).get("levelState", {}).get("level") == level):
                        candidates.append((ns, key, current))
                require(len(candidates) == 1,
                        "Cannot uniquely identify the matching journey character mirror")
                ns, key, current = candidates[0]
                for attribute in ATTRIBUTES:
                    current["stats"][attribute] = 100
                with journey:
                    journey.execute("UPDATE save_entries SET value=? WHERE namespace=? AND key=?",
                                    (encoded(current).decode(), ns, key))
                validate(journey)
            finally:
                journey.close()

            changes = {
                "v2_state.sqlite": (root / "v2_state.sqlite").read_bytes(),
                "journey.sqlite": (root / "journey-consolidated.sqlite").read_bytes(),
            }
            diagnostics = json.loads(archive.read(prefix + "diagnostics.json"))
            diagnostics["restorable"] = False
            diagnostics["incomplete"] = bool(missing)
            diagnostics["missing"] = missing
            changes["diagnostics.json"] = encoded(diagnostics)
            manifest["files"] = [e for e in manifest["files"] if e["name"] != "journey.sqlite-wal"]
            for entry in manifest["files"]:
                if entry["name"] in changes:
                    data = changes[entry["name"]]
                    entry.update(bytes=len(data), sha256=sha(data))
            changes["manifest.json"] = encoded(manifest)
            output.parent.mkdir(parents=True, exist_ok=True)
            report_path.parent.mkdir(parents=True, exist_ok=True)
            # Create exclusively; never replace a pre-existing archive.
            with output.open("xb") as dest:
                with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as result:
                    for info in archive.infolist():
                        if info.filename == prefix + "journey.sqlite-wal":
                            continue
                        relative = info.filename[len(prefix):] if info.filename.startswith(prefix) else None
                        result.writestr(info, changes[relative] if relative in changes
                                        else archive.read(info.filename))

        with zipfile.ZipFile(output) as result:
            require(result.testzip() is None, "Output ZIP CRC check failed")
            for entry in manifest["files"]:
                if entry["name"] not in missing:
                    data = result.read(prefix + entry["name"])
                    require(len(data) == entry["bytes"] and sha(data) == entry["sha256"],
                            "Output manifest validation failed")
        require(sha(source.read_bytes()) == original_hash, "Source changed during editing")
        report = {
            "format": "offline-v2-support-edit-report-v1",
            "source_sha256": original_hash,
            "output_sha256": sha(output.read_bytes()),
            "old_overall": old_attributes["overall"], "new_overall": 100,
            "individual_attributes": {k: 100 for k in ATTRIBUTES},
            "world_quality": 10000, "minimum_potential": 10000,
            "attribute_sum": 1500, "current_skill_values": 10000,
            "journey_mirrors_updated": 1, "committed_wal_consolidated": True,
            "sqlite_integrity_check": "ok", "foreign_key_check": "ok",
            "zip_crc_and_manifest_checks": "ok", "original_preserved": True,
            "restorable": False, "missing_original_files": missing,
            "game_import_tested": False,
            "limitation": "V2 support ZIP; app 1.2.55 has no V2 support-export importer. "
                          "Not an .sssave. No game-level integrity acceptance has been verified.",
        }
        with report_path.open("x", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=2)
            f.write("\n")
        return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--report", type=Path, required=True)
    args = parser.parse_args()
    report = edit(args.source, args.output, args.report, 100)
    print(json.dumps(report, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
