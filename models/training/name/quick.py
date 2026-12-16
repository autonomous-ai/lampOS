"""Local synthetic wake-word screening. Never installs or qualifies a model."""

import argparse
import json
import multiprocessing
import random
import re
import subprocess
import tempfile
import time
from functools import cache
from pathlib import Path

import numpy as np
import shared
from features import PINNED, WINDOW, FrontEnd, sha256, stacks
from phrases import QUESTIONS, REPLIES
from speak import RATE, VOICE, Speaker, speakers, trimmed

FRONT = shared.STOP_CACHE / "oww"
PIPER = {
    VOICE: "9127a559e11603f10b366d1a20ac7426826081dbc521de4c2420c57728d73f0f",
    VOICE.with_suffix(
        ".onnx.json"
    ): "2efdc6d7f954588b8180132cbd9b8001933fdd00932c92bc92fd0d2028a9eb3d",
}


def phrase(text):
    text = " ".join(text.split())
    if not re.fullmatch(r"[A-Za-z][A-Za-z '-]{0,47}", text):
        raise argparse.ArgumentTypeError("use a short English phrase")
    return text


def negatives(call, near):
    name = call.split(" ", 1)[-1]
    options = [
        *near,
        name,
        "Hey",
        "Hey Lamp",
        "Hey Siri",
        "Hey Lucy",
        "Hey robot",
        "Hey there",
        "Hey buddy",
        "Hey Rachel",
        "Hi " + name,
        "Hello " + name,
        "Is " + name + " here",
        "They said " + name,
    ]
    return [
        line
        for line in options
        if pronunciation(call).casefold() not in pronunciation(line).casefold()
    ]


def pronunciation(text):
    # en_US-libritts-high's en-us front end reads "Reachy" as /riːki/.
    return re.sub(r"\bReachy\b", "Reechy", text, flags=re.IGNORECASE)


def prompts(call, near):
    rng = random.Random(10751)
    pools = {
        "call": [call],
        "near": negatives(call, near),
        "talk": [s for s in QUESTIONS + REPLIES if call.casefold() not in s.casefold()],
    }
    for split in ("train", "test"):
        ids = speakers(split)
        for kind, lines in pools.items():
            rng.shuffle(ids)
            count = len(ids) if kind == "call" else 2 * len(ids)
            if split == "train" and kind == "talk":
                count = len(ids) // 2
            for i in range(count):
                text = rng.choice(lines)
                speaker = ids[i % len(ids)]
                yield {
                    "split": split,
                    "kind": kind,
                    "speaker": speaker,
                    "text": text,
                    "spoken": pronunciation(text),
                    "seed": rng.getrandbits(32),
                }


@cache
def worker_voice():
    return Speaker(threads=1)


def render(job):
    directory, row = job
    x = trimmed(
        worker_voice().say(
            row["spoken"], row["speaker"], random.Random(row["seed"]), False
        )
    )
    if len(x) < RATE // 10 or not np.isfinite(x).all() or not np.any(x):
        raise ValueError(f"bad synthesis for speaker {row['speaker']}")
    np.save(directory / row["file"], x)


def prepare(directory, call, near):
    for path, digest in PIPER.items():
        if sha256(path) != digest:
            raise ValueError(f"wrong Piper asset: {path}")
    manifest = [dict(row, file=f"{i}.npy") for i, row in enumerate(prompts(call, near))]
    jobs = ((directory, row) for row in manifest)
    with multiprocessing.get_context("spawn").Pool(3) as pool:
        for i, _ in enumerate(pool.imap_unordered(render, jobs, chunksize=4), 1):
            if i % 200 == 0:
                print("Rendered", i, "of", len(manifest), flush=True)
    (directory / "clips.json").write_text(json.dumps(manifest, indent=2))


def pcm(x, rng):
    """Vary peak level and background noise independently of the label."""
    peak = rng.uniform(2000, 24000)
    noise = rng.normal(0, peak * rng.uniform(0.001, 0.025), len(x))
    return np.clip(x * (peak / np.max(np.abs(x))) + noise, -32768, 32767).astype("<i2")


def inputs(directory, clips):
    front = FrontEnd(FRONT, threads=3)
    rng = np.random.default_rng(10751)
    positive, negative = [], []
    for row in clips:
        if row["split"] != "train":
            continue
        x = np.load(directory / row["file"])
        # The first positive window ends within 80 ms of the last phoneme.
        # Sample every position on negatives so an isolated greeting or a
        # word in the middle of a sentence is also seen without the call.
        call = row["kind"] == "call"
        for _ in range(3 if call else 1):
            shift = int(rng.integers(1280))
            lead = max(0, WINDOW - len(x)) if call else WINDOW - 1280
            sound = np.pad(x, (lead + shift, RATE // 2))
            windows = stacks(front.of(pcm(sound, rng)))
            if call:
                end = lead + shift + len(x)
                first = (end - WINDOW + 1279) // 1280
                positive.append(windows[first : first + 5])
            else:
                negative.append(windows)
    return np.concatenate(positive), np.concatenate(negative)


def fit(positive, negative, path):
    import torch
    from train import Listener, export

    torch.manual_seed(10751)
    # Estimate normalization on a balanced subset of both classes.
    sample = np.concatenate(
        [part[:: max(1, len(part) // 1000)] for part in (positive, negative)]
    )
    model = Listener(64, sample.mean((0, 1)), sample.std((0, 1)).clip(min=1e-5), "time")
    optimizer = torch.optim.Adam(model.parameters(), lr=0.001)
    positive, negative = map(torch.from_numpy, (positive, negative))
    labels = torch.cat([torch.ones(32), torch.zeros(96)])
    for _ in range(1800):
        batch = torch.cat(
            [
                positive[torch.randint(len(positive), (32,))],
                negative[torch.randint(len(negative), (96,))],
            ]
        )
        loss = torch.nn.functional.binary_cross_entropy_with_logits(
            model.logits(batch), labels
        )
        optimizer.zero_grad()
        loss.backward()
        optimizer.step()
    export(model.eval(), path)


def write_replay(path, sound):
    # check prints a hearing only after the score drops. Flush a full
    # receptive field of silence, excluded from measured talk duration.
    np.pad(sound, (0, WINDOW + 1280)).tofile(path)


def replay(directory, clips, binary):
    """Run the exported ONNX through the actual detector at the product grid."""
    for file in PINNED:
        (directory / file).symlink_to(FRONT / file)
    rng = np.random.default_rng(500)
    talk = []
    files = {}
    for row in clips:
        if row["split"] != "test":
            continue
        x = np.load(directory / row["file"])
        if row["kind"] == "talk":
            talk.append(pcm(np.pad(x, (0, RATE // 5)), rng))
        else:
            file = Path(row["file"]).stem + ".raw"
            write_replay(directory / file, pcm(np.pad(x, (RATE // 5, RATE)), rng))
            files[file] = row["kind"]
    stream = np.concatenate(talk + [np.zeros(RATE, dtype="<i2")])
    write_replay(directory / "talk.raw", stream)
    files["talk.raw"] = "talk"
    result = subprocess.run(
        [str(binary), "check", str(directory), "--step-ms", "10", *files],
        cwd=directory,
        text=True,
        stdout=subprocess.PIPE,
        check=True,
    )
    (directory / "replay.tsv").write_text(result.stdout)
    return summarize(files, result.stdout, len(stream))


def summarize(files, output, samples):
    complete = set()
    heard = set()
    events = 0
    for line in output.splitlines():
        file, event, _, score = line.split("\t")
        if event == "highest":
            # A peak rounded to exactly 0.9000 is ambiguous. A strictly
            # higher peak must have produced at least one closed hearing.
            if float(score) > 0.9 and file not in heard:
                raise ValueError(f"unclosed detection in {file}")
            complete.add(file)
        elif event == "heard":
            heard.add(file)
            if files[file] == "talk":
                events += 1
    if complete != files.keys():
        raise ValueError("incomplete replay")
    report = {}
    for kind in ("call", "near"):
        group = {f for f in files if files[f] == kind}
        report[kind] = {"heard": len(group & heard), "total": len(group)}
    report["talk"] = {
        "events": events,
        "seconds": samples / RATE,
        "false_wakes_per_hour": events * RATE * 3600 / samples,
    }
    return report


def read_clips(source, call):
    clips = json.loads((source / "clips.json").read_text())
    groups = set()
    for i, row in enumerate(clips):
        split, kind = row["split"], row["kind"]
        if split not in ("train", "test") or kind not in ("call", "near", "talk"):
            raise ValueError("unknown clip group")
        if row["file"] != f"{i}.npy" or row["speaker"] not in speakers(split):
            raise ValueError("unexpected clip or speaker split")
        if row.get("spoken") != pronunciation(row["text"]):
            raise ValueError("unexpected pronunciation")
        if (row["text"] == call) != (kind == "call"):
            raise ValueError("call and labels disagree")
        groups.add((split, kind))
    if len(groups) != 6:
        raise ValueError("missing clip group")
    return clips


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("call", type=phrase)
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--near", type=phrase, action="append", default=[])
    source.add_argument(
        "--reuse", type=Path, help="reuse a local run's synthetic clips"
    )
    args = parser.parse_args()
    start = time.monotonic()
    binary = shared.LAMPOS / "os/target/release/lamp-name"
    if not binary.is_file():
        parser.error("build lamp-name in release mode first")
    root = shared.CACHE / "quick"
    root.mkdir(parents=True, exist_ok=True)
    directory = Path(tempfile.mkdtemp(dir=root))
    print(directory, flush=True)
    if args.reuse:
        if args.reuse.resolve().parent != root.resolve():
            parser.error("reuse only a run in .cache/name/quick")
        clips = read_clips(args.reuse, args.call)
        for row in clips:
            (directory / row["file"]).symlink_to(args.reuse.resolve() / row["file"])
        (directory / "clips.json").write_text(json.dumps(clips, indent=2))
    else:
        prepare(directory, args.call, args.near)
        clips = read_clips(directory, args.call)
    print("Extracting training features", flush=True)
    positive, negative = inputs(directory, clips)
    print(
        "Training on",
        len(positive),
        "positive and",
        len(negative),
        "negative windows",
        flush=True,
    )
    model = directory / "name.onnx"
    fit(positive, negative, model)
    print("Replaying held-out speakers", flush=True)
    report = replay(directory, clips, binary)
    report.update(
        phrase=args.call,
        spoken=pronunciation(args.call),
        grade="quick",
        threshold=0.9,
        step_ms=10,
        exposure="synthetic only",
        reused_speech=bool(args.reuse),
        model_sha256=sha256(model),
        front_end=PINNED,
        speaker="Piper en_US-libritts-high, LibriTTS (Zen et al., 2019), CC BY 4.0",
        piper_sha256={p.name: h for p, h in PIPER.items()},
        elapsed_seconds=round(time.monotonic() - start, 1),
    )
    sheet = json.dumps(report, indent=2)
    (directory / "scores.json").write_text(sheet + "\n")
    print(sheet)


if __name__ == "__main__":
    main()
