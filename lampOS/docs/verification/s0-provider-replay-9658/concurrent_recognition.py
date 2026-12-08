"""Run the frozen speech schedule with two declared CTranslate2 compute threads."""

import argparse
import json
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from faster_whisper import WhisperModel

from repeat_end_readiness import fixture


def elapsed(origin):
    return (time.perf_counter_ns() - origin) / 1_000_000


def at(origin, ms):
    remaining = ms - elapsed(origin)
    if remaining > 0:
        time.sleep(remaining / 1000)


def decode(model, audio, origin):
    began = elapsed(origin)
    segments, _ = model.transcribe(
        audio,
        language="en",
        temperature=0,
        beam_size=3,
        vad_filter=False,
        condition_on_previous_text=False,
    )
    words = " ".join(s.text.strip() for s in segments if s.text.strip())
    return {
        "began_ms": round(began, 3),
        "ready_ms": round(elapsed(origin), 3),
        "text": words,
    }


def replay(row, pcm, private, final_one, final_two, pool, arm):
    start, end = row["start_ms"], row["end_ms"]
    audio = pcm.astype("float32") / 32768

    def through(ms):
        return audio[start * 16 : (ms + 10) * 16]

    attempts = row["attempts"] if arm == "shared" else []
    first = attempts[0]["submitted_ms"] if attempts else end
    origin = time.perf_counter_ns() - first * 1_000_000
    pending = []
    dropped = []
    for i, attempt in enumerate(attempts):
        scheduled = attempt["submitted_ms"]
        at(origin, scheduled)
        if pending and not pending[-1][1].done():
            dropped.append(i)
        else:
            pending.append(
                (i, pool.submit(decode, private, through(scheduled), origin))
            )
    at(origin, end)
    overlap = bool(pending and not pending[-1][1].done())
    final = decode(final_one if overlap else final_two, through(end), origin)
    records = [{"attempt": i, **f.result()} for i, f in pending]
    return {
        "arm": arm,
        "end_ms": end,
        "final_threads": 1 if overlap else 2,
        "final": final,
        "previews": records,
        "dropped_busy": dropped,
    }


def run(args):
    def model(threads):
        return WhisperModel(
            str(args.local_model),
            device="cpu",
            compute_type="int8",
            cpu_threads=threads,
            num_workers=1,
            local_files_only=True,
        )

    args.work.mkdir(parents=True, exist_ok=True)
    private, final_one, final_two = model(1), model(1), model(2)
    rows = [
        json.loads(line)
        for line in Path(__file__)
        .with_name("end-readiness.jsonl")
        .read_text()
        .splitlines()
    ]
    cases = [(r, fixture(r, args.work)[0]) for r in rows]
    # Pay startup costs equally before the paired schedule.
    for worker in (private, final_one, final_two):
        row, pcm = cases[0]
        decode(
            worker,
            pcm[row["start_ms"] * 16 : (row["end_ms"] + 10) * 16].astype("float32")
            / 32768,
            time.perf_counter_ns(),
        )
    with ThreadPoolExecutor(max_workers=1) as pool:
        for order, entries in (
            ("ascending", cases),
            ("descending", list(reversed(cases))),
        ):
            for i, (row, pcm) in enumerate(entries):
                arms = ("ordinary", "shared") if i % 2 == 0 else ("shared", "ordinary")
                for arm in arms:
                    trial = replay(row, pcm, private, final_one, final_two, pool, arm)
                    print(
                        json.dumps(
                            {
                                "play": row["play"],
                                "voice": row["voice"],
                                "order": order,
                                **trial,
                            }
                        ),
                        flush=True,
                    )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("work", type=Path)
    parser.add_argument("local_model", type=Path)
    run(parser.parse_args())
