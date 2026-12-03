# See and listen to topics

## Background

A topic is a named stream: **latest** keeps its newest value; **event** carries messages as they happen.
Reading joint states does not move the lamp, and a kept value does not prove fresh motion.

## Before you start

Finish [Connect](01-connect.md). In Mirror, filter `body/joint_states` and open its row.
This lesson only reads.

## Read three samples

Save as `02-topics.py`; run `.venv/bin/python 02-topics.py`.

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

Compare the raw JSON in Mirror’s Topics pane. Positions are radians from encoder
centre (2048), ordered by the message’s `name` array. Mirror’s Lamp pane and
`lamp.move` use degrees from standing with joint signs and offsets; converting raw
radians alone will not match them.

`UnknownTopic` or `Timeout` means you should check the bridge/body.
`latest()` may return `None`; it does not create a measurement or retain event topics.

Next → [Say one word and request one nod](03-services.md)
