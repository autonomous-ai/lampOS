# A reflex

## Background

A reflex reacts to a message, with no model in between.
This one nods when someone sits down.

## Before you start

Finish [Publish](04-publish.md). Stand the lamp fully (100% in the app), with clear space around it.
Start the program, leave until the lamp sees nobody, then come back within a minute.

On `lm sim`, play the room in a second terminal, then start the program within 5 seconds:

```sh
for s in false false false false false false true true; do
  lm pub room/presence "{\"someone\":$s}" --latest; sleep 1
done
```

## React once

Save as `05-reflex.py`; run `python 05-reflex.py`.

```python
import time
import lamp


def main():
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


lamp.run(main)  # Ctrl-C stops it quietly
```

## Check

```text
Waiting for empty, then occupied (up to 60 seconds)
One nod requested
```

No `room/presence` message for 2 seconds raises `Timeout`.

Next → [A move](06-move.md)
