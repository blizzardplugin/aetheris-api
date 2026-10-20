import copy
import json
import unittest

import legacy_package as package
import legacy_world as world


def fixture():
    tables = {k: [] for k in package.SCHEMA}
    league = {"id": "league-1", "competitionSchemaVersion": 1, "competitionKind": "domesticLeague",
              "name": "Liga de teste", "country": "Brazil", "seasonLabel": "2026", "tier": 1,
              "currentWeek": 2, "teams": [], "fixtures": [
                  {"weekNumber": 1, "calendarVersion": 2, "fixtures": [
                      {"homeTeamId": "home", "awayTeamId": "away", "result": {
                          "homeGoals": 2, "awayGoals": 1, "playerGoals": 2, "playerAssists": 0}}]},
                  {"weekNumber": 2, "calendarVersion": 2, "fixtures": [
                      {"homeTeamId": "away", "awayTeamId": "home", "result": None}]}]}
    for tid, won, gf, ga in (("home", 1, 2, 1), ("away", 0, 1, 2)):
        league["teams"].append({"id": tid, "leagueId": "league-1", "name": tid, "quality": 60,
            "colors": ["#FFFFFF"], "played": 1, "won": won, "drawn": 0, "lost": 1-won,
            "goalsFor": gf, "goalsAgainst": ga, "points": won * 3})
    player = {"id": "test", "name": "Teste", "teamId": "home", "stats": {k: 100 for k in package.ATTRIBUTES}}
    tables["save_entries"].append({"namespace": "player_box", "key": "current_player", "value": package.compact(player), "updated_at": 1})
    values = {"world_manifest_v1": {"version": 1, "ids": [league["id"]]}, "playerLeagueId": league["id"],
              "teams": league["teams"], "fixtures": league["fixtures"], "currentWeek": 2}
    for key, value in values.items():
        tables["save_entries"].append({"namespace": "league_box", "key": key, "value": package.compact(value), "updated_at": 1})
    payload = {"metadata": {"careerDefinitionPresent": False, "worldProjection": "v2-domestic-flat-v1"}, "tables": tables}
    pack(payload, [league])
    return payload


def pack(payload, leagues):
    payload["tables"]["large_json_chunks"] = []
    for ri, league in enumerate(leagues):
        text = package.compact(league)
        for ci, start in enumerate(range(0, len(text), 70)):
            payload["tables"]["large_json_chunks"].append({"slot_index": 0, "collection": "world_leagues", "record_index": ri,
                "chunk_index": ci, "value": text[start:start+70], "updated_at": 1})


class WorldTests(unittest.TestCase):
    def test_chunked_world_decodes_and_preserves_completed_and_pending_games(self):
        value = fixture()
        self.assertEqual(package.decode(package.encode(value)), value)
        league = world.unpack_world(value)[0]
        self.assertEqual(league["fixtures"][0]["fixtures"][0]["result"]["homeGoals"], 2)
        self.assertIsNone(league["fixtures"][1]["fixtures"][0]["result"])

    def test_missing_chunk_rejected(self):
        value = fixture()
        del value["tables"]["large_json_chunks"][1]
        with self.assertRaisesRegex(ValueError, "Missing world chunk"):
            package.validate_projection(value)

    def test_manifest_order_mismatch_rejected(self):
        value = fixture()
        next(r for r in value["tables"]["save_entries"] if r["key"] == "world_manifest_v1")["value"] = '{"version":1,"ids":["wrong"]}'
        with self.assertRaisesRegex(ValueError, "manifest"):
            package.validate_projection(value)

    def test_nonexistent_fixture_club_rejected(self):
        value = fixture()
        league = world.unpack_world(value)[0]
        league["fixtures"][0]["fixtures"][0]["homeTeamId"] = "missing"
        pack(value, [league])
        with self.assertRaisesRegex(ValueError, "absent club"):
            package.validate_projection(value)

    def test_table_result_mismatch_rejected(self):
        value = fixture()
        league = world.unpack_world(value)[0]
        league["teams"][0]["points"] = 99
        pack(value, [league])
        with self.assertRaisesRegex(ValueError, "Table does not match"):
            package.validate_projection(value)

    def test_duplicate_domestic_membership_rejected(self):
        value = fixture()
        first = world.unpack_world(value)[0]
        second = copy.deepcopy(first)
        second["id"] = "league-2"
        for team in second["teams"]:
            team["leagueId"] = "league-2"
        pack(value, [first, second])
        next(r for r in value["tables"]["save_entries"] if r["key"] == "world_manifest_v1")["value"] = package.compact({"version":1,"ids":["league-1","league-2"]})
        with self.assertRaisesRegex(ValueError, "Duplicate domestic"):
            package.validate_projection(value)


if __name__ == "__main__":
    unittest.main()
