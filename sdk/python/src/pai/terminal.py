"""First-run messages. Shell assignments and JSON bypass these helpers."""

from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import TextIO


def bold(text: str, stream: TextIO) -> str:
    if stream.isatty() and "NO_COLOR" not in os.environ:
        return f"\033[1m{text}\033[0m"
    return text


def detail(text: str, stream: TextIO) -> None:
    text = text.replace(str(Path.home()) + os.sep, "~" + os.sep)
    print("  " + text.replace("; ", "\n").replace("\n", "\n  "), file=stream, flush=True)


def step(heading: str, command: str, stream: TextIO) -> None:
    print(f"\n{heading}:", file=stream)
    detail(bold(command, stream), stream)


def problem(code: int, action: str, message: str, command: str) -> int:
    print(f"{action}... failed\n", file=sys.stderr)
    detail(message, sys.stderr)
    step("Try", command, sys.stderr)
    return code
