#!/usr/bin/env python3
"""Create an independent experimental V1 career copy; never pretend it is V2."""
import argparse
from copy import deepcopy
from datetime import datetime,timezone
import hashlib
import json
from pathlib import Path
import time
from legacy_package import ATTRIBUTES,compact,decode,encode,require,validate_projection
from legacy_world import unpack_world
from set_career_stats import EDITOR_INT_LIMIT,edit_profile,profile_summary


def clone_payload(payload,team_name,new_id,now_ms,*,goals=1224,matches=721,assists=322,level=200):
    """Retarget the existing world and reset the prior career's receipts/caches.

    A new local profile identity is not a new account or a server-issued identity.
    Historical receipts are removed, never reissued under another career ID.
    """
    original_player=validate_projection(payload)
    require(type(new_id) is str and new_id.isascii() and new_id.isdecimal()
            and 1<=len(new_id)<=16 and int(new_id)>0,"New career ID must be a positive decimal string")
    old_id=original_player['id']
    require(new_id!=old_id,"New career ID must differ from the source")
    require(type(now_ms) is int and now_ms>0,"Invalid creation timestamp")
    world=unpack_world(payload)
    targets=[(league,team) for league in world for team in league['teams']
             if team['name'].casefold()==team_name.casefold()]
    require(len(targets)==1,"Club name must resolve to exactly one existing world club")
    league,team=targets[0]
    result,_=edit_profile(payload,goals,level,matches=matches,assists=assists,
                          skill_points=EDITOR_INT_LIMIT,goal_points=goals)
    rows=result['tables']['save_entries']
    profile_row=next(r for r in rows if (r['namespace'],r['key'])==('player_box','current_player'))
    player=json.loads(profile_row['value'])
    player['id']=new_id;player['teamId']=team['id']
    for attribute in ATTRIBUTES:player['stats'][attribute]=100
    player['stats'].update(form=100,morale=100,fatigue=0,injuryWeeks=0,injuryRecoveryDay=None)
    player['suspensionMatches']=0;player['ambitionLevel']=100
    require(set(player['reputation'])=={'teamRel','coachTrust','fans','media','agent'},"Unknown reputation schema")
    player['reputation']={key:100 for key in player['reputation']}
    # This is an editor bound, not a discovered maximum currency balance in the game.
    player['bankBalance']=EDITOR_INT_LIMIT
    contract=player.get('currentContract')
    require(type(contract) is dict and contract.get('isSigned') is True,"Expected a signed contract to retarget")
    contract.update(teamId=team['id'],teamName=team['name'],startSeason=league['seasonNumber'],
                    roleSinceCareerMatches=matches,objectives=[])
    player['futureContract']=None;player['transferStatus']='stay'
    player['targetClubFiles']=[]
    for key in ('targetedClubId','targetClubResponseWeek','targetClubRequirements','targetClubMessage'):
        player[key]=None
    profile_row.update(value=compact(player),updated_at=now_ms)
    removed=[];kept=[]
    for row in rows:
        ns,key=row['namespace'],row['key']
        discard=(ns=='_meta' and key.startswith('match_result_receipt:')) or (ns=='league_box' and key.startswith('v2_receipt:')) or (ns=='player_box' and key=='manager_career_v1') or (ns=='life_box' and (key.startswith(('world_memory_v1:','narrative_checkpoint:')) or key in ('narrative_usage_v1','x_social_state')))
        if discard:removed.append([ns,key])
        else:kept.append(row)
    result['tables']['save_entries']=kept
    selected={
        'teams':[dict(t,teamQuality=t['quality'],lastResults=[]) for t in league['teams']],
        'fixtures':league['fixtures'],'season':league['seasonNumber'],
        'currentWeek':league['currentWeek'],'seasonStartYear':league['seasonStartYear'],
        'playerLeagueId':league['id'],'playerLeagueName':league['name'],
    }
    for key,value in selected.items():
        entries=[r for r in kept if (r['namespace'],r['key'])==('league_box',key)]
        require(len(entries)==1,"Missing/duplicate selected league field: "+key)
        text=compact(value);require(len(text.encode())<=65536,"Selected league inline cell too large")
        entries[0].update(value=text,updated_at=now_ms)
    result['metadata']['createdAt']=datetime.fromtimestamp(now_ms/1000,timezone.utc).isoformat()
    # No engine version/storage/definition flags are changed to imitate V2.
    validate_projection(result)
    require(result['tables']['large_json_chunks']==payload['tables']['large_json_chunks'],"World chunks were modified")
    require(old_id not in compact(result),"A source career identity reference remains; explicit migration required")
    require(player['progression']['unlockedSkills']==original_player['progression']['unlockedSkills'],"Unknown unlock catalog must not be guessed")
    return result,{'team':team['name'],'team_id':team['id'],'league':league['name'],
                   'new_local_career_id':new_id,'removed_entry_count':len(removed),
                   'removed_entry_categories':sorted({ns+'/'+key.split(':')[0] for ns,key in removed}),
                   'profile':profile_summary(player),'unlocked_skills_preserved':player['progression']['unlockedSkills'],
                   'personas_preserved':player['personas']}


def revise(source,output,report_path,team_name,**options):
    paths=[p.resolve() for p in (source,output,report_path)]
    require(len(set(paths))==3,"Source, output and report must differ")
    require(not output.exists() and not report_path.exists(),"Output/report already exists")
    original=source.read_bytes();payload=decode(original)
    now_ms=int(time.time_ns()//1_000_000)
    requested_id=options.pop('new_id',None)
    new_id=requested_id if requested_id is not None else str(now_ms)
    if requested_id is None and new_id==validate_projection(payload)['id']:new_id=str(now_ms+1)
    result,summary=clone_payload(payload,team_name,new_id,now_ms,**options)
    data=encode(result);require(decode(data)==result,"Clone round trip failed")
    require(source.read_bytes()==original,"Source changed during cloning")
    report={
        'status':'experimental-independent-legacy-career-awaiting-iphone-test',
        'app_version':'1.2.55/build 1026',
        'source_sha256':hashlib.sha256(original).hexdigest(),
        'output_sha256':hashlib.sha256(data).hexdigest(),'output_bytes':len(data),
        **summary,
        'all_15_attributes':100,'form':100,'morale':100,'fatigue':0,
        'reputation_fields':100,'bank_balance':EDITOR_INT_LIMIT,
        'editor_balance_bound_not_game_cap':True,
        'world_chunks_and_results_identical':True,
        'source_career_id_absent_from_output':True,
        'old_match_receipts_reissued':False,
        'iphone_tested':False,'server_distinct_career_acceptance_verified':False,
        'full_v2_conversion':False,'all_skills_and_traits_unlocked':False,
        'weekly_rank_set':False,'remote_endpoints_called':False,
        'limitations':[
            'The reviewed .sssave importer is legacy; no supported V2 import path or integral V2 database is available',
            'A different local career ID needs acceptance testing on iPhone; it does not create another user account',
            f"The complete skill/persona catalog is unavailable; existing valid unlocks are preserved with level {summary['profile']['levelState']['level']} and int32 SP",
            'No ownership of every property, vehicle, cosmetic or purchase is asserted',
            'A weekly online position cannot be guaranteed by local counters; no events or receipts are forged',
            'Career counters are edited, not backed by 721 newly completed match records',
            'The calendar/world inherit the existing V1 adaptation, not an exact native V2 Benfica career',
            'The input snapshot predates any later progress played on the iPhone',
        ],
    }
    output.parent.mkdir(parents=True,exist_ok=True);report_path.parent.mkdir(parents=True,exist_ok=True)
    with output.open('xb') as f:f.write(data)
    with report_path.open('x',encoding='utf-8') as f:json.dump(report,f,ensure_ascii=False,indent=2);f.write('\n')
    return report


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('source',type=Path);parser.add_argument('output',type=Path)
    parser.add_argument('--report',type=Path,required=True)
    parser.add_argument('--team',default='SL Benfica')
    parser.add_argument('--new-id',help='Optional distinct positive decimal local career ID')
    parser.add_argument('--goals',type=int,default=1224);parser.add_argument('--matches',type=int,default=721)
    parser.add_argument('--assists',type=int,default=322);parser.add_argument('--level',type=int,default=200)
    args=parser.parse_args()
    print(json.dumps(revise(args.source,args.output,args.report,args.team,new_id=args.new_id,
          goals=args.goals,matches=args.matches,assists=args.assists,level=args.level),ensure_ascii=False,indent=2))
if __name__=='__main__':main()
