"""Measure the first content and the complete token stream for the matched synthetic questions."""

import argparse
import hashlib
import json
import socket
import subprocess
import tempfile
import time
from pathlib import Path
from urllib.request import Request, urlopen


def generate(url, messages, settings):
    request = Request(
        url + "/v1/chat/completions",
        json.dumps(dict(messages=messages, **settings)).encode(),
        {"Content-Type": "application/json"},
    )
    start = time.monotonic_ns()
    pieces, finish, done = [], None, False
    with urlopen(request, timeout=90) as response:
        for line in response:
            if not line.startswith(b"data:"):
                continue
            data = line[5:].strip()
            if data == b"[DONE]":
                done = True
                break
            item = json.loads(data)["choices"][0]
            if item["delta"].get("content"):
                pieces.append(
                    {
                        "text": item["delta"]["content"],
                        "at_ms": round((time.monotonic_ns() - start) / 1e6),
                    }
                )
            finish = item.get("finish_reason") or finish
    if not done or finish != "stop" or not pieces:
        raise ValueError("incomplete generation")
    return {"pieces": pieces, "stop": finish}


def jobs(root, candidates, asks, recognized):
    if not recognized:
        for order, plays in (
            ("ascending", candidates),
            ("descending", candidates[::-1]),
        ):
            for play in plays:
                yield {"order": order, "play": play}, asks[play]
        return
    readings = [
        json.loads(line)
        for line in (root / "end-readiness.jsonl").read_text().splitlines()
    ]
    finals = {(r["voice"], r["play"]): r for r in readings}
    voices = ("script", "Samantha", "Daniel")
    if len(finals) != len(readings) or finals.keys() != {
        (voice, play) for voice in voices[1:] for play in candidates
    }:
        raise ValueError("missing, duplicate or unexpected recognition fixture")
    # Each question receives all three inputs, rotating which goes first.
    # Reverse the entire block in the second pass, including the three arms.
    block = []
    for i, play in enumerate(candidates):
        for j in range(len(voices)):
            voice = voices[(i + j) % len(voices)]
            if voice == "script":
                ask = asks[play]
            else:
                r = finals[voice, play]
                if r["script"] != asks[play] or not r["final"].strip():
                    raise ValueError("unexpected recognition source")
                ask = r["final"]
            block.append((play, voice, ask))
    for order, trials in (("ascending", block), ("descending", reversed(block))):
        for play, voice, ask in trials:
            yield {"order": order, "play": play, "input": voice, "heard": ask}, ask


def preview_jobs(root, candidates):
    readings = {
        (r["play"], r["voice"]): r
        for line in (root / "end-readiness.jsonl").read_text().splitlines()
        if (r := json.loads(line))
    }
    block = []
    for i, play in enumerate(candidates):
        for voice in ("Samantha", "Daniel") if i % 2 == 0 else ("Daniel", "Samantha"):
            r = readings[play, voice]
            for n, attempt in enumerate(r["attempts"]):
                if attempt["text"].strip():
                    block.append((play, voice, n, attempt["text"]))
    for order, trials in (("ascending", block), ("descending", reversed(block))):
        for play, voice, n, ask in trials:
            yield (
                {
                    "order": order,
                    "play": play,
                    "input": voice,
                    "attempt": n,
                    "heard": ask,
                },
                ask,
            )


def capture(model, server, recognized=False, previews=False):
    root = Path(__file__).resolve().parent
    source = json.loads((root.parent / "first-phrase-9658/streams.json").read_text())
    character = (root.parents[2] / "deploy/character/lamp.txt").read_bytes()
    with model.open("rb") as f:
        if (
            hashlib.file_digest(f, "sha256").hexdigest() != source["model_sha256"]
            or hashlib.sha256(character).hexdigest() != source["character_sha256"]
        ):
            raise ValueError("model or character differs from frozen corpus")
    system = {
        "role": "system",
        "content": character.decode() + "\n\n" + source["context"],
    }
    candidates = [
        r["play"]
        for r in json.loads((root / "matched-questions.json").read_text())
        if r.get("arrival_ms") == 500 and r.get("off_ms") is not None
    ]
    assert len(set(candidates)) == len(candidates) == 22
    asks = {int(r["id"][3:]): r["ask"] for r in source["requests"] if not r["control"]}
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    url = f"http://127.0.0.1:{port}"
    with (
        tempfile.TemporaryFile() as log,
        subprocess.Popen(
            [
                server,
                "-m",
                str(model),
                "--host",
                "127.0.0.1",
                "--port",
                str(port),
                "-c",
                "4096",
                "-np",
                "1",
                "-t",
                "4",
                "--no-webui",
            ],
            stdout=log,
            stderr=log,
        ) as proc,
    ):
        try:
            for _ in range(240):
                if proc.poll() is not None:
                    raise RuntimeError("local model server stopped")
                try:
                    with urlopen(url + "/health", timeout=2) as response:
                        if response.status == 200:
                            break
                except OSError:
                    pass
                time.sleep(0.5)
            else:
                raise TimeoutError("local server did not start")
            schedule = (
                preview_jobs(root, candidates)
                if previews
                else jobs(root, candidates, asks, recognized)
            )
            for i, (identity, ask) in enumerate(schedule):
                stream = generate(
                    url,
                    [system, {"role": "user", "content": ask}],
                    source["settings"],
                )
                print(
                    json.dumps(
                        dict(**identity, first_after_load=i == 0, **stream),
                        ensure_ascii=False,
                    ),
                    flush=True,
                )
        finally:
            proc.terminate()
            try:
                proc.wait(timeout=10)
            except subprocess.TimeoutExpired:
                proc.kill()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("model", type=Path)
    parser.add_argument("--server", default="llama-server")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--recognized",
        action="store_true",
        help="pair the script with both measured STT finals",
    )
    mode.add_argument(
        "--previews",
        action="store_true",
        help="generate streams for the measured interim words",
    )
    args = parser.parse_args()
    capture(args.model, args.server, args.recognized, args.previews)
