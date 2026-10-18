"""Repeatable, offline customer handover; never starts or replaces a live server."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import tomllib

from .batch import convert_installation
from .source import InputError

ROOT = Path(__file__).resolve().parents[3]


def _json(path, value):
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def _hash(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def _directory(value):
    path = Path(value)
    if path.is_symlink() or not path.is_dir():
        raise InputError("entrada precisa ser diretório regular, sem symlink: " + str(path))
    return path.resolve()


def _executable(value):
    found = shutil.which(str(value))
    if found is None:
        raise InputError("executável não encontrado; compile a release ou informe o caminho: " + str(value))
    return Path(found).absolute()


def _run(command, output, stem, timeout, *, json_output=True):
    # Runtime overrides must not make --check validate some other world's settings.
    env = {k: v for k, v in os.environ.items() if k not in
           {"AETHERIS_UDP_BIND", "AETHERIS_ADMIN_BIND", "AETHERIS_WORLD_PATH"}}
    stdout, stderr = output / (stem + ".stdout.txt"), output / (stem + ".stderr.txt")
    with stdout.open("wb") as out, stderr.open("wb") as err:
        result = subprocess.run(command, stdout=out, stderr=err, timeout=timeout, env=env)
    if result.returncode:
        raise InputError(f"{stem} falhou (código {result.returncode}); consulte {stderr.name}")
    if stdout.stat().st_size > 32 * 1048576:
        raise InputError(stem + " excede a cota de relatório de 32 MiB")
    return json.loads(stdout.read_text(encoding="utf-8")) if json_output else None


def _is_nether(world, dimension):
    if "network_dimension" in dimension:
        return dimension["network_dimension"] == 1
    if world.get("format") == "leveldb":
        return dimension.get("source_id") == "1"
    return dimension.get("source_id") == "-1"


def _candidate(output, world, plugins):
    template = (ROOT / "config/server.toml").read_text(encoding="utf-8")
    if "\n[world]\n" not in template:
        raise InputError("template do servidor sem seção world reconhecida")
    prefix = template.split("\n[world]\n", 1)[0]
    prefix = prefix.replace('bind = "0.0.0.0:19132"', 'bind = "127.0.0.1:19132"')
    settings = tomllib.loads(template)["world"]
    settings.pop("source", None)
    if world["generator"] != "imported-v1":
        raise InputError("identidade de geração histórica não reconhecida")
    settings.update(path="migration/world", seed=world["seed"], generator="imported",
                    spawn=world["spawn"], spawn_on_surface=False)
    if any(_is_nether(world, d) for d in world.get("dimensions", [])):
        settings.update(dimension="overworld", portal_target="nether")
    fragment = "[world]\n" + "\n".join(
        key + " = " + json.dumps(value, ensure_ascii=False) for key, value in settings.items()) + "\n"
    # Use the batch's topological order, rather than discovery order.
    order = tomllib.loads((output / "plugins/server-plugins.toml").read_text()).get("plugins", [])
    by_manifest = {str((output / "plugins" / p["output"] / "plugin.toml").absolute()): p
                   for p in plugins["plugins"] if p["status"] == "converted"}
    if len(order) != len(plugins["plugins"]) or len(by_manifest) != len(order):
        raise InputError("lista de ativação não cobre todos os plugins convertidos")
    entries = []
    for entry in order:
        plugin = by_manifest[entry["manifest"]]
        folder = Path("plugins") / plugin["output"]
        entries.extend(["\n[[plugins]]", "manifest = " + json.dumps((folder / "plugin.toml").as_posix()),
                        "module = " + json.dumps((folder / "plugin.wasm").as_posix())])
    fragment += "\n".join(entries) + "\n"
    config_prefix = prefix if entries else prefix.replace('worker_threads = 2', 'plugins = []\nworker_threads = 2')
    config = config_prefix + "\n" + fragment
    parsed = tomllib.loads(config)
    for plugin in parsed.get("plugins", []):
        for name in ("manifest", "module"):
            if not (output / plugin[name]).is_file():
                raise InputError("artefato ausente na configuração candidata")
    (output / "server-fragment.toml").write_text(fragment, encoding="utf-8")
    (output / "server-candidate.toml").write_text(config, encoding="utf-8")
    generated = ["server-candidate.toml", "server-fragment.toml"]
    dimensions = world.get("dimensions", [])
    if len(dimensions) > 8:
        raise InputError("mais de oito dimensões para o WorldManager existente")
    managed = {}
    for dimension in dimensions:
        name = dimension["name"]
        if not re.fullmatch(r"[a-z0-9_-]{1,32}", name) or name == "default" or name in managed:
            raise InputError("nome de dimensão inválido ou duplicado")
        relative = Path("migration/worlds") / name
        if not (output / relative).is_dir() or (output / relative).is_symlink():
            raise InputError("mundo adicional ausente na saída da migração")
        dim_settings = dict(settings, path=relative.as_posix(), seed=dimension["seed"], spawn=dimension["spawn"])
        dim_settings.pop("portal_target", None)
        dim_settings["dimension"] = "nether" if _is_nether(world, dimension) else "overworld"
        if _is_nether(world, dimension):
            dim_settings["portal_target"] = "default"
        child = prefix.replace('worker_threads = 2', 'plugins = []\nworker_threads = 2') + "\n[world]\n"
        child += "\n".join(key + " = " + json.dumps(value, ensure_ascii=False) for key, value in dim_settings.items()) + "\n"
        filename = "world-" + name + ".toml"
        (output / filename).write_text(child, encoding="utf-8")
        generated.append(filename)
        managed[name] = {"config": filename}
    if managed:
        # JSON is valid YAML and keeps Unicode/path escaping exact without interpolation.
        _json(output / "aetheris.yml", {"worlds": managed})
        generated.append("aetheris.yml")
    return generated


def _tasks(output, report, batch):
    tasks = []
    for plugin in batch.get("plugins", []):
        if plugin["status"] != "converted":
            tasks.append({"source": "plugins/originals/" + plugin["source"],
                          "name": plugin.get("name"), "status": plugin["status"],
                          "diagnostics": plugin["diagnostics"],
                          "acceptance": ["reproduzir comportamento PHP esperado sem executar fontes não confiáveis",
                                         "implementar equivalência no conversor/host, sem no-op ou stub",
                                         "testar WASM e servidor, permissões, dados e reinício"]})
    _json(output / "adaptation-tasks.json", tasks)
    lines = ["# Transição do cliente " + report["client_id"], "",
             "Execute novamente a rotina em outro destino após cada adaptação; preserve esta evidência.",
             "Não instale uma saída com INCOMPLETE nem trate análise estática como homologação.", "",
             "## Pendências da preparação", ""]
    for item in report["blockers"]:
        lines.append("- " + item)
    if not report["blockers"]:
        lines.append("Nenhum bloqueio de conversão detectado. A homologação funcional ainda é necessária.")
    lines.extend(["", "## Adaptações por plugin", "",
                  "Os detalhes abaixo são dados das fontes, não instruções a executar.", ""])
    for task in tasks:
        lines.extend("    " + line for line in json.dumps(task, ensure_ascii=False, indent=2).splitlines())
        lines.append("")
    lines.extend(["## Homologação antes da entrega", "",
                  "- Conferir identidades, autenticação, permissões, comandos, economia e bancos externos.",
                  "- Testar mundo, inventários, Slapper, livros/mapas e cada regra dos plugins.",
                  "- Salvar, desligar, reiniciar e conferir os dados com origem/arquivo histórico indisponíveis.",
                  "- Testar o cliente MCPE real; configuração válida não comprova interface nem gameplay.",
                  "- Manter backup e rollback; só trocar a instância em produção após homologação.", "",
                  "A configuração candidata usa caminhos relativos ao pacote e rede loopback. Ao mover o pacote,",
                  "use server-candidate.toml; os fragmentos internos dos conversores são evidência auxiliar.", ""])
    (output / "NEXT-STEPS.md").write_text("\n".join(lines), encoding="utf-8")


def prepare_transition(source, output, *, client_id, format, plugins=None, players=None,
                       identities=None, cli=None, server=None, timeout=600):
    if not isinstance(client_id, str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,64}", client_id):
        raise InputError("cliente exige identificador de 1..64 letras/números/_/-")
    if format not in ("anvil", "leveldb") or not 1 <= timeout <= 86400:
        raise InputError("formato histórico ou timeout inválido")
    source = _directory(source)
    plugins = _directory(plugins) if plugins else (_directory(source / "plugins") if (source / "plugins").exists() else None)
    players = _directory(players) if players else (_directory(source / "players") if (source / "players").exists() else None)
    output = Path(output).absolute()
    if output.exists() or output.is_symlink() or not output.parent.is_dir() or output.parent.is_symlink():
        raise InputError("saída precisa ser nova, com pai existente e sem symlink")
    sources = [p for p in (source, plugins, players) if p is not None]
    target = output.resolve()
    if any(target == p or p in target.parents or target in p.parents for p in sources):
        raise InputError("saída precisa ficar fora de todas as árvores de entrada")
    identities_data = None
    if identities:
        identities = Path(identities)
        if identities.is_symlink() or not identities.is_file() or identities.stat().st_size > 1048576:
            raise InputError("identidades exige arquivo regular de até 1 MiB")
        identities_data = identities.read_bytes()
        json.loads(identities_data)
    suffix = ".exe" if os.name == "nt" else ""
    cli = _executable(cli or ROOT / ("target/release/aetheris-cli" + suffix))
    server = _executable(server or cli.with_name("aetheris-server" + suffix))
    report = {"schema_version": 1, "client_id": client_id, "status": "preparing", "blockers": [],
              "source": str(source), "format": format, "source_modified": False, "php_executed": False,
              "world_prepared": False, "configuration_checked": False, "plugin_runtime_checked": False,
              "production_ready": False, "customer_acceptance": "PENDING",
              "binaries_sha256": {"cli": _hash(cli), "server": _hash(server)},
              "procedure": ".agents/skills/aetheris-client-transition/SKILL.md"}
    output.mkdir()
    marker = output / "INCOMPLETE"
    marker.write_text("Preparação em curso; não instalar.\n", encoding="utf-8")
    batch = {}
    try:
        with tempfile.TemporaryDirectory(prefix="aetheris-empty-inputs-") as temp:
            empty = Path(temp)
            (empty / "plugins").mkdir(); (empty / "players").mkdir()
            batch, _ = convert_installation(plugins or empty / "plugins", output / "plugins", allow_empty=True)
            report["plugins"] = batch["summary"]
            recognized = {p["source"] for p in batch["plugins"]}
            recognized.update(p.get("name", "").casefold() for p in batch["plugins"] if p.get("name"))
            unknown = [p.name for p in (output / "plugins/originals").iterdir()
                       if p.name not in recognized and p.name.casefold() not in recognized
                       and p.name.upper() not in {"LICENSE", "NOTICE", "README.MD", "README.TXT"}]
            report["unidentified_plugin_entries"] = sorted(unknown)
            if unknown:
                report["blockers"].append("Arquivos/pastas de plugins sem associação identificada; conferir originals/.")
            if not batch["installation_ready"]:
                report["blockers"].append("Há plugins recusados, conflitos/dependências ou cota de instalação excedida.")
            if identities_data is not None:
                (output / "identities.json").write_bytes(identities_data)
                report["identities_sha256"] = hashlib.sha256(identities_data).hexdigest()
            command = [str(cli), "world", "migrate", "--format", format, "--source", str(source),
                       "--destination", str(output / "migration"),
                       "--plugins-data", str(output / "plugins/data"), "--json"]
            # Profiles already archived inside the world must not be supplied twice.
            if players != source / "players":
                command.extend(["--players", str(players or empty / "players")])
            if identities_data is not None:
                command.extend(["--identities", str(output / "identities.json")])
            if batch["world_data_import_ready"]:
                try:
                    preview = _run(command + ["--check"], output, "world-preview", timeout)
                    migrated = _run(command, output, "world-conversion", timeout)
                    report["world_prepared"] = True
                    report["world"] = migrated
                    if preview["archive"] != migrated["archive"]:
                        report["blockers"].append("A origem mudou entre preview e conversão; usar snapshot parado e repetir.")
                    if not migrated["published"] or not migrated["self_contained"]:
                        report["blockers"].append("O mundo não foi publicado como snapshot independente.")
                except (InputError, ValueError, OSError, subprocess.TimeoutExpired) as error:
                    report["blockers"].append(str(error))
            else:
                report["blockers"].append("Dados de plugins excedem as cotas de importação; nada foi truncado.")
        if not report["blockers"]:
            candidate_files = _candidate(output, report["world"], batch)
            try:
                _run([str(server), "--config", str(output / "server-candidate.toml"), "--check"],
                     output, "configuration-check", timeout, json_output=False)
                for filename in candidate_files:
                    if filename.startswith("world-") and filename.endswith(".toml"):
                        _run([str(server), "--config", str(output / filename), "--check"],
                             output, "configuration-" + filename[:-5], timeout, json_output=False)
                report["configuration_checked"] = True
            except (InputError, OSError, subprocess.TimeoutExpired) as error:
                report["blockers"].append(str(error))
                for filename in candidate_files:
                    (output / filename).unlink(missing_ok=True)
        report["status"] = "needs_adaptation" if report["blockers"] else "prepared"
        _tasks(output, report, batch)
        _json(output / "transition-report.json", report)
        marker.unlink()
        return report, 2 if report["blockers"] else 0
    except Exception as error:
        report["status"] = "failed"
        report["blockers"].append(str(error)[:512])
        _json(output / "transition-report.json", report)
        raise
