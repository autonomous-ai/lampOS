# Services

## Background

A service takes a request and answers. `voice/say` answers when the line is spoken;
`body/mood` answers when the request is sent, not when the nod ends.

## Before you start

Finish [Topics](02-topics.md). Stand the lamp fully (100% in the app) with clear space around
it: a partly standing lamp drops moves.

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

A muted lamp, or one that refuses the line, stops the program before the nod. Ctrl-C doesn't
take back a request the lamp already has.

- **Wait for the nod to end:** `lamp.gesture("nod", timeout=20)` in place of the `body/mood`
  call. A drop raises `ServiceError` with the body's reason.
- **Light for a while:** `lamp.light("warm", 2, seconds=2)` borrows the ring, then gives it
  back. The saved light setting stays as it was.

Next → [Publish](04-publish.md)
