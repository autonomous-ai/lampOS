# Publish your own topic

## Goal

Send a small message and read back a fresh value on your own topic.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

Publishers send JSON; listeners receive it. Your topic is separate from the lamp’s sensor and actuator topics. The bridge advertises a new topic after discovering it.

## Before you start

Finish [Services](03-services.md). Permission to add one small topic to this developer lamp. This tutorial has no delete operation; the event topic created by its program disappears about ten seconds after its last publisher goes away.

## Tasks

### 1. Prepare

Leave sensor and actuator topic names alone. The program creates a unique name under `tutorial/hello/` so it will not command the lamp.

### 2. Run the program

Save this as `04-publish.py` in your working folder, then run `.venv/bin/python 04-publish.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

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

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Read back my fresh message
Topic: tutorial/hello/run_<random>
```

The random suffix is different every run. Filter that exact topic in Mirror to find its advertisement. This topic does not keep a value: if Mirror subscribes after the program exits, its row can say **nothing yet**. The console’s fresh matching nonce is the readback evidence; the row alone is not. Do not rerun just to make an old message appear. The first `ready` value cannot satisfy the readback. The current client waits briefly for a newly published topic to be advertised; a discovery timeout is a failure, not a reason to publish onto a sensor topic.

In 0.1.32, `lamp.publish(topic, value, latest=True)` creates a topic that keeps its newest value for later listeners, useful for your program’s current state. Choose that kind from the first publication and keep it on every publication to the same topic; one connection cannot change a topic’s kind, and a conflicting bus declaration is refused. A declared latest topic keeps its channel and newest value after its publisher leaves; unlike the event topic in this example, it is not removed by that ten-second expiry. This is not durable storage across restarts. The complete example above deliberately uses the default event kind and checks a fresh nonce. RC2 had an intermittent readback failure in this lesson; one [RC3 run](VERIFICATION.md) with client 0.1.34 read back successfully. A single pass does not establish repeated-run reliability. If readback times out, stop and ask the organizer. The `latest=True` explanation does not qualify another installed bridge or client.

Publishing your own JSON does not light the ring. For temporary visual feedback, use the `lamp.light(colour, level)` helper described in [Services](03-services.md), with a duration or a context manager to release the request.

## Summary

You created a personal topic and observed the message you just published.

## Next steps

Continue with [reflex](05-reflex.md).
