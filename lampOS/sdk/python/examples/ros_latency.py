"""How fast is the ROS-style interface on a lamp? A probe, over the door (`lampos.ros`), that prints a table.

    python examples/ros_latency.py [--runs 20] [--lamp ID | --host H [--port P]] [--topic room/presence]
                                   [--window 3] [--service light/request] [--request JSON] [--speak] [--json]

Each run connects fresh and measures, in milliseconds:

  connect      the pairing's whole start: TLS, hello, `ros`, and the bridge's first advertisements
  first_msg    after subscribing to --topic: the first message (the kept value, if the topic keeps one)
  gap_max      over --window seconds: the largest gap between two messages of --topic (and `rate_hz`, their rate)
  service      a service call's round trip: --service with --request (default: a half-second glow, light/request,
               the quietest one there is); with --speak also voice/say, which the lamp SAYS (off unless asked)
  readback     a message published on demo/latency/probe by one connection, until a second connection reads it

Then, per metric over the runs: min, median and max (a metric with no value in a run, a topic that says nothing,
is left out of that run). Nothing here moves the lamp but the glow, and the pairing needs the grants `bus`, `look` (for room/presence), `light`
(and `speak` with --speak): `lamp pair CODE --pin PIN --host HOST` first. On a fake: `lamp fake --ros`.
"""

from __future__ import annotations

import argparse
import json
import secrets
import statistics
import sys
import time
from collections.abc import Callable
from typing import Any

import lampos.ros as lamp

QUIET_GLOW = {"light": {"on": True, "colour": "warm", "level": 1}, "for_ms": 500}
PROBE_TOPIC = "demo/latency/probe"
METRICS = ("connect", "first_msg", "gap_max", "service", "say", "readback")


def ms(seconds: float) -> float:
    return round(seconds * 1000, 1)


def measure_stream(connection: Any, topic: str, window: float) -> dict[str, float]:
    """First message and the steady rate of ``topic`` over ``window`` seconds."""
    out: dict[str, float] = {}
    stamps: list[float] = []
    began = time.perf_counter()
    try:
        with connection.listen(topic, timeout=max(window, 2.0)) as messages:
            for _ in messages:
                now = time.perf_counter()
                if not stamps:
                    out["first_msg"] = ms(now - began)
                stamps.append(now)
                if now - stamps[0] >= window:
                    break
    except lamp.Timeout:
        pass  # a topic that went quiet: what came is what counts
    if len(stamps) >= 2:
        gaps = [b - a for a, b in zip(stamps, stamps[1:])]
        out["gap_max"] = ms(max(gaps))
        out["rate_hz"] = round((len(stamps) - 1) / (stamps[-1] - stamps[0]), 2)
    return out


def measure_call(connection: Any, service: str, request: dict[str, Any]) -> float | None:
    began = time.perf_counter()
    try:
        connection.call(service, request, timeout=20)
    except lamp.LampError:
        return None  # refused (no grant, private, rate): no number
    return ms(time.perf_counter() - began)


def measure_readback(first: Any, second: Any, topic: str = PROBE_TOPIC) -> float | None:
    """A message ``first`` publishes, until ``second`` has read it. A topic is made by its first message and
    ``second`` can only follow it after that, so a message sent before it is attached is lost: each try is its own
    numbered message, and the time is that of the one that arrived, from the moment it was sent."""
    nonce = secrets.token_hex(6)
    sent: dict[int, float] = {}
    first.publish(topic, {"stage": "ready"})
    deadline = time.perf_counter() + 5
    with second.listen(topic, timeout=0.1) as messages:
        while time.perf_counter() < deadline:
            number = len(sent)
            sent[number] = time.perf_counter()
            first.publish(topic, {"stage": "probe", "nonce": nonce, "n": number})
            try:
                for message in messages:
                    now = time.perf_counter()
                    if isinstance(message, dict) and message.get("nonce") == nonce and message.get("n") in sent:
                        return ms(now - sent[message["n"]])
            except lamp.Timeout:
                continue  # nothing yet: send the next
    return None


def one_run(args: argparse.Namespace, request: dict[str, Any]) -> dict[str, float]:
    row: dict[str, float] = {}
    began = time.perf_counter()
    first = lamp.connect(args.lamp, host=args.host, port=args.port)
    row["connect"] = ms(time.perf_counter() - began)
    second = lamp.connect(args.lamp, host=args.host, port=args.port)
    try:
        row.update(measure_stream(first, args.topic, args.window))
        for name, value in (("service", measure_call(first, args.service, request)),
                            ("readback", measure_readback(first, second))):
            if value is not None:
                row[name] = value
        if args.speak:
            said = measure_call(first, "voice/say", {"text": "Testing.", "exact": True, "quiet": True})
            if said is not None:
                row["say"] = said
    finally:
        second.close()
        first.close()
    return row


def table(rows: list[dict[str, float]]) -> list[dict[str, Any]]:
    """Per metric: how many runs had it, and its min, median and max."""
    out = []
    for name in (*METRICS, "rate_hz"):
        values = [row[name] for row in rows if name in row]
        if values:
            out.append({"metric": name, "n": len(values), "min": min(values), "median": round(statistics.median(values), 2), "max": max(values)})
    return out


def render(rows: list[dict[str, float]], runs: int) -> str:
    lines = [f"{'metric':<10} {'n':>3} {'min':>9} {'median':>9} {'max':>9}   (ms; rate_hz in messages a second)"]
    for entry in table(rows):
        lines.append(f"{entry['metric']:<10} {entry['n']:>3} {entry['min']:>9} {entry['median']:>9} {entry['max']:>9}")
    lines.append(f"{len(rows)} of {runs} runs gave a number")
    return "\n".join(lines)


def main(argv: list[str] | None = None, out: Callable[[str], Any] = print) -> int:
    parser = argparse.ArgumentParser(description="latency of the ROS-style interface on a paired lamp")
    parser.add_argument("--runs", type=int, default=20)
    parser.add_argument("--lamp", help="a paired lamp's id (default: the only one, or LAMP)")
    parser.add_argument("--host")
    parser.add_argument("--port", type=int)
    parser.add_argument("--topic", default="room/presence", help="the topic whose first message and rate are measured")
    parser.add_argument("--window", type=float, default=3.0, help="seconds each run listens to --topic")
    parser.add_argument("--service", default="light/request")
    parser.add_argument("--request", help="the --service request, as JSON (default: a half-second quiet glow)")
    parser.add_argument("--speak", action="store_true", help="also time voice/say (the lamp speaks)")
    parser.add_argument("--json", action="store_true", help="print the table as JSON")
    args = parser.parse_args(argv)
    request = json.loads(args.request) if args.request else dict(QUIET_GLOW)
    rows: list[dict[str, float]] = []
    for number in range(1, args.runs + 1):
        try:
            rows.append(one_run(args, request))
        except lamp.LampError as error:
            print(f"run {number}: {error}", file=sys.stderr)
            if not rows and number >= 2:
                break  # nothing works here: say so once, not 20 times
    if args.json:
        out(json.dumps({"runs": args.runs, "ok": len(rows), "table": table(rows)}))
    else:
        out(render(rows, args.runs))
    return 0 if rows else 1


if __name__ == "__main__":
    sys.exit(main())
