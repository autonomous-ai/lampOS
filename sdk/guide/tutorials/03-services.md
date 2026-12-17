# Ask and Do

## Background

**Ask** <sub>(service)</sub> for one answer. `pai.call` returns the reply.
**Do** <sub>(action)</sub> lets a program on the lamp follow a job’s progress and ask it to stop.
Your laptop asks `voice/say` to speak. The lamp runs the action and reports the outcome.

## Before you start

Finish [Listen](02-topics.md). A real robot: stand it fully (100% in the app), space clear.
A simulated one is ready.

## Say one word, request one nod

Save as `03-services.py`; run `python 03-services.py`.

```python
import pai

with pai.connect(timeout=5):
    available = pai.services()
    for name in ("voice/say", "body/mood"):
        if name not in available:
            raise RuntimeError("Missing service: " + name)
    spoken = pai.call("voice/say", {"text": "Hello", "expires_in_ms": 5000}, timeout=10)
    print("Speech outcome:", spoken.get("outcome", "missing"))
    if spoken.get("outcome") != "spoken":
        raise RuntimeError("Speech did not complete; no automatic retry")
    nod = pai.call("body/mood", {"gesture": "nod"}, timeout=5)
    print("Nod sent:", nod.get("sent") is True)
    if nod.get("sent") is not True:
        raise RuntimeError("Nod request was not delivered")
```

## Check

```text
Speech outcome: spoken
Nod sent: True
```

A mute stops it before the nod. `sent` means the bridge sent the nod request. The nod may still be in progress.

- **Wait for the nod to end:** call `pai.gesture("nod", timeout=20)` instead of `body/mood`.
- **Light for a while:** `pai.light("warm", 2, seconds=2)` borrows the ring, then gives it back.

Next → [Publish](04-publish.md)
