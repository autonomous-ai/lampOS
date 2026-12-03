# Say one word and request one nod

## Background

A service accepts a request and returns a response.
Speech reports playback outcome; the raw body service reports delivery, not completed motion.

## Before you start

Finish [Topics](02-topics.md). Use a lamp you may speak through and move, with clear space, standing fully (100% in the app): a
partly standing lamp drops moves.
Check `voice/say` and `body/mood` in Mirror’s service list; do not also press Call.

## Send each request once

Save as `03-services.py`; run `.venv/bin/python 03-services.py`.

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

Listen and watch the lamp separately. `sent: true` does not establish a completed nod.
Muted, dropped or refused speech stops this program before the nod.
Ctrl-C or closing Python does not retract an accepted request.

To wait for a gesture, use `lamp.gesture("nod", timeout=20)` instead of the raw call.
It waits for matching began/over events; a drop raises `ServiceError` with the reason,
and missing completion raises `Timeout`. Do not send both calls for one nod.

For temporary light, use `lamp.light("warm", 2, seconds=2)` within a connection.
Its `Glow` can be released early with `release()` or a context manager; higher-priority
light may win. It does not change the saved light setting.

Next → [Publish your own topic](04-publish.md)
