# Record 60 seconds of JSON payloads; replay once into demo/replay/<original-topic>.
# Uses the named topics and publish; times are laptop receipt times, not bus history.
# Run: LAMP=lamp-xxxx.local python record_replay.py record|replay minute.json
import contextlib, json, re, sys, threading, time
import lamp
SECONDS, MAX_BYTES = 60, 1_048_576
def destination(topic):
    name = "demo/replay/" + topic
    if len(name) > 96 or any(not re.fullmatch(r"[a-z][a-z0-9_]{0,31}", part) or part in {"subs", "latest", "pubs", "declaration"} for part in name.split("/")):
        raise ValueError(f"Unreplayable topic after prefix: {topic!r}")
    return name
def record(connection, path, topics):
    if not 1 <= len(topics) <= 8: raise ValueError("Choose 1 to 8 JSON topics")
    for topic in topics: destination(topic)
    rows, size, stop, lock = [], 0, threading.Event(), threading.Lock()
    started = time.monotonic()
    def receive(topic, data):
        nonlocal size
        with lock:
            at = time.monotonic() - started
            if stop.is_set() or at >= SECONDS:
                return
            row = [at, topic, data]
            try:
                size += len(json.dumps(row, allow_nan=False).encode()) + 2
            except (TypeError, ValueError):
                return stop.set()
            if size > MAX_BYTES - 1024 or len(rows) >= 10000:
                stop.set()
            else:
                rows.append(row)
    with open(path, "x", encoding="utf-8") as file, contextlib.ExitStack() as stack:
        streams = [stack.enter_context(lamp.subscribe(t, lambda d, t=t: receive(t, d))) for t in topics]
        while time.monotonic() - started < SECONDS and not connection.closed:
            if stop.wait(min(0.1, SECONDS - (time.monotonic() - started))): break
        with lock:
            complete = not stop.is_set() and not connection.closed and not any(s.dropped for s in streams)
            stop.set()
            if not complete:
                raise RuntimeError("Recording incomplete (disconnect, invalid payload, overflow or local drops); file left empty.")
            json.dump({"seconds": SECONDS, "messages": rows}, file, allow_nan=False)
    print(f"Recorded {len(rows)} payloads over {SECONDS} seconds; upstream loss is not detectable.")
def replay(path):
    with open(path, "rb") as file: raw = file.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES: raise ValueError("Recording exceeds 1 MiB")
    saved = json.loads(raw)
    json.dumps(saved, allow_nan=False)  # Reject nonfinite numbers anywhere before any publish.
    rows, previous = saved["messages"], 0
    if saved["seconds"] != SECONDS or not isinstance(rows, list) or len(rows) > 10000:
        raise ValueError("Expected a bounded one-minute payload recording")
    for at, topic, data in rows:  # Validate the whole file before publishing anything.
        if type(at) not in (int, float) or not previous <= at <= SECONDS:
            raise ValueError("Invalid timestamp or topic")
        previous = at
        destination(topic)
    # Said only once the whole file is valid; the minute is otherwise silent.
    print(f"Replaying {len(rows)} payloads under demo/replay/ for {SECONDS} seconds.", flush=True)
    started = time.monotonic()
    for at, topic, data in rows:
        time.sleep(max(0, started + at - time.monotonic()))
        lamp.publish(destination(topic), data)
    time.sleep(max(0, started + SECONDS - time.monotonic()))
    print(f"Replayed {len(rows)} payloads under demo/replay/.")
if __name__ == "__main__":
    mode, path, *topics = sys.argv[1:]
    with lamp.connect() as connection:
        if mode == "record": record(connection, path, topics or ["room/presence", "body/joint_states"])
        elif mode == "replay": replay(path)
        else: raise SystemExit("Choose record or replay")
