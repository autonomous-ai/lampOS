"""bwrap sandbox for the model's code: no network but the sim's one socket, a temp working dir,
read-only Python and pai, a timeout. Nothing of the home directory (so no ~/brain-test/.env) is visible."""
import os, shutil, socket, subprocess, sys, tempfile, threading
from pathlib import Path

HERE = Path(__file__).resolve().parent
PAI_SRC = HERE.parents[1] / "sdk" / "python" / "src"


def bridge_to_sim(sim_port, path):
    """A unix socket that relays to the sim's TCP port: the only door out of the sandbox."""
    srv = socket.socket(socket.AF_UNIX)
    srv.bind(path)
    srv.listen(16)

    def pump(a, b):
        try:
            while (d := a.recv(65536)):
                b.sendall(d)
        except OSError:
            pass
        for s in (a, b):
            try:
                s.shutdown(socket.SHUT_RDWR)
            except OSError:
                pass

    def serve():
        while True:
            try:
                c, _ = srv.accept()
            except OSError:
                return
            t = socket.create_connection(("127.0.0.1", sim_port))
            threading.Thread(target=pump, args=(c, t), daemon=True).start()
            threading.Thread(target=pump, args=(t, c), daemon=True).start()
    threading.Thread(target=serve, daemon=True).start()
    return srv


IMAGE = "python:3.12-slim"
DEPS = None


def deps_dir():
    """websockets (pure Python) copied beside the checkout's pai, so the container needs no pip or network."""
    global DEPS
    if DEPS is None:
        import websockets
        DEPS = tempfile.mkdtemp(prefix="brain-deps-")
        shutil.copytree(Path(websockets.__file__).parent, Path(DEPS) / "websockets")
    return DEPS


def argv(mode, sim_port, workdir, unix_sock, codefile, name):
    """A container with no network at all (docker --network none): the one door is the unix socket."""
    return ["docker", "run", "--rm", "-i", "--name", name, "--network", "none", "--read-only", "--cap-drop", "ALL",
            "--security-opt", "no-new-privileges", "--pids-limit", "128", "--memory", "512m", "--cpus", "1",
            "--user", f"{os.getuid()}:{os.getgid()}", "--tmpfs", "/work:rw,size=64m", "-w", "/work",
            "-e", "HOME=/work", "-e", "PYTHONDONTWRITEBYTECODE=1", "-e", "PYTHONPATH=/pai-src:/deps",
            "-v", f"{PAI_SRC}:/pai-src:ro", "-v", f"{deps_dir()}:/deps:ro",
            "-v", f"{HERE / 'child.py'}:/child.py:ro", "-v", f"{unix_sock}:/sim.sock", "-v", f"{codefile}:/code.py:ro",
            IMAGE, "python", "-I", "-c",
            "import sys,runpy;sys.argv=['child.py']+sys.argv[1:];sys.path[:0]=['/pai-src','/deps'];runpy.run_path('/child.py',run_name='__main__')",
            mode, str(sim_port), "/sim.sock", "/code.py"]


def start(mode, code, sim_port):
    """Start the model's code; returns (Popen, tempdir, cleanup). stdout carries the JSON protocol."""
    tmp = tempfile.mkdtemp(prefix="brain-")
    work = os.path.join(tmp, "work")
    os.mkdir(work)
    codefile = os.path.join(tmp, "code.py")
    Path(codefile).write_text(code)
    sock = os.path.join(tmp, "sim.sock")
    srv = bridge_to_sim(sim_port, sock)
    name = "brain-" + os.path.basename(tmp)[6:]
    p = subprocess.Popen(argv(mode, sim_port, work, sock, codefile, name), stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, text=True, bufsize=1)

    def cleanup():
        subprocess.run(["docker", "rm", "-f", name], capture_output=True)
        try:
            srv.close()
        finally:
            shutil.rmtree(tmp, ignore_errors=True)
    p.container = name
    return p, cleanup
