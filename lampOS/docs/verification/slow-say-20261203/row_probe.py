#!/usr/bin/env python3
"""Bridge evidence only; a person and the lamp journal decide the physical ROW."""
import argparse
import importlib.metadata
import json
import os
import threading
import time
from datetime import datetime, timezone

import lamp


def probe(host, mode, task=None, observe=None):
    version = importlib.metadata.version("lampos-kit")
    if tuple(int(n) for n in version.split(".")[:3]) < (0, 1, 48):
        raise RuntimeError("Use lampos-kit 0.1.48 or newer")
    marker = "amber lantern" if mode == "silent" else "teal lantern"
    task = task or f"Reply with exactly this sentence: The {marker} is ready."
    observe = observe if observe is not None else (35 if mode == "silent" else 90)
    began = time.monotonic()
    lock = threading.RLock()
    seen = {"voice_lines": 0, "matching_final_lines": 0, "working_at_s": None}

    def record(kind, **fields):
        with lock:
            print(json.dumps({"utc": datetime.now(timezone.utc).isoformat(),
                "elapsed_s": round(time.monotonic() - began, 3),
                "kind": kind, **fields}), flush=True)

    def said(message):
        with lock:
            matched = marker in str(message.get("text", "")).lower()
            seen["voice_lines"] += 1
            seen["matching_final_lines"] += int(matched and message.get("finished") is True)
            # No microphone, camera or unrelated spoken text is retained.
            record("voice/said", request=message.get("request"),
                   finished=message.get("finished"), marker_matched=matched)

    def state(value, seconds):
        with lock:
            if value == "working" and seen["working_at_s"] is None:
                seen["working_at_s"] = round(time.monotonic() - began, 3)
            record("task_state", state=value, seconds=seconds)

    record("begin", mode=mode, library=version, observe_after_answer_s=observe)
    with lamp.connect(host) as client:
        with client.subscribe("voice/said", said, timeout=5, queue_size=2048) as speech:
            client.flush(timeout=5)
            # Same-connection barrier plus a non-admitting check for the new schema.
            try:
                client.call("think/slow", {"task": "", "say": False}, timeout=5)
            except lamp.ServiceError as error:
                if "task must be nonblank" not in str(error):
                    raise RuntimeError("Wrong bridge or unavailable service; no task submitted") from error
            else:
                raise RuntimeError("Empty task was accepted; stop and inspect before any retry")
            record("subscribed", topic="voice/said")
            kwargs = {"say": True} if mode == "say" else {}  # Default really is omitted.
            answer = client.think_slow(task, timeout=240, on_state=state, **kwargs)
            if not isinstance(answer, str) or marker not in answer.lower():
                raise RuntimeError("No expected canary answer; inspect task, do not auto-resubmit")
            record("answer", text=str(answer), task_id=answer.task_id, store=answer.store)
            # Observation window, not a retry/poll loop. The topic reader stays active.
            threading.Event().wait(observe)
            if client.closed or speech.dropped:
                raise RuntimeError("Disconnected or dropped speech evidence: row is inconclusive")
            with lock:
                candidate = (seen["voice_lines"] == 0 if mode == "silent"
                             else seen["matching_final_lines"] > 0)
                record("summary", **seen, dropped=speech.dropped,
                       bridge_candidate=candidate, physical_row="NOT ASSESSED")
    return 0 if candidate else 2


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("silent", "say"))
    parser.add_argument("--lamp", default=os.environ.get("LAMP"))
    parser.add_argument("--task", help="Optional long task; keep the mode's canary in its final answer")
    args = parser.parse_args()
    if not args.lamp:
        parser.error("Set LAMP or pass --lamp; no default device")
    raise SystemExit(probe(args.lamp, args.mode, args.task))
