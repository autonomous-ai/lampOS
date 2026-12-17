"""pai sim app FOLDER, end to end against a simulated lamp (DRAFT, sdk/docs/one-library.md)."""
from __future__ import annotations

import threading
from pathlib import Path

import pai
from pai import sim_app, testing

EXAMPLE = Path(__file__).resolve().parents[2] / "examples" / "app-hello"


def test_an_app_folder_runs_against_the_sim_with_its_grants_only():
    bridge = testing.lamp_bridge(port=0, record=False, fast=True)
    bridge.kept["room/presence"] = {"someone": True, "nobody_s": 0}
    bridge.add_topic("demo/hello", "json", kind="event")
    heard: list = []
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as watcher, watcher.listen("demo/hello", timeout=20) as published:
            got = threading.Thread(target=lambda: heard.append(next(published)), daemon=True)
            got.start()
            with pai.connect(f"127.0.0.1:{bridge.port}") as lamp:
                code = sim_app.run(EXAMPLE, lamp)
            got.join(timeout=10)
    finally:
        bridge.close()
    assert code == 0
    assert heard == [{"from": "app-hello", "someone": True}]
