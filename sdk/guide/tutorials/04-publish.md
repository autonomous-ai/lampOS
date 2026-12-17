# Publish

## Background

Your program can publish its own topics, for other programs and Mirror to read.
Use your own prefix, never a robot's sensor topics. (On `pai sim` only, [A reflex](05-reflex.md) publishes
`room/presence` to stand in for the missing sensor.)

## Before you start

Finish [Ask and Do](03-services.md). Either lamp does.

## Publish and read back

Save as `04-publish.py`; run `python 04-publish.py`.

```python
import secrets
import time
import pai

topic = "tutorial/hello/run_" + secrets.token_hex(4)
with pai.connect(timeout=5):
    pai.publish(topic, {"stage": "ready"})
    with pai.listen(topic, timeout=5, queue_size=8) as messages:
        wanted = {"stage": "hello", "nonce": secrets.token_hex(8)}
        pai.publish(topic, wanted)
        deadline = time.monotonic() + 5
        for message in messages:
            if time.monotonic() > deadline:
                raise RuntimeError("No matching message before the deadline")
            if message == wanted:
                print("Read back my fresh message")
                break
        else:
            raise RuntimeError("Stream ended before the fresh message arrived")
    print("Topic:", topic)
```

## Check

```text
Read back my fresh message
Topic: tutorial/hello/run_<random>
```

Publish once before you listen: the first publish makes the topic.

For a value that stays, publish with `latest=True` every time, from the first:
`pai.publish(topic, value, latest=True)`.

Next → [A reflex](05-reflex.md)
