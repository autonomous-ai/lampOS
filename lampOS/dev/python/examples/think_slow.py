"""Think slow: the lamp's agent (OpenClaw or Hermes) works on a task, step by step, for seconds
to minutes; then the lamp says its answer.

    python think_slow.py lamp-xxxx.local
"""

import sys

import lampkit


def show(step: dict) -> None:  # the lamp's own tasks/step message
    print(f"step {step['n']}: {step['kind']} {step['tool']}")


def main(address: str) -> None:
    with lampkit.connect(address) as lamp:
        answer = lamp.think_slow("Check tomorrow's weather where I am.", on_step=show)
        print(answer)
        if answer:
            lamp.call("voice/say", {"text": answer})


if __name__ == "__main__":
    main(sys.argv[1])
