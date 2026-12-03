# Your first reflex: presence to nod

## Background

A reflex reacts to a message without a language model; this one runs on your laptop.
Presence comes from sensors, not a named person or proof of attention.

## Before you start

Finish [Publish](04-publish.md). Use a lamp you may move, with clear space, standing fully (100% in the app): a partly standing
lamp drops moves.
Start the program, leave the desk until presence says empty, then return within 60 seconds.
Stay away and quiet long enough for that transition; do not inject fake presence onto the lamp.

On `lm sim` nobody leaves or returns. Play the room in a second terminal, then start the program
within 5 seconds:

```sh
for s in false false false false false false true true; do
  lm pub room/presence "{\"someone\":$s}" --latest; sleep 1
done
```

## React once

Save as `05-reflex.py`; run `.venv/bin/python 05-reflex.py`.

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

`lamp.run(main)` runs the program and ends it quietly on Ctrl-C, as a loop that waits should.
The program ignores the startup value and requires a later false→true transition.
Unknown presence is not empty. Two seconds without messages raises `Timeout`;
continued messages without a transition end the wait after about 60 seconds.

The reply confirms delivery only; observe the nod separately and wait for it to finish
before starting another move. No automatic retry. Payload source age is unavailable
through this API, so this is not a safety or identity gate.

The dispatch target is under 100 ms from Python receiving the qualifying message to
sending the nod request, excluding sensing, transport and motion. It is a target,
not a device guarantee; see [verification](VERIFICATION.md).

Next → [Make a small custom move](06-move.md)
