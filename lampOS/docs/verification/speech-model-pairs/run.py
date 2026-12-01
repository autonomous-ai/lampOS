"""On dbda: python3 run.py /absolute/path/to/lamp-voice EXPECTED_BINARY_SHA256."""
import csv
import hashlib
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import wave

ROOT = Path("/var/lib/lampos-core-loop-1201")
MODELS = ("eleven_v4_turbo", "eleven_flash_v2_5")
LISTEN = ("A1", "A13", "A17", "C1.3")
PIECE = re.compile(r"request (\d+) ElevenLabs piece 1: (\d+) chars, sent \d+ ms after the words were heard on a (reused|new) connection; its first audio byte (\d+) ms after it went")


def digest(path):
    with path.open("rb") as f:
        h = hashlib.sha256()
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
        return h.hexdigest()


def summarize(work):
    out = work / "output"
    first = {}
    for req, chars, conn, ms in PIECE.findall((work / "diagnostics.log").read_text()):
        if req in first:
            raise ValueError("duplicate first byte")
        first[req] = int(chars), conn, int(ms)
    with (out / "pairs.tsv").open() as f:
        rows = list(csv.DictReader(f, delimiter="\t"))
    texts = [json.loads(line) for line in (out / "answers.jsonl").read_text().splitlines()]
    if len(texts) != 32 or len({t["id"] for t in texts}) != 32 or len(rows) != 64 or len(first) != 64:
        raise ValueError("incomplete experiment")
    samples = {m: [] for m in MODELS}
    diffs = []
    clips = []
    for i, answer in enumerate(texts):
        pair = {}
        for j, row in enumerate(rows[2*i:2*i+2]):
            model = MODELS[(i + j) % 2]
            req = str(2*i + j + 1)
            if (row["request"], row["id"], row["model"], row["order"]) != (req, answer["id"], model, str(j+1)):
                raise ValueError("mismatched pair")
            count, conn, ms = first[req]
            if count != len(answer["answer"]) or count != int(row["chars"]) or int(row["samples"]) <= 0:
                raise ValueError("mismatched text or empty audio")
            row.update(first_byte_ms=ms, connection=conn)
            samples[model].append(ms)
            pair[model] = ms
            if row["id"] in LISTEN:
                path = out / f"{row['id']}-{model}.wav"
                assert path.name == row["clip"]
                with wave.open(str(path), "rb") as w:
                    assert (w.getnchannels(), w.getsampwidth(), w.getframerate(), w.getnframes()) == (1, 2, 24000, int(row["samples"]))
                    pcm = w.readframes(w.getnframes())
                    assert len(pcm) == 2*int(row["samples"]) and pcm.strip(b"\0")
                clips.append((digest(path), path.name))
            elif row["clip"] != "-":
                raise ValueError("unexpected clip")
        diffs.append(pair[MODELS[1]] - pair[MODELS[0]])
    def percentiles(v):
        a = sorted(v)
        return {f"p{p}_ms": a[math.ceil(p * len(a)/100)-1] for p in (50, 90)}
    with (out / "timings.tsv").open("w") as f:
        writer = csv.DictWriter(f, fieldnames=rows[0].keys(), delimiter="\t", lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    report = {m: dict(percentiles(samples[m]), n=len(samples[m]),
                      reused=sum(r["connection"]=="reused" and r["model"]==m for r in rows)) for m in MODELS}
    report["paired_flash_minus_turbo"] = dict(percentiles(diffs), faster=sum(d < 0 for d in diffs))
    (out / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    (out / "clips.sha256").write_text("".join(f"{sha}  {name}\n" for sha, name in clips))
    print(json.dumps(report), flush=True)


def main():
    binary = Path(sys.argv[1]).resolve(strict=True)
    expected = sys.argv[2]
    if not re.fullmatch(r"[0-9a-f]{64}", expected) or digest(binary) != expected:
        sys.exit("binary SHA-256 mismatch")
    os.umask(0o077)
    work = Path(tempfile.mkdtemp(prefix="speech-pairs-", dir=ROOT))
    print(work, flush=True)
    (work / "binary.sha256").write_text(expected + "\n")
    env = {"PATH": "/usr/bin:/bin", "HOME": str(work), "TMPDIR": str(work),
           "LAMP_RELAY_ROUTES": "on", "LAMP_CHOSEN_VOICE": "on",
           "LAMP_LANGUAGE_FILE": "/etc/lampOS/setup/language"}
    with (work/"diagnostics.log").open("w") as log:
        subprocess.run([str(binary), "probe-speech-pairs", "/etc/lampOS/voice/provider.json",
                        "/etc/lampOS/voice/second.json", str(work/"output")],
                       stdin=subprocess.DEVNULL, stdout=log, stderr=log, cwd=work,
                       env=env, check=True, timeout=900)
    summarize(work)


if __name__ == "__main__":
    main()
