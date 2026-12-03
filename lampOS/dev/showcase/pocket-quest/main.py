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
