# Listen

## Background

**Listen** <sub>(topic)</sub> for news that anyone can hear, like someone arriving.
A **latest** topic keeps its newest value. An **event** topic keeps nothing, so listen first.

## Before you start

Finish [Connect](01-connect.md). Either lamp does.

## Read three samples

Save as `02-topics.py`; run `python 02-topics.py`.

```python
import pai

with pai.connect(timeout=5):
    topics = pai.topics()
    print("Joint topic:", any(t["topic"] == "body/joint_states" for t in topics))
    with pai.listen("body/joint_states", timeout=3, queue_size=8) as messages:
        for number in range(1, 4):
            message = next(messages)
            print("Sample", number, "joints:", len(message["position"]))
    newest = pai.latest("body/joint_states", timeout=2)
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

A wrong name raises `UnknownTopic`. A silent topic raises `Timeout`.

`position`: radians from each encoder's middle, ordered as `name`.
`pai.move` takes degrees from standing.

Next → [Ask and Do](03-services.md)
