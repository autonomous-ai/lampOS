# Services

## Background

A service takes a request and answers.
`voice/say` answers once the line is spoken; `body/mood`, once the nod is sent.

## Before you start

Finish [Topics](02-topics.md). Stand the lamp fully (100% in the app), with clear space around it.

## Say one word, request one nod

Save as `03-services.py`; run `python 03-services.py`.

```python
import lamp

with lamp.connect(timeout=5):
    available = lamp.services()
    for name in ("voice/say", "body/mood"):
        if name not in available:
            raise RuntimeError("Missing service: " + name)
    spoken = lamp.call("voice/say", {"text": "Hello", "expires_in_ms": 5000}, timeout=10)
    print("Speech outcome:", spoken.get("outcome", "missing"))
    if spoken.get("outcome") != "spoken":
        raise RuntimeError("Speech did not complete; no automatic retry")
    nod = lamp.call("body/mood", {"gesture": "nod"}, timeout=5)
    print("Nod datagram sent:", nod.get("sent") is True)
    if nod.get("sent") is not True:
        raise RuntimeError("Nod request was not delivered")
```

## Check

```text
Speech outcome: spoken
Nod datagram sent: True
```

A muted lamp stops the program before the nod.

- **Wait for the nod to end:** call `lamp.gesture("nod", timeout=20)` instead of `body/mood`.
- **Light for a while:** `lamp.light("warm", 2, seconds=2)` borrows the ring, then gives it back.

Next → [Publish](04-publish.md)
