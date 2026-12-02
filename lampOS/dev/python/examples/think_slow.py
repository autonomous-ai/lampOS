"""Think slow: the lamp's agent (OpenClaw or Hermes) works on a task, step by step, for seconds
to minutes; then the lamp says its answer.

    python think_slow.py lamp-xxxx.local      (or set LAMP=lamp-xxxx.local)
"""

import sys

import lamp


def show(step: dict) -> None:  # the lamp's own tasks/step message
    print(f"step {step['n']}: {step['kind']} {step['tool']}")


def main(address: str | None = None) -> None:
    with lamp.connect(address):
        answer = lamp.think_slow("Check tomorrow's weather where I am.", on_step=show)
        print(answer)
        if answer:  # word for word, and again after 2 s if the voice couldn't make it in time
            print(lamp.say(answer))


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
