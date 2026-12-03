# Publish

## Background

Your program can add its own topics, for other programs and Mirror to read.
Use your own prefix, so you never write on a sensor's topic.

## Before you start

Finish [Services](03-services.md). The program makes its own event topic under `tutorial/hello/`.

## Publish and read back

Save as `04-publish.py`; run `python 04-publish.py`.

```python
import secrets
import time
import lamp

topic = "tutorial/hello/run_" + secrets.token_hex(4)
with lamp.connect(timeout=5):
    lamp.publish(topic, {"stage": "ready"})
    with lamp.listen(topic, timeout=5, queue_size=8) as messages:
        wanted = {"stage": "hello", "nonce": secrets.token_hex(8)}
        lamp.publish(topic, wanted)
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

The first publish makes the topic; the second, with its random `nonce`, is the one read back.
An event topic keeps nothing, and leaves the list about 10 seconds after its publisher.

For a value that stays, publish with `latest=True` every time, from the first:
`lamp.publish(topic, value, latest=True)`. It outlives your program, but not a restart of the lamp.

Next → [A reflex](05-reflex.md)
