"""Measure first nonblank content with a real local model, scoped messages and declared tools."""

import argparse
import hashlib
import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path
from urllib.request import ProxyHandler, build_opener

MODEL_SHA = "3d3a5470ffe8a3b9d5dff58f3be2c87c184b53f0b7fe25887328d17e8fd32eb2"
CASE_SHA = "a5b6a30bac29df7100b73f6996b860c33d92433f134d119054b4e0fa35cb7b28"


def check(path, expected):
    with path.open("rb") as source:
        if hashlib.file_digest(source, "sha256").hexdigest() != expected:
            raise ValueError(f"unexpected {path.name}")


def capture(model, binary, cases, executable, coalesce):
    check(model, MODEL_SHA)
    check(cases, CASE_SHA)
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    args = [executable, "-m", str(model), "--host", "127.0.0.1", "--port", str(port),
            "--alias", "desk-model", "-c", "16384", "-np", "1", "-n", "128",
            "-t", "2", "-tb", "2", "--seed", "9658", "--temp", "0", "--no-webui"]
    env = dict(os.environ, NO_PROXY="127.0.0.1", no_proxy="127.0.0.1",
               LAMP_TEST_LOCAL_CHAT_PORT=str(port), LAMP_END_PACKET_CASES=str(cases.resolve()),
               LAMP_TEST_COALESCE_SYSTEM="1" if coalesce else "0")
    expected = {(r["play"], r["voice"], r["order"])
                for r in map(json.loads, cases.read_text().splitlines())}
    with subprocess.Popen(args, stdout=sys.stderr, stderr=sys.stderr) as server:
        try:
            local = build_opener(ProxyHandler({}))
            for _ in range(240):
                if server.poll() is not None:
                    raise RuntimeError("model server stopped during startup")
                try:
                    with local.open(f"http://127.0.0.1:{port}/health", timeout=2) as response:
                        if response.status == 200:
                            break
                except OSError:
                    pass
                time.sleep(0.5)
            else:
                raise TimeoutError("model server did not start")
            with subprocess.Popen([binary, "measure_declared_local_chat", "--ignored", "--nocapture",
                                   "--test-threads=1"], env=env, stdout=subprocess.PIPE, text=True) as proc:
                seen = set()
                for line in proc.stdout:
                    # libtest can put the first row after its test-name prefix.
                    if line.startswith("test ") and " ... LOCAL_DECLARED " in line:
                        line = line.split(" ... ", 1)[1]
                    if line.startswith("LOCAL_DECLARED "):
                        row = json.loads(line.removeprefix("LOCAL_DECLARED "))
                        key = (row["play"], row["voice"], row["order"])
                        if key not in expected or key in seen:
                            raise ValueError("foreign or duplicate result")
                        seen.add(key)
                        print(json.dumps(row, ensure_ascii=False), flush=True)
                if proc.wait() or seen != expected or len(seen) != 84:
                    raise RuntimeError(f"incomplete model qualification, {len(seen)} of 84")
        finally:
            server.terminate()
            try:
                server.wait(timeout=10)
            except subprocess.TimeoutExpired:
                server.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path)
    parser.add_argument("binary", type=Path)
    parser.add_argument("cases", type=Path)
    parser.add_argument("--server", default="llama-server")
    parser.add_argument("--coalesce-system", action="store_true",
                        help="combine adjacent leading system messages in order")
    args = parser.parse_args()
    capture(args.model, args.binary, args.cases, args.server, args.coalesce_system)
