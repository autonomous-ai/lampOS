"""Think slow: the lamp's agent (OpenClaw or Hermes) works on a task, step by step, for seconds
to minutes; then the lamp says its answer.

    python think_slow.py lamp-xxxx.local      (or set LAMP=lamp-xxxx.local)
"""

import sys

import lamp


def show(step: dict) -> None:  # the agent's progress words (untrusted), or a redacted tool step
    text = step.get("about") or f"{step['kind']} {step['tool']}".rstrip()
    safe = " ".join("".join(each if each.isprintable() else " " for each in str(text)).split())[:200]
    print(f"step {step['n']}: {safe}", flush=True)  # no escape sequences or control characters reach the terminal


def main(address: str | None = None) -> None:
    with lamp.connect(address):
        answer = lamp.think_slow("Check tomorrow's weather where I am.", on_step=show)
        print(answer, flush=True)
        if answer:  # word for word, and again after 2 s if the voice couldn't make it in time
            print(lamp.say(answer), flush=True)


if __name__ == "__main__":
    lamp.run(lambda: main(sys.argv[1] if len(sys.argv) > 1 else None))  # Ctrl-C ends it quietly
