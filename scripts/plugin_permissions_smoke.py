#!/usr/bin/env python3
"""Permissões declarativas reais para WASM/Lua, usando logins MCPE assinados."""
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import ROOT, Client, chat, login, public, wait_ready, free_port


def run(binary):
    with tempfile.TemporaryDirectory(prefix="aetheris-plugin-permissions-") as folder:
        path = Path(folder)
        key = ec.generate_private_key(ec.SECP384R1())
        udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{admin}")
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('path = "../data/world"', f'path = "{path / "world"}"')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(key) + '"]')
        metadata = path / "permission.toml"
        metadata.write_text((ROOT / "plugins/permission-example/plugin.toml").read_text())
        module = ROOT / "plugins/permission-example/plugin.wat"
        lua_metadata = path / "lua.toml"
        lua_metadata.write_text('''name = "permission-lua"
version = "1.0.0"
author = "Aetheris"
description = "Contrato de teste de autorização Lua"
api_version = 1
runtime = "lua"
[permissions]
commands = true
[limits]
memory_mb = 4
execution_fuel = 10000
[commands.securelua]
aliases = ["lualias"]
permission = "plugin.permission-lua.inspect"
default = "operator"
''')
        lua_module = path / "permissions.lua"
        lua_module.write_text('''function on_load() end
function on_enable() aetheris.register_command("securelua") end
function on_disable() end
function on_unload() end
function on_error() end
function on_tick(tick) end
function on_command(name) aetheris.log("lua-permission-ok") end
''')
        config += f'\n[[plugins]]\nmanifest = "{metadata}"\nmodule = "{module}"\n'
        config += f'\n[[lua_plugins]]\nmanifest = "{lua_metadata}"\nmodule = "{lua_module}"\n'
        (path / "server.toml").write_text(config)
        access = path / "world.administration"
        access.mkdir()
        (access / "access.json").write_text(json.dumps({"grants": {"clientebr": ["plugin.permission-example.greet", "plugin.permission-example.consolehello"]}}))
        environment = os.environ.copy()
        for name in ["AETHERIS_UDP_BIND", "AETHERIS_ADMIN_BIND", "AETHERIS_WORLD_PATH", "AETHERIS_ADMIN_TOKEN"]:
            environment.pop(name, None)
        environment["RUST_LOG"] = "info"
        clients = []
        with (path / "server.log").open("w+") as log:
            process = subprocess.Popen([str(binary), "--config", str(path / "server.toml")], stdin=subprocess.PIPE, stdout=log, stderr=log, env=environment, cwd=ROOT, text=True)
            try:
                wait_ready(process, admin)
                for name, identity in [("ClienteBR", "00112233-4455-4677-8899-aabbccddeeff"), ("Visitante", "11112233-4455-4677-8899-aabbccddeeff")]:
                    client = Client(udp)
                    clients.append(client)
                    client.handshake()
                    client.application(login(key, name=name, identity=identity))
                    client.application(b"\x3d" + struct.pack(">i", 2))
                    client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)
                grant_user, visitor = clients

                def command(client, line, expected):
                    time.sleep(0.55)
                    marker = len(client.records)
                    client.application(chat("/" + line))
                    client.until(lambda: any(expected in p[4:].decode() for p in client.records[marker:] if p[0] == 7 and p[1] == 0))
                    return [p[4:].decode() for p in client.records[marker:] if p[0] == 7 and p[1] == 0]

                command(grant_user, "securehi", "permission-ok")
                denied = command(visitor, "securehi", "Sem permissão")
                assert not any("permission-ok" in message for message in denied)
                command(visitor, "publichi", "public-ok")
                command(visitor, "ola", "Olá do plugin")  # manifesto antigo conserva acesso público
                command(grant_user, "consolehi", "Sem permissão")  # grant não ultrapassa console-only
                command(grant_user, "lualias", "Sem permissão")
                process.stdin.write("op Visitante\n")
                process.stdin.flush()
                command(visitor, "securehi", "permission-ok")
                command(visitor, "lualias", "lua-permission-ok")
                command(visitor, "consolehi", "Sem permissão")
                command(visitor, "help securehi", "plugin.permission-example.greet")
                command(visitor, "permissioncheck ClienteBR securehi", "true")
                command(visitor, "pluginpermissions permission-example", "permissions=")
                assert not any(p[0] == 7 and p[1] == 0 and b"lua-permission-ok" in p for p in grant_user.records)
                process.stdin.write("consolehi\nstop\n")
                process.stdin.flush()
                assert process.wait(timeout=15) == 0
                log.seek(0)
                assert "console-ok" in log.read()
            except Exception:
                log.seek(0)
                print(log.read())
                raise
            finally:
                for client in clients:
                    client.close()
                if process.poll() is None:
                    process.send_signal(signal.SIGTERM)
                    process.wait(timeout=15)
                process.stdin.close()

        # Alias não pode ocupar namespace de comando nativo.
        metadata.write_text(metadata.read_text().replace('aliases = ["securehi"]', 'aliases = ["status"]'))
        result = subprocess.run([str(binary), "--config", str(path / "server.toml"), "--no-console", "--run-ticks", "1"], env=environment, cwd=ROOT, capture_output=True, timeout=15)
        assert result.returncode != 0 and "conflito" in result.stderr.decode(), result.stderr.decode()
        metadata.write_text((ROOT / "plugins/permission-example/plugin.toml").read_text())
        # Metadados Lua não podem inventar um callback não registrado pelo processo.
        lua_metadata.write_text(lua_metadata.read_text() + '\n[commands.missing]\ndefault = "operator"\n')
        result = subprocess.run([str(binary), "--config", str(path / "server.toml"), "--no-console", "--run-ticks", "1"], env=environment, cwd=ROOT, capture_output=True, timeout=15)
        assert result.returncode != 0 and "comando declarado não registrado" in result.stderr.decode(), result.stderr.decode()
    return {"result": "PASS", "wasm_and_lua_policy": "PASS", "aliases_and_exact_grants": "PASS", "console_only": "PASS", "legacy_manifest_compatibility": "PASS", "conflict_and_missing_callback_rejection": "PASS", "original_client": "NOT VERIFIED"}


if __name__ == "__main__":
    print(json.dumps(run((ROOT / "target/release/aetheris-server").resolve()), indent=2))
