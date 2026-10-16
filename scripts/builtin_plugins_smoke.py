#!/usr/bin/env python3
"""Integração de distribuição: módulos, comandos, permissões e delegação WASM reais."""
import json
import os
from pathlib import Path
import signal
import socket
import struct
import subprocess
import tempfile
import time
from cryptography.hazmat.primitives.asymmetric import ec
from inventory_events_smoke import snapshot
from survival_progress_smoke import attribute
from inventory_crafting_smoke import inventory
from mcpe_smoke import ROOT, Client, chat, login, public, messages, wait_ready, http, free_port


def run(binary):
    with tempfile.TemporaryDirectory(prefix="aetheris-builtins-") as folder:
        path = Path(folder)
        key = ec.generate_private_key(ec.SECP384R1())
        udp, admin = free_port(socket.SOCK_DGRAM), free_port(socket.SOCK_STREAM)
        config = (ROOT / "config/server.toml").read_text()
        config = config.replace("0.0.0.0:19132", f"127.0.0.1:{udp}").replace("127.0.0.1:9090", f"127.0.0.1:{admin}")
        config = config.replace("../plugins/", (ROOT / "plugins").as_posix() + "/")
        config = config.replace('path = "../data/world"', f'path = "{path / "world"}"')
        config = config.replace('mode = "trusted"', 'mode = "trusted"\ntrusted_keys = ["' + public(key) + '"]')
        config += '\n[[plugins]]\nmanifest = "' + (ROOT / "plugins/admin-bridge/plugin.toml").as_posix() + '"\nmodule = "' + (ROOT / "plugins/admin-bridge/plugin.wat").as_posix() + '"\n'
        (path / "server.toml").write_text(config)
        (path / "extra.toml").write_text(config.replace(str(path / "world"),str(path / "extra-world")).replace("seed = 0", "seed = 123"))
        (path / "aetheris.yml").write_text("worlds:\n  extra:\n    config: extra.toml\n")
        environment = os.environ.copy()
        for name in ["AETHERIS_UDP_BIND", "AETHERIS_ADMIN_BIND", "AETHERIS_WORLD_PATH", "AETHERIS_ADMIN_TOKEN"]:
            environment.pop(name, None)
        environment["RUST_LOG"] = "info"
        client = None
        with (path / "server.log").open("w+") as log:
            process = subprocess.Popen([str(binary), "--config", str(path / "server.toml")], stdin=subprocess.PIPE, stdout=log, stderr=log, env=environment, cwd=ROOT, text=True)
            try:
                wait_ready(process, admin)
                assert json.loads(http(admin, "/api/v1/status")[1])["plugins_active"] == 9
                client = Client(udp)
                client.handshake()
                client.application(login(key))
                client.application(b"\x3d" + struct.pack(">i", 2))
                client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)

                def command(line, expected):
                    time.sleep(0.55)  # cota de chat existente do protocolo
                    marker = len(client.records)
                    client.application(chat("/" + line))
                    client.until(lambda: any(expected in p[4:].decode() for p in client.records[marker:] if p[0] == 7 and p[1] == 0))

                command("give ClienteBR 1 3", "Sem permissão")
                command("adminhealth", "Sem permissão")
                process.stdin.write("op ClienteBR\n")
                process.stdin.flush()
                command("give ClienteBR 1 3", "Item entregue")
                command("clear ClienteBR 1", "Inventário limpo")
                command("tp ~1 ~ ~1", "Teleporte realizado")
                assert any(p[0] == 0x10 and p[33] == 2 for p in client.records)
                command("gamemode 0", "Gamemode = 0")
                assert b"\x37\x00\x00\x00\x00" in client.records
                command("gamemode 1", "Gamemode = 1")
                command("adminhealth", "workers=true")
                command("plugins", "AetherisWorldTP")
                command("time stop", "Tempo atualizado")
                command("time set night", "Tempo atualizado")
                command("time query", "14000")
                command("backup create", "Backup solicitado")
                client.until(lambda: any("Backup concluído" in m for m in messages(client)))
                backup = next((path / "world.backups").glob("backup-*"))
                assert list((backup / "players").glob("*.aein")), "backup sem inventário confirmado"
                command("backup verify " + backup.name, "verificado")
                command("pluginstatus admin-bridge", "enabled=true")
                command("doctor", "workers=true")
                command("configcheck", "Arquivos de configuração")
                before_transfer = snapshot(client)
                command("worldload extra", "Carregamento solicitado")
                command("worldinfo extra", "extra: seed=123")
                marker = len(client.records)
                time.sleep(0.55)
                client.application(chat("/worldtp extra"))
                client.until(lambda: any(p[0] == 9 and struct.unpack_from(">i", p, 1)[0] == 123 for p in client.records[marker:]) and b"\x02\x00\x00\x00\x03" in client.records[marker:])
                assert snapshot(client) != before_transfer, "perfil do destino não foi carregado separadamente"
                command("worldunload extra", "mundo ocupado")
                marker = len(client.records)
                time.sleep(0.55)
                client.application(chat("/worldtp default"))
                client.until(lambda: any(p[0] == 9 and struct.unpack_from(">i", p, 1)[0] == 0 for p in client.records[marker:]) and b"\x02\x00\x00\x00\x03" in client.records[marker:])
                assert snapshot(client) == before_transfer, "retorno mudou inventário/hotbar"
                command("worldunload extra", "Mundo descarregado")
                command("op Attacker", "Sem permissão")
                command("kill", "Dano administrativo aplicado")
                marker = len(client.records)
                client.application(b"\x20" + bytes(8) + struct.pack(">iiiii", 7, 0, 0, 0, 0))
                client.until(lambda: attribute(client,"generic.health")==20 and any(p[:1]==b"\x1d" for p in client.records[marker:]))
                expected_inventory = snapshot(client)
                process.stdin.write("stop\n")
                process.stdin.flush()
                assert process.wait(timeout=15) == 0
            except Exception:
                log.seek(0)
                print(log.read())
                raise
            finally:
                if client:
                    client.close()
                if process.poll() is None:
                    process.send_signal(signal.SIGTERM)
                    process.wait(timeout=15)
                process.stdin.close()

        # Mesmo binário, todos os opcionais desligados; núcleo e WASM continuam ativos.
        config = config[:config.rfind("\n[[plugins]]")]
        (path / "server.toml").write_text(config)
        modules = ["worldtp", "world-manager", "profiler", "doctor", "backup", "plugin-tools", "security-tools"]
        (path / "aetheris.yml").write_text("built-in-plugins:\n" + "".join(f"  {name}: false\n" for name in modules))
        with (path / "disabled.log").open("w+") as log:
            process = subprocess.Popen([str(binary), "--config", str(path / "server.toml"), "--no-console"], stdout=log, stderr=log, env=environment, cwd=ROOT)
            try:
                wait_ready(process, admin)
                assert json.loads(http(admin, "/api/v1/status")[1])["plugins_active"] == 1
                client = Client(udp); client.handshake(); client.application(login(key))
                client.until(lambda: b"\x02\x00\x00\x00\x03" in client.records)
                assert inventory(next(p for p in client.records if p[:2] == b"\x2e\x00")) == expected_inventory
                client.close(); client = None
            finally:
                if process.poll() is None:
                    process.send_signal(signal.SIGTERM)
                assert process.wait(timeout=15) == 0
        # Dependência desligada e colisão nativa devem falhar antes de abrir sockets.
        bridge_config = config + '\n[[plugins]]\nmanifest = "' + (ROOT / "plugins/admin-bridge/plugin.toml").as_posix() + '"\nmodule = "' + (ROOT / "plugins/admin-bridge/plugin.wat").as_posix() + '"\n'
        (path / "server.toml").write_text(bridge_config)
        result = subprocess.run([str(binary), "--config", str(path / "server.toml"), "--no-console"], env=environment, cwd=ROOT, capture_output=True, timeout=15)
        assert result.returncode != 0 and "dependência" in result.stderr.decode()
        collision_manifest = path / "collision.toml"
        collision_manifest.write_text((ROOT / "plugins/hello-world/plugin.toml").read_text().replace('name = "AetherisHelloWorld"', 'name = "collision"'))
        collision_module = path / "collision.wat"
        collision_module.write_text((ROOT / "plugins/hello-world/plugin.wat").read_text().replace('"ola"', '"say"'))
        (path / "server.toml").write_text(config + f'\n[[plugins]]\nmanifest = "{collision_manifest}"\nmodule = "{collision_module}"\n')
        result = subprocess.run([str(binary), "--config", str(path / "server.toml"), "--no-console"], env=environment, cwd=ROOT, capture_output=True, timeout=15)
        assert result.returncode != 0 and "conflito" in result.stderr.decode(), result.stderr.decode()
        # Launcher oficial com caminhos redirecionados para diretório temporário.
        # Exercita cópia inicial e preservação de arquivos do operador sem requerer Docker.
        container = path / "container"
        container.mkdir()
        launcher = path / "pterodactyl.sh"
        launcher.write_text((ROOT / "scripts/pterodactyl.sh").read_text().replace("/home/container", str(container)).replace("/srv/aetheris", str(ROOT)).replace("/usr/local/bin/aetheris-server", str(binary)))
        environment["SERVER_PORT"] = str(udp)
        environment["AETHERIS_ADMIN_BIND"] = f"127.0.0.1:{admin}"
        for iteration in range(2):
            with (path / "launcher.log").open("w+") as log:
                process = subprocess.Popen(["bash", str(launcher)], stdin=subprocess.PIPE, stdout=log, stderr=log, env=environment, cwd=ROOT, text=True)
                try:
                    wait_ready(process, admin)
                    assert (container / "config/aetheris.yml").is_file()
                    assert json.loads(http(admin, "/api/v1/status")[1])["plugins_active"] == (8 if iteration == 0 else 7)
                    process.stdin.write("status\nstop\n")
                    process.stdin.flush()
                    assert process.wait(timeout=15) == 0
                finally:
                    if process.poll() is None:
                        process.send_signal(signal.SIGTERM)
                        process.wait(timeout=15)
                    process.stdin.close()
            if iteration == 0:
                operator_config = (container / "config/server.toml").read_text() + "\n# operator marker\n"
                (container / "config/server.toml").write_text(operator_config)
                (container / "config/aetheris.yml").write_text("built-in-plugins:\n  profiler: false\n")
            else:
                assert (container / "config/server.toml").read_text() == operator_config
                assert (container / "config/aetheris.yml").read_text() == "built-in-plugins:\n  profiler: false\n"
    return {"result": "PASS", "native_commands": "PASS", "permissions": "PASS", "wasm_delegation": "PASS", "consistent_backup": "PASS", "disabled_modules": "PASS", "world_transfer": "PASS", "death_respawn": "PASS", "dependency_and_conflict_rejection": "PASS", "pterodactyl_launcher_and_preservation": "PASS", "original_client": "NOT VERIFIED"}


if __name__ == "__main__":
    print(json.dumps(run((ROOT / "target/release/aetheris-server").resolve()), indent=2))
