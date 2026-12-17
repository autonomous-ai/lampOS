"""pai sim app FOLDER, end to end against a simulated lamp (DRAFT, sdk/docs/one-library.md)."""
from __future__ import annotations

import json
import shutil
import threading
from pathlib import Path

import pai
from pai import sim_app, testing

EXAMPLE = Path(__file__).resolve().parents[2] / "examples" / "app-hello"


def test_the_example_folder_packs_as_the_store_takes_it_and_says_its_line():
    from pai.store import app

    report = app.check(EXAMPLE)
    assert not report.errors, report.errors
    bridge = testing.lamp_bridge(port=0, record=False, fast=True)
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as lamp:
            assert sim_app.run(EXAMPLE, lamp) == 0
    finally:
        bridge.close()


def test_an_app_folder_runs_against_the_sim_with_its_topics_only(tmp_path):
    folder = tmp_path / "app-topics"
    shutil.copytree(EXAMPLE, folder)
    manifest = json.loads((folder / "app.json").read_text())
    manifest["topics"] = {"read": ["room/presence"], "publish": ["demo/*"]}
    (folder / "app.json").write_text(json.dumps(manifest))
    (folder / "src" / "main.py").write_text(
        "import pai\npai.connect()\n"
        "presence = next(iter(pai.listen('room/presence', timeout=5)))\n"
        "pai.publish('demo/hello', {'from': 'app-topics', 'someone': presence.get('someone')})\n"
        "try:\n    pai.listen('camera/jpeg', timeout=1)\n    raise SystemExit(1)\n"
        "except pai.ServiceError as error:\n    assert 'not granted' in str(error)\n")
    bridge = testing.lamp_bridge(port=0, record=False, fast=True)
    bridge.kept["room/presence"] = {"someone": True, "nobody_s": 0}
    bridge.add_topic("demo/hello", "json", kind="event")
    heard: list = []
    try:
        with pai.connect(f"127.0.0.1:{bridge.port}") as watcher, watcher.listen("demo/hello", timeout=20) as published:
            got = threading.Thread(target=lambda: heard.append(next(published)), daemon=True)
            got.start()
            with pai.connect(f"127.0.0.1:{bridge.port}") as lamp:
                code = sim_app.run(folder, lamp)
            got.join(timeout=10)
    finally:
        bridge.close()
    assert code == 0
    assert heard == [{"from": "app-topics", "someone": True}]
