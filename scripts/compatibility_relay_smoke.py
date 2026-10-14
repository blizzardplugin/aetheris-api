#!/usr/bin/env python3
"""Verifica coletor com servidor real e cliente sintético; não usa APK original."""
import argparse
import hashlib
import json
from pathlib import Path
import signal
import socket
import subprocess
import sys
import tempfile
import time

from cryptography.hazmat.primitives.asymmetric import ec
from compatibility_capture import report
from mcpe_smoke import ROOT, Client, chat, chunks, login, movement, public, start, stop, wait_ready
from smoke import free_port


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-relay-") as directory:
        path = Path(directory)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{admin}")
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('path = "../data/world"', 'path = "' + (path / "world").as_posix() + '"')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        with (path / "server.log").open("w+") as output:
            server = start(binary, config, path, output)
            capture = client = None
            try:
                wait_ready(server, admin)
                capture = subprocess.Popen([
                    sys.executable, str(ROOT / "scripts/compatibility_capture.py"), "capture",
                    "--listen", f"127.0.0.2:{udp}", "--server", f"127.0.0.1:{udp}",
                    "--duration", "15", "--client-kind", "synthetic", "--output", str(path / "capture.jsonl"),
                ], stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
                assert "Relay ativo" in capture.stdout.readline(), "coletor não iniciou"
                client = Client(udp)
                client.endpoint = ("127.0.0.2", udp)
                client.handshake()
                client.application(login(root))
                client.until(lambda: any(p[:5] == b"\x02\x00\x00\x00\x03" for p in client.records), seconds=12)
                assert len(chunks(client)) == 25, "chunks não chegaram através do relay"
                client.application(movement(0.7, 5.62, 0.5))
                client.application(chat("Coletor verificado"))
                client.until(lambda: any(p[0] == 7 and b"Coletor verificado" in p for p in client.records))
                client.close()
                client = None
                time.sleep(0.2)
                capture.send_signal(signal.SIGINT)
                stdout, stderr = capture.communicate(timeout=5)
                assert capture.returncode == 0, "coletor encerrou com erro"
                result = report(path / "capture.jsonl")
                assert result["observed"]["login_success"] and result["observed"]["spawn_status"]
                assert result["observed"]["chunks"] == 25 and result["parser_errors"] == 0
                assert result["capture_complete"]
                assert "Coletor verificado" not in (path / "capture.jsonl").read_text() + stdout + stderr
                return {
                    **result,
                    "result": "PASS",
                    "evidence_source": "cliente sintético Python independente passando pelo relay UDP real, mesma porta e endereços loopback distintos",
                    "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
                    "original_mcpe_0_15_10": "NOT VERIFIED",
                }
            finally:
                if client:
                    client.close()
                if capture and capture.poll() is None:
                    capture.kill()
                    capture.communicate(timeout=5)
                if server.poll() is None:
                    stop(server)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), ensure_ascii=False, indent=2))
