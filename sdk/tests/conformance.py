#!/usr/bin/env python3
"""Exercise the public kit API; never save topic or service response payloads."""
from __future__ import annotations

import argparse
import importlib
import json
import logging
import math
import secrets
import threading
import time
from pathlib import Path

REQUIRED_SERVICES = (
    "voice/say", "body/mood", "body/gaze", "actions/call", "actions/tools",
    "skills/call", "skills/tools", "schedule/call", "memory/call", "eyes/who",
    "tasks/call", "think/fast", "think/slow", "lamp/socket",
)
# These requests do not change settings, stores, volume, reminders or files.
# voice/say speaks; body/mood nods; lamp_help can speak its product notes.
REQUESTS = {
    "voice/say": {"text": "Hello", "expires_in_ms": 5000},
    "body/mood": {"gesture": "nod"},
    "body/gaze": {"face": None},
    "actions/call": {"name": "volume_level", "args": {}},
    "actions/tools": {},
    "skills/call": {"name": "lamp_help", "args": {"topic": "about"}},
    "skills/tools": {},
    "schedule/call": {"op": "status"},
    "memory/call": {"op": "status"},
    "eyes/who": {"list": True},
    "tasks/call": {"op": "status"},
    "lamp/socket": {"path": "/run/lampos-tasks/request.sock", "line": {"op": "status"},
                    "lines": 1, "timeout_ms": 5000},
}
PROMPT = "Reply with the single word OK. Do not use tools, change files, or contact anyone."


def successful(service, reply):
    """Check the actual service response shape, not merely receipt of some JSON."""
    if service in ("think/fast", "think/slow"):
        return isinstance(reply, str) and bool(reply.strip())
    if not isinstance(reply, dict) or "error" in reply or reply.get("ok") is False:
        return False
    if service == "voice/say":
        return reply.get("outcome") == "spoken"
    if service.startswith("body/"):
        return reply.get("sent") is True
    if service.endswith("/tools"):
        return isinstance(reply.get("tools"), list)
    if service == "actions/call":
        # volume_level returns actions::sound::Level, whose three fields are u8.
        level = reply.get("level")
        return (reply.get("ok") is True and isinstance(level, dict)
                and all(type(level.get(field)) is int and 0 <= level[field] <= 255
                        for field in ("volume", "raw", "max_volume")))
    if service == "memory/call":
        return reply.get("ok") is True and isinstance(reply.get("people"), list)
    if service == "eyes/who":
        return isinstance(reply.get("people"), list)
    if service == "schedule/call":
        return isinstance(reply.get("store_id"), str) and type(reply.get("items")) is int
    if service == "tasks/call":
        return isinstance(reply.get("store_id"), str) and isinstance(reply.get("summary"), dict)
    if service == "lamp/socket":
        lines = reply.get("lines")
        return (reply.get("timed_out") is not True and isinstance(lines, list)
                and len(lines) == 1 and successful("tasks/call", lines[0]))
    return reply.get("ok") is True


class Report:
    def __init__(self, emit=print):
        self.rows = []
        self.emit = emit

    def add(self, check, status, detail, **numbers):
        row = {"check": check, "status": status, "detail": detail, **numbers}
        self.rows.append(row)
        # JSON quoting also prevents a topic name from injecting terminal control characters.
        self.emit(f"{status} {json.dumps(check, ensure_ascii=True)} {detail}"
                  + (" " + json.dumps(numbers, sort_keys=True) if numbers else ""))

    def result(self):
        return {"schema": "lamp-kit-conformance/1",
                "passed": not any(r["status"] == "FAIL" for r in self.rows),
                "rows": self.rows,
                "limits": ["QUIET topics were listed but not observed; no live-delivery claim for them",
                           "body sent=true proves datagram delivery, not physical actuation",
                           "host elapsed time is not acoustic or motor latency"]}


def topic_names(client):
    topics = client.topics()
    if not isinstance(topics, list):
        raise ValueError("bad topic list")
    names = [t["topic"] for t in topics]
    if any(not isinstance(n, str) or not n for n in names) or len(names) != len(set(names)):
        raise ValueError("bad topic names")
    return sorted(names)


def observe_topics(client, report, seconds, live_topics, max_topics):
    counts, subscriptions, failures = {}, {}, set()
    lock = threading.Lock()
    deadline = time.monotonic() + seconds

    def received(name):
        def count(_payload):
            with lock:
                counts[name] += 1
        return count

    try:
        while True:
            names = topic_names(client)
            if len(set(counts) | set(names)) > max_topics:
                report.add("topics", "FAIL", "topic_limit_exceeded", limit=max_topics)
                break
            for name in names:
                if name in counts:
                    continue
                counts[name] = 0
                try:
                    subscriptions[name] = client.subscribe(name, received(name), queue_size=4)
                except Exception as error:
                    failures.add(name)
                    report.add("topic/" + name, "FAIL", type(error).__name__)
            left = deadline - time.monotonic()
            if left <= 0:
                break
            # Bounded discovery rescan: topics can appear after connect(), including first audio.
            threading.Event().wait(min(left, 0.05))
    finally:
        for name, subscription in subscriptions.items():
            try:
                subscription.close()
            except Exception as error:
                failures.add(name)
                report.add("topic_close/" + name, "FAIL", type(error).__name__)
    report.add("topics/list", "PASS" if counts else "FAIL", "advertised_topic_count", count=len(counts))
    for name in sorted(set(counts) | set(live_topics)):
        if name in failures:
            continue
        count = counts.get(name, 0)
        status = ("PASS" if count >= 2 else "FAIL") if name in live_topics else ("PASS" if count else "QUIET")
        report.add("topic/" + name, status,
                   "samples_received" if count else "not_observed_in_window",
                   messages=count, required_live=name in live_topics)


def round_trip(client, report, timeout):
    topic = "dev/tests/conformance/run_" + secrets.token_hex(12)
    deadline = time.monotonic() + timeout
    client.publish(topic, {"stage": "advertise"})
    while topic not in topic_names(client):
        left = deadline - time.monotonic()
        if left <= 0:
            report.add("publish/readback", "FAIL", "new_topic_not_advertised")
            return
        threading.Event().wait(min(left, 0.02))
    payload = {"nonce": secrets.token_hex(16), "stage": "readback"}
    started = time.monotonic()
    with client.listen(topic, timeout=max(0.001, deadline - started), queue_size=8) as messages:
        client.publish(topic, payload)
        for reply in messages:
            if time.monotonic() > deadline:
                break
            if reply == payload:
                report.add("publish/readback", "PASS", "exact_new_nonce_received",
                           elapsed_ms=round((time.monotonic() - started) * 1000, 3))
                return
    report.add("publish/readback", "FAIL", "exact_nonce_not_received")


def run(client, *, observe_seconds=3.0, timeout=10.0, slow_timeout=90.0,
        live_topics=(), max_topics=256, limited_live=False, emit=print):
    report = Report(emit)
    try:
        observe_topics(client, report, observe_seconds, live_topics, max_topics)
    except Exception as error:
        report.add("topics", "FAIL", type(error).__name__)
    if limited_live:
        report.add("publish/readback", "FAIL", "not_run_read_only_scope")
    else:
        try:
            round_trip(client, report, timeout)
        except Exception as error:
            report.add("publish/readback", "FAIL", type(error).__name__)
    try:
        advertised = client.services()
        if (not isinstance(advertised, list) or any(not isinstance(s, str) for s in advertised)
                or len(set(advertised)) != len(advertised)):
            raise ValueError("bad services")
        report.add("services/list", "PASS", "advertised_service_count", count=len(advertised))
    except Exception as error:
        report.add("services/list", "FAIL", type(error).__name__)
        advertised = []
    for name in sorted(set(advertised) - set(REQUIRED_SERVICES)):
        report.add("service/" + name, "FAIL", "no_reviewed_safe_request_for_extra_service")
    for service in REQUIRED_SERVICES:
        if service not in advertised:
            report.add("service/" + service, "FAIL", "required_service_not_advertised")
            continue
        if limited_live and service in ("body/gaze", "skills/call", "think/slow"):
            report.add("service/" + service, "FAIL", "not_run_read_only_scope")
            continue
        started = time.monotonic()
        steps = 0

        def step(_payload):
            nonlocal steps
            steps += 1

        try:
            if service == "think/fast":
                reply = client.think_fast(PROMPT, timeout=timeout)
            elif service == "think/slow":
                reply = client.think_slow(PROMPT, on_step=step, timeout=slow_timeout)
            else:
                reply = client.call(service, REQUESTS[service], timeout=timeout)
            ok = successful(service, reply)
            detail = "validated_reply" if ok else "unexpected_or_error_reply"
            if ok and service.startswith("body/"):
                detail = "datagram_sent_not_actuation_proof"
            if ok and service == "think/slow":
                detail = "final_answer_received"
            report.add("service/" + service, "PASS" if ok else "FAIL", detail,
                       elapsed_ms=round((time.monotonic() - started) * 1000, 3), steps=steps)
        except Exception as error:
            report.add("service/" + service, "FAIL", type(error).__name__,
                       elapsed_ms=round((time.monotonic() - started) * 1000, 3))
    return report.result()


def bounded_seconds(value):
    number = float(value)
    if not math.isfinite(number) or not 0 < number <= 600:
        raise argparse.ArgumentTypeError("seconds must be finite, positive and at most 600")
    return number


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, epilog=
        "Speaks Hello and product help, asks for one nod, clears one gaze sample, and runs short model/agent prompts. "
        "Run only in the robot holder's test window. No payloads are printed or saved.")
    parser.add_argument("host", help="lamp-xxxx.local (or a loopback fake bridge)")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--observe-seconds", type=bounded_seconds, default=3.0)
    parser.add_argument("--timeout", type=bounded_seconds, default=10.0)
    parser.add_argument("--slow-timeout", type=bounded_seconds, default=90.0)
    parser.add_argument("--live-topic", action="append", default=[],
                        help="require at least two samples from this named live topic; repeatable")
    parser.add_argument("--limited-live", action="store_true",
                        help="only one Hello and one nod; omit publish, gaze, skill and slow-task mutations; incomplete checks fail")
    parser.add_argument("--report", type=Path, help="write a new metadata-only JSON report; never overwrite")
    args = parser.parse_args(argv)
    # Reserve output before any live request. An existing report must never be overwritten.
    output = args.report.open("x", encoding="utf-8") if args.report else None
    client = None
    logger = logging.getLogger("lamp")
    was_disabled = logger.disabled
    logger.disabled = True  # Bridge status text can contain payloads; report classified failures only.
    try:
        package = importlib.import_module("lamp")
        client = package.connect(args.host, port=args.port, timeout=args.timeout)
        result = run(client, observe_seconds=args.observe_seconds, timeout=args.timeout,
                     slow_timeout=args.slow_timeout, live_topics=args.live_topic, limited_live=args.limited_live)
    except Exception as error:
        report = Report()
        report.add("connect", "FAIL", type(error).__name__)
        result = report.result()
    finally:
        if client is not None:
            try:
                client.close()
            except Exception as error:
                row = {"check": "close", "status": "FAIL", "detail": type(error).__name__}
                result["rows"].append(row)
                result["passed"] = False
                print("FAIL close " + type(error).__name__)
        logger.disabled = was_disabled
    if output:
        with output:
            json.dump(result, output, indent=2)
            output.write("\n")
    print("PASS conformance" if result["passed"] else "FAIL conformance")
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
