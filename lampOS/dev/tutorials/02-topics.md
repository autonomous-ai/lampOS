# See and listen to topics

## Goal

Read three joint-state messages and ask for the latest one.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

A topic is a named stream. Joint positions arrive without asking the body to move. A new listener may receive a kept value first; it is not proof of new physical motion.

Topics have two kinds: **latest** keeps the newest value for later listeners; **event** carries messages as they happen. `lamp.latest()` reads a kept value when available; it does not turn an event stream into a retained topic. [Publish](04-publish.md) shows how to choose the kind for a topic you create.

## Before you start

Finish [Connect](01-connect.md). Keep Mirror open. This page only reads.

## Tasks

### 1. Prepare

In Mirror, filter `body/joint_states`. Its row should show a JSON object; keep the pane visible while the Python listener runs.

### 2. Run the program

Save this as `02-topics.py` in your working folder, then run `.venv/bin/python 02-topics.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

```python
import lamp

with lamp.connect(timeout=5):
    topics = lamp.topics()
    print("Joint topic:", any(t["topic"] == "body/joint_states" for t in topics))
    with lamp.listen("body/joint_states", timeout=3, queue_size=8) as messages:
        for number in range(1, 4):
            message = next(messages)
            print("Sample", number, "joints:", len(message["position"]))
    newest = lamp.latest("body/joint_states", timeout=2)
    print("Latest available:", newest is not None)
```

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Joint topic: True
Sample 1 joints: 5
Sample 2 joints: 5
Sample 3 joints: 5
Latest available: True
```

In Mirror, type `body/joint_states` into **Filter topics** and expand its row. Positions are radians from each encoder’s centre (count 2048), paired with the message’s `name` array; do not assume the order used by `lamp.move`. Mirror’s Lamp pane converts these into degrees from standing, using its joint signs and standing offsets from `body/limits`. `lamp.move` also takes degrees from standing. Merely converting the raw radians to degrees will not reproduce the Lamp pane’s angles; compare the raw message in the Topics pane instead. If the topic is absent or silent, `UnknownTopic`/`Timeout` is a useful diagnosis: confirm the bridge/body are running. `latest()` can return `None`; it does not create a measurement.

## Summary

A topic listener receives messages; `latest()` gives a cached/kept or next available value. Neither is a command.

## Next steps

Continue with [services](03-services.md).
