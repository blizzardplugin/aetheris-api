#!/usr/bin/env python3
"""Valida cancelamento WASM e traps no servidor real por UDP, sem cliente original."""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client, ROOT, chat, chunks, free_port, http, login, messages, public, start, stop, wait_ready


def remove(x, y, z):
    return b"\x12" + bytes(8) + struct.pack(">iiB", x, z, y)


def place(x, z):
    return (b"\x1f" + struct.pack(">iiiB", x, 3, z, 1)
            + struct.pack(">ffffffi", .5, 1, .5, .5, 4, .5, 0)
            + struct.pack(">HBH", 1, 64, 0) + bytes(2))


def block_updates(client, x, y, z, block, since):
    return any(p[0] == 0x13 and struct.unpack_from(">ii", p, 1) == (x, z)
               and p[9] == y and p[10] == block for p in client.records[since:])


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    clients, processes = [], []
    with tempfile.TemporaryDirectory(prefix="aetheris-wasm-game-") as directory:
        path = Path(directory)
        trap = path / "trap.wat"
        trap.write_text('''(module
          (import "aetheris" "subscribe_event" (func $subscribe (param i32 i32) (result i32)))
          (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
          (memory (export "memory") 1)
          (data (i32.const 0) "DIAGNOSTICO_EVENTO")
          (func (export "on_load"))
          (func (export "on_enable") i32.const 2 i32.const 1 call $subscribe drop)
          (func (export "on_disable"))
          (func (export "on_unload"))
          (func (export "on_error"))
          (func (export "on_event") (param i32 i64) (result i32)
            i32.const 0 i32.const 18 call $log drop unreachable))''')
        manifest = path / "trap.toml"
        manifest.write_text('''name="FalhaContida"
version="1.0.0"
author="Testes Aetheris"
description="Falha deliberada para validar contenção de trap"
api_version=1
runtime="wasm"
[permissions]
events=true
[limits]
memory_mb=2
execution_fuel=10000
''')
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{port}")
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('path = "../data/world"', f'path = "{path / "world"}"')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        config += f'\n[[plugins]]\nmanifest="{ROOT / "plugins/example-events/plugin.toml"}"\nmodule="{ROOT / "plugins/example-events/plugin.wat"}"\n'
        config += f'\n[[plugins]]\nmanifest="{manifest}"\nmodule="{trap}"\n'
        with (path / "server.log").open("w+") as output:
            try:
                process = start(binary, config, path, output); processes.append(process); wait_ready(process, port)
                client = Client(udp); clients.append(client); client.handshake(); client.application(login(root))
                client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)
                # O trap cancela a ação atual fora da área protegida e desativa só o módulo.
                since = len(client.records); client.application(remove(3, 3, 0))
                client.until(lambda: block_updates(client, 3, 3, 0, 2, since))
                assert process.poll() is None and http(port, "/ready")[0] == 200
                metric = http(port, "/metrics")[1]
                assert b"aetheris_plugin_errors_total 1" in metric
                # O exemplo protege spawn, enquanto o bloco fora da área segue utilizável.
                since = len(client.records); client.application(remove(0, 3, 0))
                client.until(lambda: block_updates(client, 0, 3, 0, 2, since))
                since = len(client.records); client.application(place(2, 0))
                client.until(lambda: block_updates(client, 2, 4, 0, 0, since))
                since = len(client.records); client.application(remove(3, 3, 0))
                client.until(lambda: block_updates(client, 3, 3, 0, 0, since))
                client.application(chat("bloquear: mensagem de teste"))
                time.sleep(.65)
                client.application(chat("chat permitido"))
                client.until(lambda: any("chat permitido" in text for text in messages(client)))
                assert not any("bloquear:" in text for text in messages(client))
                time.sleep(.65); client.application(chat("/ola"))
                client.until(lambda: any("Olá" in text for text in messages(client)))
                assert not any("DIAGNOSTICO_EVENTO" in text for text in messages(client)), "diagnóstico de evento vazou para jogador"
                # Pacotes históricos de controle/animação não derrubam a conexão.
                client.application(b"\x20" + struct.pack(">Qiiiii", 0, 9, 0, 0, 0, -1))
                client.until(lambda: any(p[0] == 0x22 and len(p) == 12 and p[10] == 8 for p in client.records))
                observer = Client(udp); clients.append(observer); observer.handshake()
                observer.application(login(root, name="ObservadorBR", identity="11223344-5566-4788-99aa-bbccddeeff00"))
                observer.until(lambda: b"\x02\x00\x00\x00\x03" in observer.records)
                client.application(b"\x33" + struct.pack(">ffB", .5, 0, 0x80))
                client.application(b"\x27\x01" + bytes(8))
                observer.until(lambda: any(p[0] == 0x27 and p[1] == 1 and int.from_bytes(p[2:], "big") != 0 for p in observer.records))
                observer.close(); client.close(); stop(process)
                output.flush(); output.seek(0)
                assert "DIAGNOSTICO_EVENTO" in output.read(), "callback de diagnóstico não foi exercitado"
                output.seek(0, 2)
                process = start(binary, config, path, output); processes.append(process); wait_ready(process, port)
                again = Client(udp); clients.append(again); again.handshake(); again.application(login(root))
                again.until(lambda: b"\x02\x00\x00\x00\x03" in again.records)
                terrain = chunks(again)[(0, 0)]
                assert terrain[3] == 2 and terrain[(2 << 11) | 4] == 0 and terrain[(3 << 11) | 3] == 0
                again.close(); stop(process)
                return {"result": "PASS", "wasm_cancellation_and_persistence": "PASS", "trap_containment": "PASS", "chat_and_command": "PASS", "legacy_controls": "PASS", "original_client": "NOT VERIFIED"}
            except Exception:
                output.seek(0); print(output.read()); raise
            finally:
                for client in clients: client.socket.close()
                for process in processes:
                    if process.poll() is None: process.terminate(); process.wait(timeout=15)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), ensure_ascii=False, indent=2))
