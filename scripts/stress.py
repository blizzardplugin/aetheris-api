#!/usr/bin/env python3
"""Carga local reproduzível de clientes sintéticos; não é teste do APK original."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import signal
import socket
import subprocess
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client, login, public, chat
from smoke import ROOT, free_port, http


def run(binary, count, duration):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    clients = []
    with tempfile.TemporaryDirectory(prefix="aetheris-load-") as directory:
        path = Path(directory)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{port}")
        config = config.replace('path = "../data/world"', 'path = "' + (path / "world").as_posix() + '"')
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        # Todos os clientes compartilham o IP do harness; documenta cota, não desativa o limiter.
        config = config.replace("packets_per_second = 100", "packets_per_second = 500")
        (path / "server.toml").write_text(config)
        environment = os.environ.copy()
        for key in ["AETHERIS_ADMIN_TOKEN", "AETHERIS_UDP_BIND", "AETHERIS_ADMIN_BIND", "AETHERIS_WORLD_PATH"]:
            environment.pop(key, None)
        environment["RUST_LOG"] = "warn"
        with (path / "server.log").open("w+") as output:
            process = subprocess.Popen([str(binary), "--config", str(path / "server.toml"), "--no-console"], env=environment, cwd=ROOT, stdout=output, stderr=output)
            try:
                deadline = time.monotonic() + 15
                while time.monotonic() < deadline:
                    try:
                        if http(port, "/ready")[0] == 200:
                            break
                    except OSError:
                        pass
                    assert process.poll() is None
                    time.sleep(0.05)
                else:
                    raise AssertionError("startup falhou")
                starts = {}
                for i in range(count):
                    client = Client(udp); client.handshake(); client.socket.settimeout(0.002)
                    starts[i] = time.monotonic()
                    client.application(login(root, name=f"Brasil{i}", identity=f"00112233-4455-4677-8899-{i + 1:012x}"))
                    client.application(b"\x3d\x00\x00\x00\x02")
                    clients.append(client)
                latencies = {}
                deadline = time.monotonic() + 20
                while len(latencies) != count and time.monotonic() < deadline:
                    for i, client in enumerate(clients):
                        client.receive()
                        if i not in latencies and any(p == b"\x02\x00\x00\x00\x03" for p in client.records):
                            latencies[i] = time.monotonic() - starts[i]
                assert len(latencies) == count, "nem todos os clientes chegaram ao spawn"
                initial = json.loads(http(port, "/api/v1/status")[1])
                assert initial["players_online"] == count
                start = time.monotonic(); next_message = start; batches = 0
                while time.monotonic() - start < duration:
                    now = time.monotonic()
                    if now >= next_message:
                        for i, client in enumerate(clients):
                            client.application(chat(f"carga Brasil{i} {batches}"))
                        batches += 1; next_message += 1
                    for client in clients:
                        client.receive()
                elapsed = time.monotonic() - start
                final = json.loads(http(port, "/api/v1/status")[1])
                assert final["players_online"] == count and final["engine_healthy"]
                assert all(any(p[0] == 7 for p in c.records) for c in clients)
                metrics = http(port, "/metrics")[1].decode()
                def value(name):
                    return float(next(line.split()[-1] for line in metrics.splitlines() if line.startswith(name + " ")))
                result = {"result": "PASS", "scenario": "clientes sintéticos locais, mundo plano, chat por jogador 1/s, sem movimento contínuo", "clients": count, "duration_seconds": elapsed, "tps_measured_window": (final["ticks"] - initial["ticks"]) / elapsed, "synthetic_spawn_latency_seconds": list(latencies.values()), "rss_bytes_final": value("aetheris_memory_bytes"), "tick_overruns_lifetime": value("aetheris_tick_overruns_total"), "intervals_skipped_lifetime": value("aetheris_tick_skipped_total"), "packet_rate_limit_per_ip": 500, "tick_count_lifetime": final["ticks"], "real_client": "NOT VERIFIED", "instance_density": "NOT MEASURED", "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest()}
                for client in clients:
                    client.close()
                process.send_signal(signal.SIGTERM); assert process.wait(timeout=15) == 0
                return result
            except Exception:
                output.seek(0); print(output.read()); raise
            finally:
                if process.poll() is None:
                    process.kill(); process.wait(timeout=5)
                for client in clients:
                    client.socket.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    parser.add_argument("--clients", type=int, default=4)
    parser.add_argument("--duration", type=int, default=10)
    parser.add_argument("--output", type=Path, default=ROOT / "data/stress.json")
    args = parser.parse_args()
    if not 1 <= args.clients <= 4 or not 5 <= args.duration <= 60:
        parser.error("harness inicial: 1..4 clientes, 5..60 segundos")
    result = run(args.binary.resolve(), args.clients, args.duration)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(result, ensure_ascii=False, indent=2))
