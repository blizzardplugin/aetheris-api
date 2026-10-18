#!/usr/bin/env python3
"""HTTPS control for one locally configured Aetheris child; no remote shell."""
import argparse
import hashlib
import hmac
import json
import os
import queue
import re
from pathlib import Path
import signal
import shutil
import ssl
import subprocess
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.error import HTTPError, URLError
from urllib.parse import parse_qs, urlsplit
from urllib.request import HTTPRedirectHandler, build_opener
from workspace_fs import Folders, FolderError, MAX_FILE


class ControlError(Exception):
    """Public, credential-free error code."""


class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class Controller:
    def __init__(self, command, cwd, log, stop_timeout=30, ready_url=None):
        if not isinstance(command, list) or not command or any(
            not isinstance(arg, str) or not arg or '\0' in arg for arg in command
        ):
            raise ValueError('command must be a nonempty argument array')
        if '--no-console' in command:
            raise ValueError('console stdin is required; remove --no-console')
        if not isinstance(stop_timeout, (int, float)) or not 0 < stop_timeout <= 30:
            raise ValueError('stop_timeout must be in (0, 30] seconds')
        if ready_url is not None:
            parsed = urlsplit(ready_url)
            if (parsed.scheme != 'http' or parsed.hostname not in ('127.0.0.1', '::1', 'localhost')
                    or parsed.username or parsed.password or parsed.path != '/ready'
                    or parsed.query or parsed.fragment):
                raise ValueError('ready_url must be a loopback HTTP /ready URL')
        self.command = command
        self.cwd, self.log = Path(cwd), Path(log)
        self.stop_timeout, self.ready_url = stop_timeout, ready_url
        self.process = None
        self.lock = threading.Lock()
        self.closed = False
        self.writer = None
        self.pending = None
        self.stop_queued = False
        self.sequence = 0
        self.last_command = 0.0
        self.probe = build_opener(NoRedirect())

    def _status(self):
        process = self.process
        running = process is not None and process.poll() is None
        ready = False if not running else None
        if running and self.ready_url:
            try:
                with self.probe.open(self.ready_url, timeout=0.4) as response:
                    ready = response.status == 200
            except (OSError, HTTPError, URLError):
                ready = False
        return dict(state='running' if running else 'stopped', ready_for_login=ready,
                    pid=process.pid if running else None,
                    exit_code=process.returncode if process and not running else None)

    def _start(self):
        if self.process is not None:
            if self.process.poll() is None:
                return
            self.process.stdin.close()
        try:
            self.log.parent.mkdir(parents=True, exist_ok=True)
            with self.log.open('ab', buffering=0) as output:
                self.process = subprocess.Popen(
                    self.command, cwd=self.cwd, stdin=subprocess.PIPE,
                    stdout=output, stderr=subprocess.STDOUT, shell=False,
                )
            self.pending = queue.PriorityQueue(maxsize=33)
            self.stop_queued = False
            self.writer = threading.Thread(target=self._write_stdin,
                                           args=(self.process, self.pending), daemon=True)
            self.writer.start()
        except OSError as error:
            raise ControlError('start_failed_check_local_config_and_log') from error

    @staticmethod
    def _write_stdin(process, pending):
        try:
            while process.poll() is None:
                try:
                    _priority, _sequence, line = pending.get(timeout=0.1)
                except queue.Empty:
                    continue
                process.stdin.write(line)
                process.stdin.flush()
        except (BrokenPipeError, OSError, ValueError):
            pass
        finally:
            process.stdin.close()

    def _stop(self):
        if self.process is None or self.process.poll() is not None:
            return
        if not self.stop_queued:
            self.sequence += 1
            self.pending.put_nowait((0, self.sequence, b'stop\n'))
            self.stop_queued = True
        try:
            self.process.wait(timeout=self.stop_timeout)
        except subprocess.TimeoutExpired as error:
            # Never kill after a timeout, or start a second process on the same world.
            raise ControlError('shutdown_timeout_process_preserved') from error
        finally:
            if self.process.poll() is not None:
                self.writer.join(timeout=1)
                self.process.stdin.close()

    def guarded(self, callback, stopped=False):
        if not self.lock.acquire(blocking=False):
            raise ControlError('action_in_progress')
        try:
            if self.closed:
                raise ControlError('agent_stopping')
            if stopped and self.process is not None and self.process.poll() is None:
                raise ControlError('stop_server_before_changing_files')
            return callback()
        finally:
            self.lock.release()

    def command_line(self, text, chat=False):
        if not isinstance(text, str) or not text.strip() or not text.isprintable():
            raise ControlError('invalid_console_line')
        line = ('say ' + text) if chat else text.lstrip('/').strip()
        if not line or len(line.encode('utf-8')) > 255:
            raise ControlError('console_line_too_long')
        def send():
            if self.process is None or self.process.poll() is not None:
                raise ControlError('server_not_running')
            if self.stop_queued:
                raise ControlError('server_stopping')
            if self.pending.qsize() >= 32 or time.monotonic() - self.last_command < 0.1:
                raise ControlError('console_queue_busy')
            self.sequence += 1
            self.pending.put_nowait((1, self.sequence, (line + '\n').encode()))
            self.last_command = time.monotonic()
            return {'queued': True}  # Admission is not execution confirmation.
        return self.guarded(send)

    def log_records(self, offset=None):
        if offset is not None and (not isinstance(offset, int) or not 0 <= offset < 2**63):
            raise ControlError('invalid_log_offset')
        if not self.log.exists():
            return {'records': [], 'offset': 0, 'reset': False}
        with self.log.open('rb') as source:
            size = os.fstat(source.fileno()).st_size
            reset = offset is not None and offset > size
            start = max(0, size - 65536) if offset is None or reset else offset
            source.seek(start)
            if start and (offset is None or reset):
                source.readline(65536)  # Skip a possible partial first record.
            position = source.tell()
            block = source.read(65536)
        records = []
        for line in block.splitlines(keepends=True):
            if not line.endswith(b'\n'):
                if len(block) == 65536:
                    position += len(line)  # Oversized record: skip without unbounded reads.
                break
            position += len(line)
            try:
                event = json.loads(line)
                fields = event.get('fields', {})
                if not isinstance(fields, dict):
                    continue
                if event.get('target') == 'aetheris_chat' and fields.get('message') in ('player_chat', 'server_chat'):
                    records.append(dict(kind='chat', message=str(fields.get('chat_message', ''))[:512],
                                        player=str(fields.get('chat_player', ''))[:64],
                                        world=str(fields.get('chat_world', ''))[:64]))
                elif fields.get('message') == 'command_result':
                    records.append(dict(kind='console', message=str(fields.get('command_message', ''))[:2048]))
                elif fields.get('message') == 'command_failed':
                    records.append(dict(kind='console', message=str(fields.get('error', 'Comando recusado'))[:2048]))
            except (ValueError, TypeError, AttributeError):
                continue
            if len(records) >= 128:
                break
        return {'records': records, 'offset': position, 'reset': reset}

    def execute(self, action):
        if action not in ('status', 'start', 'stop', 'restart'):
            raise ControlError('unknown_action')
        if not self.lock.acquire(blocking=False):
            raise ControlError('action_in_progress')
        try:
            if self.closed:
                raise ControlError('agent_stopping')
            if action in ('stop', 'restart'):
                self._stop()
            if action in ('start', 'restart'):
                self._start()
            return self._status()
        finally:
            self.lock.release()

    def close(self):
        with self.lock:
            self.closed = True
            try:
                self._stop()
            finally:
                if self.process and self.process.stdin and self.process.poll() is not None:
                    self.process.stdin.close()


class ControlServer(ThreadingHTTPServer):
    daemon_threads = True
    request_queue_size = 8

    def __init__(self, address, controller, token, context, folders=None):
        self.controller, self.token = controller, token
        self.folders = folders or Folders({})
        self.slots = threading.BoundedSemaphore(8)
        super().__init__(address, Handler)
        self.context = context

    def process_request(self, request, address):
        if not self.slots.acquire(blocking=False):
            request.close()
            return
        try:
            super().process_request(request, address)
        except BaseException:
            self.slots.release()
            raise

    def process_request_thread(self, request, address):
        try:
            request.settimeout(5)
            # TLS handshake occurs in a bounded worker, never in the accept loop.
            request = self.context.wrap_socket(request, server_side=True)
            super().process_request_thread(request, address)
        except (OSError, ssl.SSLError):
            request.close()
        finally:
            self.slots.release()


class Handler(BaseHTTPRequestHandler):
    server_version = 'AetherisControl/1'

    def log_message(self, *_args):
        pass  # Do not record bearer headers, request paths or client identities.

    def respond(self, status, payload, etag=None):
        raw = isinstance(payload, bytes)
        data = payload if raw else json.dumps(payload, separators=(',', ':')).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/octet-stream' if raw else 'application/json')
        self.send_header('Content-Length', str(len(data)))
        if etag:
            self.send_header('ETag', '"' + etag + '"')
        self.send_header('Cache-Control', 'no-store')
        self.send_header('Connection', 'close')
        self.end_headers()
        self.wfile.write(data)
        self.close_connection = True

    def dispatch(self):
        auth = self.headers.get_all('Authorization', [])
        expected = 'Bearer ' + self.server.token
        if len(auth) != 1 or not hmac.compare_digest(auth[0].encode(), expected.encode()):
            self.respond(401, dict(error='unauthorized'))
            return
        lengths = self.headers.get_all('Content-Length', [])
        if (self.headers.get('Origin') or self.headers.get('Transfer-Encoding')
                or len(lengths) > 1 or (lengths and not re.fullmatch('[0-9]{1,10}', lengths[0]))):
            self.respond(400, dict(error='invalid_body_or_browser_origin'))
            return
        length = int(lengths[0]) if lengths else 0
        routes = {('GET', '/v1/status'): 'status', ('POST', '/v1/start'): 'start',
                  ('POST', '/v1/stop'): 'stop', ('POST', '/v1/restart'): 'restart'}
        action = routes.get((self.command, self.path))
        if action is not None:
            if length:
                self.respond(400, dict(error='body_not_allowed'))
                return
            try:
                self.respond(200, self.server.controller.execute(action))
            except ControlError as error:
                self.respond(409, dict(error=str(error)))
            return
        try:
            url = urlsplit(self.path)
            if url.scheme or url.netloc or url.fragment:
                raise ValueError('invalid URL')
            query = parse_qs(url.query, keep_blank_values=True, strict_parsing=True, max_num_fields=4)
            if any(len(values) != 1 for values in query.values()):
                raise ValueError('duplicate query key')
            query = {key: values[0] for key, values in query.items()}
            controller, folders = self.server.controller, self.server.folders
            endpoint = (self.command, url.path)
            if endpoint == ('GET', '/v1/folders') and not query and not length:
                self.respond(200, folders.names())
            elif endpoint == ('GET', '/v1/console') and query.keys() <= {'offset'} and not length:
                offset = int(query['offset']) if 'offset' in query else None
                self.respond(200, controller.log_records(offset))
            elif endpoint in (('GET', '/v1/files'), ('GET', '/v1/file'), ('PUT', '/v1/file'), ('PUT', '/v1/archive')):
                if not {'root'} <= query.keys() or query.keys() - {'root', 'path'}:
                    raise ValueError('invalid folder query')
                root, path = query['root'], query.get('path', '')
                if self.command == 'GET':
                    if length:
                        raise ValueError('body not allowed')
                    if url.path == '/v1/files':
                        self.respond(200, controller.guarded(lambda: folders.listing(root, path)))
                    else:
                        data, digest = controller.guarded(lambda: folders.read(root, path))
                        self.respond(200, data, digest)
                else:
                    if length > MAX_FILE or not lengths:
                        self.respond(413, dict(error='file_too_large_or_length_missing'))
                        return
                    def save():
                        self.connection.settimeout(10)
                        data = self.rfile.read(length)
                        if len(data) != length:
                            raise ValueError('incomplete body')
                        if url.path == '/v1/archive':
                            return folders.extract(root, path, data)
                        expected = self.headers.get('If-Match')
                        if expected:
                            expected = expected.strip('"')
                        if expected and not re.fullmatch('[0-9a-f]{64}', expected):
                            raise ValueError('invalid digest')
                        return folders.upload(root, path, data, expected)
                    self.respond(200, controller.guarded(save, stopped=True))
            elif endpoint in (('POST', '/v1/chat'), ('POST', '/v1/console'),
                              ('POST', '/v1/files/mkdir'), ('POST', '/v1/files/rename'), ('POST', '/v1/files/remove')) and not query:
                if length > 4096 or not length or self.headers.get_content_type() != 'application/json':
                    raise ValueError('small JSON body required')
                body = self.rfile.read(length)
                if len(body) != length:
                    raise ValueError('incomplete body')
                payload = json.loads(body)
                if not isinstance(payload, dict):
                    raise ValueError('object required')
                if url.path in ('/v1/chat', '/v1/console'):
                    key = 'message' if url.path == '/v1/chat' else 'line'
                    if payload.keys() != {key}:
                        raise ValueError('invalid console payload')
                    self.respond(200, controller.command_line(payload[key], chat=key == 'message'))
                else:
                    operation = url.path.rsplit('/', 1)[1]
                    required = {'root', 'path'} | ({'destination'} if operation == 'rename' else set())
                    allowed = required | ({'sha256'} if operation == 'remove' else set())
                    if not required <= payload.keys() or payload.keys() - allowed:
                        raise ValueError('invalid file payload')
                    def change():
                        if operation == 'mkdir':
                            return folders.mkdir(payload['root'], payload['path'])
                        if operation == 'rename':
                            return folders.rename(payload['root'], payload['path'], payload['destination'])
                        return folders.remove(payload['root'], payload['path'], payload.get('sha256'))
                    self.respond(200, controller.guarded(change, stopped=True))
            else:
                self.respond(404, dict(error='unknown_route'))
        except ControlError as error:
            self.respond(409, dict(error=str(error)))
        except FolderError as error:
            self.respond(409, dict(error=str(error)))
        except (ValueError, TypeError, KeyError, UnicodeError):
            self.respond(400, dict(error='invalid_request'))
        except OSError:
            self.respond(409, dict(error='local_filesystem_error_check_paths_and_permissions'))

    do_GET = dispatch
    do_POST = dispatch
    do_PUT = dispatch


def load_config(path):
    path = Path(path).resolve()
    config = json.loads(path.read_text(encoding='utf-8'))
    required = {'listen', 'port', 'certificate', 'private_key', 'token_file', 'cwd', 'command', 'log'}
    if not isinstance(config, dict) or not required <= config.keys() or config.keys() - required - {'stop_timeout', 'ready_url', 'folders'}:
        raise ValueError('invalid configuration keys')
    for key in ('certificate', 'private_key', 'token_file', 'cwd', 'log'):
        if not isinstance(config[key], str) or not config[key]:
            raise ValueError('paths must be nonempty strings')
        config[key] = (path.parent / config[key]).resolve()
    token = config['token_file'].read_text(encoding='ascii').strip()
    if not 32 <= len(token) <= 256 or any(not 33 <= ord(c) <= 126 for c in token):
        raise ValueError('token must contain 32..256 printable ASCII characters without spaces')
    if not isinstance(config['port'], int) or not 0 < config['port'] <= 65535:
        raise ValueError('invalid port')
    return config, token


def tls_context(certificate, private_key):
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version = ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(certificate, private_key)
    return context


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--config', type=Path)
    parser.add_argument('--fingerprint', type=Path, help='SHA-256 of the leaf certificate DER')
    args = parser.parse_args()
    if args.fingerprint:
        der = ssl.PEM_cert_to_DER_cert(args.fingerprint.read_text(encoding='ascii'))
        print(hashlib.sha256(der).hexdigest())
        return 0
    if not args.config:
        parser.error('--config or --fingerprint is required')
    config, token = load_config(args.config)
    context = tls_context(config['certificate'], config['private_key'])
    controller = Controller(config['command'], config['cwd'], config['log'],
                            config.get('stop_timeout', 30), config.get('ready_url'))
    roots = config.get('folders', {})
    if not isinstance(roots, dict) or any(not isinstance(value, str) or not value for value in roots.values()):
        raise ValueError('folders must be a mapping of names to local paths')
    roots = {name: args.config.resolve().parent / value for name, value in roots.items()}
    executable = Path(config['command'][0])
    if len(executable.parts) == 1 and shutil.which(config['command'][0]):
        executable = Path(shutil.which(config['command'][0]))
    if not executable.is_absolute():
        executable = config['cwd'] / executable
    folders = Folders(roots, protected=[args.config, args.config.resolve().with_suffix('.lock'),
                                      config['certificate'], config['private_key'], config['token_file'],
                                      config['log'], executable])
    # One owner per config. A crash leaves the lock for manual verification; no PID guessing.
    lock = args.config.resolve().with_suffix('.lock')
    descriptor = os.open(lock, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    try:
        with os.fdopen(descriptor, 'w') as output:
            output.write(str(os.getpid()) + '\n')
        server = ControlServer((config['listen'], config['port']), controller, token, context, folders)
        with server:
            def stop_agent(_signum, _frame):
                threading.Thread(target=server.shutdown, daemon=True).start()
            signal.signal(signal.SIGINT, stop_agent)
            if hasattr(signal, 'SIGTERM'):
                signal.signal(signal.SIGTERM, stop_agent)
            print(f'HTTPS control listening on {config["listen"]}:{config["port"]}', flush=True)
            try:
                server.serve_forever(poll_interval=0.2)
            finally:
                controller.close()
    finally:
        if controller.process is None or controller.process.poll() is not None:
            lock.unlink(missing_ok=True)
    return 0


if __name__ == '__main__':
    try:
        sys.exit(main())
    except ControlError as error:
        print(f'Agent error: {error}; check the child process locally.', file=sys.stderr)
        sys.exit(1)
    except (OSError, ValueError, TypeError, KeyError):
        print('Agent setup failed; check local config, files, port and ownership lock.', file=sys.stderr)
        sys.exit(1)
