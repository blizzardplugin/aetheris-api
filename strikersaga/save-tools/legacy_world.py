#!/usr/bin/env python3
"""Project recoverable V2 domestic worlds into the legacy reader's row format."""

import argparse
from collections import defaultdict
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import sqlite3
import tempfile
import zipfile

from legacy_package import compact, decode, encode, require, validate_projection

ASSOCIATIONS = {
    "arg": "Argentina", "bra": "Brazil", "chi": "Chile", "col": "Colombia",
    "eng": "England", "esp": "Spain", "fra": "France", "ger": "Germany",
    "ita": "Italy", "mex": "Mexico", "ned": "Netherlands", "por": "Portugal",
    "usa": "USA",
}


def row_value(payload, key):
    rows = [r for r in payload["tables"]["save_entries"] if r["namespace"] == "league_box" and r["key"] == key]
    require(len(rows) == 1, "Missing or duplicated league key: " + key)
    return json.loads(rows[0]["value"])


def unpack_world(payload):
    """Reconstruct chunked records just as SQLite group_concat(value, '') does."""
    records = defaultdict(dict)
    for row in payload["tables"]["large_json_chunks"]:
        require(row["collection"] == "world_leagues" and row["slot_index"] == 0, "Unexpected chunk collection")
        group = records[row["record_index"]]
        require(row["chunk_index"] not in group, "Duplicate chunk")
        group[row["chunk_index"]] = row["value"]
    require(sorted(records) == list(range(len(records))), "Non-contiguous world records")
    world = []
    for i in range(len(records)):
        chunks = records[i]
        require(sorted(chunks) == list(range(len(chunks))), "Missing world chunk")
        world.append(json.loads("".join(chunks[j] for j in range(len(chunks)))))
    return world


def validate_world_payload(payload):
    require(payload["metadata"].get("worldProjection") == "v2-domestic-flat-v1", "Unknown world projection")
    world = unpack_world(payload)
    require(bool(world), "Established career has no world leagues")
    manifest = row_value(payload, "world_manifest_v1")
    require(manifest == {"version": 1, "ids": [l["id"] for l in world]}, "World manifest membership mismatch")
    ids, all_teams = set(), set()
    for league in world:
        require(type(league) is dict and type(league.get("id")) is str and league["id"] not in ids, "Invalid competition identity")
        ids.add(league["id"])
        require(type(league.get("competitionSchemaVersion")) is int and league["competitionSchemaVersion"] == 1
                and league.get("competitionKind") == "domesticLeague", "Unsupported legacy competition kind/version")
        require(all(type(league.get(k)) is str and league[k] for k in ("name", "country", "seasonLabel")), "Missing league text")
        require(type(league.get("tier")) is int and league["tier"] >= 1, "Invalid league tier")
        teams = league.get("teams")
        require(type(teams) is list and len(teams) >= 2, "Insufficient domestic clubs")
        team_ids = {t["id"] for t in teams}
        require(len(team_ids) == len(teams) and not team_ids & all_teams, "Duplicate domestic club membership")
        all_teams |= team_ids
        for team in teams:
            require(type(team["id"]) is str and team["leagueId"] == league["id"], "Club league reference mismatch")
            require(type(team["name"]) is str and bool(team["name"]), "Club name absent")
            require(type(team["quality"]) is int and 1 <= team["quality"] <= 100, "Invalid club quality")
            require(type(team["colors"]) is list and all(type(c) is str for c in team["colors"]), "Invalid club colors")
        weeks = league.get("fixtures")
        require(type(weeks) is list and bool(weeks), "World schedule absent")
        require([w["weekNumber"] for w in weeks] == list(range(1, len(weeks) + 1)), "Invalid week sequence")
        require(type(league["currentWeek"]) is int and 1 <= league["currentWeek"] <= len(weeks) + 1, "Invalid current week")
        derived = {tid: dict(played=0, won=0, drawn=0, lost=0, goalsFor=0, goalsAgainst=0, points=0) for tid in team_ids}
        for week in weeks:
            require(type(week["calendarVersion"]) is int and week["calendarVersion"] == 2, "Unsupported week calendar version")
            seen = set()
            for fixture in week["fixtures"]:
                home, away = fixture["homeTeamId"], fixture["awayTeamId"]
                require(home in team_ids and away in team_ids and home != away, "Fixture references absent club")
                require(home not in seen and away not in seen, "Club scheduled twice in a legacy round")
                seen.update((home, away))
                result = fixture["result"]
                if result is not None:
                    require(all(type(result[k]) is int and result[k] >= 0 for k in ("homeGoals", "awayGoals", "playerGoals", "playerAssists")), "Invalid fixture scores")
                    update_table(derived, home, away, result["homeGoals"], result["awayGoals"])
        for team in teams:
            require(all(team[k] == v for k, v in derived[team["id"]].items()), "Table does not match preserved match results")
    player = json.loads(next(r["value"] for r in payload["tables"]["save_entries"] if r["namespace"] == "player_box" and r["key"] == "current_player"))
    owned = [l for l in world if any(t["id"] == player["teamId"] for t in l["teams"])]
    require(len(owned) == 1, "Player must belong to exactly one domestic league")
    selected = owned[0]
    require(row_value(payload, "playerLeagueId") == selected["id"], "Selected league identity mismatch")
    require(row_value(payload, "fixtures") == selected["fixtures"], "Selected schedule differs from world schedule")
    teams = row_value(payload, "teams")
    require({t["id"] for t in teams} == {t["id"] for t in selected["teams"]}, "Selected team list differs from world")
    require(row_value(payload, "currentWeek") == selected["currentWeek"], "Selected week differs from world")
    return world


def update_table(stats, home, away, hg, ag):
    for tid, gf, ga in ((home, hg, ag), (away, ag, hg)):
        s = stats[tid]
        s["played"] += 1
        s["goalsFor"] += gf
        s["goalsAgainst"] += ga
        if gf > ga:
            s["won"] += 1
            s["points"] += 3
        elif gf == ga:
            s["drawn"] += 1
            s["points"] += 1
        else:
            s["lost"] += 1


def project_world(db, active, player):
    meta = dict(db.execute("SELECT key,value FROM meta"))
    scope = json.loads(meta["careerWorldScope"])["plan"]
    bindings = [b for b in scope["editionBindings"] if b["kind"] == "domesticLeague"]
    clubs = {r["id"]: dict(r) for r in db.execute("SELECT * FROM clubs")}
    editions = {r["id"]: dict(r) for r in db.execute("SELECT * FROM editions")}
    members = {b["editionId"]: {r[0] for r in db.execute("SELECT club_id FROM memberships WHERE edition_id=?", (b["editionId"],))} for b in bindings}
    for b in bindings:
        require(b["editionId"] in editions and len(members[b["editionId"]]) >= 2, "Missing domestic edition/members")
        require(members[b["editionId"]] <= clubs.keys(), "Domestic edition contains non-club side")
    # V1 requires one domestic membership per club. Flatten paired Apertura /
    # Clausura editions with overlapping memberships, keeping their fixtures.
    groups = []
    for b in bindings:
        group = [b]
        overlap = [g for g in groups if any(members[x["editionId"]] & members[b["editionId"]] for x in g)]
        for old in overlap:
            require(all(x["associationKey"] == b["associationKey"] and x["tier"] == b["tier"] for x in old), "Overlapping leagues have incompatible tiers/associations")
            group.extend(old)
            groups.remove(old)
        groups.append(group)
    quality = {r[0]: max(1, min(100, round(r[1] / 100))) for r in db.execute("SELECT club_id,avg(quality) FROM players WHERE club_id IS NOT NULL AND eligible=1 GROUP BY club_id")}
    reputation = dict(db.execute("SELECT club_id,reputation FROM economy_reputation"))
    now = int(json.loads(meta["clock"]))
    controlled = db.execute("SELECT player_id FROM career_journey_character").fetchone()[0]
    contrib = {r["fixture_id"]: dict(r) for r in db.execute("SELECT * FROM contributions WHERE player_id=?", (controlled,))}
    world, ledger, merge_report = [], [], []
    for group in sorted(groups, key=lambda g: min(x["editionId"] for x in g)):
        group.sort(key=lambda b: b["editionId"])
        primary = group[0]
        edition_ids = [b["editionId"] for b in group]
        league_id = primary["definitionId"]
        cids = set.union(*(members[e] for e in edition_ids))
        teams = []
        for cid in sorted(cids):
            club = clubs[cid]
            name = active["cardNames"].get(str(cid), club["name"])
            teams.append({"id": f"v2:club:{cid}", "name": name, "shortName": name[:12],
                          "colors": ["#203955", "#FFFFFF"], "leagueId": league_id,
                          "quality": quality.get(cid, 50), "budget": 0,
                          "played": 0, "won": 0, "drawn": 0, "lost": 0,
                          "goalsFor": 0, "goalsAgainst": 0, "points": 0,
                          "trophies": [], "history": [], "defenseStrength": quality.get(cid, 50),
                          "goalkeeperStrength": quality.get(cid, 50), "logoUrl": ""})
        stats = {t["id"]: {k: 0 for k in ("played", "won", "drawn", "lost", "goalsFor", "goalsAgainst", "points")} for t in teams}
        placeholders = ",".join("?" for _ in edition_ids)
        source = list(db.execute("SELECT f.*,r.home_goals,r.away_goals FROM fixtures f LEFT JOIN results r ON r.fixture_id=f.id WHERE f.edition_id IN (" + placeholders + ") ORDER BY f.due_at,f.edition_id,f.id", edition_ids))
        require(bool(source), "Domestic league has no materialized schedule")
        rounds = []
        last_date = None
        for f in source:
            require(f["home_id"] in cids and f["away_id"] in cids, "Fixture references club outside edition membership")
            home, away = f"v2:club:{f['home_id']}", f"v2:club:{f['away_id']}"
            day = f["due_at"] // 86400
            # Split dates with repeated clubs into separate legacy rounds.
            if not rounds or day != last_date or any(home in (x["homeTeamId"], x["awayTeamId"]) or away in (x["homeTeamId"], x["awayTeamId"]) for x in rounds[-1]["fixtures"]):
                rounds.append({"weekNumber": len(rounds) + 1, "calendarVersion": 2, "fixtures": []})
                last_date = day
            result = None
            if f["status"] == "completed":
                require(f["home_goals"] is not None and f["away_goals"] is not None, "Completed fixture has no result")
                contribution = contrib.get(f["id"])
                result = {"homeGoals": f["home_goals"], "awayGoals": f["away_goals"],
                          "playerGoals": contribution["goals"] if contribution else 0,
                          "playerAssists": contribution["assists"] if contribution else 0,
                          "playerRating": contribution["rating"] / 1000 if contribution else 0.0}
                update_table(stats, home, away, result["homeGoals"], result["awayGoals"])
            else:
                require(f["status"] == "scheduled" and f["home_goals"] is None, "Unknown fixture status")
            rounds[-1]["fixtures"].append({"homeTeamId": home, "awayTeamId": away, "result": result, "matchDetail": None})
            ledger.append({"source_fixture": f["id"], "league": league_id, "week": len(rounds), "completed": result is not None})
        for team in teams:
            team.update(stats[team["id"]])
        unplayed = [w["weekNumber"] for w in rounds if any(f["result"] is None for f in w["fixtures"])]
        current_week = min(unplayed) if unplayed else len(rounds) + 1
        labels = list(dict.fromkeys(editions[e]["season"] for e in edition_ids))
        year_match = re.search(r"\d{4}", labels[0])
        require(year_match is not None, "Missing season year")
        year = int(year_match[0])
        country = ASSOCIATIONS.get(primary["associationKey"].split(":")[-1])
        require(country is not None, "Unknown association country")
        names = [active["cardCompetitions"].get(b["definitionId"], b["definitionId"]) for b in group]
        world.append({"id": league_id, "competitionSchemaVersion": 1, "competitionKind": "domesticLeague",
                      "name": " / ".join(dict.fromkeys(names)), "country": country, "tier": primary["tier"],
                      "reputation": max(1, min(100, round(sum(reputation.get(c, 5000) for c in cids) / len(cids) / 100))),
                      "teams": teams, "currentWeek": current_week, "fixtures": rounds,
                      "seasonStartYear": year, "seasonLabel": " / ".join(labels),
                      "seasonNumber": max(editions[e]["cycle_index"] for e in edition_ids) + 1})
        if len(group) > 1:
            merge_report.append({"source_editions": edition_ids, "legacy_league": league_id})
    selected = [l for l in world if any(t["id"] == player["teamId"] for t in l["teams"])]
    require(len(selected) == 1, "Player club does not resolve to a single projected league")
    return world, selected[0], now, ledger, merge_report, len(bindings)


def revise(base_path, support_path, output, report_path):
    require(not output.exists() and not report_path.exists(), "Output exists")
    require(len({base_path.resolve(), support_path.resolve(), output.resolve(), report_path.resolve()}) == 4, "Paths must differ")
    inputs = {str(p): hashlib.sha256(p.read_bytes()).hexdigest() for p in (base_path, support_path)}
    payload = decode(base_path.read_bytes())
    require(not payload["tables"]["large_json_chunks"], "Expected original journey-only package")
    player = json.loads(next(r["value"] for r in payload["tables"]["save_entries"] if r["namespace"] == "player_box" and r["key"] == "current_player"))
    with tempfile.TemporaryDirectory(prefix="striker-world-projection-") as tmp:
        root = Path(tmp)
        with zipfile.ZipFile(support_path) as archive:
            names = archive.namelist()
            require(len(names) == len(set(names)), "Duplicate support ZIP entries")
            manifests = [n for n in names if n.endswith("/manifest.json") and not n.startswith("__MACOSX/")]
            require(len(manifests) == 1, "Ambiguous source manifest")
            manifest = json.loads(archive.read(manifests[0]))
            require(manifest.get("format") == "strikersaga.v2.support-export", "Unknown source format")
            prefix = manifests[0][:-len("manifest.json")]
            needed = ("v2_state.sqlite", "presentation/active.json")
            for name in needed:
                info = archive.getinfo(prefix + name)
                require(info.file_size <= 128 * 1024**2, "Oversized source")
                data = archive.read(info)
                entry = next(e for e in manifest["files"] if e["name"] == name)
                require(len(data) == entry["bytes"] and hashlib.sha256(data).hexdigest() == entry["sha256"], "Source checksum mismatch")
                (root / Path(name).name).write_bytes(data)
        db = sqlite3.connect((root / "v2_state.sqlite").as_uri() + "?mode=ro", uri=True)
        db.row_factory = sqlite3.Row
        try:
            db.execute("PRAGMA query_only=ON")
            db.execute("PRAGMA trusted_schema=OFF")
            require(db.execute("PRAGMA integrity_check").fetchone()[0] == "ok", "World SQLite integrity failure")
            require(not db.execute("PRAGMA foreign_key_check").fetchall(), "World foreign key failure")
            world, selected, now, ledger, merged, source_leagues = project_world(db, json.loads((root / "active.json").read_text()), player)
        finally:
            db.close()
    updated = now * 1000
    date = datetime.fromtimestamp(now, timezone.utc)
    values = {"world_manifest_v1": {"version": 1, "ids": [l["id"] for l in world]},
              "teams": [dict(t, teamQuality=t["quality"], lastResults=[]) for t in selected["teams"]],
              "fixtures": selected["fixtures"], "season": selected["seasonNumber"],
              "currentWeek": selected["currentWeek"], "seasonStartYear": selected["seasonStartYear"],
              "calendarDay": date.day, "calendarMonth": date.month, "calendarYear": date.year,
              "playerLeagueId": selected["id"], "playerLeagueName": selected["name"]}
    entries = payload["tables"]["save_entries"]
    require(not any(r["namespace"] == "league_box" and r["key"] in values for r in entries), "Refusing to replace existing league state")
    for key, value in values.items():
        text = compact(value)
        require(len(text.encode("utf-8")) <= 65536, "Selected inline league state exceeds reviewed cell limit")
        entries.append({"namespace": "league_box", "key": key, "value": text, "updated_at": updated})
    for index, league in enumerate(world):
        text = compact(league)
        for ci, start in enumerate(range(0, len(text), 4096)):
            payload["tables"]["large_json_chunks"].append({"slot_index": 0, "collection": "world_leagues", "record_index": index,
                "chunk_index": ci, "value": text[start:start + 4096], "updated_at": updated})
    payload["metadata"]["worldProjection"] = "v2-domestic-flat-v1"
    validate_projection(payload)
    data = encode(payload)
    require(decode(data) == payload, "Revised package round-trip mismatch")
    for name, digest in inputs.items():
        require(hashlib.sha256(Path(name).read_bytes()).hexdigest() == digest, "Source changed")
    report = {"status": "revised-experimental-legacy-domestic-world", "previous_device_result": "Profile import and overall 100 confirmed by user; career opening failed",
              "fix": "Populate missing world records, membership manifest, selected league state and schedule",
              "input_sha256": inputs, "output_sha256": hashlib.sha256(data).hexdigest(), "output_bytes": len(data),
              "source_domestic_editions": source_leagues, "projected_domestic_leagues": len(world),
              "clubs": sum(len(l["teams"]) for l in world), "fixtures_preserved": len(ledger),
              "completed_results_preserved": sum(r["completed"] for r in ledger), "merged_split_season_editions": merged,
              "chunk_rows": len(payload["tables"]["large_json_chunks"]), "original_journey_rows_preserved": len(entries) - len(values),
              "originals_preserved": True, "all_15_attributes": 100, "world_references_manifest_and_tables": "verified",
              "iphone_import_tested": False, "iphone_career_open_tested": False, "full_v2_restore": False,
              "limitations": ["Domestic staged competitions are flattened; V1 scheduling rules differ from V2 dates",
                              "Cups, national competitions, V2 engine jobs, exact NPC rosters, finances and assets are not restored",
                              "Club strengths use roster averages; legacy budget defaults to zero and colors are neutral",
                              "Career opening and subsequent gameplay still need validation on the iPhone"]}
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
    p.add_argument("base", type=Path)
    p.add_argument("support", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--report", type=Path, required=True)
    a = p.parse_args()
    print(json.dumps(revise(a.base, a.support, a.output, a.report), indent=2, ensure_ascii=False))


if __name__ == "__main__":
    main()
