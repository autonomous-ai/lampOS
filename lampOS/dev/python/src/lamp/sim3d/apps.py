"""Local, user-deployed Python programs; the native bridge's apps/* contract.

This is process supervision, not a security sandbox. Children run as the user,
with a small environment and isolated Python; only explicit deploy/start calls
or previously deployed, unfinished programs run. No hardware/model setup occurs.
"""
from __future__ import annotations

import asyncio
import base64
import binascii
import importlib.util
import inspect
import json
import logging
import os
import re
import shutil
import signal
import sys
import tempfile
import time
from collections import deque
from dataclasses import dataclass, field
from pathlib import Path
from weakref import WeakValueDictionary

MOST_BYTES = 5 * 1024 * 1024
MOST_FILES = 1024
MOST_APPS = 64
MOST_JOBS = 8
MOST_LINE = 16 * 1024
FIRST_WAIT = 1.0
MOST_WAIT = 30.0
RAN_WELL = 30.0
END_WITHIN = 2.0
GONE_WITHIN = 1.0
NOTE = ".lamp-app.json"
BOOT = """import json, runpy, sys
app, libraries, entry = sys.argv[1:4]
sys.argv = [entry]
sys.path[:0] = [app, *json.loads(libraries)]
runpy.run_path(entry, run_name='__main__')
"""


def _name(value):
    if not isinstance(value, str) or not re.fullmatch(r"[a-z0-9-]{1,32}", value):
        raise ValueError("name is 1 to 32 of a-z, 0-9 and -")
    return value


def _path(value):
    if (not isinstance(value, str) or not value or len(value.encode()) > 512
            or "\\" in value or "\0" in value
            or any(part in ("", ".", "..") for part in value.split("/"))
            or value.split("/")[0].startswith(NOTE)):
        raise ValueError("entry and files must be relative paths of plain parts")
    return value


def _write_note(folder, note):
    # A unique temporary file cannot follow an app-created .new symlink.
    fd, writing = tempfile.mkstemp(prefix=NOTE + ".", dir=folder)
    try:
        with os.fdopen(fd, "w") as stream:
            json.dump(note, stream)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(writing, folder / NOTE)
    finally:
        if os.path.exists(writing):
            os.unlink(writing)


def _read_note(folder):
    if folder.is_symlink() or (folder / NOTE).is_symlink():
        raise ValueError("app folders and notes cannot be symbolic links")
    note = json.loads((folder / NOTE).read_text())
    _path(note["entry"])
    entry = folder / note["entry"]
    if not entry.is_file() or not entry.resolve().is_relative_to(folder.resolve()):
        raise ValueError("entry must be a file inside the app folder")
    return {"entry": note["entry"], "stopped": note.get("stopped") is True,
            "finished": note.get("finished") is True,
            "restart": "always" if note.get("restart") == "always" else "on-failure"}


async def _io(function, *args):
    """Finish an owned filesystem operation even if its awaiting task is cancelled."""
    task = asyncio.create_task(asyncio.to_thread(function, *args))
    try:
        return await asyncio.shield(task)
    except asyncio.CancelledError:
        await task
        raise


@dataclass
class _App:
    name: str
    note: dict
    state: str = "stopped"
    pid: int | None = None
    started: float | None = None
    restarts: int = 0
    last_exit: dict | None = None
    lines: deque = field(default_factory=lambda: deque(maxlen=200))
    stop: asyncio.Event = field(default_factory=asyncio.Event)
    ready: asyncio.Event = field(default_factory=asyncio.Event)
    note_lock: asyncio.Lock = field(default_factory=asyncio.Lock)
    task: asyncio.Task | None = None

    def status(self):
        status = {key: getattr(self, key) for key in
                ("name", "state", "pid", "started", "restarts", "last_exit")}
        if self.last_exit is not None:
            status["last_exit"] = dict(self.last_exit)
        return status


class Apps:
    """Use start_all after listening, call for apps services, close before shutdown.

    publish_callback(topic, value) can be synchronous or asynchronous. Slow
    listeners lose oldest queued events; the per-app 200-line history remains.
    Service errors raise ValueError, OSError or RuntimeError for the caller's
    existing service-error envelope. One supervisor owns one private root.
    """

    def __init__(self, root: Path, address: str, publish_callback):
        host, separator, port = address.rpartition(":")
        if host not in ("127.0.0.1", "localhost") or not separator or not port.isdigit() or not 0 < int(port) < 65536:
            raise ValueError("apps require a loopback host:port")
        self.root = Path(root).absolute()
        self.address = f"127.0.0.1:{int(port)}"
        self.publish = publish_callback
        self.apps: dict[str, _App] = {}
        self._locks = WeakValueDictionary()
        self._jobs = set()
        self._deploying = set()
        self._closing = False
        self._close_task = None
        self._started = False
        self._startup = None
        self._events = asyncio.Queue(maxsize=1024)
        self._publisher = None
        self._libraries = []
        for module in ("lamp", "websockets"):
            spec = importlib.util.find_spec(module)
            if spec is None or spec.origin is None:
                raise RuntimeError(f"apps require {module} installed in the simulator interpreter")
            parent = str(Path(spec.origin).parent.parent)
            if parent not in self._libraries:
                self._libraries.append(parent)

    async def start_all(self):
        if self._closing:
            raise RuntimeError("the simulator is stopping")
        if self._startup is None:
            self._startup = asyncio.create_task(self._start_all())
        await asyncio.shield(self._startup)

    def _load(self):
        self.root.mkdir(parents=True, exist_ok=True, mode=0o700)
        # Recover a whole staged version or its predecessor after an interrupted swap.
        for beside in sorted(self.root.glob(".replaced-*")):
            name = _name(beside.name.removeprefix(".replaced-"))
            folder = self.root / name
            staged = self.root / (".deploying-" + name)
            if not folder.exists():
                try:
                    _read_note(staged)
                except (OSError, ValueError, KeyError):
                    os.replace(beside, folder)
                else:
                    os.replace(staged, folder)
            if beside.exists():
                shutil.rmtree(beside)
        found = []
        for folder in sorted(self.root.iterdir()):
            if folder.name.startswith("."):
                continue
            _name(folder.name)
            if len(found) >= MOST_APPS:
                raise ValueError(f"at most {MOST_APPS} apps may be deployed")
            note = _read_note(folder)
            found.append((folder.name, note))
        return found

    async def _start_all(self):
        found = await _io(self._load)
        if self._closing:
            return
        self._publisher = asyncio.create_task(self._publish())
        self._started = True
        for name, note in found:
            app = self.apps[name] = _App(name, note)
            if note["stopped"]:
                app.state = "stopped"
            elif note["finished"]:
                app.state = "finished"
            else:
                self._launch(app)

    async def _note(self, app):
        # A stop and a natural exit may both persist state. Serialize their
        # snapshots so an older write cannot overwrite the later intent.
        async with app.note_lock:
            await _io(_write_note, self.root / app.name, dict(app.note))

    async def _publish(self):
        while True:
            topic, value = await self._events.get()
            try:
                result = self.publish(topic, value)
                if inspect.isawaitable(result):
                    await asyncio.wait_for(result, timeout=0.5)
            except (TimeoutError, OSError, ValueError, RuntimeError):
                # Keep supervision alive; report the callback failure for diagnosis.
                logging.getLogger(__name__).warning("app log delivery failed", exc_info=True)

    def _say(self, app, stream, line):
        value = {"stream": stream, "line": line, "ts": time.time()}
        app.lines.append(value)
        if self._events.full():
            self._events.get_nowait()
        self._events.put_nowait((f"apps/{app.name}/log", dict(value)))

    async def call(self, service, request):
        if self._closing:
            raise RuntimeError("the simulator is stopping")
        if not self._started:
            raise RuntimeError("call start_all before apps services")
        if not isinstance(request, dict):
            raise TypeError("request must be an object")
        if service == "apps/list":
            return [self.apps[name].status() for name in sorted(self.apps)]
        if service not in {"apps/deploy", "apps/start", "apps/stop", "apps/remove", "apps/logs"}:
            raise ValueError(f"{service} is not an apps service")
        name = _name(request.get("name"))
        if service == "apps/logs":
            return {"lines": [dict(line) for line in self._get(name).lines]}
        if len(self._jobs) >= MOST_JOBS:
            raise RuntimeError(f"{MOST_JOBS} apps calls are under way already; try again")
        task = asyncio.create_task(self._change(service, name, request))
        self._jobs.add(task)
        task.add_done_callback(self._job_done)
        # A disconnected caller cannot abandon a child or half a deployment.
        return await asyncio.shield(task)

    def _job_done(self, task):
        self._jobs.discard(task)
        if not task.cancelled():
            task.exception()

    def _get(self, name):
        if name not in self.apps:
            raise ValueError(f"no app {name} is deployed")
        return self.apps[name]

    async def _change(self, service, name, request):
        lock = self._locks.setdefault(name, asyncio.Lock())
        async with lock:
            if self._closing:
                raise RuntimeError("the simulator is stopping")
            if service == "apps/deploy":
                if name not in self.apps and len(self.apps.keys() | self._deploying) >= MOST_APPS:
                    raise ValueError(f"at most {MOST_APPS} apps may be deployed")
                self._deploying.add(name)
                try:
                    return await self._deploy(name, request)
                finally:
                    self._deploying.discard(name)
            app = self._get(name)
            if service == "apps/start":
                if app.task is not None and not app.task.done():
                    return app.status()
                app.note.update(stopped=False, finished=False)
                await self._note(app)
                self._launch(app)
                await self._settled(app)
            else:
                app.note["stopped"] = True
                app.stop.set()
                await self._note(app)
                await self._stop(app)
                if service == "apps/remove":
                    removing = self.root / (".removing-" + name)
                    await _io(os.replace, self.root / name, removing)
                    await _io(shutil.rmtree, removing)
                    del self.apps[name]
                    return {"name": name, "removed": True}
            return app.status()

    async def _deploy(self, name, request):
        entry = _path(request.get("entry", "main.py"))
        restart = request.get("restart", "on-failure")
        if restart not in ("always", "on-failure"):
            raise ValueError('restart is "always" or "on-failure"')
        given = request.get("files")
        if not isinstance(given, dict) or len(given) > MOST_FILES:
            raise ValueError(f"files is an object of at most {MOST_FILES} relative paths to base64")
        files, total = {}, 0
        for path, data in given.items():
            _path(path)
            if not isinstance(data, str):
                raise TypeError(f"{path}: base64, please")
            if len(data) > ((MOST_BYTES + 2) // 3) * 4:
                raise ValueError(f"the files are over {MOST_BYTES} bytes")
            try:
                decoded = base64.b64decode(data, validate=True)
            except (ValueError, binascii.Error) as error:
                raise ValueError(f"{path}: not base64") from error
            total += len(decoded)
            if total > MOST_BYTES:
                raise ValueError(f"the files are over {MOST_BYTES} bytes")
            files[path] = decoded
        if entry not in files:
            raise ValueError(f"the entry {entry} is not among the files")
        for path in files:
            if any(str(parent) in files for parent in Path(path).parents if str(parent) != "."):
                raise ValueError("a file cannot also be a directory")
        if name not in self.apps and len(self.apps) >= MOST_APPS:
            raise ValueError(f"at most {MOST_APPS} apps may be deployed")
        note = {"entry": entry, "stopped": False, "finished": False, "restart": restart}
        folder = self.root / name
        staged = self.root / (".deploying-" + name)
        replaced = self.root / (".replaced-" + name)

        def stage():
            if staged.exists():
                shutil.rmtree(staged)
            staged.mkdir(mode=0o700)
            for path, data in files.items():
                target = staged / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
            _write_note(staged, note)

        await _io(stage)
        if self._closing:
            await _io(shutil.rmtree, staged)
            raise RuntimeError("the simulator is stopping: nothing was replaced")
        old = self.apps.get(name)
        if old:
            await self._stop(old)
        def swap():
            try:
                if folder.exists():
                    os.replace(folder, replaced)
                os.replace(staged, folder)
            except OSError:
                if not folder.exists() and replaced.exists():
                    os.replace(replaced, folder)
                raise

        await _io(swap)
        app = _App(name, note)
        if old:
            app.lines = old.lines
        self.apps[name] = app
        self._say(app, "bridge", "deployed")
        self._launch(app)
        def remove_replaced():
            if replaced.exists():
                shutil.rmtree(replaced)

        await _io(remove_replaced)
        await self._settled(app)
        return app.status()

    def _launch(self, app):
        if self._closing:
            return
        app.stop = asyncio.Event()
        app.ready = asyncio.Event()
        app.state = "starting"
        app.task = asyncio.create_task(self._supervise(app))
        app.task.add_done_callback(lambda task: self._supervision_done(app, task))

    def _supervision_done(self, app, task):
        if not task.cancelled() and (error := task.exception()) is not None:
            app.state = "stopping"
            self._say(app, "bridge", f"supervision failed: {error}")
        app.ready.set()

    async def _settled(self, app):
        try:
            await asyncio.wait_for(app.ready.wait(), timeout=0.8)
        except TimeoutError:
            pass  # Truthfully return starting if process creation is still pending.

    async def _stop(self, app):
        app.stop.set()
        if app.task is not None:
            try:
                await asyncio.shield(app.task)
            except asyncio.CancelledError:
                if not app.task.cancelled() or app.pid is not None:
                    raise
        app.state = "stopped"

    async def _lines(self, app, reader, stream):
        pending = bytearray()
        while chunk := await reader.read(4096):
            pending.extend(chunk)
            while pending:
                newline = pending.find(b"\n", 0, MOST_LINE)
                if newline >= 0:
                    size = newline + 1
                elif len(pending) >= MOST_LINE:
                    size = MOST_LINE
                else:
                    break
                line = pending[:size]
                del pending[:size]
                self._say(app, stream, line.rstrip(b"\r\n").decode("utf-8", "replace"))
            # A continuously writing process cannot monopolize the server loop.
            await asyncio.sleep(0)
        if pending:
            self._say(app, stream, pending.decode("utf-8", "replace"))

    @staticmethod
    def _group_exists(pid):
        try:
            os.killpg(pid, 0)
            return True
        except ProcessLookupError:
            return False
        except PermissionError:
            # A signal-zero permission result does not prove the group is gone.
            # Keep the bounded wait (including the child watcher) and verify again.
            return True

    async def _end_group(self, process):
        for sig, delay in ((signal.SIGTERM, END_WITHIN), (signal.SIGKILL, GONE_WITHIN)):
            try:
                os.killpg(process.pid, sig)
            except ProcessLookupError:
                break
            deadline = time.monotonic() + delay
            while self._group_exists(process.pid) and time.monotonic() < deadline:
                await asyncio.sleep(0.02)
            if not self._group_exists(process.pid):
                break
        if self._group_exists(process.pid):
            raise RuntimeError(f"pid {process.pid}'s process group has not ended after SIGKILL")
        await asyncio.wait_for(process.wait(), GONE_WITHIN)

    async def _supervise(self, app):
        wait = FIRST_WAIT
        while not app.stop.is_set() and not self._closing:
            began = time.monotonic()
            ran = False
            folder = self.root / app.name
            try:
                spawning = asyncio.create_task(asyncio.create_subprocess_exec(
                    sys.executable, "-I", "-u", "-c", BOOT, str(folder),
                    json.dumps(self._libraries), app.note["entry"], cwd=folder,
                    env={"PATH": os.defpath, "HOME": str(folder), "LANG": "C.UTF-8",
                         "LAMP": self.address, "LAMP_APP": app.name},
                    stdin=asyncio.subprocess.DEVNULL, stdout=asyncio.subprocess.PIPE,
                    stderr=asyncio.subprocess.PIPE, start_new_session=True))
                try:
                    process = await asyncio.shield(spawning)
                except asyncio.CancelledError:
                    # Process creation itself can outlive cancellation of its waiter.
                    process = await spawning
                    await self._end_group(process)
                    raise
            except OSError as error:
                app.last_exit = {"error": str(error), "at": time.time()}
                self._say(app, "bridge", f"could not start: {error}")
            else:
                ran = True
                app.pid, app.started, app.state = process.pid, time.time(), "running"
                self._say(app, "bridge", f"started, pid {process.pid}")
                app.ready.set()
                readers = [asyncio.create_task(self._lines(app, process.stdout, "stdout")),
                           asyncio.create_task(self._lines(app, process.stderr, "stderr"))]
                try:
                    # wait() may await pipes held open by descendants after the leader
                    # exited. returncode reflects the child watcher independently.
                    while process.returncode is None and not app.stop.is_set() and not self._closing:
                        await asyncio.sleep(0.01)
                finally:
                    app.state = "stopping"
                    cleanup = asyncio.create_task(self._end_group(process))
                    try:
                        try:
                            await asyncio.shield(cleanup)
                        except asyncio.CancelledError:
                            await cleanup
                            raise
                    finally:
                        if cleanup.done() and not cleanup.cancelled() and cleanup.exception() is None:
                            app.pid = None
                        # Drain output already in the pipes before ending their readers.
                        _, pending = await asyncio.wait(readers, timeout=0.5)
                        for reader in pending:
                            reader.cancel()
                        await asyncio.gather(*readers, return_exceptions=True)
                code = process.returncode
                app.last_exit = {"code": code if code >= 0 else None,
                                 "signal": -code if code < 0 else None, "at": time.time()}
                app.pid = None
                self._say(app, "bridge", f"exited with code {code}" if code >= 0 else f"ended by signal {-code}")
                if not app.stop.is_set() and code == 0 and app.note["restart"] != "always":
                    app.note["finished"] = True
                    await self._note(app)
                    app.state = "finished"
                    self._say(app, "bridge", "finished (exit 0): not started again until apps/start")
                    return
            if app.stop.is_set() or self._closing:
                break
            if time.monotonic() - began >= RAN_WELL:
                wait = FIRST_WAIT
            app.state = "restarting"
            app.ready.set()
            self._say(app, "bridge", f"restarting in {wait:g} s")
            try:
                await asyncio.wait_for(app.stop.wait(), timeout=wait)
                break
            except TimeoutError:
                if ran:
                    app.restarts += 1
                wait = min(wait * 2, MOST_WAIT)
        app.state = "stopped"
        app.ready.set()

    async def close(self):
        if self._close_task is None:
            self._closing = True
            self._close_task = asyncio.create_task(self._close())
        await asyncio.shield(self._close_task)

    async def _close(self):
        if self._startup is not None:
            await asyncio.gather(self._startup, return_exceptions=True)
        # Existing mutation jobs finish at safe points before the final app census.
        await asyncio.gather(*self._jobs, return_exceptions=True)
        results = await asyncio.gather(*(self._stop(app) for app in self.apps.values()), return_exceptions=True)
        if self._publisher is not None:
            self._publisher.cancel()
            await asyncio.gather(self._publisher, return_exceptions=True)
        for result in results:
            if isinstance(result, BaseException):
                raise result
