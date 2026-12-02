# Say one word and request one nod

## Goal

Call two services and distinguish completion from delivery.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

A service accepts a request and returns a response. Speech reports its outcome after playback; the body adapter reports that a datagram was sent. Those replies mean different things.

## Before you start

Finish [Topics](02-topics.md). Use a lamp you can speak through and move, with clear space around it. Automated tests use a simulated response; check the actual sound and motion separately.

## Tasks

### 1. Prepare

Check that `voice/say` and `body/mood` appear in Mirror’s **Call a service** list. Do not press **Call** as well: the Python program below sends each request once.

### 2. Run the program

Save this as `03-services.py` in your working folder, then run `.venv/bin/python 03-services.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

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

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Speech outcome: spoken
Nod datagram sent: True
```

Listen and observe the actual lamp separately. `sent: true` is not a claim that the body accepted or completed a nod. A muted/dropped/refused speech result stops this script before the nod. Closing Python or pressing Ctrl-C does not retract a request already sent.

## Summary

You made one speech request and one gesture request, checked their distinct responses, and closed the connection.

## Next steps

Continue with [publish](04-publish.md).
