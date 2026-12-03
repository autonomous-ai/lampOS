# Topics

## Background

A topic is a named stream of messages. A **latest** topic keeps its newest value;
an **event** topic carries messages only as they happen.

## Before you start

Finish [Connect](01-connect.md). This step only reads: nothing moves.

## Read three samples

Save as `02-topics.py`; run `python 02-topics.py`.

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

## Check

```text
Joint topic: True
Sample 1 joints: 5
Sample 2 joints: 5
Sample 3 joints: 5
Latest available: True
```

`listen` gives messages as they arrive; `latest` gives the kept value, or `None` when there is
none. A wrong name raises `UnknownTopic`; a quiet topic raises `Timeout`.

Positions here are radians from each encoder's middle, in the order of the message's `name`.
`lamp.move` and Mirror use degrees from standing instead.

Next → [Services](03-services.md)
