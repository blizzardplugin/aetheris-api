#!/usr/bin/env python3
"""Valida artefato convertido no binário Aetheris existente, com cliente UDP assinado."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "scripts"))


def python_executable(value):
    executable = shutil.which(value)
    if executable is None:
        raise argparse.ArgumentTypeError(f"Executável Python não encontrado: {value}")
    # Keep virtualenv symlinks intact while resolving names through PATH.
    return Path(executable).absolute()


def run(binary, converter_python):
    from cryptography.hazmat.primitives.asymmetric import ec
    from mcpe_smoke import Client, chat, login, public, start, stop, wait_ready
    from smoke import free_port, http

    tool = Path(__file__).resolve().parent
    with tempfile.TemporaryDirectory(prefix="aetheris-php-host-") as folder:
        path = Path(folder)
        env = os.environ.copy(); env["PYTHONPATH"] = str(tool)
        conversion = subprocess.run([str(converter_python), "-m", "aetheris_php", "transpile", str(tool / "examples/HelloBR"), "--out", str(path / "converted")], env=env, capture_output=True, text=True, check=True)
        assert json.loads(conversion.stdout)["status"] == "converted"
        private = ec.generate_private_key(ec.SECP384R1())
        udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
        config = (ROOT / "config/server.toml").read_text().split("\n[[plugins]]")[0]
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{admin}")
        config = config.replace("../data/world", (path / "world").as_posix())
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(private) + '"]')
        config += f'\n[[plugins]]\nmanifest = "{path}/converted/plugin.toml"\nmodule = "{path}/converted/plugin.wasm"\n'
        process = client = None
        with (path / "server.log").open("w+") as log:
            try:
                process = start(binary, config, path, log); wait_ready(process, admin)
                client = Client(udp); client.handshake(); client.application(login(private))
                client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)
                for command, expected in [("ola", "Olá, Brasil!"), ("oi", "Olá, Brasil!"), ("regras", "Respeite os demais jogadores.")]:
                    time.sleep(0.55)
                    marker = len(client.records); client.application(chat("/" + command))
                    client.until(lambda: any(expected == p[4:].decode() for p in client.records[marker:] if p[:2] == b"\x07\x00"))
                assert b"aetheris_plugin_errors_total 0" in http(admin, "/metrics")[1]
                client.close(); client = None; stop(process)
                log.seek(0); content = log.read(); assert "HelloBR carregado." in content
                return {"result": "PASS", "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(), "target": "public WASM ABI v1", "generated_wasm_loaded_in_aetheris": "PASS", "generated_wasm_sha256": hashlib.sha256((path / "converted/plugin.wasm").read_bytes()).hexdigest(), "signed_mcpe_login": "PASS", "literal_commands_and_alias": "PASS", "lifecycle_on_enable": "PASS", "server_shutdown": "PASS", "engine_files_modified": False, "original_iphone": "NOT VERIFIED"}
            except Exception:
                log.seek(0); print(log.read()); raise
            finally:
                if client: client.socket.close()
                if process and process.poll() is None: process.kill(); process.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    parser.add_argument("--converter-python", type=python_executable, default=sys.executable)
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve(), args.converter_python), ensure_ascii=False, indent=2))
