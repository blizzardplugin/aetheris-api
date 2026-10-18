import sys,json,os
from pathlib import Path
from playwright.sync_api import sync_playwright
lab=Path('/tmp/aetheris-panel-lab')
with sync_playwright() as p:
 browser=p.chromium.launch(executable_path='/usr/bin/chromium',headless=True,args=['--no-sandbox'])
 state=lab/'amp-ui-state.json'
 context=browser.new_context(storage_state=str(state) if state.exists() else None,viewport={'width':1920,'height':1080})
 page=context.new_page()
 page.set_default_timeout(12000)
 url=(lab/'amp-ui-url').read_text() if (lab/'amp-ui-url').exists() else 'http://127.0.0.1:18086/'
 page.goto(url)
 page.wait_for_timeout(2000)
 if page.locator('input[name=username]').is_visible():
  page.locator('input[name=username]').fill('paneltest')
  page.locator('input[name=password]').fill((lab/'.test-password').read_text())
  if page.locator('#loginButton').is_visible():page.locator('#loginButton').click()
  page.locator('#loginButton').wait_for(state='hidden')
 page.wait_for_timeout(1000)
 if len(sys.argv)>1: exec(Path(sys.argv[1]).read_text())
 print('URL',page.url)
 print(page.locator('body').inner_text()[:7000])
 print(page.locator('input:visible,button:visible,select:visible').evaluate_all("(xs)=>xs.map(x=>({tag:x.tagName,name:x.name,id:x.id,type:x.type,text:x.innerText.slice(0,200),value:['password','hidden'].includes(x.type)?'REDACTED':x.value}))"))
 context.storage_state(path=str(state));state.chmod(0o600)
 (lab/'amp-ui-url').write_text(page.url)
 browser.close()
