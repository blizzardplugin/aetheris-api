"""Gera WAT/WASM usando somente register_command/log do ABI público estável."""
import json
import os
from pathlib import Path
import shutil
import tempfile
import wasmtime


def emit(program):
    if getattr(program, "advanced", None):
        from .advanced import emit as advanced_emit
        return advanced_emit(program)
    literals = {}
    offset = 1024

    def address(message):
        nonlocal offset
        if message not in literals:
            data = message.encode("utf-8")
            literals[message] = (offset, data)
            offset += len(data)
        return literals[message][0], len(literals[message][1])

    def log(message):
        start, size = address(message)
        return f"i32.const {start} i32.const {size} call $log drop"

    registrations = []
    cases = []
    for name, info in program.commands.items():
        for command in [name] + info["aliases"]:
            start, size = address(command)
            index = len(registrations)
            registrations.append(f"i32.const {start} i32.const {size} call $register i32.const {index} i32.ne if unreachable end")
            actions = "\n".join(log(message) for message in info["messages"])
            cases.append(f"local.get $index i32.const {index} i32.eq if {actions} return end")
    on_load = "\n".join(log(message) for message in program.lifecycle.get("onLoad", []))
    on_enable = "\n".join(registrations + [log(message) for message in program.lifecycle.get("onEnable", [])])
    on_disable = "\n".join(log(message) for message in program.lifecycle.get("onDisable", []))
    if offset > 32768:
        raise ValueError("literais excedem cota da memória gerada")
    data = "\n".join(f'(data (i32.const {start}) "' + "".join(f"\\{byte:02x}" for byte in raw) + '")' for start, raw in literals.values())
    wat = f'''(module
      (import "aetheris" "register_command" (func $register (param i32 i32) (result i32)))
      (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
      (memory (export "memory") 1 1)
      {data}
      (func (export "on_load") {on_load})
      (func (export "on_enable") {on_enable})
      (func (export "on_command") (param $index i32) {chr(10).join(cases)})
      (func (export "on_disable") {on_disable})
      (func (export "on_unload"))
      (func (export "on_error")))
'''
    # WASM is compiled and validated before touching the output directory.
    wasm = bytes(wasmtime.wat2wasm(wat))
    config = wasmtime.Config()
    config.consume_fuel = True
    engine = wasmtime.Engine(config)
    wasmtime.Module(engine, wasm)
    quote = lambda value: json.dumps(value, ensure_ascii=False)
    manifest = f'''name = {quote(program.name)}
version = {quote(program.version)}
author = {quote(program.author)}
description = {quote(program.description)}
api_version = 1
runtime = "wasm"
[permissions]
commands = true
[limits]
memory_mb = 2
execution_fuel = 100000
'''
    return {"plugin.toml": manifest.encode(), "plugin.wat": wat.encode(), "plugin.wasm": wasm}


def write_output(output, artifacts, report, source_path):
    output = Path(output).absolute()
    source = Path(source_path).resolve()
    target = output.resolve()
    if output.exists() or output.is_symlink():
        raise ValueError("saída já existe; use um diretório novo")
    # No source mutation: neither in the source folder nor replacing one of its ancestors.
    if target == source or source in target.parents or target in source.parents:
        raise ValueError("saída deve ficar fora da árvore de entrada")
    if not output.parent.is_dir() or output.parent.is_symlink():
        raise ValueError("diretório pai da saída deve existir e ser regular")
    staging = Path(tempfile.mkdtemp(prefix=".aetheris-php-", dir=output.parent))
    try:
        for name, data in artifacts.items():
            with (staging / name).open("xb") as handle:
                handle.write(data)
                handle.flush()
                os.fsync(handle.fileno())
        (staging / "conversion-report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        # The tool never removes/overwrites an existing file or populated directory.
        # mkdir reserves the target exclusively; a failed publication removes only our empty target.
        output.mkdir()
        try:
            for name in [*artifacts, "conversion-report.json"]:
                os.rename(staging / name, output / name)
        except Exception:
            # Partial artifacts are explicitly marked rather than silently treated as a complete plugin.
            (output / "INCOMPLETE").write_text("Publicação interrompida; remova este diretório antes de refazer a conversão.\n")
            raise
    finally:
        shutil.rmtree(staging)
