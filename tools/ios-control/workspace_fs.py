"""Named server folders. No path outside the operator's configured roots is exposed."""
import hashlib
import io
import os
from pathlib import Path
import re
import shutil
import stat
import tempfile
import zipfile

MAX_FILE = 32 * 1024 * 1024
MAX_EXPANDED = 128 * 1024 * 1024
MAX_ENTRIES = 2048


class FolderError(Exception):
    pass


def parts(path, allow_empty=True):
    if not isinstance(path, str) or len(path.encode('utf-8')) > 1024:
        raise FolderError('invalid_path')
    if path == '' and allow_empty:
        return []
    result = path.split('/')
    for part in result:
        stem = part.split('.')[0].upper()
        if (not part or part in ('.', '..') or len(part.encode('utf-8')) > 200
                or any(ord(c) < 32 or c in '\\:*?"<>|' for c in part)
                or part.endswith(('.', ' ')) or part.startswith('.ae-')
                or stem in {'CON', 'PRN', 'AUX', 'NUL', 'CLOCK$'}
                or re.fullmatch(r'(COM|LPT)[1-9]', stem)):
            raise FolderError('invalid_path')
    if len(result) > 32:
        raise FolderError('path_too_deep')
    return result


def reject_link(path):
    try:
        info = path.lstat()
    except FileNotFoundError:
        return
    if (stat.S_ISLNK(info.st_mode) or getattr(info, 'st_file_attributes', 0) & 0x400
            or (stat.S_ISREG(info.st_mode) and info.st_nlink > 1)):
        raise FolderError('links_not_allowed')
    if not stat.S_ISREG(info.st_mode) and not stat.S_ISDIR(info.st_mode):
        raise FolderError('special_files_not_allowed')


class Folders:
    def __init__(self, roots, protected=()):
        if not isinstance(roots, dict) or len(roots) > 12:
            raise ValueError('folders must contain at most 12 named roots')
        self.roots = {}
        for name, value in roots.items():
            if not isinstance(name, str) or not re.fullmatch(r'[a-zA-Z0-9_-]{1,32}', name):
                raise ValueError('invalid folder name')
            root = Path(value).resolve()
            if any(root == Path(secret).resolve() or root in Path(secret).resolve().parents
                   or Path(secret).resolve() in root.parents for secret in protected):
                raise ValueError('folder overlaps agent files or executable')
            if any(root == other or root in other.parents or other in root.parents
                   for other in self.roots.values()):
                raise ValueError('folder roots must not overlap')
            self.roots[name] = root

    def target(self, name, path='', allow_empty=True):
        if name not in self.roots:
            raise FolderError('unknown_folder')
        root = self.roots[name]
        # Also check ancestors: a locally replaced parent must not redirect this root.
        for ancestor in reversed((root, *root.parents)):
            reject_link(ancestor)
        result = root
        for part in parts(path, allow_empty):
            result = result / part
            reject_link(result)
        if result.resolve() != root and root not in result.resolve().parents:
            raise FolderError('path_outside_folder')
        return result

    def names(self):
        return {'folders': sorted(self.roots), 'max_file_bytes': MAX_FILE,
                'max_archive_expanded_bytes': MAX_EXPANDED}

    def listing(self, name, path=''):
        directory = self.target(name, path)
        if not directory.exists() and path == '':
            return {'entries': [], 'exists': False, 'truncated': False}
        if not directory.is_dir():
            raise FolderError('not_a_directory')
        entries = []
        truncated = False
        with os.scandir(directory) as scan:
            for item in scan:
                if len(entries) >= 256:
                    truncated = True
                    break
                try:
                    parts(item.name, False)
                    reject_link(Path(item.path))
                    info = item.stat(follow_symlinks=False)
                except (FolderError, OSError):
                    continue
                entries.append(dict(name=item.name, directory=stat.S_ISDIR(info.st_mode),
                                    size=info.st_size if stat.S_ISREG(info.st_mode) else 0))
        entries.sort(key=lambda item: (not item['directory'], item['name'].casefold()))
        return {'entries': entries, 'exists': True, 'truncated': truncated}

    def read(self, name, path):
        target = self.target(name, path, False)
        if not target.is_file() or target.stat().st_size > MAX_FILE:
            raise FolderError('not_a_file_or_file_too_large')
        data = target.read_bytes()
        if len(data) > MAX_FILE:
            raise FolderError('file_too_large')
        return data, hashlib.sha256(data).hexdigest()

    def upload(self, name, path, data, expected=None):
        target = self.target(name, path, False)
        if len(data) > MAX_FILE:
            raise FolderError('file_too_large')
        self.target(name).mkdir(parents=True, exist_ok=True)
        if not target.parent.is_dir():
            raise FolderError('parent_directory_missing')
        if target.exists():
            if not target.is_file() or expected is None:
                raise FolderError('destination_exists')
            if target.stat().st_size > MAX_FILE or hashlib.sha256(target.read_bytes()).hexdigest() != expected:
                raise FolderError('file_changed_refresh_before_saving')
        elif expected is not None:
            raise FolderError('file_changed_refresh_before_saving')
        descriptor, temporary = tempfile.mkstemp(prefix='.ae-upload-', dir=target.parent)
        try:
            with os.fdopen(descriptor, 'wb') as output:
                output.write(data)
                output.flush()
                os.fsync(output.fileno())
            # Recheck after staging; local folder maintenance must not change the destination.
            self.target(name, path, False)
            if target.exists():
                if expected is None or hashlib.sha256(target.read_bytes()).hexdigest() != expected:
                    raise FolderError('file_changed_refresh_before_saving')
                os.replace(temporary, target)
            else:
                if expected is not None:
                    raise FolderError('file_changed_refresh_before_saving')
                # Hardlink publication is exclusive; the temporary link is removed immediately.
                os.link(temporary, target)
        finally:
            Path(temporary).unlink(missing_ok=True)
        return {'saved': True, 'sha256': hashlib.sha256(data).hexdigest()}

    def mkdir(self, name, path):
        target = self.target(name, path, False)
        self.target(name).mkdir(parents=True, exist_ok=True)
        target.mkdir()
        return {'created': True}

    def rename(self, name, path, destination):
        source = self.target(name, path, False)
        target = self.target(name, destination, False)
        if target.exists() or source == target:
            raise FolderError('destination_exists')
        if not target.parent.is_dir() or source in target.parents:
            raise FolderError('invalid_destination')
        # Windows refuses replacement; this preflight also protects normal Unix use.
        source.rename(target)
        return {'renamed': True}

    def remove(self, name, path, expected):
        # Empty directories only. A recursive world delete is deliberately not an HTTP operation.
        target = self.target(name, path, False)
        if target.is_dir():
            target.rmdir()
        elif target.is_file():
            if expected is None or target.stat().st_size > MAX_FILE or hashlib.sha256(target.read_bytes()).hexdigest() != expected:
                raise FolderError('file_changed_refresh_before_removing')
            target.unlink()
        else:
            raise FolderError('not_found')
        return {'removed': True}

    def extract(self, name, path, data):
        target = self.target(name, path, False)
        if target.exists():
            raise FolderError('destination_exists')
        if len(data) > MAX_FILE:
            raise FolderError('archive_too_large')
        self.target(name).mkdir(parents=True, exist_ok=True)
        if not target.parent.is_dir():
            raise FolderError('parent_directory_missing')
        staging = Path(tempfile.mkdtemp(prefix='.ae-import-', dir=target.parent))
        try:
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                entries = archive.infolist()
                if not entries or len(entries) > MAX_ENTRIES or sum(e.file_size for e in entries) > MAX_EXPANDED:
                    raise FolderError('archive_limit_exceeded')
                names = set()
                total = 0
                for entry in entries:
                    relative = entry.filename[:-1] if entry.is_dir() else entry.filename
                    safe = parts(relative, False)
                    canonical = '/'.join(safe).casefold()
                    mode = (entry.external_attr >> 16) & 0xFFFF
                    if (canonical in names or entry.flag_bits & 1
                            or (stat.S_IFMT(mode) not in (0, stat.S_IFREG, stat.S_IFDIR))):
                        raise FolderError('unsafe_or_duplicate_archive_entry')
                    names.add(canonical)
                    destination = staging.joinpath(*safe)
                    if entry.is_dir():
                        destination.mkdir(parents=True, exist_ok=True)
                    else:
                        if entry.file_size > MAX_FILE:
                            raise FolderError('archive_file_too_large')
                        destination.parent.mkdir(parents=True, exist_ok=True)
                        with archive.open(entry) as source, destination.open('xb') as output:
                            copied = 0
                            while block := source.read(65536):
                                copied += len(block)
                                total += len(block)
                                if copied > MAX_FILE or total > MAX_EXPANDED:
                                    raise FolderError('archive_limit_exceeded')
                                output.write(block)
                # No extraction into an existing world/plugin, and no executable permission bits.
                self.target(name, path, False)
                if target.exists():
                    raise FolderError('destination_exists')
                staging.rename(target)
        except (zipfile.BadZipFile, RuntimeError, NotImplementedError, EOFError) as error:
            raise FolderError('invalid_or_unsupported_zip') from error
        finally:
            if staging.exists():
                shutil.rmtree(staging)
        return {'imported': True, 'entries': len(entries)}
