import argparse
import hashlib
import io
import json
import sys
import zipfile
import yaml
import wasmtime
from .source import InputError, read_project
from .analyzer import analyze
from .emitter import emit, write_output


def run(argv=None):
    parser = argparse.ArgumentParser(description="Analisa/transpila um subconjunto explícito de plugins PocketMine 2.0.0 sem executar PHP.")
    parser.add_argument("operation", choices=["analyze", "transpile", "batch"])
    parser.add_argument("source")
    parser.add_argument("--out", help="diretório novo, fora da pasta de entrada")
    parser.add_argument("--advanced", action="store_true", help="compilador modular com estado/eventos/tarefas; rejeita APIs sem equivalente")
    arguments = parser.parse_args(argv)
    if (arguments.operation in ("transpile", "batch")) != bool(arguments.out):
        parser.error("transpile/batch exigem --out; analyze não grava artefatos")
    try:
        if arguments.operation == "batch":
            from .batch import convert_installation
            report, status = convert_installation(arguments.source, arguments.out)
            print(json.dumps(report, ensure_ascii=False, indent=2))
            return status
        files, manifest = read_project(arguments.source)
        report, program = analyze(files, manifest, advanced=arguments.advanced)
        from pathlib import Path
        if Path(arguments.source).is_file():
            with Path(arguments.source).open("rb") as container:
                report["input_archive_sha256"] = hashlib.sha256(container.read(32*1048576+1)).hexdigest()
        if arguments.operation == "transpile" and program:
            artifacts = emit(program)
            # Preserve provenance and original notices; none of these text files are executable PHP.
            original = next(data for name, data in files.items() if name.lower().endswith(".php"))
            artifacts["ORIGINAL.php.txt"] = original
            artifacts["ORIGINAL-plugin.yml"] = files["plugin.yml"]
            for notice in ("LICENSE", "NOTICE"):
                if notice in files:
                    artifacts[notice] = files[notice]
            original_archive = io.BytesIO()
            with zipfile.ZipFile(original_archive, "w", compression=zipfile.ZIP_DEFLATED) as archive:
                for name, data in sorted(files.items()):
                    entry = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
                    entry.compress_type = zipfile.ZIP_DEFLATED
                    entry.external_attr = 0o100644 << 16
                    archive.writestr(entry, data)
            artifacts["ORIGINAL-source.zip"] = original_archive.getvalue()
            report["artifacts_sha256"] = {name: hashlib.sha256(data).hexdigest() for name, data in artifacts.items()}
            report["status"] = "converted"
            write_output(arguments.out, artifacts, report, arguments.source)
    except (InputError, ValueError, OSError, UnicodeError, yaml.YAMLError, zipfile.BadZipFile, RuntimeError, RecursionError, wasmtime.WasmtimeError) as error:
        # No stub/plugin is emitted when parsing, lowering or validation fails.
        report = {"schema_version": 1, "status": "error", "diagnostics": [{"severity": "error", "code": "input_or_output", "message": str(error)[:512]}]}
        print(json.dumps(report, ensure_ascii=False, indent=2))
        return 1
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0 if program else 2


if __name__ == "__main__":
    sys.exit(run())
