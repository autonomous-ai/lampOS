"""Think fast: the voice's own chat model writes a line in about a second, and the lamp says it.

    python think_fast.py lamp-xxxx.local      (or set LAMP=lamp-xxxx.local)
"""

import sys

import lamp


def main(address: str | None = None) -> None:
    with lamp.connect(address):
        line = lamp.think_fast(
            "Say something kind to someone who has worked all afternoon.",
            system="You are a desk lamp. Answer in one short sentence.",
        )
        print(line)
        print(lamp.call("voice/say", {"text": line}))  # {'outcome': 'spoken'}


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else None)
