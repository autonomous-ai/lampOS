# A reflex

## Background

A reflex reacts to a message, with no model in between.
This one nods when someone sits down. It counts the room empty only after nobody for 20 seconds
(`nobody_s`), so someone who turns away for a moment and back gets no nod.

## Before you start

Finish [Publish](04-publish.md).

- **With a robot:** stand it fully (100% in the app), space clear. Start the program, leave for half a
  minute, then come back within the minute.
- **With `pai sim`:** start the program and wait for its first message. In a second terminal with the same `ROBOT`, publish each transition after the listener starts.

## React once

Save as `05-reflex.py`; run `python 05-reflex.py`.

```python
import time
import pai


def main():
    with pai.connect(timeout=5):
        deadline = time.monotonic() + 60
        saw_empty = False
        with pai.listen("room/presence", timeout=2, queue_size=8) as messages:
            next(messages)  # Ignore the startup value; it may be kept from before this program.
            print("Waiting for empty, then occupied (up to 60 seconds)")
            for message in messages:
                if time.monotonic() >= deadline:
                    print("No transition in the window")
                    break
                if message.get("someone") is False and message.get("nobody_s", 0) >= 20:
                    saw_empty = True  # Nobody for 20 s: a glance away is not a leaving.
                elif saw_empty and message.get("someone") is True:
                    reply = pai.call("body/mood", {"gesture": "nod"}, timeout=5)
                    if reply.get("sent") is not True:
                        raise RuntimeError("Nod request was not delivered")
                    print("One nod requested")
                    break
            else:
                raise RuntimeError("Presence stream ended before the transition")


pai.run(main)  # Ctrl-C stops it quietly
```

## Send the simulated events

With `pai sim`, wait for `Waiting for empty, then occupied` in the program terminal.
Leave the program and simulator running. In a second terminal, set the same `ROBOT`
and run both commands within 60 seconds. This stands in for the simulator's missing sensor;
never publish `room/presence` on a real robot.

```sh
pai pub room/presence '{"someone":false,"nobody_s":90}'
pai pub room/presence '{"someone":true,"nobody_s":0}'
```

## Check

```text
Waiting for empty, then occupied (up to 60 seconds)
One nod requested
```

No `room/presence` message for 2 seconds raises `Timeout`.

Next → [A move](06-move.md)
