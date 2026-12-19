"""The simulated robot's programs, run as another user than the simulator: ``pai sim programs SOCKET``
is a host that starts, ends and watches them, as the user it runs as; ``pai sim --programs-by SOCKET``
asks it to, in place of starting them itself.

Why: a program run as the simulator's own user can read the simulator's environment, files and
memory, and signal it. Where the simulator holds what a program must not have (a key, a token that
lets a test runner speak for the room), it runs as a user of its own and its programs as another,
through this host. Without --programs-by, nothing changes: the simulator runs its programs itself.

One connection is one run of a program, over a Unix socket:
- the simulator sends one line of JSON, {"argv", "cwd", "env"}, with the write ends of the program's
  standard output and error (SCM_RIGHTS), which it keeps reading as before;
- the host starts it in a session of its own and answers {"pid"}, or {"error"};
- then the host says {"code"} once it has exited, and answers {"do": "end"} (SIGTERM, then SIGKILL to
  what is left of its group, as the simulator's own end) with {"gone"}, and {"do": "left"} with
  {"left"};
- the connection closing, from either side, ends all of the program's group.

The host takes a connection only from the user it is told to (--from-user, SO_PEERCRED or
LOCAL_PEERCRED), and gives a program its own HOME, USER, LOGNAME and TMPDIR, never the simulator's."""

from __future__ import annotations

import contextlib
import json
import os
import socket
import struct
import subprocess
import sys
import threading
from pathlib import Path
from typing import Any

OWN_NAMES = ("HOME", "USER", "LOGNAME", "TMPDIR")  # a program's own, the host's, never the simulator's
MOST_LINE = 4 * 1024 * 1024
ANSWER_WITHIN = 10.0


def peer_uid(connection: socket.socket) -> int | None:
    """The user id of the process at the other end of a Unix socket, or None where it cannot be told."""
    if hasattr(socket, "SO_PEERCRED"):  # Linux: struct ucred {pid, uid, gid}
        _pid, uid, _gid = struct.unpack("3i", connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, struct.calcsize("3i")))
        return uid
    if sys.platform == "darwin":  # LOCAL_PEERCRED: struct xucred {u_int cr_version; uid_t cr_uid; ...}
        said = connection.getsockopt(0, 0x001, struct.calcsize("IIh16I"))  # SOL_LOCAL, LOCAL_PEERCRED
        return struct.unpack_from("II", said)[1]
    return None


def user_id(user: str | None) -> int | None:
    """--from-user: a user's name or number; None: the host's own user."""
    if user is None:
        return os.getuid()
    if user.isdigit():
        return int(user)
    import pwd

    return pwd.getpwnam(user).pw_uid


class _Lines:
    """JSON lines on a stream socket, read one at a time."""

    def __init__(self, connection: socket.socket, first: bytes = b"") -> None:
        self.connection, self.held = connection, first

    def read(self, timeout: float | None = None) -> dict[str, Any] | None:
        self.connection.settimeout(timeout)
        while b"\n" not in self.held:
            if len(self.held) > MOST_LINE:
                raise OSError("a line over the most a line may be")
            got = self.connection.recv(65536)
            if not got:
                return None
            self.held += got
        line, self.held = self.held.split(b"\n", 1)
        said = json.loads(line)
        if not isinstance(said, dict):
            raise OSError("not a JSON object")
        return said


def _say(connection: socket.socket, lock: threading.Lock, message: dict[str, Any]) -> None:
    with lock, contextlib.suppress(OSError):
        connection.sendall(json.dumps(message).encode() + b"\n")


# The host.


def serve(path: str, allowed: int | None) -> None:
    """pai sim programs: listen at ``path`` until ended, each connection one run of a program."""
    with contextlib.suppress(FileNotFoundError):
        os.unlink(path)
    listening = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    listening.bind(path)
    os.chmod(path, 0o666)  # anyone may connect; only `allowed` is answered (peer_uid)
    listening.listen(16)
    try:
        while True:
            connection, _ = listening.accept()
            threading.Thread(target=_run_one, args=(connection, allowed), name="sim program", daemon=True).start()
    finally:
        listening.close()
        with contextlib.suppress(OSError):
            os.unlink(path)


def _run_one(connection: socket.socket, allowed: int | None) -> None:
    lock = threading.Lock()
    with connection:
        uid = peer_uid(connection)
        if allowed is not None and uid != allowed:
            _say(connection, lock, {"error": f"only user {allowed} may start a program here, not {uid}"})
            return
        try:
            first, fds, _flags, _address = socket.recv_fds(connection, 65536, 2)
        except OSError:
            return
        try:
            if len(fds) != 2:
                _say(connection, lock, {"error": "two descriptors are needed: its output and its errors"})
                return
            lines = _Lines(connection, first)
            request = lines.read(ANSWER_WITHIN)
            if request is None:
                return
            process = _start(request, fds)
        except (OSError, ValueError, KeyError, TypeError) as error:
            _say(connection, lock, {"error": str(error) or type(error).__name__})
            return
        finally:
            for fd in fds:
                os.close(fd)
        _say(connection, lock, {"pid": process.pid})
        threading.Thread(target=lambda: _say(connection, lock, {"code": process.wait()}), daemon=True).start()
        from .testing import _end_group, _group_left

        try:
            while True:
                asked = lines.read()
                if asked is None:
                    break
                if asked.get("do") == "end":
                    _say(connection, lock, {"gone": _end_group(process)})
                elif asked.get("do") == "left":
                    _say(connection, lock, {"left": _group_left(process.pid)})
        except (OSError, ValueError):
            pass
        _end_group(process)  # the simulator is gone, or went quiet: so is its program


def _start(request: dict[str, Any], fds: list[int]) -> subprocess.Popen:
    argv, cwd, given = request["argv"], request["cwd"], request["env"]
    if not (isinstance(argv, list) and argv and all(isinstance(word, str) for word in argv)):
        raise ValueError("argv is a list of words")
    if not isinstance(cwd, str) or not isinstance(given, dict):
        raise ValueError("cwd is a path and env an object")
    env = {str(key): str(value) for key, value in given.items() if key not in OWN_NAMES}
    env.update({name: os.environ[name] for name in OWN_NAMES if name in os.environ})
    return subprocess.Popen(argv, cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=fds[0], stderr=fds[1],
                            start_new_session=True)


# The simulator's end: a process as subprocess.Popen's, as far as the simulator uses one.


class HostedProcess:
    """A program the host runs: pid, stdout and stderr (the read ends, the simulator's own), wait and poll;
    end_group and group_left in place of signalling a group that is another user's."""

    def __init__(self, path: str, argv: list[str], cwd: str, env: dict[str, str]) -> None:
        self.args, self.returncode, self.host_gone = argv, None, False
        self._ended = threading.Event()
        self._answers: list[dict[str, Any]] = []
        self._answered = threading.Condition()
        self._lock = threading.Lock()
        out_read, out_write = os.pipe()
        err_read, err_write = os.pipe()
        self.connection = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        try:
            # A host that refuses this user says why and closes at once, maybe before the
            # request is all sent: the send then fails (a broken pipe on macOS) though its
            # answer is already here to read. Read it before saying the send failed.
            unsent: OSError | None = None
            try:
                self.connection.settimeout(ANSWER_WITHIN)
                self.connection.connect(path)
                said = json.dumps({"argv": argv, "cwd": cwd, "env": env}).encode() + b"\n"
                try:
                    sent = socket.send_fds(self.connection, [said[:65536]], [out_write, err_write])
                    self.connection.sendall(said[sent:])
                except (BrokenPipeError, ConnectionResetError) as error:
                    unsent = error
            finally:
                os.close(out_write)
                os.close(err_write)
            self._lines = _Lines(self.connection)
            try:
                answer = self._lines.read(ANSWER_WITHIN)
            except OSError:
                if unsent is None:
                    raise
                answer = None
            if unsent is not None and not (answer and "error" in answer):
                raise unsent
        except (OSError, ValueError) as error:
            for fd in (out_read, err_read):
                os.close(fd)
            self.connection.close()
            raise OSError(f"the program host at {path}: {error}") from None
        if not answer or "pid" not in answer:
            for fd in (out_read, err_read):
                os.close(fd)
            self.connection.close()
            raise OSError(f"the program host at {path}: {(answer or {}).get('error', 'no answer')}")
        self.pid = int(answer["pid"])
        self.stdout = os.fdopen(out_read, "rb")
        self.stderr = os.fdopen(err_read, "rb")
        threading.Thread(target=self._listen, name=f"hosted program {self.pid}", daemon=True).start()

    def _listen(self) -> None:
        try:
            while (said := self._lines.read()) is not None:
                if "code" in said:
                    self.returncode = int(said["code"])
                    self._ended.set()
                else:
                    with self._answered:
                        self._answers.append(said)
                        self._answered.notify_all()
        except (OSError, ValueError):
            pass
        with self._answered:  # the host went away: so did its program, as far as anyone here can tell
            self.host_gone = True
            if self.returncode is None:
                self.returncode = -9
            self._ended.set()
            self._answered.notify_all()

    def _ask(self, do: str, key: str, within: float) -> Any:
        with self._answered:
            self._answers.clear()
        with self._lock, contextlib.suppress(OSError):
            self.connection.sendall(json.dumps({"do": do}).encode() + b"\n")
        with self._answered:
            self._answered.wait_for(lambda: self._answers or self.host_gone, within)
            return self._answers[0].get(key) if self._answers else None

    def poll(self) -> int | None:
        return self.returncode

    def wait(self, timeout: float | None = None) -> int:
        if not self._ended.wait(timeout):
            raise subprocess.TimeoutExpired(self.args, timeout)
        return self.returncode  # type: ignore[return-value]

    def end_group(self, within: float) -> bool:
        """SIGTERM, then SIGKILL to what is left, by the host: whether none of its group is left (a host gone
        counts as none left: nothing here could end it)."""
        gone = True if self.host_gone else bool(self._ask("end", "gone", within))
        if gone:
            self.close()  # this run is over: the host's end of it closes too
        return gone

    def group_left(self) -> bool:
        return not self.host_gone and bool(self._ask("left", "left", ANSWER_WITHIN))

    def close(self) -> None:
        with contextlib.suppress(OSError):
            self.connection.close()


def readable(folder: Path) -> None:
    """A program's folder, readable by the host's user: folders 0755, files 0644 (no more)."""
    for root, folders, files in os.walk(folder):
        os.chmod(root, 0o755)
        for name in files:
            with contextlib.suppress(OSError):
                os.chmod(os.path.join(root, name), 0o644)
