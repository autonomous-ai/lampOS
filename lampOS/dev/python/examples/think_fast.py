"""Think fast: the voice's own chat model writes a line in about a second, as the lamp (its own
character, then your instructions), and the lamp says it.

    python think_fast.py lamp-xxxx.local      (or set LAMP=lamp-xxxx.local)
"""

import sys

import lamp


def main(address: str | None = None) -> None:
    with lamp.connect(address):
        line = lamp.think_fast(
            "Say something kind to someone who has worked all afternoon.",
            system="Answer in one short sentence.",  # your own instructions, after the lamp's character
        )
        print(line, flush=True)
        print(lamp.say(line), flush=True)  # {'outcome': 'spoken'}


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
