#!/usr/bin/env python3
"""Valida a imagem Linux e o launcher Pterodactyl sem exigir um painel externo."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import secrets
import socket
import struct
import subprocess
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from mcpe_smoke import Client, chunks, login, public, chat, messages, inventory_sync, movement
from smoke import ROOT, free_port, http
from terrain_smoke import GOLDEN_COLUMNS, underground_content, mine_underground
from landscape_smoke import FIXTURES as LANDSCAPE_FIXTURES, GOLDEN_COLUMNS as LANDSCAPE_GOLDENS
from inventory_crafting_smoke import book,craft,CRAFTING_COUNT
from catalog_smoke import confirmed,propose,item_bytes
from inventory_events_smoke import barrier,snapshot
from gameplay_latency import place,update
from containers_survival_smoke import use as container_use, open_window, close_window, deposit, last_inventory, last_contents, slot as conservative_slot, mine as survival_mine, collect_drop


def docker(*args, environment=None):
    return subprocess.run(["docker", *args], env=environment, capture_output=True, text=True, check=True).stdout.strip()


def scenario(image, panel, legacy_local=False, generator="flat", fixture=None, inventory_guard=False, container_gameplay=False, builtins=True):
    root = ec.generate_private_key(ec.SECP384R1())
    token = secrets.token_urlsafe(32)
    udp, port = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
    name = "aetheris-test-" + secrets.token_hex(6)
    environment = os.environ.copy()
    environment["AETHERIS_ADMIN_TOKEN"] = token
    created = False
    client = None
    with tempfile.TemporaryDirectory(prefix="aetheris-docker-") as directory:
        path = Path(directory)
        try:
            args = ["create", "--name", name, "--memory", "512m", "--cpus", "2",
                    "-p", f"127.0.0.1:{udp}:{udp}/udp", "-p", f"127.0.0.1:{port}:9090",
                    "-e", "AETHERIS_ADMIN_TOKEN", "-e", "AETHERIS_ADMIN_BIND=0.0.0.0:9090",
                    "-e", f"AETHERIS_UDP_BIND=0.0.0.0:{udp}"]
            if panel:
                args += ["-e", f"SERVER_PORT={udp}", "--entrypoint", "/bin/bash", image, "/srv/aetheris/pterodactyl.sh"]
            else:
                args += [image]
            docker(*args, environment=environment)
            created = True
            template=f"config/{generator}.toml" if generator!="flat" else "config/server.toml"
            config = (ROOT / template).read_text().replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(root) + '"]')
            if legacy_local:
                config = config.replace('mode = "trusted"', 'mode = "legacy_local"')
            if fixture is not None:
                kind,x,z,level=fixture
                config=config.replace('spawn = [0.5, 4.0, 0.5]',f'spawn = [{x+0.5},4.0,{z+0.5}]')
            config += '\n[[lua_plugins]]\nmanifest = "../plugins/lua-hello-world/plugin.toml"\nmodule = "../plugins/lua-hello-world/plugin.lua"\n'
            if inventory_guard or container_gameplay:
                guest=ROOT/'plugins/sdk-example/target/wasm32-unknown-unknown/release/aetheris_sdk_example.wasm'
                assert guest.is_file()
                docker("cp",str(guest),name+":/srv/aetheris/plugins/sdk-example/guard.wasm")
                config+='\n[[plugins]]\nmanifest="../plugins/sdk-example/plugin.toml"\nmodule="../plugins/sdk-example/guard.wasm"\n'
            config = "# SENTINELA: configuração existente do operador\n" + config
            file = path / "server.toml"
            file.write_text(config); file.chmod(0o644)
            if panel:
                cfg = path / "config"; cfg.mkdir(); (cfg / "server.toml").write_text(config); (cfg / "server.toml").chmod(0o644)
                docker("cp", str(cfg), name + ":/home/container/config")
            else:
                docker("cp", str(file), name + ":/srv/aetheris/config/server.toml")
            yaml = (ROOT / "config/aetheris.yml").read_text()
            if not builtins:
                yaml = yaml.replace(": true", ": false")
            yaml_file = path / "aetheris.yml"; yaml_file.write_text(yaml); yaml_file.chmod(0o644)
            yaml_target = "/home/container/config/aetheris.yml" if panel else "/srv/aetheris/config/aetheris.yml"
            docker("cp", str(yaml_file), name + ":" + yaml_target)
            docker("start", name)
            deadline = time.monotonic() + 20
            while time.monotonic() < deadline:
                assert docker("inspect","--format","{{.State.Running}}",name)=="true", "container encerrou no startup"
                try:
                    if http(port, "/ready")[0] == 200:
                        break
                except OSError:
                    pass
                time.sleep(0.1)
            else:
                raise AssertionError("container não alcançou readiness")
            assert http(port, "/api/v1/status")[0] == 401
            status = json.loads(http(port, "/api/v1/status", token)[1])
            assert status["ready_for_login"] and not status["client_compatibility_verified"]
            assert status["plugins_active"] == 2 + int(inventory_guard or container_gameplay) + (7 if builtins else 0), status
            initialized = json.loads(docker("exec", name, "/usr/local/bin/aetheris-cli", "license", "init", "--data", "/tmp/aetheris-license-test", "--json"))
            assert initialized["license_state"] is None and not initialized["server_policy_applied"]
            region = path / "region.mca"; region.write_bytes(bytes(8192)); region.chmod(0o444)
            docker("cp", str(region), name + ":/tmp/aetheris-region-test.mca")
            inspected = json.loads(docker("exec", name, "/usr/local/bin/aetheris-cli", "world", "inspect", "--region", "/tmp/aetheris-region-test.mca", "--region-x", "0", "--region-z", "0", "--chunk-x", "0", "--chunk-z", "0", "--json"))
            assert inspected["read_only"] and not inspected["chunk_present"] and inspected["server_world_loading_implemented"]
            credentials = login(root, name="DockerBR", issued_at=int(time.time()) - 7200 if legacy_local else None)
            client = Client(udp, raknet_protocol=8); client.handshake(); client.application(credentials)
            client.until(lambda: any(p == b"\x02\x00\x00\x00\x03" for p in client.records), seconds=10)
            assert len(chunks(client)) == 25
            standing_y=struct.unpack_from(">f",next(p for p in client.records if p[0]==9),38)[0]
            working_y=standing_y+8 if generator!="flat" else standing_y
            generated=chunks(client)
            if container_gameplay:
                # O SDK compilado também decodifica as novas origens/área; sua política permite esmeraldas.
                chest=(54,1,0);confirmed(client,chest);propose(client,(388,10,0),slot=10)
                for x in [2,3]:
                    marker=len(client.records);container_use(client,x,3,2,chest)
                    client.until(lambda:any(update(p,x,4,2,54) for p in client.records[marker:]))
                window=open_window(client,2,4,2,chest,0,54)
                deposit(client,window,10,(388,4,0),53,(388,6,0));close_window(client,window)
                furnace=(61,1,0);confirmed(client,furnace);marker=len(client.records);container_use(client,4,3,2,furnace)
                client.until(lambda:any(update(p,4,4,2,61) for p in client.records[marker:]))
                propose(client,(15,1,0),slot=11);propose(client,(263,1,0),slot=12)
                window=open_window(client,4,4,2,furnace,2,3)
                deposit(client,window,11,(0,0,0),0,(15,1,0));deposit(client,window,12,(0,0,0),1,(263,1,0))
                client.until(lambda:last_contents(client,window)[2]==(265,1,0),seconds=16);close_window(client,window)
                confirmed(client,(5,2,0));close_window(client,0);client.close();client=None
                docker("stop","--time","20",name);assert docker("inspect","--format","{{.State.ExitCode}}",name)=="0"
                survival_config=config.replace('[gameplay]','[gameplay]\ngame_mode = "survival"')
                file.write_text(survival_config);file.chmod(0o644);docker("cp",str(file),name+":/srv/aetheris/config/server.toml");docker("start",name)
                deadline=time.monotonic()+20
                while time.monotonic()<deadline:
                    try:
                        if http(port,"/ready")[0]==200:break
                    except OSError:pass
                    time.sleep(.1)
                else:raise AssertionError("survival não alcançou readiness")
                client=Client(udp,raknet_protocol=8);client.handshake();client.application(login(root,name="DockerBR"))
                client.until(lambda:b"\x02\x00\x00\x00\x03" in client.records)
                assert struct.unpack_from('>i',next(p for p in client.records if p[0]==9),10)[0]==0
                assert not any(p[:2]==b"\x2e\x79" for p in client.records)
                assert struct.unpack_from('>I',next(p for p in client.records if p[0]==0x31),1)[0]==0x6e
                assert last_inventory(client)[0]==(5,2,0)
                marker=len(client.records);container_use(client,1,3,2,(5,2,0))
                client.until(lambda:any(update(p,1,4,2,5) for p in client.records[marker:]) and last_inventory(client)[0]==(5,1,0))
                marker=len(client.records);conservative_slot(client,0,0,(388,64,0))
                client.until(lambda:any(p[:2]==b"\x2e\x00" for p in client.records[marker:]),seconds=4)
                assert last_inventory(client)[0]==(5,1,0)
                survival_mine(client,2,3,0,.95)
                collect_drop(client,2,4,0,3,65)
                assert sum(n for i,n,d in last_inventory(client) if (i,d)==(3,0))==65
                window=open_window(client,2,4,2,(5,1,0),0,54);assert last_contents(client,window)[53]==(388,6,0);close_window(client,window)
                window=open_window(client,4,4,2,(5,1,0),2,3);assert last_contents(client,window)[2]==(265,1,0);close_window(client,window)
                client.close();client=None;docker("stop","--time","20",name)
                assert docker("inspect","--format","{{.State.ExitCode}}",name)=="0"
                return {"result":"PASS","container":"Docker default","generator":"flat","double_chest_conservative_transfer":"PASS","furnace_fuel_progress_smelt":"PASS","survival_restart_and_consumption":"PASS","survival_forged_creation_denied":"PASS","survival_hand_mining_timing":"PASS","compiled_sdk_new_actions_and_container_area":"PASS","graceful_shutdown":"PASS"}
            creative=next(p for p in client.records if p[:2]==b"\x2e\x79")
            assert struct.unpack_from('>H',creative,2)[0]==577
            recipes=book(next(p for p in client.records if p[0]==0x2f));assert len(recipes)==CRAFTING_COUNT
            if inventory_guard:
                marker=len(client.records);propose(client,(264,23,0));barrier(client,(1,64,0),marker)
                confirmed(client,(17,2,0));before=snapshot(client);assert craft(client,recipes[0])==before
                full=(325,1,8);empty=(325,1,0);confirmed(client,full);marker=len(client.records)
                client.application(place(2,3,0)[:-7]+item_bytes(full))
                client.until(lambda:any(update(p,2,4,0,8) for p in client.records[marker:]))
                confirmed(client,empty);marker=len(client.records)
                client.application(place(2,4,0)[:-7]+item_bytes(empty))
                client.until(lambda:any(update(p,2,4,0,8) and p[-1]&15==0 for p in client.records[marker:]))
                barrier(client,empty,marker)
                client.close();client=None;docker("stop","--time","20",name)
                assert docker("inspect","--format","{{.State.ExitCode}}",name)=="0"
                return {"result":"PASS","container":"Docker default","generator":"flat","compiled_sdk_inventory_guard":"PASS","slot_craft_bucket_cancelled_before_commit":"PASS","graceful_shutdown":"PASS"}
            if fixture is not None:
                raw=generated[(x//16,z//16)];at=(x%16<<11)|(z%16<<7)
                assert raw[at+level]==(9 if kind=="lake" else 98)
                assert hashlib.sha256(b"".join(generated[pos] for pos in sorted(generated))).hexdigest()==LANDSCAPE_GOLDENS[kind]
                client.close();client=None;docker("stop","--time","20",name)
                assert docker("inspect","--format","{{.State.ExitCode}}",name)=="0"
                return {"result":"PASS","container":"Docker default","generator":"landscape","fixture":kind,"chunks":25,"world_generation_golden":"PASS","recipes_announced":CRAFTING_COUNT,"graceful_shutdown":"PASS"}
            if generator!="flat":
                assert standing_y==generated[(0,0)][81920]+1
                assert hashlib.sha256(b"".join(generated[pos] for pos in sorted(generated))).hexdigest()==(LANDSCAPE_GOLDENS["spawn"] if generator=="landscape" else GOLDEN_COLUMNS[generator])
            underground=underground_content(generated) if generator=="underground" else None
            confirmed(client,(17,1,0));crafted=craft(client,recipes[0]);assert (17,1,0) not in crafted[0]
            assert sum(n for i,n,d in crafted[0] if (i,d)==(5,0))==68
            if generator=="flat":
                confirmed(client,(325,1,8));marker=len(client.records)
                client.application(place(2,3,0)[:-7]+item_bytes((325,1,8)))
                client.until(lambda:any(update(p,3,4,0,8) and p[-1]&15==1 for p in client.records[marker:]))
            inventory_sync(client,working_y)
            # Isola a fixture de inventário do burst de movimento; a cota por tick permanece ativa.
            time.sleep(0.1)
            marker=len(client.records)
            for x in (1.2,1.9,2.6,3.3):client.application(movement(x,working_y+1.62,0.5))
            client.application(movement(0.5,working_y+1.62,0.5))
            client.application(b"\x2c\x00\x00\x00\xff\xff"+struct.pack(">HBH",510,1,0)+bytes(2))
            client.until(lambda:any(p[0]==0x2c for p in client.records[marker:]))
            assert not any(p[0]==0x10 and p[33]==1 for p in client.records[marker:]), "movimento agrupado recebeu teleporte"
            client.application(movement(0.5,standing_y+1.62,0.5))
            top=int(standing_y)-1
            client.application(b"\x12" + bytes(8) + struct.pack(">iiB", 0, 0, top))
            block_id=chunks(client)[(0,0)][top]
            expected_effect = b"\x16" + struct.pack(">Hfffi", 2001, 0.5, top+0.5, 0.5, block_id)
            client.until(lambda: expected_effect in client.records)
            mined=mine_underground(client,generated) if generator=="underground" else None
            time.sleep(0.55)
            marker = len(client.records)
            client.application(chat("/status"))
            client.until(lambda: any("ready_for_login=true" in p[4:].decode() for p in client.records[marker:] if p[:2] == b"\x07\x00"))
            time.sleep(0.55)
            client.application(chat("/luabrasil"))
            client.until(lambda: any("Lua isolado:" in m for m in messages(client)))
            probe=json.loads(docker("exec",name,"/usr/local/bin/aetheris-lua-worker","--sandbox-probe"))
            assert all(probe.values()), "sandbox Lua não bloqueou syscalls no container"
            client.close(); client = None
            if legacy_local:
                deadline = time.monotonic() + 5
                while json.loads(http(port, "/api/v1/status", token)[1])["players_online"] != 0:
                    assert time.monotonic() < deadline, "sessão legada não foi recolhida"
                    time.sleep(0.05)
                client = Client(udp, raknet_protocol=8); client.handshake(); client.application(credentials)
                client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)
                assert len(chunks(client)) == 25
                client.close(); client = None
            docker("stop", "--time", "20", name)
            assert docker("inspect", "--format", "{{.State.ExitCode}}", name) == "0"
            if panel:
                copy = path / "preserved.toml"
                docker("cp", name + ":/home/container/config/server.toml", str(copy))
                assert copy.read_text() == config, "launcher sobrescreveu configuração do operador"
                yaml_copy = path / "preserved.yml"
                docker("cp", name + ":/home/container/config/aetheris.yml", str(yaml_copy))
                assert yaml_copy.read_text() == yaml, "launcher sobrescreveu módulos do operador"
            return {"built_in_plugins_enabled": builtins, "native_status_command": "PASS", "plugin_count_with_origin": "PASS", "container": "Pterodactyl launcher" if panel else "Docker default", "mode": "legacy_local" if legacy_local else "trusted", "generator":generator, "world_generation_golden": "PASS" if generator!="flat" else "N/A", "underground_content":underground, "underground_mining":mined, "result": "PASS", "crafting_atomic": "PASS", "water_bucket_flow": "PASS" if generator=="flat" else "N/A", "login_and_world": "PASS", "grouped_movement_without_correction": "PASS", "expired_local_reconnect": "PASS" if legacy_local else "N/A", "legacy_inventory_sync": "PASS", "block_break_effect": "PASS", "graceful_shutdown": "PASS", "cli_license_init": "PASS", "cli_anvil_inspect": "PASS", "lua_command": "PASS", "lua_syscall_sandbox": "PASS", "operator_config_preserved": "PASS" if panel else "N/A"}
        except Exception:
            if created:
                # Não imprime inspect/env; logs do motor não incluem JWT ou token.
                logs=subprocess.run(["docker","logs",name],stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,check=True).stdout
                print(logs)
            raise
        finally:
            if client:
                client.socket.close()
            if created:
                docker("rm", "--force", name)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--image", default="aetheris-enterprise:local")
    args = parser.parse_args()
    results = [scenario(args.image, False), scenario(args.image, True), scenario(args.image, True, legacy_local=True), scenario(args.image, False, legacy_local=True, generator="terrain"), scenario(args.image, False, legacy_local=True, generator="biomes"), scenario(args.image, False, legacy_local=True, generator="underground"), scenario(args.image, False, legacy_local=True, generator="nature"), scenario(args.image, False, legacy_local=True, generator="landscape")]
    results += [scenario(args.image, False, generator="landscape", fixture=fixture) for fixture in LANDSCAPE_FIXTURES if fixture[0]!="spawn"]
    results.append(scenario(args.image, False, inventory_guard=True))
    results.append(scenario(args.image, False, container_gameplay=True))
    results.append(scenario(args.image, False, builtins=False))
    print(json.dumps({"image": args.image, "image_id": docker("image", "inspect", "--format", "{{.Id}}", args.image), "checks": results, "memory_limit_bytes": 512 * 1024 * 1024, "cpu_limit_cores": 2, "panel_wings": "NOT VERIFIED", "real_mcpe_client": "NOT VERIFIED"}, ensure_ascii=False, indent=2))
