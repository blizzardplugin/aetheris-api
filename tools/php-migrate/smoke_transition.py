#!/usr/bin/env python3
"""Customer transition CLI → relocated package → real UDP/WASM → restart."""
import hashlib
import json
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import tomllib
import zlib
import yaml

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "scripts"), str(Path(__file__).parent / "tests"), str(Path(__file__).parent)]

from cryptography.hazmat.primitives.asymmetric import ec
from aetheris_php.source import read_project
from mcpe_smoke import Client, chat, login, public, start, stop, wait_ready
from migration_smoke import prepare, compound, tag, digests
from smoke import free_port, http
from survival_systems_smoke import content
from test_phar import pack


def run():
    results = {}
    tool = ROOT / "tools/php-migrate/aetheris-php"
    for format in ("anvil", "leveldb"):
        with tempfile.TemporaryDirectory(prefix="aetheris-customer-transition-") as directory:
            path = Path(directory)
            source = path / "world source"; source.mkdir(); prepare(source, format)
            if format == "anvil":
                nether = source / "DIM-1"; nether.mkdir()
                shutil.copytree(source / "region", nether / "region")
                shutil.copy2(source / "level.dat", nether / "level.dat")
            plugins = path / "plugins"; plugins.mkdir()
            shutil.copytree(tool.parent / "examples/HelloBR", plugins / "HelloBR")
            guard, manifest = read_project(tool.parent / "examples/GuardBR")
            manifest["depend"] = ["HelloBR"]
            guard["plugin.yml"] = yaml.safe_dump(manifest).encode()
            (plugins / "GuardBR.phar").write_bytes(pack(guard, 0x1000))
            (plugins / "GuardBR").mkdir()
            (plugins / "GuardBR/config.yml").write_bytes(b"protected: 4\n")
            (plugins / "GuardBR/state.bin").write_bytes(bytes(range(256)))
            players = path / "players"; players.mkdir()
            item = tag(1, "Slot", b"\x09") + tag(2, "id", struct.pack(">h", 267))
            item += tag(1, "Count", b"\x01") + tag(2, "Damage", bytes(2)) + b"\0"
            inventory = tag(9, "Inventory", b"\x0a" + struct.pack(">i", 1) + item)
            (players / "clientebr.dat").write_bytes(zlib.compress(compound(inventory)))
            identities = path / "identities.json"
            identities.write_text(json.dumps({"ClienteBR": "01" + "00112233445546778899aabbccddeeff"}))
            before = [digests(p) for p in (source, plugins, players)]
            output = path / "prepared"
            command = [sys.executable, str(tool), "transition", str(source), "--out", str(output),
                       "--client", "fixture-client", "--format", format, "--plugins", str(plugins),
                       "--players", str(players), "--identities", str(identities)]
            converted = subprocess.run(command, capture_output=True, text=True, timeout=120)
            assert converted.returncode == 0, converted.stdout + converted.stderr
            report = json.loads(converted.stdout)
            assert report["status"] == "prepared" and report["configuration_checked"]
            assert not report["production_ready"] and not report["plugin_runtime_checked"]
            assert report["plugins"] == {"discovered": 2, "converted": 2, "blocked": 0}
            assert report["world"]["players"] == 1
            assert report["world"]["plugin_files"] == 2 * (1 + len(report["world"].get("dimensions", [])))
            # Relocation must not leave runtime paths pointing to the old destination.
            relocated = path / "relocated package"; output.rename(relocated)
            cfg = (relocated / "server-candidate.toml").read_text()
            parsed = tomllib.loads(cfg)
            assert [tomllib.loads((relocated / p["manifest"]).read_text())["name"]
                    for p in parsed["plugins"]] == ["HelloBR", "GuardBR"]
            for plugin in parsed["plugins"]:
                assert (relocated / plugin["manifest"]).is_file()
                assert (relocated / plugin["module"]).is_file()
            assert not output.exists()
            if format == "anvil":
                managed = json.loads((relocated / "aetheris.yml").read_text())
                child = tomllib.loads((relocated / managed["worlds"]["nether"]["config"]).read_text())
                assert child["world"]["path"] == "migration/worlds/nether"
                assert (relocated / child["world"]["path"]).is_dir()
                access = relocated / "migration/world.administration"; access.mkdir()
                (access / "access.json").write_text(json.dumps({"operators": ["clientebr"]}))
            key = ec.generate_private_key(ec.SECP384R1())
            udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
            cfg = cfg.replace("127.0.0.1:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{admin}")
            cfg = cfg.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(key) + '"]')
            cfg = cfg.replace("mob_spawning = true", "mob_spawning = false")
            cfg = cfg.replace("[gameplay]", '[gameplay]\ngame_mode = "survival"')
            offline = [(p, p.with_name(p.name + "-offline")) for p in (source, plugins, players)]
            for original, hidden in offline:
                original.rename(hidden)
            (relocated / "migration/archive").rename(relocated / "migration/archive-offline")
            with (path / "server.log").open("w+") as log:
                for iteration in range(2):
                    process = client = None
                    try:
                        process = start(ROOT / "target/release/aetheris-server", cfg, relocated, log)
                        wait_ready(process, admin)
                        client = Client(udp, ack_interval=0.02); client.handshake()
                        client.application(login(key)); client.application(b"\x3d" + struct.pack(">i", 2))
                        client.until(lambda: b"\x02\0\0\0\x03" in client.records)
                        client.until(lambda: content(client) is not None)
                        assert content(client)[0][:3] == (267, 1, 0)
                        for label, expected in [("oi", "Olá, Brasil!"), ("guardbr Brasil", "Olá, Brasil #")]:
                            time.sleep(.55)
                            marker = len(client.records); client.application(chat("/" + label))
                            client.until(lambda: any(p[:2] == b"\x07\0" and expected.encode() in p for p in client.records[marker:]))
                        if format == "anvil":
                            time.sleep(.55)
                            marker = len(client.records); client.application(chat("/worldload nether"))
                            client.until(lambda: any(p[:2] == b"\x07\0" and b"Carregamento solicitado" in p for p in client.records[marker:]))
                            for target in ["nether", "default"]:
                                time.sleep(.55)
                                marker = len(client.records); client.application(chat("/worldtp " + target))
                                client.until(lambda: b"\x02\0\0\0\x03" in client.records[marker:] and any(p[:2] == bytes([0x36, 1 if target == "nether" else 0]) and len(p) == 15 and p[-1] == 0 for p in client.records[marker:]))
                            assert content(client)[0][:3] == (267, 1, 0)
                        assert b"aetheris_plugin_errors_total 0\n" in http(admin, "/metrics")[1]
                    except Exception:
                        log.seek(0); print(log.read()); raise
                    finally:
                        if client: client.close()
                        if process and process.poll() is None: stop(process)
            for original, hidden in offline:
                hidden.rename(original)
            assert before == [digests(p) for p in (source, plugins, players)]
            # A refused project still preserves all data and the world, but creates no activation config.
            (plugins / "broken.phar").write_bytes(b"not a PHP archive")
            blocked = path / "needs adaptation"
            command[command.index(str(output))] = str(blocked)
            partial = subprocess.run(command, capture_output=True, text=True, timeout=120)
            assert partial.returncode == 2, partial.stdout + partial.stderr
            refused = json.loads(partial.stdout)
            assert refused["world_prepared"] and refused["status"] == "needs_adaptation"
            assert not (blocked / "server-candidate.toml").exists()
            assert len(json.loads((blocked / "adaptation-tasks.json").read_text())) == 1
            assert (blocked / "plugins/originals/broken.phar").read_bytes() == b"not a PHP archive"
            # Missing identity associations must not fabricate a UUID or drop profiles.
            missing = path / "missing identities"
            command[command.index(str(blocked))] = str(missing)
            command = command[:-2]
            no_identity = subprocess.run(command, capture_output=True, text=True, timeout=120)
            assert no_identity.returncode == 2, no_identity.stdout + no_identity.stderr
            assert not json.loads(no_identity.stdout)["world_prepared"]
            assert not (missing / "server-candidate.toml").exists()
            results[format] = {"portable_candidate_real_server_restart": "PASS",
                               "additional_realm_after_relocation": "PASS" if format == "anvil" else "not present",
                               "sources_and_historical_archive_offline": "PASS",
                               "php_profile_inventory_restored": "PASS", "generated_php_modules_commands": "PASS",
                               "source_files_unchanged": "PASS", "blocked_plugin_actionable_no_activation": "PASS",
                               "missing_identities_no_invention": "PASS"}
    return {"result": "PASS", "scenario": "reusable customer transition", "formats": results,
            "binary_sha256": hashlib.sha256((ROOT / "target/release/aetheris-server").read_bytes()).hexdigest(),
            "customer_projects": "NOT PROVIDED", "original_client": "NOT VERIFIED"}


if __name__ == "__main__":
    print(json.dumps(run(), ensure_ascii=False, indent=2))
