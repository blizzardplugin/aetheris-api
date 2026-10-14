#!/usr/bin/env python3
"""Mede idle da fundação release; não simula jogadores nem prova escala comercial."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import signal
import socket
import subprocess
import tempfile
import time
from smoke import ROOT, free_port, http


def scalar(text, name):
    for line in text.splitlines():
        if line.startswith(name + " "):
            return float(line.split()[-1])
    raise AssertionError("métrica ausente: " + name)


def bucket_bound(text, quantile):
    count = scalar(text, "aetheris_tick_duration_seconds_count")
    for line in text.splitlines():
        if line.startswith("aetheris_tick_duration_seconds_bucket{"):
            bound = float(line.split('le="')[1].split('"')[0])
            if float(line.split()[-1]) >= count * quantile:
                return bound
    return None


def run(duration):
    binary = ROOT / "target/release/aetheris-server"
    binary_sha256 = hashlib.sha256(binary.read_bytes()).hexdigest()
    port = free_port(socket.SOCK_STREAM)
    udp = free_port(socket.SOCK_DGRAM)
    config = (ROOT / "config/server.toml").read_text()
    config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}")
    config = config.replace("127.0.0.1:9090", f"127.0.0.1:{port}")
    config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
    with tempfile.TemporaryDirectory(prefix="aetheris-bench-") as directory:
        path = Path(directory) / "server.toml"
        config=config.replace('path = "../data/world"','path = "'+(path.parent / "world").as_posix()+'"')
        path.write_text(config)
        environment = os.environ.copy()
        for key in ["AETHERIS_UDP_BIND","AETHERIS_ADMIN_BIND","AETHERIS_WORLD_PATH"]: environment.pop(key,None)
        environment.pop("AETHERIS_ADMIN_TOKEN", None)
        environment["RUST_LOG"] = "warn"
        process = subprocess.Popen([str(ROOT / "target/release/aetheris-server"), "--config", str(path), "--no-console"], env=environment, cwd=ROOT, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            deadline = time.monotonic() + 15
            while True:
                try:
                    if http(port, "/health")[0] == 200:
                        break
                except OSError:
                    pass
                if process.poll() is not None or time.monotonic() > deadline:
                    raise AssertionError("startup falhou no benchmark")
                time.sleep(0.05)
            time.sleep(2)  # Warmup e duas amostras de CPU.
            start = time.monotonic()
            first = http(port, "/metrics")[1].decode()
            first_ticks = json.loads(http(port, "/api/v1/status")[1])["ticks"]
            samples = []
            while time.monotonic() - start < duration:
                time.sleep(1)
                samples.append(http(port, "/metrics")[1].decode())
            elapsed = time.monotonic() - start
            last = samples[-1]
            ticks = json.loads(http(port, "/api/v1/status")[1])["ticks"] - first_ticks
            process.send_signal(signal.SIGTERM)
            assert process.wait(timeout=10) == 0
            result = {
                "binary_sha256": binary_sha256,
                "scenario": "idle, zero jogadores, mundo plano inicial, plugin hello-world assinando ticks, sem tráfego UDP",
                "platform": platform.platform(), "logical_cpus_visible": os.cpu_count(),
                "toolchain": "Rust 1.99.0", "profile": "release (thin LTO)",
                "warmup_seconds": 2, "measurement_seconds": elapsed, "completed_ticks": ticks,
                "tps_window": ticks / elapsed,
                "rss_bytes_max": max(scalar(s, "aetheris_memory_bytes") for s in samples),
                "cpu_cores_mean": sum(scalar(s, "aetheris_cpu_usage") for s in samples) / len(samples),
                "tick_seconds_mean_lifetime": scalar(last, "aetheris_tick_duration_seconds_sum") / scalar(last, "aetheris_tick_duration_seconds_count"),
                "tick_p50_upper_bound_seconds_lifetime": bucket_bound(last, 0.50),
                "tick_p95_upper_bound_seconds_lifetime": bucket_bound(last, 0.95),
                "tick_p99_upper_bound_seconds_lifetime": bucket_bound(last, 0.99),
                "tick_overruns_window": scalar(last, "aetheris_tick_overruns_total") - scalar(first, "aetheris_tick_overruns_total"),
                "skipped_intervals_window": scalar(last, "aetheris_tick_skipped_total") - scalar(first, "aetheris_tick_skipped_total"),
                "pocketmine_baseline": "NOT MEASURED", "player_load": "NOT MEASURED", "instance_density": "NOT MEASURED", "real_client_join_latency": "NOT MEASURED",
            }
            return result
        finally:
            if process.poll() is None:
                process.kill(); process.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--duration", type=int, default=10)
    parser.add_argument("--output", type=Path, default=ROOT / "data/idle-benchmark.json")
    args = parser.parse_args()
    if not 5 <= args.duration <= 120:
        parser.error("duração permitida: 5..120 segundos")
    result = run(args.duration)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    print(json.dumps(result, ensure_ascii=False, indent=2))
