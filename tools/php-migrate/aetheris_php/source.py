"""Leitura limitada, sem extrair ZIP, executar PHP ou seguir symlinks."""
from pathlib import Path, PurePosixPath
import hashlib
import os
import stat
import zipfile
import zlib
import struct
import yaml

MAX_FILES = 2048
MAX_FILE = 1_048_576
MAX_TOTAL = 32 * MAX_FILE


class InputError(ValueError):
    pass


class StrictLoader(yaml.SafeLoader):
    def __init__(self, stream):
        self.depth = self.nodes = 0
        super().__init__(stream)

    def compose_node(self, parent, index):
        self.depth += 1
        self.nodes += 1
        try:
            if self.depth > 32 or self.nodes > 4096 or self.check_event(yaml.AliasEvent):
                raise InputError("YAML excede limites ou contém aliases")
            return super().compose_node(parent, index)
        finally:
            self.depth -= 1

    def construct_mapping(self, node, deep=False):
        mapping = {}
        for key_node, value_node in node.value:
            key = self.construct_object(key_node, deep=deep)
            if not isinstance(key, (str, int, float, bool)) or key in mapping:
                raise InputError("chave YAML duplicada ou inválida")
            mapping[key] = self.construct_object(value_node, deep=deep)
        return mapping


def read_project(path):
    path = Path(path)
    if path.is_symlink():
        raise InputError("entrada simbólica não é aceita")
    if not path.is_dir() and not path.is_file():
        raise InputError("entrada deve ser arquivo regular ou diretório")
    files = {}
    total = 0
    seen = set()

    def add(name, data):
        nonlocal total
        parts = PurePosixPath(name)
        if (not name or "\\" in name or parts.is_absolute() or ":" in name
                or ".." in parts.parts or parts.as_posix() != name
                or any(ord(c) < 32 for c in name) or len(name) > 512):
            raise InputError("caminho inseguro no projeto")
        if name.casefold() in seen:
            raise InputError("caminhos duplicados ou ambíguos")
        seen.add(name.casefold())
        if len(files) >= MAX_FILES or len(data) > MAX_FILE:
            raise InputError("projeto excede cota de arquivos/tamanho")
        total += len(data)
        if total > MAX_TOTAL:
            raise InputError("projeto excede cota total")
        files[name] = data

    if path.is_dir():
        directories = 0
        for current, dirs, names in os.walk(path, followlinks=False):
            directories += 1
            if directories > 256:
                raise InputError("projeto excede cota de diretórios")
            for name in dirs + names:
                candidate = Path(current) / name
                if candidate.is_symlink():
                    raise InputError("projeto contém symlink")
            for name in names:
                candidate = Path(current) / name
                if not candidate.is_file() or candidate.stat().st_size > MAX_FILE:
                    raise InputError("arquivo não regular ou excede cota")
                with candidate.open("rb") as handle:
                    add(candidate.relative_to(path).as_posix(), handle.read(MAX_FILE + 1))
    elif path.suffix.lower() == ".zip" or (path.suffix.lower() == ".phar" and zipfile.is_zipfile(path)):
        # Central directory itself is bounded by compressed archive size before loading it.
        if path.stat().st_size > MAX_TOTAL:
            raise InputError("ZIP excede cota")
        with zipfile.ZipFile(path) as archive:
            entries = archive.infolist()
            if len(entries) > MAX_FILES * 2:
                raise InputError("ZIP excede cota de entradas")
            for entry in entries:
                if entry.is_dir():
                    # Directories are never extracted, but unsafe names are still rejected.
                    name = entry.filename.rstrip("/")
                    if not name or PurePosixPath(name).is_absolute() or ".." in PurePosixPath(name).parts or "\\" in name:
                        raise InputError("diretório ZIP inseguro")
                    continue
                mode = entry.external_attr >> 16
                if stat.S_ISLNK(mode) or entry.flag_bits & 1 or entry.file_size > MAX_FILE:
                    raise InputError("ZIP cifrado/symlink/arquivo excessivo não suportado")
                with archive.open(entry) as handle:
                    add(entry.filename, handle.read(MAX_FILE + 1))
                if entry.filename.startswith(".phar/"):
                    if entry.filename not in {".phar/stub.php", ".phar/signature.bin", ".phar/alias.txt", ".phar/.metadata.bin"}:
                        raise InputError("metadado ZIP-PHAR não suportado")
                    del files[entry.filename]  # metadados do container não são fontes PHP do plugin.
    elif path.name.lower().endswith((".phar", ".phar.gz", ".phar.bz2")):
        from .phar import read_phar
        if path.stat().st_size > MAX_TOTAL:
            raise InputError("PHAR excede cota")
        with path.open("rb") as handle:
            data = handle.read(MAX_TOTAL + 1)
        try:
            read_phar(data, add, InputError, MAX_FILE, MAX_TOTAL, MAX_FILES)
        except (ValueError, EOFError, OSError, zlib.error, struct.error) as exc:
            raise InputError(str(exc)) from exc
    else:
        raise InputError("entrada deve ser pasta, ZIP ou PHAR")
    descriptors = [name for name in files if PurePosixPath(name).name == "plugin.yml"]
    if len(descriptors) != 1:
        raise InputError("projeto deve conter exatamente um plugin.yml")
    descriptor = descriptors[0]
    prefix = str(PurePosixPath(descriptor).parent)
    prefix = "" if prefix == "." else prefix + "/"
    if prefix and any(not name.startswith(prefix) for name in files):
        raise InputError("ZIP contém arquivos fora da pasta do plugin")
    files = {name[len(prefix):]: data for name, data in files.items()}
    if len(files["plugin.yml"]) > 65536:
        raise InputError("plugin.yml excede cota")
    manifest = yaml.load(files["plugin.yml"].decode("utf-8"), Loader=StrictLoader)
    if not isinstance(manifest, dict):
        raise InputError("plugin.yml deve ser um mapa")
    return files, manifest


def fingerprints(files):
    return {name: hashlib.sha256(data).hexdigest() for name, data in sorted(files.items())}
