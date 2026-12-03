#!/usr/bin/env python3
"""Run only tutorials 01, 02 and 07, without any service call or publication."""
from __future__ import annotations
import argparse
import contextlib
import hashlib
import io
import json
import logging
import os
from pathlib import Path
import re
import time
from unittest.mock import patch

import lamp

ROOT = Path(__file__).resolve().parent
READ_ONLY = ("01-connect.md", "02-topics.md", "07-camera-and-mic.md")


def deny(*args, **kwargs):
    raise RuntimeError("read-only verification refuses this operation")


def run(host):
    rows = []
    with contextlib.ExitStack() as guard:
        guard.enter_context(patch.dict(os.environ, {"LAMP": host}))
        guard.enter_context(patch.object(logging.getLogger("lamp"), "disabled", True))
        for name in ("call", "publish", "move", "think_fast", "think_slow"):
            guard.enter_context(patch.object(lamp, name, deny))
            guard.enter_context(patch.object(lamp.Lamp, name, deny))
        for name in READ_ONLY:
            source = (ROOT / name).read_bytes()
            blocks = re.findall(r"^```python\n(.*?)^```", source.decode(), re.M | re.S)
            if len(blocks) != 1:
                raise ValueError("expected exactly one Python block")
            row = {"page": name, "sha256": hashlib.sha256(source).hexdigest()}
            output = io.StringIO()
            started = time.monotonic()
            try:
                with contextlib.redirect_stdout(output):
                    exec(compile(blocks[0], name, "exec"), {"__name__": "__main__"})
                row["status"] = "PASS"
            except Exception as error:
                row.update(status="FAIL", error=type(error).__name__)
            finally:
                lamp.close()
            row.update(elapsed_ms=round((time.monotonic() - started) * 1000, 3), output=output.getvalue().splitlines())
            rows.append(row)
    return {"schema": "lamp-tutorial-readonly/1", "passed": all(r["status"] == "PASS" for r in rows), "rows": rows}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("host")
    parser.add_argument("--report", type=Path, required=True, help="new metadata-only report file")
    args = parser.parse_args()
    with args.report.open("x") as file:
        result = run(args.host)
        json.dump(result, file, indent=2)
        file.write("\n")
    for row in result["rows"]:
        print(row["status"], row["page"], row["elapsed_ms"], "ms", row.get("error", ""))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
