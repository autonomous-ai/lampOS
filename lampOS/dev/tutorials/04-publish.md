# Publish your own topic

## Background

Publishers send JSON; listeners receive it.
Use your own topic name so your message cannot command a sensor or actuator.

## Before you start

Finish [Services](03-services.md). Use a developer lamp where you may add a topic.
The program creates a unique event topic under `tutorial/hello/`.

## Publish and read back

Save as `04-publish.py`; run `.venv/bin/python 04-publish.py`.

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

The matching random nonce proves fresh readback; the initial `ready` message cannot pass.
Filter the printed topic in Mirror to see its advertisement. This event topic retains
no value, so opening its row after the program ends may show **nothing yet**.
It expires about ten seconds after its last publisher leaves; there is no delete step.

For state, use `lamp.publish(topic, value, latest=True)` on every publication, starting
with the first. The kind cannot change within a connection; conflicting declarations
are refused. A latest topic keeps its channel/value after its publisher leaves, but
is not durable across restarts.

If discovery or readback times out, stop and ask the organizer; do not rerun to populate
Mirror or publish onto a sensor topic. [Recorded runs](VERIFICATION.md) include an
intermittent RC2 failure and one RC3 pass, not repeated-run qualification.
Your JSON does not light the ring; use [the light helper](03-services.md) for that.

Next → [Your first reflex](05-reflex.md)
