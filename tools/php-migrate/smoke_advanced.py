#!/usr/bin/env python3
"""Converte PHAR modular e valida comandos, eventos e tasks no servidor UDP real."""
import argparse,hashlib,json,os,socket,struct,subprocess,sys,tempfile,time
from pathlib import Path
ROOT=Path(__file__).resolve().parents[2]
sys.path[:0]=[str(ROOT/'scripts'),str(Path(__file__).parent/'tests')]
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import chat,public,start,stop,wait_ready,messages
from inventory_crafting_smoke import connect
from catalog_smoke import confirmed
from gameplay_latency import update
from containers_survival_smoke import use
from smoke import free_port,http


def run(binary,python):
    tool=Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory(prefix='aetheris-php-complex-') as folder:
        path=Path(folder);archive=path/'GuardBR.phar'
        env=os.environ.copy();env['PYTHONPATH']=str(tool)+os.pathsep+str(tool/'tests')
        pack_code='from pathlib import Path; import sys; from aetheris_php.source import read_project; from test_phar import pack; files,_=read_project(sys.argv[1]); Path(sys.argv[2]).write_bytes(pack(files,0x1000))'
        subprocess.run([str(python),'-c',pack_code,str(tool/'examples/GuardBR'),str(archive)],env=env,check=True)
        result=subprocess.run([str(python),'-m','aetheris_php','transpile',str(archive),'--advanced','--out',str(path/'converted')],env=env,capture_output=True,text=True,check=True)
        report=json.loads(result.stdout);assert report['status']=='converted'
        root=ec.generate_private_key(ec.SECP384R1());udp=free_port(socket.SOCK_DGRAM);admin=free_port(socket.SOCK_STREAM)
        config=(ROOT/'config/server.toml').read_text().split('\n[[plugins]]')[0]
        config=config.replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{admin}').replace('../data/world',str(path/'world'))
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config+=f'\n[[plugins]]\nmanifest="{path}/converted/plugin.toml"\nmodule="{path}/converted/plugin.wasm"\n'
        client=process=None
        with (path/'server.log').open('w+') as log:
            try:
                process=start(binary,config,path,log);wait_ready(process,admin);client=connect(udp,root)
                for label in ['guardbr','gbr']:
                    time.sleep(.55);marker=len(client.records);client.application(chat('/'+label+' Brasil'))
                    client.until(lambda:any(p[:2]==b'\x07\x00' and p[4:].decode().startswith('Olá, Brasil #') for p in client.records[marker:]))
                    client.until(lambda:any(p[:2]==b'\x07\x00' and b'ready_for_login=true' in p for p in client.records[marker:]))
                    assert any(p[0]==7 and b'Brasil #' in p for p in client.records[marker:])
                marker=len(client.records);time.sleep(.55);client.application(chat('bloquear'));time.sleep(.6);client.application(chat('/guardbr'))
                client.until(lambda:any('Visitas ' in p[4:].decode() for p in client.records[marker:] if p[:2]==b'\x07\x00'))
                assert not any(b'bloquear' in p for p in client.records[marker:] if p[:1]==b'\x07')
                confirmed(client,(7,1,0));marker=len(client.records);use(client,2,3,0,(7,1,0))
                client.until(lambda:any(update(p,2,4,0,0) for p in client.records[marker:]))
                confirmed(client,(1,1,0));marker=len(client.records);use(client,2,3,0,(1,1,0))
                client.until(lambda:any(update(p,2,4,0,1) for p in client.records[marker:]))
                marker=len(client.records);client.application(b'\x12'+bytes(8)+struct.pack('>iiB',2,0,4))
                client.until(lambda:any(update(p,2,4,0,1) for p in client.records[marker:]))
                assert b'aetheris_plugin_errors_total 0' in http(admin,'/metrics')[1]
                client.close();client=None;stop(process);log.seek(0);content=log.read();assert 'Pulso ' in content and 'Quebra ' in content
                return {'result':'PASS','input':'signed native PHAR with deflate','source_classes':3,'real_wasm_load':'PASS','command_arguments_and_alias':'PASS','persistent_in_memory_counter':'PASS','configured_block_cancel_and_allowed_place':'PASS','chat_cancellation':'PASS','native_command_delegation':'PASS','world_block_and_player_name_snapshots':'PASS','repeating_task_real_ticks':'PASS','universal_php_compatibility':'NOT CLAIMED','original_iphone':'NOT VERIFIED','wasm_sha256':hashlib.sha256((path/'converted/plugin.wasm').read_bytes()).hexdigest()}
            except Exception:
                log.seek(0);print(log.read());raise
            finally:
                if client:client.socket.close()
                if process and process.poll() is None:process.kill();process.wait(timeout=5)

if __name__=='__main__':
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('--binary',type=Path,default=ROOT/'target/release/aetheris-server');p.add_argument('--converter-python',type=Path,default=Path(sys.executable));a=p.parse_args();print(json.dumps(run(a.binary.resolve(),a.converter_python),indent=2))
