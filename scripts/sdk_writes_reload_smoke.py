#!/usr/bin/env python3
"""Escritas SDK Rust/Lua e recarga com troca de runtime, via servidor e UDP reais."""
import json
import os
from pathlib import Path
import subprocess
import socket
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import ROOT, Client, login, public, wait_ready, chat, messages, stop
from smoke import free_port
from inventory_crafting_smoke import inventory
from survival_progress_smoke import attribute, read_vitals


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    wasm = ROOT/'plugins/sdk-writes/target/wasm32-unknown-unknown/release/aetheris_sdk_writes.wasm'
    assert wasm.is_file(), 'compile plugins/sdk-writes antes do smoke'
    with tempfile.TemporaryDirectory(prefix='aetheris-sdk-writes-') as directory:
        path = Path(directory)
        manifest = path/'sdk.toml'
        module = path/'sdk.wasm'
        manifest.write_text((ROOT/'plugins/sdk-writes/plugin.toml').read_text())
        module.write_bytes(wasm.read_bytes())
        config = (ROOT/'config/server.toml').read_text().replace('0.0.0.0:19132',f'127.0.0.1:{udp}').replace('127.0.0.1:9090',f'127.0.0.1:{port}')
        config = config.replace('../plugins/',str(ROOT/'plugins')+'/').replace('path = "../data/world"',f'path = "{path}/world"')
        config = config.replace('mode = "trusted"','mode = "trusted"\ntrusted_keys = ["'+public(root)+'"]')
        base = config
        config += f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{module}"\n'
        lua = (ROOT/'plugins/lua-writes/plugin.toml').read_text().replace('runtime="lua"','runtime="lua"\ndependencies=["EscritasSDK"]')
        lua_manifest = path/'lua.toml'; lua_manifest.write_text(lua)
        config += f'\n[[lua_plugins]]\nmanifest="{lua_manifest}"\nmodule="{ROOT}/plugins/lua-writes/plugin.lua"\n'
        (path/'server.toml').write_text(config)
        environment = {k:v for k,v in os.environ.items() if k not in ('AETHERIS_UDP_BIND','AETHERIS_ADMIN_BIND','AETHERIS_WORLD_PATH','AETHERIS_ADMIN_TOKEN')}
        environment['RUST_LOG'] = 'info'
        with (path/'server.log').open('w') as output:
            process = subprocess.Popen([str(binary),'--config',str(path/'server.toml')],stdin=subprocess.PIPE,stdout=output,stderr=output,cwd=ROOT,env=environment,text=True)
            client = Client(udp)
            def console(command, expected):
                before = len((path/'server.log').read_text())
                process.stdin.write(command+'\n');process.stdin.flush()
                deadline = time.monotonic()+15
                while time.monotonic()<deadline:
                    assert process.poll() is None
                    if expected in (path/'server.log').read_text()[before:]:return
                    time.sleep(.05)
                raise AssertionError(f'console sem resultado esperado: {command}: {expected}')
            def command(line, expected):
                start = len(client.records)
                before_messages = len(messages(client))
                time.sleep(.55);client.application(chat('/'+line))
                client.until(lambda:any(expected in m for m in messages(client)[before_messages:] if m),seconds=8)
                return client.records[start:]
            def slots():
                return inventory(next(p for p in reversed(client.records) if p[:2]==b'\x2e\x00'))[0]
            try:
                wait_ready(process,port);client.handshake();client.application(login(root))
                client.until(lambda:any(p==b'\x02\0\0\0\x03' for p in client.records))
                command('sdkescrever','Sem permissão')
                console('op ClienteBR','Alteração aplicada')
                command('sdkescrever','Escritas SDK admitidas')
                client.until(lambda:slots()[0]==(265,3,0) and attribute(client,'generic.health')==19.9375)
                command('luaescrever','Escritas Lua admitidas')
                client.until(lambda:slots()[1]==(266,4,0) and attribute(client,'generic.health')==18.6875)
                # Falha de candidato mantém ambos os runtimes e seus comandos ativos.
                module.write_bytes(b'invalid wasm')
                console('reload plugins','WASM:')
                command('sdkescrever','Escritas SDK admitidas')
                # Mesma identidade migra WASM -> Lua; dependência Lua permanece satisfeita.
                replacement=path/'replacement.toml'
                replacement.write_text(manifest.read_text().replace('runtime="wasm"','runtime="lua"').replace('commands.sdkescrever','commands.migrado').replace('aliases=["sdkgravar"]',''))
                source=path/'replacement.lua'
                source.write_text("function on_load()end\nfunction on_enable()aetheris.register_command('migrado')end\nfunction on_disable()end\nfunction on_unload()end\nfunction on_error()end\nfunction on_command()aetheris.player_send_message(aetheris.world_id(),aetheris.sender_id(),'Recarga entre runtimes confirmada')end\n")
                migrated=base+f'\n[[lua_plugins]]\nmanifest="{replacement}"\nmodule="{source}"\n[[lua_plugins]]\nmanifest="{lua_manifest}"\nmodule="{ROOT}/plugins/lua-writes/plugin.lua"\n'
                (path/'server.toml').write_text(migrated)
                console('reload plugins','Plugins WASM/Lua e registro de comandos recarregados')
                command('migrado','Recarga entre runtimes confirmada')
                command('sdkescrever','Comando desconhecido')
                command('sdkgravar','Comando desconhecido')
                assert slots()[0]==(265,3,0) and slots()[1]==(266,4,0)
                # Volta Lua -> WASM, remove comando/alias antigo sem reconectar jogador.
                module.write_bytes(wasm.read_bytes());(path/'server.toml').write_text(config)
                console('reload plugins','Plugins WASM/Lua e registro de comandos recarregados')
                command('sdkescrever','Escritas SDK admitidas')
                command('migrado','Comando desconhecido')
                client.close();stop(process)
                saved=list((path/'world'/'players').glob('*.aein'));assert len(saved)==1
                assert read_vitals(saved[0])==19.9375
                return {'result':'PASS','rust_sdk_writes':'PASS','isolated_lua_writes':'PASS','permission_denial':'PASS','candidate_failure_preserves_old_runtimes':'PASS','wasm_to_lua_to_wasm':'PASS','cross_runtime_dependencies':'PASS','old_commands_removed':'PASS','player_inventory_preserved':'PASS','fractional_sdk_lua_network_and_save':'PASS'}
            except Exception:
                print((path/'server.log').read_text());raise
            finally:
                client.socket.close()
                if process.poll() is None:process.terminate();process.wait(timeout=15)
                process.stdin.close()

if __name__=='__main__':
    print(json.dumps(run(ROOT/'target/release/aetheris-server'),ensure_ascii=False,indent=2))
