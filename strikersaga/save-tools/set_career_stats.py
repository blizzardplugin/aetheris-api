#!/usr/bin/env python3
"""Edit the profile counters in a validated legacy save, preserving its world."""

import argparse
from copy import deepcopy
import hashlib
import json
from pathlib import Path

from legacy_package import compact, decode, encode, require

LEVEL_CURVE_LIMIT = 200


def required_xp(level):
    # App 1.2.55/build 1026, PlayerLevelCurve.requiredXpForLevel @ 0x3d994:
    # clamp level to 1..200, truncate 75 * level**1.6, then double at level >= 10.
    # This bounds the XP curve, not necessarily every runtime's level counter.
    require(type(level) is int and 1 <= level <= LEVEL_CURVE_LIMIT, "Level outside reviewed XP curve")
    return int(75 * level ** 1.6) * (2 if level >= 10 else 1)


def edit_profile(payload, goals, level):
    require(type(goals) is int and 0 <= goals < 2**31, "Goals must be a nonnegative int32")
    xp = required_xp(level)
    result = deepcopy(payload)
    row = next(r for r in result["tables"]["save_entries"]
               if (r["namespace"], r["key"]) == ("player_box", "current_player"))
    player = json.loads(row["value"])
    old = {"careerGoals": player["careerGoals"], "seasonGoals": player["seasonGoals"],
           "levelState": deepcopy(player["progression"]["levelState"])}
    player["careerGoals"] = goals
    player["seasonGoals"] = goals
    state = player["progression"]["levelState"]
    state.update(level=level, levelXp=0, levelXpRequired=xp)
    row["value"] = compact(player)
    # Keep only the profile value changed: fixture scores, history, caches,
    # timestamps, money, skill points and weighted goal points remain identical.
    return result, old


def revise(source, output, report_path, goals, level):
    paths = [source.resolve(), output.resolve(), report_path.resolve()]
    require(len(set(paths)) == 3, "Input/output/report paths must differ")
    require(not output.exists() and not report_path.exists(), "Output already exists")
    original = source.read_bytes()
    payload = decode(original)
    result, old = edit_profile(payload, goals, level)
    data = encode(result)
    require(decode(data) == result, "Edited package failed validation/round trip")
    changed = []
    for table, rows in payload["tables"].items():
        require(len(rows) == len(result["tables"][table]), "Row count changed")
        for before, after in zip(rows, result["tables"][table]):
            if before != after:
                require(table == "save_entries" and before["namespace"] == "player_box"
                        and before["key"] == "current_player", "Unexpected changed row")
                changed.append([table, before["namespace"], before["key"]])
    require(len(changed) == 1, "Expected one profile row change")
    require(source.read_bytes() == original, "Source changed during editing")
    report = {
        "status": "profile-counters-edited-awaiting-device-test",
        "source_sha256": hashlib.sha256(original).hexdigest(),
        "output_sha256": hashlib.sha256(data).hexdigest(),
        "output_bytes": len(data), "before": old,
        "after": {"careerGoals": goals, "seasonGoals": goals, "level": level,
                  "levelXp": 0, "levelXpRequired": required_xp(level)},
        "changed_rows": changed,
        "world_chunks_and_results_identical": True,
        "base_revision_2_opening_confirmed_by_user": True,
        "this_revision_iphone_tested": False,
        "level_evidence": {
            "app_version": "1.2.55/build 1026",
            "app_sha256": "e0b43de7bbfd0ba505ec43a8cd2a13802d477d2cabe368e6975f18af889d3638",
            "curve_address": "0x3d994", "curve_input_limit": LEVEL_CURVE_LIMIT,
            "formula": "truncate(75 * clamp(level, 1, 200)^1.6) * (level >= 10 ? 2 : 1)",
            "scope": "XP curve reference limit; not proof of an absolute level cap in every runtime",
        },
        "preserved": ["original source", "overall and attributes", "world and fixture results",
                      "match history", "weighted careerGoalPoints", "money", "skill points",
                      "skill unlocks and milestone claims", "cached historical summaries"],
        "limitations": [
            "Counters are edited; historical match scores are not rewritten to total 3000 goals",
            "The game may recompute counters or cached summaries during play; device test required",
            "This uses the revision 2 snapshot, not any subsequent progress on the iPhone",
        ],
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
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--report", type=Path, required=True)
    parser.add_argument("--goals", type=int, required=True, help="Career and season counters")
    parser.add_argument("--level", type=int, default=LEVEL_CURVE_LIMIT)
    args = parser.parse_args()
    print(json.dumps(revise(args.source, args.output, args.report, args.goals, args.level), indent=2))


if __name__ == "__main__":
    main()
