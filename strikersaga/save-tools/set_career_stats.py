#!/usr/bin/env python3
"""Edit the profile counters in a validated legacy save, preserving its world."""

import argparse
from copy import deepcopy
import hashlib
import json
import math
from pathlib import Path

from legacy_package import compact, decode, encode, require

LEVEL_CURVE_LIMIT = 200
EDITOR_INT_LIMIT = 2**31 - 1


def counter(value, label):
    require(type(value) is int and 0 <= value <= EDITOR_INT_LIMIT,
            label + " must be a nonnegative int32")
    return value


def profile_summary(player):
    fields = ("careerGoals", "seasonGoals", "careerGoalPoints", "careerAssists",
              "seasonAssists", "careerMatches", "seasonMatches", "seasonDifficulty")
    summary = {key: deepcopy(player.get(key)) for key in fields}
    summary["levelState"] = deepcopy(player["progression"]["levelState"])
    summary["skillPoints"] = player["progression"]["skillPoints"]
    return summary


def required_xp(level):
    # App 1.2.55/build 1026, PlayerLevelCurve.requiredXpForLevel @ 0x3d994:
    # clamp level to 1..200, truncate 75 * level**1.6, then double at level >= 10.
    # This bounds the XP curve, not necessarily every runtime's level counter.
    require(type(level) is int and 1 <= level <= LEVEL_CURVE_LIMIT, "Level outside reviewed XP curve")
    return int(75 * level ** 1.6) * (2 if level >= 10 else 1)


def edit_profile(payload, goals, level, *, assists=None, matches=None,
                 skill_points=None, goal_points=None):
    counter(goals, "Goals")
    xp = required_xp(level)
    result = deepcopy(payload)
    row = next(r for r in result["tables"]["save_entries"]
               if (r["namespace"], r["key"]) == ("player_box", "current_player"))
    player = json.loads(row["value"])
    old = profile_summary(player)
    player["careerGoals"] = goals
    player["seasonGoals"] = goals
    state = player["progression"]["levelState"]
    state.update(level=level, levelXp=0, levelXpRequired=xp)
    if assists is not None:
        player["careerAssists"] = player["seasonAssists"] = counter(assists, "Assists")
    if matches is not None:
        counter(matches, "Matches")
        require(matches >= player["careerMVPs"] and matches >= player["seasonMVPs"],
                "Match count cannot be lower than existing MVP count")
        # The reviewed source has one difficulty throughout its current season.
        # Refuse to invent a split when editing another save with mixed modes.
        distribution = player.get("seasonDifficulty")
        require(type(distribution) is dict and len(distribution) == 1,
                "Mixed/unknown season difficulty needs an explicit match distribution")
        difficulty = next(iter(distribution))
        player["seasonDifficulty"] = {difficulty: matches}
        player["careerMatches"] = player["seasonMatches"] = matches
    if skill_points is not None:
        player["progression"]["skillPoints"] = counter(skill_points, "Skill points")
    if goal_points is not None:
        require(type(goal_points) in (int, float) and math.isfinite(goal_points)
                and 0 <= goal_points <= EDITOR_INT_LIMIT, "Invalid weighted goal points")
        player["careerGoalPoints"] = float(goal_points)
    row["value"] = compact(player)
    # Ranking points are a separate local field, explicitly opt-in. Editing
    # this profile does not prove server acceptance or create completed matches.
    return result, old


def revise(source, output, report_path, goals, level, **options):
    paths = [source.resolve(), output.resolve(), report_path.resolve()]
    require(len(set(paths)) == 3, "Input/output/report paths must differ")
    require(not output.exists() and not report_path.exists(), "Output already exists")
    original = source.read_bytes()
    payload = decode(original)
    result, old = edit_profile(payload, goals, level, **options)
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
    new_player = next(json.loads(r["value"]) for r in result["tables"]["save_entries"]
                      if (r["namespace"], r["key"]) == ("player_box", "current_player"))
    preserved = ["original source", "overall and attributes", "world and fixture results",
                 "match history", "money", "skill unlocks and milestone claims",
                 "cached historical summaries", "identity and server authentication data"]
    if options.get("skill_points") is None:
        preserved.append("skill points")
    if options.get("goal_points") is None:
        preserved.append("weighted careerGoalPoints")
    report = {
        "status": "profile-counters-edited-awaiting-device-test",
        "source_sha256": hashlib.sha256(original).hexdigest(),
        "output_sha256": hashlib.sha256(data).hexdigest(),
        "output_bytes": len(data), "before": old,
        "after": profile_summary(new_player),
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
        "editor_integer_limit": EDITOR_INT_LIMIT,
        "skill_point_cap_in_game": "not identified; editor uses a signed-int32 bound",
        "server_ranking_updated": False,
        "server_career_summary_acceptance_verified": False,
        "previous_revision_device_feedback": "3000 goals and level 200 visible inside career; online profile still old",
        "ranking_findings": [
            "Previous file preserved careerGoalPoints=25 despite careerGoals=3000",
            "Career summary sync includes careerGoals, careerGoalPoints, matches, assists and level",
            "Public profile is loaded through getGoalLeaderboardPlayerProfile, not directly from this file",
            "Competitive goal events use a separate recordGoalMatch flow; no such events are generated here",
            "Backend rejection, stale summary and synchronization state cannot be diagnosed from a local save alone",
        ],
        "preserved": preserved,
        "limitations": [
            "Counters are edited; historical match records are not rewritten to match the totals",
            "The game may recompute counters or cached summaries during play; device test required",
            "This uses the revision 2 snapshot, not any subsequent progress on the iPhone",
            "An edited local weighted counter does not guarantee acceptance in the online ranking",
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
    parser.add_argument("--assists", type=int, help="Career and season assist counters")
    parser.add_argument("--matches", type=int, help="Career and season match counters; single difficulty only")
    parser.add_argument("--skill-points", type=int, help="Unspent SP; no game-specific cap established")
    parser.add_argument("--goal-points", type=float, help="Separate local weighted goal counter; server acceptance unverified")
    args = parser.parse_args()
    print(json.dumps(revise(args.source, args.output, args.report, args.goals, args.level,
                           assists=args.assists, matches=args.matches,
                           skill_points=args.skill_points, goal_points=args.goal_points), indent=2))


if __name__ == "__main__":
    main()
