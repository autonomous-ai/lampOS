"""`start.sh --virtual` with a stand-in `docker`, `uv` and `lm`: what runs beside what, and what a
failure leaves behind. Nothing is downloaded and no container is started."""

import os
import signal
import socket
import subprocess
import time
from pathlib import Path

import pytest

START = Path(__file__).resolve().parents[2] / "start.sh"
pytestmark = pytest.mark.skipif(os.name == "nt", reason="start.sh is a Mac and Linux script")

DOCKER = """#!/bin/sh
echo "docker $*" >>"$LOG"
case "$1" in
    info) exit "${FAKE_INFO:-0}" ;;
    ps)
        case "$2" in -a) there="${FAKE_STOPPED:-}${FAKE_RUNNING:-}" ;; *) there="${FAKE_RUNNING:-}" ;; esac
        if [ -n "$there" ] || { [ "$2" != -a ] && [ -e "$STATE/up" ]; }; then echo lampos-virtual; fi ;;
    port) echo "127.0.0.1:${FAKE_RUNNING_PORT:-8765}" ;;
    image) exit "${FAKE_ABSENT:-1}" ;;
    pull)
        echo $$ >"$STATE/pull.pid"
        # exec: what the script kills is the download itself, as with the real docker.
        if [ -n "${FAKE_PULL_HANGS:-}" ]; then exec sleep 60; fi
        sleep "${FAKE_PULL_SECONDS:-0}"
        if [ -n "${FAKE_PULL_FAILS:-}" ]; then echo "Error response from daemon: denied" >&2; exit 1; fi
        echo "pull ended" >>"$LOG" ;;
    run)
        [ -z "${FAKE_RUN_FAILS:-}" ] || exit 125
        [ -n "${FAKE_DIES:-}" ] || : >"$STATE/up" ;;
    logs) printf '  Open this on this computer:\\n\\n    http://localhost:8737/\\n' ;;
esac
"""

UV = """#!/bin/sh
echo "uv $*" >>"$LOG"
case "$1 $2" in
    "tool install")
        # Waits for the download to have begun: with the two one after the other it never would.
        if [ -n "${FAKE_WANT_PULL:-}" ]; then
            for _ in $(seq 1 100); do [ -e "$STATE/pull.pid" ] && break; sleep 0.05; done
            [ -e "$STATE/pull.pid" ] || { echo "no download beside the install" >&2; exit 9; }
        fi
        if [ -n "${FAKE_INSTALL_HANGS:-}" ]; then : >"$STATE/installing"; sleep 60; fi
        [ -z "${FAKE_INSTALL_FAILS:-}" ] || exit 1
        echo "kit installed" >>"$LOG" ;;
    "tool dir") echo "$BIN" ;;
esac
"""

LM = """#!/bin/sh
echo "lm $*" >>"$LOG"
case "$*" in
    *echo*) [ -z "${FAKE_SILENT:-}" ] || exit 1 ;;
    *hello*) echo "it nodded." ;;
esac
"""


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class World:
    def __init__(self, root, docker=True):
        self.bin = root / "bin"
        self.state = root / "state"
        self.log = root / "log"
        for folder in (self.bin, self.state, root / "home", root / "tmp"):
            folder.mkdir()
        for name, text in (("docker", DOCKER), ("uv", UV), ("lm", LM)):
            if name != "docker" or docker:
                (self.bin / name).write_text(text)
                (self.bin / name).chmod(0o755)
        self.env = {
            "PATH": f"{self.bin}:/usr/bin:/bin",
            "HOME": str(root / "home"),
            "TMPDIR": str(root / "tmp"),
            "BIN": str(self.bin),
            "STATE": str(self.state),
            "LOG": str(self.log),
            "LAMPOS_KIT": "kit.whl",
            "LAMPOS_KIT_PORT": str(free_port()),
            "LAMPOS_DOOR_PORT": str(free_port()),
            "LAMPOS_PAGE_PORT": str(free_port()),
        }

    def run(self, *args, **extra):
        return subprocess.run(
            ["sh", str(START), *args], env={**self.env, **extra}, capture_output=True, text=True, timeout=40
        )

    def calls(self):
        return self.log.read_text().splitlines() if self.log.exists() else []

    def pull_alive(self):
        pid = int((self.state / "pull.pid").read_text())
        for _ in range(50):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return False
            time.sleep(0.05)
        os.kill(pid, signal.SIGKILL)
        return True


@pytest.fixture
def world(tmp_path):
    return World(tmp_path)


def at(calls, start):
    return next(i for i, line in enumerate(calls) if line.startswith(start))


def test_the_image_downloads_while_the_kit_installs_and_the_lamp_starts_after_both(world):
    done = world.run("--virtual", FAKE_WANT_PULL="1", FAKE_PULL_SECONDS="1")
    assert done.returncode == 0, done.stderr
    calls = world.calls()
    assert at(calls, "docker pull ghcr.io/autonomous-ai/lampos-virtual") < at(calls, "kit installed")
    assert max(at(calls, "kit installed"), at(calls, "pull ended")) < at(calls, "docker run")
    assert at(calls, "docker run") < at(calls, f"lm hello 127.0.0.1:{world.env['LAMPOS_KIT_PORT']}")
    assert "image: ready" in done.stdout
    assert "it nodded." in done.stdout
    assert "see it move: http://localhost:8737/" in done.stdout
    assert "docker rm -f lampos-virtual" in done.stdout
    assert not list((world.state.parent / "tmp").iterdir()), "the download's log is left behind"


def test_a_slow_download_says_it_is_still_going(world):
    done = world.run("--virtual", FAKE_PULL_SECONDS="6")
    assert done.returncode == 0, done.stderr
    assert "image: still downloading (" in done.stdout


def test_the_lamp_is_run_on_this_computer_alone_and_mounts_nothing(world):
    assert world.run("--virtual").returncode == 0
    run = next(line for line in world.calls() if line.startswith("docker run"))
    published = [word for before, word in zip(run.split(), run.split()[1:]) if before == "-p"]
    assert len(published) == 3 and all(p.startswith("127.0.0.1:") for p in published)
    assert " -v " not in run and "--privileged" not in run


def test_another_image_is_named_by_one_variable(world):
    assert world.run("--virtual", LAMPOS_VIRTUAL_IMAGE="example.test/lamp@sha256:abc").returncode == 0
    calls = world.calls()
    assert "docker pull example.test/lamp@sha256:abc" in calls
    assert next(line for line in calls if line.startswith("docker run")).endswith(" example.test/lamp@sha256:abc")


def test_an_image_already_here_is_not_downloaded_again(world):
    done = world.run("--virtual", FAKE_ABSENT="0")
    assert done.returncode == 0, done.stderr
    assert "image: already here" in done.stdout
    assert not [line for line in world.calls() if line.startswith("docker pull")]


def test_no_docker_stops_before_anything_is_installed(tmp_path):
    world = World(tmp_path, docker=False)
    # Only the stand-ins and the shell's own tools: a real docker in /usr/bin must not be found.
    for tool in ("sh", "grep", "sed", "head"):
        os.symlink(f"/bin/{tool}" if os.path.exists(f"/bin/{tool}") else f"/usr/bin/{tool}", world.bin / tool)
    done = world.run("--virtual", PATH=str(world.bin))
    assert done.returncode == 2
    assert "needs Docker" in done.stderr
    assert not world.calls()


def test_docker_not_answering_stops_before_anything_is_installed(world):
    done = world.run("--virtual", FAKE_INFO="1")
    assert done.returncode == 2
    assert "does not answer" in done.stderr
    assert world.calls() == ["docker info"]


def test_a_taken_port_stops_before_the_download(world):
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        s.listen()
        port = str(s.getsockname()[1])
        done = world.run("--virtual", LAMPOS_KIT_PORT=port)
    assert done.returncode == 1
    assert f"port {port} is in use" in done.stderr
    assert not [line for line in world.calls() if line.startswith(("docker pull", "docker run", "uv"))]


def test_a_failed_download_keeps_the_kit_and_starts_nothing(world):
    done = world.run("--virtual", FAKE_PULL_FAILS="1")
    assert done.returncode == 1
    assert "Error response from daemon: denied" in done.stderr
    assert "run the same command again" in done.stderr
    calls = world.calls()
    assert "kit installed" in calls
    assert not [line for line in calls if line.startswith("docker run")]


def test_a_failed_install_stops_the_download(world):
    done = world.run("--virtual", FAKE_WANT_PULL="1", FAKE_PULL_HANGS="1", FAKE_INSTALL_FAILS="1")
    assert done.returncode != 0
    assert not world.pull_alive()
    assert not [line for line in world.calls() if line.startswith("docker run")]


def test_ctrl_c_stops_the_download(world):
    env = {**world.env, "FAKE_WANT_PULL": "1", "FAKE_PULL_HANGS": "1", "FAKE_INSTALL_HANGS": "1"}
    script = subprocess.Popen(
        ["sh", str(START), "--virtual"], env=env, start_new_session=True,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    )
    try:
        for _ in range(200):
            if (world.state / "installing").exists():
                break
            time.sleep(0.05)
        os.killpg(script.pid, signal.SIGINT)
        assert script.wait(timeout=20) != 0
        assert not world.pull_alive()
    finally:
        if script.poll() is None:
            os.killpg(script.pid, signal.SIGKILL)


def test_a_running_virtual_lamp_is_used_and_not_started_again(world):
    done = world.run("--virtual", FAKE_RUNNING="1", FAKE_RUNNING_PORT="9999")
    assert done.returncode == 0, done.stderr
    assert "already running" in done.stdout
    calls = world.calls()
    assert "lm hello 127.0.0.1:9999" in calls
    assert not [line for line in calls if line.startswith(("docker pull", "docker run", "docker rm"))]


def test_a_stopped_container_of_that_name_is_left_alone(world):
    done = world.run("--virtual", FAKE_STOPPED="1")
    assert done.returncode == 1
    assert "docker rm lampos-virtual" in done.stderr
    assert not [line for line in world.calls() if line.startswith(("docker pull", "docker run", "docker rm", "uv"))]


def test_docker_refusing_the_container_is_said(world):
    done = world.run("--virtual", FAKE_RUN_FAILS="1")
    assert done.returncode == 1
    assert "did not start the virtual lamp" in done.stderr
    assert not [line for line in world.calls() if line.startswith("lm hello")]


def test_a_lamp_that_ends_at_once_shows_its_last_lines(world):
    done = world.run("--virtual", FAKE_DIES="1", FAKE_SILENT="1")
    assert done.returncode == 1
    assert "did not come up" in done.stderr
    assert "docker logs --tail 15 lampos-virtual" in world.calls()


def test_virtual_takes_no_lamp_name(world):
    done = world.run("--virtual", "lamp-1a2b")
    assert done.returncode == 2
    assert not world.calls()


def test_without_virtual_docker_is_not_asked_and_the_name_reaches_hello(world):
    done = world.run("lamp-1a2b")
    assert done.returncode == 0, done.stderr
    calls = world.calls()
    assert "lm hello lamp-1a2b" in calls
    assert not [line for line in calls if line.startswith("docker")]
