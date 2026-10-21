"""Isolation, world coherence, preserved inputs and honest engine/unlock status."""
from copy import deepcopy
import json
from pathlib import Path
import tempfile
import unittest
from clone_career import clone_payload,revise
from legacy_package import decode,validate_projection
from legacy_world import row_value,unpack_world

SOURCE=Path(__file__).parent/'downloads/StrikerSaga-g3000-j1866-a852-sp.sssave'

class CloneTests(unittest.TestCase):
    def setUp(self):
        self.original=SOURCE.read_bytes();self.payload=decode(self.original)
        self.player=validate_projection(self.payload)
    def clone(self,**options):
        return clone_payload(self.payload,'SL Benfica','1999999999999',1999999999999,**options)
    def test_club_contract_league_and_new_identity_agree_without_changing_the_world(self):
        result,summary=self.clone();player=validate_projection(result)
        self.assertNotEqual(player['id'],self.player['id'])
        self.assertEqual(player['teamId'],'v2:club:749')
        self.assertEqual(player['currentContract']['teamId'],player['teamId'])
        self.assertEqual(player['currentContract']['teamName'],'SL Benfica')
        self.assertEqual(row_value(result,'playerLeagueName'),'Liga Portugal')
        league=next(l for l in unpack_world(result) if l['id']==row_value(result,'playerLeagueId'))
        self.assertEqual(row_value(result,'fixtures'),league['fixtures'])
        self.assertEqual(result['tables']['large_json_chunks'],self.payload['tables']['large_json_chunks'])
        self.assertEqual(decode(self.original),self.payload)
        self.assertEqual(summary['team'],'SL Benfica')
    def test_counters_health_and_preserved_unlocks_do_not_claim_unknown_full_unlock(self):
        result,_=self.clone();p=validate_projection(result)
        self.assertEqual((p['careerGoals'],p['careerMatches'],p['careerAssists']),(1224,721,322))
        self.assertEqual((p['seasonGoals'],p['seasonMatches'],p['seasonAssists']),(1224,721,322))
        self.assertEqual(p['careerGoalPoints'],1224.0)
        self.assertEqual(p['progression']['levelState']['level'],200)
        self.assertEqual(p['progression']['skillPoints'],2147483647)
        self.assertEqual(p['stats']['fatigue'],0)
        self.assertEqual(p['stats']['injuryWeeks'],0)
        self.assertEqual(p['progression']['unlockedSkills'],self.player['progression']['unlockedSkills'])
        self.assertEqual(p['personas'],self.player['personas'])
    def test_requested_level_38_uses_the_reviewed_xp_curve_and_keeps_requested_counters(self):
        result,summary=self.clone(level=38)
        player=validate_projection(result)
        from set_career_stats import required_xp
        level=player['progression']['levelState']
        self.assertEqual(level['level'],38)
        self.assertEqual(level['levelXp'],0)
        self.assertEqual(level['levelXpRequired'],required_xp(38))
        self.assertEqual(summary['profile']['careerGoals'],1224)
        self.assertEqual(player['progression']['skillPoints'],2147483647)

    def test_prior_receipts_and_bound_caches_are_removed_instead_of_reissued(self):
        result,summary=self.clone();encoded=json.dumps(result)
        self.assertNotIn(self.player['id'],encoded)
        self.assertGreater(summary['removed_entry_count'],0)
        self.assertFalse(any(r['namespace']=='_meta' for r in result['tables']['save_entries']))
        self.assertFalse(any(r['key']=='manager_career_v1' for r in result['tables']['save_entries']))
        before=next(r for r in self.payload['tables']['save_entries'] if r['key']=='life_profile')
        after=next(r for r in result['tables']['save_entries'] if r['key']=='life_profile')
        self.assertEqual(before,after)
        self.assertEqual(result['metadata']['worldProjection'],'v2-domestic-flat-v1')
    def test_unresolved_identity_reuse_missing_club_and_unknown_reputation_are_rejected(self):
        with self.assertRaisesRegex(ValueError,'differ'):
            clone_payload(self.payload,'SL Benfica',self.player['id'],1999999999999)
        with self.assertRaisesRegex(ValueError,'exactly one'):
            clone_payload(self.payload,'Missing FC','1999999999999',1999999999999)
        altered=deepcopy(self.payload)
        row=next(r for r in altered['tables']['save_entries'] if r['key']=='current_player')
        player=json.loads(row['value']);player['reputation']['unknown']=0;row['value']=json.dumps(player)
        with self.assertRaisesRegex(ValueError,'reputation'):
            clone_payload(altered,'SL Benfica','1999999999999',1999999999999)
    def test_outputs_never_overwrite_input_or_existing_files_and_reports_are_honest(self):
        with tempfile.TemporaryDirectory() as directory:
            root=Path(directory);out=root/'new.sssave';report=root/'report.json'
            result=revise(SOURCE,out,report,'SL Benfica',new_id='1999999999999')
            self.assertFalse(result['full_v2_conversion'])
            self.assertFalse(result['all_skills_and_traits_unlocked'])
            self.assertFalse(result['weekly_rank_set'])
            self.assertFalse(result['old_match_receipts_reissued'])
            before=out.read_bytes()
            with self.assertRaisesRegex(ValueError,'already exists'):
                revise(SOURCE,out,root/'other-report.json','SL Benfica')
            self.assertEqual(before,out.read_bytes())
            with self.assertRaisesRegex(ValueError,'must differ'):
                revise(SOURCE,SOURCE,root/'input-report.json','SL Benfica')
            self.assertEqual(self.original,SOURCE.read_bytes())

if __name__=='__main__':unittest.main()
