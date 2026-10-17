#!/usr/bin/env python3
"""Importa apenas fatos numéricos de receitas; não executa PHP nem faz downloads."""
from pathlib import Path
import json,hashlib,argparse
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument('source', type=Path, help='recipes.json da referência histórica extraída localmente')
parser.add_argument('--check', action='store_true', help='compara sem alterar o catálogo')
args = parser.parse_args()
source = args.source
assert hashlib.sha256(source.read_bytes()).hexdigest() == '2d87d07dcc4236615e20756751038871fa5508cfb281dac1ca7359582b2ce07c', 'referência diferente do snapshot auditado'
raw=json.loads(source.read_text());recipes=[];notes=[]
for index,r in enumerate(raw):
 if r['Type'] not in (0,1):continue
 inputs=[]
 for v in r['Ingredients']:
  ident,data=v['ID'],v['Damage']
  if ident==244:ident,data=457,0;notes.append([index,'beetroot crop ID 244 corrected to beetroot item 457 (CraftingManager::registerFood)'])
  inputs.append([ident,65535 if data<0 else data] if ident else [0,0])
 width,height=(r['Width'],r['Height']) if r['Type']==1 else(0,0)
 if width:
  rows=[inputs[y*width:(y+1)*width] for y in range(height)]
  while not any(v[0] for v in rows[0]):rows.pop(0)
  while not any(v[0] for v in rows[-1]):rows.pop()
  while not any(row[0][0] for row in rows):
   for row in rows:row.pop(0)
  while not any(row[-1][0] for row in rows):
   for row in rows:row.pop()
  height,width=len(rows),len(rows[0]);inputs=sum(rows,[])
  if any(v['Count']>1 for v in r['Ingredients']):notes.append([index,'one ingredient per occupied shaped cell; source repeats aggregate ingredient count'])
 outputs=[]
 for v in r['Result']:
  ident,count,data=v['ID'],v['Count'],v['Damage']
  if ident in (77,143) and data==5:data=0;notes.append([index,'button block orientation normalized to inventory item metadata zero'])
  if ident==466 and data==1:data=0;notes.append([index,'enchanted golden apple uses dedicated ID 466 and canonical inventory metadata zero'])
  outputs.append([ident,count,data])
 recipes.append(dict(source_index=index,width=width,height=height,input=inputs,output=outputs[0],extra_outputs=outputs[1:]))
out={'source':{'repository':'yToqst/PMMP-API-2.0.0-MCPE-0.15.10-','commit':'65274c89ccbe3708e364b063b8c178c6a2ae452d','file':'src/pocketmine/resources/recipes.json','sha256':hashlib.sha256(source.read_bytes()).hexdigest()},'normalizations':notes,'recipes':recipes}
p = Path(__file__).resolve().parents[1] / 'crates/aetheris-game/src/recipes_015.json'
assert len(recipes) == 313
# Counts of shapeless ingredients in this snapshot are always one.
assert all(v['Count'] == 1 for r in raw if r['Type'] == 0 for v in r['Ingredients'])
encoded = '{\n"source":' + json.dumps(out['source'],ensure_ascii=False,indent=2) + ',\n"normalizations":' + json.dumps(notes,ensure_ascii=False,indent=2) + ',\n"recipes":[\n' + ',\n'.join(json.dumps(r,separators=(',',':')) for r in recipes) + '\n]}\n'
if args.check:
 assert p.read_text() == encoded, 'catálogo normalizado diverge da referência'
else:
 p.write_text(encoded)
print(json.dumps(dict(result='PASS', crafting_definitions=len(recipes), source_sha256=out['source']['sha256'], check_only=args.check)))
