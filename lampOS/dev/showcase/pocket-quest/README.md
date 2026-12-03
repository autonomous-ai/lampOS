# Pocket quest

**A five-minute build · think fast, move, light and deploy** · `pocket-quest/main.py`, 56 lines

Your lamp is a tiny quest giver. It glows purple while thinking, offers one playful
desk quest, then gives a curious peek with a green light. The quest stays in Mirror
after the program ends. No speech, extra packages or API keys needed.

## Run it

Install from [the start page](../../README.md) and keep that environment active.
From the repository root, in one terminal:

```sh
lm sim --mirror lampOS/dev/mirror/dist
```

Leave it running. In another terminal, activate the same environment and paste the
`export LAMP=…` line it printed. Then, from the repository root:

```sh
lm doctor
lm mirror
python lampOS/dev/showcase/pocket-quest/main.py "space explorer"
lm echo pocket_quest/state --once --json
```

In Mirror, filter for `pocket_quest/state` and **click the row to open it**. Watch
`thinking → quest → ready`; the body and ring show the move and temporary light.
If you open it later, the kept `ready` message still has the quest. `light: true`
means the ring reported showing green when asked; the light returns to its earlier
setting when the program ends.

On `lm sim`, every prompt returns `Time for a short walk.` This tests the flow,
not a real model. On a real lamp, use its address, stand it fully and clear space
before running. Hardware motion and model quality need a real-lamp check.

## Deploy it

```sh
lm deploy lampOS/dev/showcase/pocket-quest
lm logs pocket-quest -f --seconds 8
lm apps
lm echo pocket_quest/state --once --json
lm start pocket-quest
```

The deployed program uses `space explorer`. It runs once, then appears as `finished`.
`lm start pocket-quest` gives you another round; on the simulator it is the same
canned quest. Change the default theme in `main.py` and redeploy to make it yours.

To stop or remove it:

```sh
lm stop pocket-quest
lm rm pocket-quest
```

Stopping the simulator ends its apps and clears their files and topics. Removing
the app alone leaves the latest quest until the simulator restarts.

## How it works

- `think_fast` supplies text only. Its answer never controls the move or light.
- `PEEK` is a small four-frame turn and head lift, 2.4 seconds, under one fixed name.
- Light claims use context managers, so each gives the ring back on exit.
- Every state uses `latest=True`; `flush()` sends it before the program exits.
- A model error or dropped move publishes `unavailable` and finishes without retrying.
  Read `why`, fix the cause, then start another round yourself.

The first state is sent before the model call. Target: visible progress within
250 ms of connecting, with a ten-second model deadline. Simulator timing is not
a real-model latency promise.

## The code

```python
"""A tiny desk quest, a curious peek and a green glow. Run again for another quest."""

import argparse
import time

import lamp

TOPIC = "pocket_quest/state"
PEEK = [[0, 0, 0, 0, 0], [4, 0, 5, 0, 0], [6, 0, -5, 0, 0], [0, 0, 0, 0, 0]]


def tell(phase, **more):
    message = {"phase": phase, **more}
    lamp.publish(TOPIC, message, latest=True)
    lamp.flush(timeout=2)
    print(phase + ": " + str(more), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("theme", nargs="?", default="space explorer")
    args = parser.parse_args()
    theme = " ".join(args.theme.split())[:80] or "space explorer"
    with lamp.connect(timeout=5):
        started = time.monotonic()
        tell("thinking", theme=theme)
        try:
            with lamp.light("purple", 2, seconds=12) as glow:
                answer = lamp.think_fast(
                    f"Invent a tiny desk quest with this theme: {theme!r}.",
                    system="One playful sentence, under 120 characters. It takes ten seconds, "
                    "uses only imagination, and needs no tools or movement. Plain text only.",
                    timeout=10,
                )
                quest = " ".join(answer.split())[:160]
                if not quest:
                    raise ValueError("the model returned an empty quest")
                tell("quest", theme=theme, quest=quest, thinking_light=glow.shown,
                     answer_ms=round((time.monotonic() - started) * 1000))
            with lamp.light("green", 3, seconds=6) as glow:
                reply = lamp.move(PEEK, step_ms=800, name="pocket-quest", timeout=10,
                                  source="skill:pocket-quest", priority="skill")
                tell("ready", theme=theme, quest=quest, move=reply["state"], light=glow.shown)
                time.sleep(1)
        except lamp.NotConnected:
            raise
        except (lamp.LampError, ValueError) as error:
            # A deployed failed round must not restart and repeat its move by itself.
            tell("unavailable", theme=theme, why=str(error))
            print("No retry. Run again when the lamp is ready.", flush=True)
        finally:
            lamp.flush(timeout=2)


if __name__ == "__main__":
    lamp.run(main)
```

Tests: from `lampOS/dev/showcase`, run `python -m pytest -q tests/test_pocket_quest.py`.
They cover a finished quest, late readers, light release, unavailable or empty
model answers, a dropped move, and Ctrl-C during thinking.
