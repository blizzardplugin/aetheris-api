#!/usr/bin/env python3
"""Real columns packets: torch propagation/removal, source regeneration and restart."""
import argparse
import json
from pathlib import Path
import socket
import struct
import tempfile
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import chunks, public, start, stop, wait_ready
from inventory_crafting_smoke import connect
from survival_systems_smoke import pose, barrier
from catalog_smoke import confirmed
from gameplay_latency import remove, update
from water_smoke import use
from smoke import ROOT, free_port


def light(data, x, y, z):
    i = (x << 11) | (z << 7) | y
    return (data[65536 + i // 2] >> (4 * (i % 2))) & 15


def run(binary):
    root = ec.generate_private_key(ec.SECP384R1())
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    with tempfile.TemporaryDirectory(prefix="aetheris-fluid-physics-") as directory:
        path = Path(directory)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{port}")
        config = config.replace("../data/world", (path / "world").as_posix()).replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
        process = client = None
        with (path / "server.log").open("w+") as log:
            try:
                process = start(binary, config, path, log)
                wait_ready(process, port)
                client = connect(udp, root)
                confirmed(client, (50, 1, 0))
                marker = len(client.records)
                use(client, 2, 3, 0, (50, 1, 0))
                client.until(lambda: any(update(p, 2, 4, 0, 50) for p in client.records[marker:]))
                client.until(lambda: light(chunks(client)[(0, 0)], 3, 4, 0) == 14, seconds=20)
                client.application(remove(2, 4, 0))
                client.until(lambda: any(update(p, 2, 4, 0, 0) for p in client.records[marker:]))
                client.until(lambda: light(chunks(client)[(0, 0)], 3, 4, 0) == 0, seconds=20)
                full = (325, 1, 8)
                confirmed(client, full)
                use(client, 2, 3, 0, full)
                client.until(lambda: any(update(p, 2, 4, 0, 8) and p[-1] & 15 == 0 for p in client.records[marker:]))
                marker = len(client.records)
                use(client, 4, 3, 0, full)
                client.until(lambda: any(update(p, 3, 4, 0, 8) and p[-1] & 15 == 0 for p in client.records[marker:]), seconds=20)
                # A water column above spawn provides real submersion after restart.
                marker=len(client.records)
                use(client,0,5,0,full)
                client.until(lambda:any(update(p,0,5,0,8) for p in client.records[marker:]))
                client.close()
                client = None
                stop(process)
                config=config.replace('[gameplay]','[gameplay]\ngame_mode="survival"')
                process = start(binary, config, path, log)
                wait_ready(process, port)
                client = connect(udp, root)
                terrain = chunks(client)[(0, 0)]
                i = (3 << 11) | 4
                assert terrain[i] in (8, 9)
                assert (terrain[32768 + i // 2] >> (4 * (i % 2))) & 15 == 0
                assert light(terrain, 3, 4, 0) == 0
                marker=len(client.records)
                pose(client,0.5,4.2,0.5)
                barrier(client)
                pose(client,1000,40,1000)
                client.until(lambda:any(len(p)==35 and p[0]==0x10 and p[33]==1 and abs(struct.unpack_from('>f',p,13)[0]-5.82)<0.01 for p in client.records[marker:]))
                client.until(lambda:any(len(p)==13 and p[0]==0x22 and p[9]==0x21 and struct.unpack_from('<H',p,10)[0]<300 for p in client.records[marker:]),seconds=5)
                client.close()
                client = None
                stop(process)
                return {"result": "PASS", "torch_light_in_real_columns": "PASS", "removed_torch_has_no_ghost_light": "PASS", "two_water_sources_regenerate_middle": "PASS", "regenerated_source_and_light_after_restart": "PASS", "survival_swim_ascent_and_teleport_rejection": "PASS", "submerged_oxygen_metadata": "PASS", "original_iphone": "NOT VERIFIED"}
            except Exception:
                log.seek(0)
                print(log.read())
                raise
            finally:
                if client:
                    client.socket.close()
                if process and process.poll() is None:
                    process.kill()
                    process.wait(timeout=5)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/aetheris-server")
    print(json.dumps(run(parser.parse_args().binary.resolve()), ensure_ascii=False, indent=2))
