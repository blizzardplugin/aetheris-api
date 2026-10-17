"""Conversão de uma instalação de plugins, com snapshot e diagnóstico por módulo."""
from pathlib import Path, PurePosixPath
import hashlib
import io
import json
import os
import re
import shutil
import stat
import tempfile
import zipfile

import yaml
import wasmtime
from .analyzer import analyze
from .emitter import emit
from .source import InputError, MAX_TOTAL, StrictLoader, read_project

MAX_PLUGINS = 256
MAX_SNAPSHOT = 128 * 1048576
MAX_ENTRIES = 16384
# Always-registered core commands; optional/installed modules are rechecked by the host.
CORE_COMMANDS = set("book map iteminfo itemproperty op deop gamemode gm give clear tp teleport kick ban pardon ban-ip pardon-ip banlist whitelist list say tell w msg me kill help ? time weather difficulty spawnpoint setworldspawn seed save-all save-on save-off stop reload plugins pl version ver about status aetheris".split())


def _inventory(root):
    entries = {}
    directories = 0
    for current, dirs, files in os.walk(root, followlinks=False):
        directories += 1
        if directories > 2048:
            raise InputError("instalação excede cota de diretórios")
        for name in dirs + files:
            candidate = Path(current) / name
            relative = candidate.relative_to(root).as_posix()
            if candidate.is_symlink() or len(relative) > 512 or any(ord(c) < 32 for c in relative) or "\\" in relative or ":" in relative:
                raise InputError("caminho não portátil ou symlink na instalação")
        for name in files:
            candidate = Path(current) / name
            details = candidate.stat()
            if not stat.S_ISREG(details.st_mode) or details.st_size > MAX_TOTAL:
                raise InputError("arquivo não regular ou excessivo na instalação")
            entries[candidate.relative_to(root).as_posix()] = (details.st_size, details.st_mtime_ns)
            if len(entries) > MAX_ENTRIES or sum(v[0] for v in entries.values()) > MAX_SNAPSHOT:
                raise InputError("instalação excede 16384 arquivos/128 MiB")
    return entries


def _snapshot(source, target):
    entries = _inventory(source)
    hashes = {}
    for name, (size, _) in sorted(entries.items()):
        origin, destination = source / name, target / name
        destination.parent.mkdir(parents=True, exist_ok=True)
        with origin.open("rb") as reader:
            data = reader.read(MAX_TOTAL + 1)
        if len(data) != size:
            raise InputError("origem mudou durante o snapshot; pare o servidor antigo")
        destination.write_bytes(data)
        hashes[name] = hashlib.sha256(data).hexdigest()
    if entries != _inventory(source):
        raise InputError("origem mudou durante o snapshot; pare o servidor antigo")
    # Detect edits of equal length, including writers preserving timestamps.
    for name, expected in hashes.items():
        with (source / name).open("rb") as reader:
            if hashlib.sha256(reader.read(MAX_TOTAL + 1)).hexdigest() != expected:
                raise InputError("conteúdo da origem mudou durante o snapshot")
    return hashes


def _archive(files):
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in sorted(files.items()):
            entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            entry.compress_type = zipfile.ZIP_DEFLATED
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, data)
    return buffer.getvalue()


def convert_installation(source, output, *, allow_empty=False):
    """Never runs PHP; successful modules and incompatible modules share one report.

    Returns the report and exit status (0 all converted, 2 partial/incompatible).
    Broken individual plugins do not prevent conversion of independent plugins.
    """
    source, output = Path(source), Path(output).absolute()
    if source.is_symlink() or not source.is_dir():
        raise InputError("batch exige o diretório de plugins de um servidor parado")
    source = source.resolve()
    resolved = output.resolve()
    if output.exists() or output.is_symlink() or resolved == source or source in resolved.parents or resolved in source.parents:
        raise InputError("saída precisa ser nova e fora da árvore de entrada")
    if not output.parent.is_dir() or output.parent.is_symlink():
        raise InputError("diretório pai da saída precisa existir")
    staging = Path(tempfile.mkdtemp(prefix=".aetheris-php-batch-", dir=output.parent))
    try:
        originals = staging / "originals"
        originals.mkdir()
        (staging/"data").mkdir()
        hashes = _snapshot(source, originals)
        candidates = []
        for candidate in sorted(originals.iterdir()):
            if candidate.is_dir() and (candidate / "plugin.yml").is_file():
                candidates.append(candidate)
            elif candidate.is_file() and candidate.name.lower().endswith((".phar", ".phar.gz", ".phar.bz2", ".zip")):
                candidates.append(candidate)
        if (not candidates and not allow_empty) or len(candidates) > MAX_PLUGINS:
            raise InputError("instalação precisa conter 1..256 plugins (pastas com plugin.yml, ZIP ou PHAR)")
        records, artifacts = [], {}
        exported_data = {}
        config = []
        for index, candidate in enumerate(candidates):
            key = f"{index + 1:03d}"
            record = {"source": candidate.name, "output": f"plugins/{key}", "status": "blocked", "diagnostics": []}
            records.append(record)
            try:
                files, manifest = read_project(candidate)
                plugin_name = manifest.get("name")
                if isinstance(plugin_name,str) and re.fullmatch(r"[A-Za-z0-9_-]{1,64}",plugin_name):
                    folders = [d for d in originals.iterdir() if d.is_dir() and d.name.casefold()==plugin_name.casefold()]
                    if len(folders)>1:
                        raise InputError("pastas de dados ambíguas para o nome do plugin")
                    if folders:
                        data_folder=folders[0]
                        data_files = ([data_folder/"config.yml"] if (data_folder/"plugin.yml").is_file() and (data_folder/"config.yml").is_file()
                                      else [] if (data_folder/"plugin.yml").is_file() else sorted(p for p in data_folder.rglob("*") if p.is_file()))
                        for data_file in data_files:
                            relative=plugin_name+"/"+data_file.relative_to(data_folder).as_posix()
                            payload=data_file.read_bytes()
                            target=staging/"data"/relative
                            if target.exists() and target.read_bytes()!=payload:
                                raise InputError("conflito entre dados de plugins com o mesmo nome")
                            target.parent.mkdir(parents=True,exist_ok=True)
                            target.write_bytes(payload)
                            exported_data[relative]={"bytes":len(payload),"sha256":hashlib.sha256(payload).hexdigest()}
                compile_files = dict(files)
                config_inputs = [d / "config.yml" for d in originals.iterdir() if d.is_dir()
                                 and d.name.casefold() == str(manifest.get("name", "")).casefold()
                                 and (d / "config.yml").is_file()]
                if len(config_inputs) > 1:
                    raise InputError("pastas de dados ambíguas para o nome do plugin")
                if config_inputs:
                    defaults = yaml.load(files.get("resources/config.yml", b"{}"), Loader=StrictLoader)
                    actual = yaml.load(config_inputs[0].read_bytes(), Loader=StrictLoader)
                    if not isinstance(defaults, dict) or not isinstance(actual, dict):
                        raise InputError("config.yml precisa ser mapa; formato sem conversão")
                    effective = {**defaults, **actual}
                    compile_files["resources/config.yml"] = yaml.safe_dump(effective, allow_unicode=True).encode()
                    compile_files.pop("config.yml", None)
                    record["configuration_source"] = config_inputs[0].relative_to(originals).as_posix()
                    record["configuration_sha256"] = hashlib.sha256(config_inputs[0].read_bytes()).hexdigest()
                report, program = analyze(compile_files, manifest, advanced=True)
                record["original_project_sha256"] = {n: hashlib.sha256(b).hexdigest() for n,b in sorted(files.items())}
                record.update({"name": manifest.get("name") if isinstance(manifest.get("name"),str) else None, "analysis": report, "diagnostics": list(report.get("diagnostics", []))})
                if program is not None:
                    # Compile now, including VM validation, before declaring success.
                    artifacts[key] = emit(program)
                    if len(artifacts[key]["plugin.wasm"])>2*1048576:
                        raise InputError("WASM gerado excede a cota de 2 MiB do host")
                    artifacts[key]["ORIGINAL-source.zip"] = _archive(files)
                    for notice in ("LICENSE", "NOTICE"):
                        if notice in files:
                            artifacts[key][notice] = files[notice]
                    record["status"] = "converted"
                    record["dependencies"] = list(getattr(program, "dependencies", []))
                    # Advanced compiler is authoritative for dependency metadata.
                    compiler = getattr(program, "advanced", {}).get("compiler")
                    if compiler:
                        record["dependencies"] = list(compiler.dependencies)
                    record["commands"] = sorted({name for name in program.commands} | {alias for c in program.commands.values() for alias in c.get("aliases", [])})
                else:
                    record["status"] = "incompatible"
            except (InputError, ValueError, OSError, UnicodeError, yaml.YAMLError, zipfile.BadZipFile, RuntimeError, RecursionError, wasmtime.WasmtimeError) as error:
                record["diagnostics"].append({"severity": "error", "code": "plugin_input_or_compile", "message": str(error)[:512]})
            record["key"] = key
        # Installation-level identity and command conflicts are real failures.
        for record in records:
            conflicts=CORE_COMMANDS.intersection(record.get("commands",[]))
            if record["status"]=="converted" and conflicts:
                record["status"]="blocked"
                record["diagnostics"].append({"severity":"error","code":"native_command_conflict","message":"comando do núcleo já registrado: "+", ".join(sorted(conflicts))})
        names, commands = {}, {}
        for record in records:
            if record["status"] == "converted":
                names.setdefault(record["name"].casefold(), []).append(record)
                for name in record["commands"]:
                    commands.setdefault(name, []).append(record)
        for category, groups in (("duplicate_plugin_name", names), ("command_conflict", commands)):
            for name, owners in groups.items():
                if len(owners) > 1:
                    for record in owners:
                        record["status"] = "blocked"
                        record["diagnostics"].append({"severity": "error", "code": category, "message": f"conflito na instalação: {name}"})
        # Topological order also propagates missing/failed dependencies and cycles.
        enabled = []
        pending = [r for r in records if r["status"] == "converted"]
        while pending:
            ready = [r for r in pending if set(r["dependencies"]).issubset({p["name"] for p in enabled})]
            if not ready:
                break
            for record in ready:
                enabled.append(record)
                pending.remove(record)
        for record in pending:
            record["status"] = "blocked"
            record["diagnostics"].append({"severity": "error", "code": "dependency_unavailable_or_cycle", "message": "dependência ausente, incompatível, bloqueada ou cíclica: " + ", ".join(record["dependencies"])})
        for record in records:
            if record["status"] != "converted":
                record.pop("output", None)
                continue
            destination = staging / record["output"]
            destination.mkdir(parents=True)
            for name, data in artifacts[record["key"]].items():
                (destination / name).write_bytes(data)
            record["artifacts_sha256"] = {name: hashlib.sha256(data).hexdigest() for name, data in sorted(artifacts[record["key"]].items())}
            (destination / "conversion-report.json").write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        runtime_capacity_ok = len(enabled) <= 16
        installation_ready = runtime_capacity_ok and len(enabled)==len(records)
        for record in enabled if runtime_capacity_ok else []:
            plugin = output / record["output"]
            config.extend(["[[plugins]]", "manifest = " + json.dumps(str(plugin / "plugin.toml"), ensure_ascii=False), "module = " + json.dumps(str(plugin / "plugin.wasm"), ensure_ascii=False), ""])
        data_import_ready = len(exported_data)<=1024 and sum(f["bytes"] for f in exported_data.values())<=4*1048576 and all(f["bytes"]<=1048576 and len(n.encode())<=256 for n,f in exported_data.items())
        report = {"schema_version": 1, "status": "converted" if installation_ready else "partial", "plugins": records,
                  "installation_ready": installation_ready,
                  "destination_server_checked": False,
                  "installation_diagnostics": [] if runtime_capacity_ok else [{"code": "wasm_capacity", "message": "O host admite 16 plugins WASM por instância. Módulos foram gerados; distribuir em instâncias ou adaptar o host antes de instalar. Nenhuma lista parcial é ativada automaticamente."}],
                  "summary": {"discovered": len(records), "converted": len(enabled), "blocked": len(records) - len(enabled)},
                  "exported_data": exported_data, "world_data_import_ready": data_import_ready,
                  "world_data_import_limits": {"files":1024,"file_bytes":1048576,"total_bytes":4*1048576},
                  "originals_sha256": hashes, "source_modified": False, "php_executed": False,
                  "configuration": "server-plugins.toml contém somente os módulos convertidos, na ordem de dependências; incorporar à configuração existente",
                  "plugin_data": "Arquivos originais são preservados por caminho em originals/. Dados identificados ficam em data/<Nome>/; use world migrate --plugins-data <saída>/data quando world_data_import_ready for true. Regras sem lowering não são convertidas por preservação."}
        (staging / "conversion-report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        (staging / "server-plugins.toml").write_text("\n".join(config), encoding="utf-8")
        output.mkdir()  # Reserve exclusively; never replace even an empty destination.
        try:
            for child in sorted(staging.iterdir()):
                os.rename(child, output / child.name)
        except Exception:
            (output / "INCOMPLETE").write_text("Publicação interrompida. Não instale os módulos desta saída.\n", encoding="utf-8")
            raise
        return report, 0 if report["status"] == "converted" and installation_ready else 2
    finally:
        shutil.rmtree(staging)
