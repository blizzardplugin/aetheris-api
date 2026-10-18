#!/usr/bin/env python3
"""SDK guest Rust compilado e plugin Lua isolado exercitados por jogador UDP."""
import json
from pathlib import Path
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import ROOT,Client,login,public,start,stop,wait_ready,chat,messages


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1()); udp,port=19460,9150
    wasm = ROOT/'plugins/sdk-example/target/wasm32-unknown-unknown/release/aetheris_sdk_example.wasm'
    assert wasm.is_file(), 'compile o plugin SDK antes do smoke'
    with tempfile.TemporaryDirectory(prefix='aetheris-sdk-lua-') as directory:
        path=Path(directory)
        config=(ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
        config=config.replace('../plugins/',(ROOT/'plugins').as_posix()+'/').replace('path = "../data/world"',f'path = "{path}/world"')
        config=config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        config+=f'\n[[plugins]]\nmanifest = "{ROOT}/plugins/sdk-example/plugin.toml"\nmodule = "{wasm}"\n'
        config+=f'\n[[lua_plugins]]\nmanifest = "{ROOT}/plugins/lua-hello-world/plugin.toml"\nmodule = "{ROOT}/plugins/lua-hello-world/plugin.lua"\n'
        with (path/'server.log').open('w+') as output:
            process=start(binary,config,path,output); client=Client(udp)
            try:
                wait_ready(process,port); client.handshake(); client.application(login(root));client.until(lambda:any(p==b'\x02\0\0\0\x03' for p in client.records))
                client.application(chat('Teste de Player/World'))
                client.until(lambda:any('<ClienteBR> Teste de Player/World'==m for m in messages(client)))
                time.sleep(.55);client.application(chat('/brasil'));client.until(lambda:any('Engenharia brasileira. Desempenho sem fronteiras.'==m for m in messages(client)))
                time.sleep(.55);client.application(chat('/luabrasil'));client.until(lambda:any('Lua isolado:' in m for m in messages(client)))
                time.sleep(.55);client.application(chat('bloqueado_pelo_lua'))
                time.sleep(.55);client.application(chat('depois_do_veto_lua'))
                client.until(lambda:any('<ClienteBR> depois_do_veto_lua'==m for m in messages(client)))
                assert not any('<ClienteBR> bloqueado_pelo_lua'==m for m in messages(client)), 'veto Lua não impediu o broadcast'
                output.flush();output.seek(0);log=output.read();assert 'Player/World consultados com handles seguros.' in log
                assert 'Tarefa WASM executada dentro das cotas.' in log
                assert 'Tarefa Lua executada dentro das cotas.' in log
                client.close();stop(process)
                conflicting=path/'conflict.lua'
                conflicting.write_text((ROOT/'plugins/lua-hello-world/plugin.lua').read_text().replace('luabrasil','brasil'))
                bad_config=config.replace(str(ROOT/'plugins/lua-hello-world/plugin.lua'),str(conflicting))
                failed=start(binary,bad_config,path,output)
                assert failed.wait(timeout=10)!=0, 'comandos de runtimes diferentes foram aceitos'
                output.flush();output.seek(0);assert 'comando registrado por runtimes diferentes: brasil' in output.read()
                return {'result':'PASS','compiled_rust_sdk':'PASS','player_world_getters_in_gameplay':'PASS','isolated_lua_command':'PASS','compiled_sdk_entity_inventory_sender':'PASS','wasm_and_lua_scheduled_tasks':'PASS','synchronous_lua_chat_veto':'PASS','cross_runtime_command_conflict':'PASS','original_client':'NOT VERIFIED'}
            except Exception:
                output.seek(0);print(output.read());raise
            finally:
                client.socket.close()
                if process.poll() is None:process.terminate();process.wait(timeout=15)


if __name__=='__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server'),ensure_ascii=False,indent=2))
