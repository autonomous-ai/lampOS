# Your first reflex: presence to nod

## Goal

Request one nod when the room changes from empty to occupied.

**Time needed:** 5 minutes (up to 8 minutes for first-time setup).

## Background

A reflex reacts locally to a message; it does not need a language model. Presence can come from several sensors. The reflex dispatch target is under 100 ms from the qualifying message arriving at Python to the outgoing nod request, excluding sensor detection, transport and body motion. It is not a named person or proof that someone is looking at the lamp.

Here the reflex is an ordinary program running on your laptop while its connection is open. Deployment of programs onto the lamp is in the first release; the skills framework is **COMING LATER**. Neither is needed for this lesson.

## Before you start

Finish [Publish](04-publish.md). A lamp you can move, with room around it. For the real exercise, leave and return to its sensing area. Automated tests supply synthetic presence only to a test bridge; do not publish fake presence onto the real lamp.

## Tasks

### 1. Prepare

Start the program, leave the desk until presence becomes empty, then return within its 60-second window. An occupied sample already kept at startup must not trigger the nod.

### 2. Run the program

Save this as `05-reflex.py` in your working folder, then run `.venv/bin/python 05-reflex.py` with the same Python environment. Copy the whole block, without the Markdown fence lines.

```python
import time
import lamp

with lamp.connect(timeout=5):
    deadline = time.monotonic() + 60
    saw_empty = False
    with lamp.listen("room/presence", timeout=2, queue_size=8) as messages:
        next(messages)  # Ignore the startup value; it may be kept from before this program.
        print("Waiting for empty, then occupied (up to 60 seconds)")
        for message in messages:
            if time.monotonic() >= deadline:
                print("No transition in the window")
                break
            if message.get("someone") is False:
                saw_empty = True
            elif saw_empty and message.get("someone") is True:
                reply = lamp.call("body/mood", {"gesture": "nod"}, timeout=5)
                if reply.get("sent") is not True:
                    raise RuntimeError("Nod request was not delivered")
                print("One nod requested")
                break
        else:
            raise RuntimeError("Presence stream ended before the transition")
```

### 3. Check the result

Expected output (device-dependent fields are shown in angle brackets):

```text
Waiting for empty, then occupied (up to 60 seconds)
One nod requested
```

The success output requires the false→true transition after startup. The raw service reply checks delivery only, as in [Services](03-services.md); it does not establish a completed nod. If messages stop for two seconds, `Timeout` ends the program; if messages continue without the transition, it stops after about 60 seconds. Missing/unknown presence is not treated as an empty room. This finite example never loops into repeated nods. Payloads do not expose source age through this API: do not use this as a safety or identity gate.

## Summary

You used state and a transition to avoid nodding for every occupied-room sample.

## Next steps

Continue with [move](06-move.md).
