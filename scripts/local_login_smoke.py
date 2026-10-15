#!/usr/bin/env python3
"""Exercita credencial expirada real por UDP: políticas estritas e reconexão local legada."""
import argparse
import json
from pathlib import Path
import socket
import tempfile
import time

from cryptography.hazmat.primitives.asymmetric import ec

from mcpe_smoke import Client, chunks, login, public, start, stop, wait_ready
from smoke import ROOT, free_port, http


def wait_empty(port):
    deadline = time.monotonic() + 5
    while json.loads(http(port, "/api/v1/status")[1])["players_online"] != 0:
        assert time.monotonic() < deadline, "sessão anterior não foi recolhida"
        time.sleep(0.05)


def scenario(binary, mode, root, cached):
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    clients, processes = [], []
    with tempfile.TemporaryDirectory(prefix="aetheris-local-login-") as directory:
        path = Path(directory)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{port}")
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('path = "../data/world"', f'path = "{(path / "world").as_posix()}"')
        keys = json.dumps([public(root)] if mode == "trusted" else [])
        config = config.replace('mode = "trusted"', f'mode = "{mode}"\ntrusted_keys = {keys}')
        with (path / "server.log").open("w+") as output:
            try:
                process = start(binary, config, path, output); processes.append(process)
                wait_ready(process, port)

                def attempt(packet, accepted):
                    client = Client(udp, raknet_protocol=8); clients.append(client)
                    client.handshake(); client.application(packet)
                    if accepted:
                        client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)
                        assert len(chunks(client)) == 25
                        assert json.loads(http(port, "/api/v1/status")[1])["players_online"] == 1
                    else:
                        client.until(lambda: any(p[0] == 5 for p in client.records))
                        assert not any(p[0] == 9 for p in client.records), "login recusado recebeu StartGame"
                    client.close()
                    wait_empty(port)

                if mode == "legacy_local":
                    # Certificado expirado não dispensa a assinatura da skin.
                    attempt(login(root, tampered=True, issued_at=int(time.time()) - 7200), False)
                    # Bytes idênticos, transportes distintos, sem renovar a credencial.
                    attempt(cached, True)
                    attempt(cached, True)
                    stop(process)
                    process = start(binary, config, path, output); processes.append(process)
                    wait_ready(process, port)
                    attempt(cached, True)
                else:
                    attempt(cached, False)
                    # A recusa não bloqueia uma credencial nova com assinatura válida.
                    attempt(login(root), True)
                stop(process)
                if mode == "legacy_local":
                    output.flush(); output.seek(0)
                    assert "Modo legacy_local:" in output.read(), "política local não foi anunciada"
                return {"mode": mode, "result": "PASS",
                        "expired_certificate": "ACCEPTED_AS_SELF_DECLARED" if mode == "legacy_local" else "REJECTED",
                        "same_credentials_reconnect_and_restart": "PASS" if mode == "legacy_local" else "N/A"}
            except Exception:
                output.seek(0); print(output.read())
                raise
            finally:
                for process in processes:
                    if process.poll() is None:
                        process.kill(); process.wait(timeout=5)
                for client in clients:
                    client.socket.close()


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    cached = login(root, issued_at=int(time.time()) - 7200)
    return {"result": "PASS", "checks": [scenario(binary, mode, root, cached)
            for mode in ("trusted", "self_signed", "legacy_local")],
            "original_iphone_reconnect": "NOT VERIFIED"}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    print(json.dumps(run(parser.parse_args().binary.resolve()), ensure_ascii=False, indent=2))
