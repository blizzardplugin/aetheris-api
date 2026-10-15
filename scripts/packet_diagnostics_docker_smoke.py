#!/usr/bin/env python3
"""Verifica captura bidirecional em eth0 com peers Docker; não é um cliente original."""
import json
from pathlib import Path
import secrets
import subprocess
import time

ROOT = Path(__file__).resolve().parents[1]


def docker(*args):
    return subprocess.run(["docker", *args], check=True, capture_output=True, text=True).stdout.strip()


def run():
    suffix = secrets.token_hex(6)
    network, server, capture = ("aetheris-diag-" + kind + "-" + suffix for kind in ("net", "server", "capture"))
    created_network = created_server = False
    process = None
    mount = f"type=bind,source={ROOT},target=/work,readonly"
    image = "python:3.13-slim"
    server_code = 'import socket,time; from compatibility_capture_test import frame; s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.bind(("0.0.0.0",19132)); print("ready",flush=True); data,peer=s.recvfrom(2048); s.sendto(frame(b"\\xfe\\x05\\x00\\x00"),peer); time.sleep(15)'
    client_code = 'import socket,sys; from compatibility_capture_test import frame; s=socket.socket(socket.AF_INET,socket.SOCK_DGRAM); s.settimeout(3); s.sendto(frame(b"\\xfe\\x04TokenPrivado"),(sys.argv[1],19132)); s.recvfrom(2048)'
    try:
        docker("network", "create", network)
        created_network = True
        docker("run", "-d", "--rm", "--name", server, "--network", network, "--mount", mount,
               "-e", "PYTHONPATH=/work/scripts", image, "python", "-u", "-c", server_code)
        created_server = True
        for _ in range(30):
            if "ready" in docker("logs", server):
                break
            time.sleep(0.1)
        else:
            raise AssertionError("Fixture UDP não inicializou")
        address = docker("inspect", "--format", "{{range .NetworkSettings.Networks}}{{.IPAddress}}{{end}}", server)
        process = subprocess.Popen(["docker", "run", "--rm", "--name", capture, "--network", "container:" + server,
                                    "--cap-add", "NET_RAW", "--mount", mount, "-w", "/work", image,
                                    "python", "-u", "scripts/packet_diagnostics.py", "--duration", "15"],
                                   stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        assert "Aguardando" in process.stdout.readline(), "Captura não inicializou"
        docker("run", "--rm", "--network", network, "--mount", mount, "-e", "PYTHONPATH=/work/scripts",
               image, "python", "-c", client_code, address)
        output, stderr = process.communicate(timeout=20)
        assert process.returncode == 0, "Captura falhou"
        assert '"id": "0x04"' in output, "Pacote de entrada não foi observado: " + output
        assert '"disconnect_observed": true' in output, "Disconnect de saída não foi observado em eth0: " + output
        assert "TokenPrivado" not in output + stderr, "Conteúdo privado vazou na saída"
        assert address not in output + stderr, "Endereço de peer vazou na saída"
        return {"result": "PASS", "interface": "eth0", "incoming_application_id": "PASS", "outgoing_disconnect": "PASS",
                "private_content_absent": "PASS", "fixture": "peers Docker em bridge isolada; não cliente Minecraft"}
    finally:
        if process is not None:
            if process.poll() is None:
                process.kill()
                process.communicate(timeout=5)
            subprocess.run(["docker", "rm", "-f", capture], capture_output=True)
        if created_server:
            subprocess.run(["docker", "rm", "-f", server], capture_output=True)
        if created_network:
            subprocess.run(["docker", "network", "rm", network], capture_output=True)


if __name__ == "__main__":
    print(json.dumps(run(), ensure_ascii=False, indent=2))
