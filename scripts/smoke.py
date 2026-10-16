#!/usr/bin/env python3
"""Verificação funcional do executável: HTTP, UDP, plugin e shutdown real."""
import argparse
import json
import os
from pathlib import Path
import secrets
import signal
import socket
import struct
import subprocess
import tempfile
import time
import urllib.error
import urllib.request

ROOT = Path(__file__).resolve().parents[1]
MAGIC = bytes.fromhex("00ffff00fefefefefdfdfdfd12345678")


def free_port(kind):
    with socket.socket(socket.AF_INET, kind) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def http(port, path, token=None):
    headers = {"Authorization": "Bearer " + token} if token else {}
    request = urllib.request.Request(f"http://127.0.0.1:{port}{path}", headers=headers)
    try:
        with urllib.request.urlopen(request, timeout=2) as response:
            return response.status, response.read()
    except urllib.error.HTTPError as error:
        return error.code, error.read()


def address(ip, port):
    return b"\x04" + bytes(byte ^ 255 for byte in socket.inet_aton(ip)) + struct.pack(">H", port)


def datagram(sequence, payload):
    index = sequence.to_bytes(3, "little")
    return b"\x84" + index + b"\x60" + struct.pack(">H", len(payload) * 8) + index + index + b"\x00" + payload


def connected_replies(sock, expected):
    replies = [sock.recv(2048) for _ in range(expected)]
    assert sum(reply[0] == 0xC0 for reply in replies) == 1
    return [reply for reply in replies if reply[0] != 0xC0]


def run(binary):
    udp_port = free_port(socket.SOCK_DGRAM)
    http_port = free_port(socket.SOCK_STREAM)
    token = secrets.token_urlsafe(32)
    config = (ROOT / "config/server.toml").read_text()
    config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp_port}")
    config = config.replace("127.0.0.1:9090", f"127.0.0.1:{http_port}")
    config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
    with tempfile.TemporaryDirectory(prefix="aetheris-smoke-") as directory:
        path = Path(directory)
        config=config.replace('path = "../data/world"','path = "'+(path / "world").as_posix()+'"')
        (path / "server.toml").write_text(config)
        environment = os.environ.copy()
        for key in ["AETHERIS_UDP_BIND","AETHERIS_ADMIN_BIND","AETHERIS_WORLD_PATH"]: environment.pop(key,None)
        environment["AETHERIS_ADMIN_TOKEN"] = token
        environment["RUST_LOG"] = "info"
        with (path / "stdout.log").open("w+") as output, (path / "stderr.log").open("w+") as errors:
            process = subprocess.Popen(
                [str(binary), "--config", str(path / "server.toml")],
                cwd=ROOT, env=environment, stdin=subprocess.PIPE,
                stdout=output, stderr=errors, text=True,
            )
            try:
                deadline = time.monotonic() + 15
                while True:
                    if process.poll() is not None:
                        raise AssertionError("servidor encerrou durante startup")
                    try:
                        if http(http_port, "/health")[0] == 200 and http(http_port,"/ready")[0]==200:
                            break
                    except (OSError, urllib.error.URLError):
                        pass
                    if time.monotonic() > deadline:
                        raise AssertionError("startup excedeu prazo")
                    time.sleep(0.05)
                assert http(http_port, "/ready")[0] == 200
                assert http(http_port, "/metrics")[0] == 401
                assert http(http_port, "/api/v1/status", "invalido")[0] == 401
                code, body = http(http_port, "/api/v1/status", token)
                state = json.loads(body)
                assert code == 200 and state["engine_healthy"]
                assert not state["gameplay_ready"] and state["protocol"] == 84
                assert state["plugins_active"] == 8  # sete módulos integrados + hello-world WASM
                with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as sock:
                    sock.settimeout(2)
                    sock.sendto(b"\x01" + struct.pack(">Q", 123) + MAGIC, ("127.0.0.1", udp_port))
                    pong = sock.recv(2048)
                    assert pong[0] == 0x1C and struct.unpack(">Q", pong[1:9])[0] == 123
                    assert b"MCPE;Aetheris Enterprise;84;0.15.10;0;20" in pong
                    request1 = (b"\x05" + MAGIC + b"\x06").ljust(1200, b"\x00")
                    sock.sendto(request1, ("127.0.0.1", udp_port))
                    reply1 = sock.recv(2048)
                    assert reply1[0] == 6 and reply1[1:17] == MAGIC
                    assert struct.unpack(">H", reply1[26:28])[0] == 1200
                    request2 = b"\x07" + MAGIC + address("127.0.0.1", udp_port) + struct.pack(">HQ", 1200, 456)
                    sock.sendto(request2, ("127.0.0.1", udp_port))
                    reply2 = sock.recv(2048)
                    assert reply2[0] == 8 and len(reply2) == 35
                    assert struct.unpack(">H", reply2[32:34])[0] == 1200
                    endpoint = ("127.0.0.1", udp_port)
                    connect = b"\x09" + struct.pack(">QQB", 456, 123, 0)
                    sock.sendto(datagram(0, connect), endpoint)
                    replies = connected_replies(sock, 2)
                    assert replies[0][7] == 0x10  # Server handshake, frame unreliable.
                    handshake = b"\x13" + address("127.0.0.1", udp_port)
                    handshake += address("0.0.0.0", 0) * 10 + bytes(16)
                    sock.sendto(datagram(1, handshake), endpoint)
                    assert not connected_replies(sock, 1)
                    assert "aetheris_active_connections 1" in http(http_port, "/metrics", token)[1].decode()
                    sock.sendto(datagram(2, b"\x00" + struct.pack(">Q", 321)), endpoint)
                    replies = connected_replies(sock, 2)
                    assert replies[0][7:] == b"\x03" + struct.pack(">Q", 321)
                    # Aplicação não implementada recebe Disconnect; não simula sucesso de login.
                    sock.sendto(datagram(3, b"\xfe\x07"), endpoint)
                    replies = connected_replies(sock, 2)
                    assert replies[0][14:16] == b"\xfe\x05"
                    sock.sendto(b"\xc0\x00\x01\x01" + replies[0][1:4], endpoint)
                    # Formato inválido destrói a sessão e incrementa rejeições.
                    sock.sendto(b"\x84\x04\x00\x00", endpoint)
                process.stdin.write("ola\nstatus\n")
                process.stdin.flush()
                time.sleep(1.2)
                code, body = http(http_port, "/metrics", token)
                metrics = body.decode()
                assert code == 200 and "aetheris_tick_duration_seconds_count" in metrics
                assert "aetheris_packets_received_total 9" in metrics
                assert "aetheris_packets_sent_total 10" in metrics
                assert "aetheris_packets_rejected_total 2" in metrics
                assert "aetheris_active_connections 0" in metrics
                code, body = http(http_port, "/api/v1/status", token)
                assert json.loads(body)["ticks"] >= 20
                process.send_signal(signal.SIGTERM if os.name == "posix" else signal.SIGINT)
                assert process.wait(timeout=10) == 0
                output.seek(0)
                logs = [json.loads(line) for line in output if line.strip()]
                assert any("Olá do plugin" in str(record) for record in logs)
                assert any("Encerramento ordenado" in str(record) for record in logs)
                assert token not in json.dumps(logs)
                return {"result": "PASS", "http_auth": "PASS", "offline_raknet": "PASS", "synthetic_connected_handshake": "PASS", "application_fail_closed": "PASS", "wasm_command": "PASS", "graceful_shutdown": "PASS", "real_client_compatibility": "NOT VERIFIED"}
            except Exception:
                output.seek(0); errors.seek(0)
                # Não imprime ambiente, token nem payloads de login.
                print(output.read(), errors.read())
                raise
            finally:
                if process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)
                if process.stdin:
                    process.stdin.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    args = parser.parse_args()
    print(json.dumps(run(args.binary.resolve()), ensure_ascii=False, indent=2))
