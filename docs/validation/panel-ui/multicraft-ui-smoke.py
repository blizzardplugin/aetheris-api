import sys,json,time,hashlib,urllib.request,urllib.error
from pathlib import Path
from cryptography.hazmat.primitives import serialization
from playwright.sync_api import sync_playwright
sys.path.insert(0,'/workspace/aetheris-api/scripts')
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed
from survival_systems_smoke import barrier,content
lab=Path('/tmp/aetheris-panel-lab');root=lab/'multicraft/servers/server1'
evidence=Path('/workspace/aetheris-api/docs/validation/panel-ui');evidence.mkdir(exist_ok=True)
key=serialization.load_pem_private_key((lab/'.gameplay-key.pem').read_bytes(),password=None)
config=(root/'config/server.toml').read_bytes();marker=(root/'plugins/customer-owned.txt').read_bytes()
base='http://127.0.0.1:18084/index.php?r=server/'
results=[];client=None

def ready():
 try:
  with urllib.request.urlopen('http://127.0.0.1:19143/ready',timeout=.4) as r:return r.status==200
 except (urllib.error.URLError,TimeoutError):return False

def poll(check,timeout=25):
 deadline=time.monotonic()+timeout
 while not check():
  if time.monotonic()>deadline:raise AssertionError('Timed out checking real panel/server state')
  if client:client.receive()
  page.wait_for_timeout(250)

with sync_playwright() as p:
 browser=p.chromium.launch(executable_path='/usr/bin/chromium',headless=True,args=['--no-sandbox'])
 ctx=browser.new_context(storage_state=str(lab/'ui-state.json'),viewport={'width':1440,'height':1100})
 page=ctx.new_page();page.set_default_timeout(15000)
 page.goto(base+'view&id=1')
 if ready():
  page.get_by_role('button',name='Stop',exact=True).click();poll(lambda:not ready())
 try:
  for iteration,jar in enumerate(['aetheris-test.py','aetheris-test.py','aetheris-next.py','aetheris-test.py']):
   page.goto(base+'view&id=1')
   page.locator('#Server_jarfile').fill('/lab/multicraft/jar/'+jar)
   page.locator('#saveButton').click()
   page.get_by_role('button',name='Start',exact=True).click()
   poll(ready)
   def online():
    page.reload();return 'Online' in page.locator('body').inner_text()
   poll(online)
   client=connect(19142,key,ack_interval=.02)
   if iteration==0:confirmed(client,(264,7,0));barrier(client)
   else:assert content(client)[0][:3]==(264,7,0)
   page.goto(base+'log&id=1')
   save_count=page.locator('body').inner_text().count('save_all_complete')
   for command in ['list',f'help {8400+iteration}','save-all']:
    page.locator('#command').fill(command)
    with page.expect_response(lambda r: 'ajax=command' in r.url or (r.request.method=='POST' and 'server/log' in r.url)):
     page.get_by_role('button',name='Send',exact=True).click()
    page.wait_for_function("document.querySelector('#command').value === ''")
   def has_list():
    page.reload();text=page.locator('body').inner_text();return f'Comandos ({8400+iteration}):' in text and 'save_all_complete' in text
   poll(has_list)
   assert 'ready_for_login' in page.locator('body').inner_text()
   if iteration==0:
    (evidence/'multicraft-console.txt').write_text(page.locator('body').inner_text())
    page.screenshot(path=str(evidence/'multicraft-console.png'),full_page=True)
   page.goto(base+'view&id=1')
   def listed_player():
    page.reload();return '1/10 players' in page.locator('body').inner_text() and 'ClienteBR' in page.locator('body').inner_text()
   poll(listed_player,timeout=35)
   if iteration==0:
    (evidence/'multicraft-running.txt').write_text(page.locator('body').inner_text())
    page.screenshot(path=str(evidence/'multicraft-running.png'),full_page=True)
   client.close();client=None
   page.get_by_role('button',name='Stop',exact=True).click();poll(lambda:not ready())
   def offline():
    page.reload();return 'Offline' in page.locator('body').inner_text()
   poll(offline)
   assert (root/'config/server.toml').read_bytes()==config
   assert (root/'plugins/customer-owned.txt').read_bytes()==marker
   assert not (root/'data/world/pending.aetx').exists()
   results.append({'cycle':['initial','restart','upgrade','rollback'][iteration],'jar':jar,'ui_start_online_console_player_count_stop_offline':'PASS','signed_udp_spawn_inventory_config_plugins_preserved':'PASS'})
   print(json.dumps(results[-1]),flush=True)
  page.screenshot(path=str(evidence/'multicraft-stopped.png'),full_page=True)
  report={'result':'PASS','product':'Multicraft','version':'2.5.0 build 913188 / panel 2.5.0-64','license':'official free mode, one test server, 10 player slots','automation':'Playwright Chromium actual PHP UI + official proprietary daemon + real Aetheris process','server_sha256':hashlib.sha256((root/'versions/0.1.0-local.f354169/aetheris-server').read_bytes()).hexdigest(),'cycles':results,'version_switch_scope':'Upgrade fixture changes release manifest version but keeps binary bytes; no schema downgrade claim.','config_sha256':hashlib.sha256(config).hexdigest()}
  (evidence/'multicraft-result.json').write_text(json.dumps(report,indent=2)+'\n');print('PASS actual Multicraft UI',flush=True)
 finally:
  if client:client.socket.close()
  browser.close()
