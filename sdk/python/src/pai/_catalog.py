"""catalog.json, which `sdk/reference/gen.py` writes beside this: every topic and service of the
reference by name, each with what it is, its fields and an example. What stays on the lamp is
not in it (only how many: `stays_on_the_robot`)."""

from __future__ import annotations

import json
from functools import lru_cache
from pathlib import Path
from typing import Any


@lru_cache(maxsize=None)
def catalog() -> dict[str, Any]:
    return json.loads(Path(__file__).with_name("catalog.json").read_text(encoding="utf-8"))
