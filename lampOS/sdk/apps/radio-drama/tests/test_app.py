"""The app as the lamp runs it, on the SDK's fake lamp and its fake backend: it says tonight's episode and tells the
backend it was played. No key, no account token, no network."""

import asyncio
import sys
from pathlib import Path

from lampos.testing import FakeLamp

HERE = Path(__file__).resolve().parent.parent
SDK = HERE.parents[1] / "python" / "src"
RUN = 'import runpy, sys; sys.path[:0] = sys.argv[1:3]; runpy.run_module(sys.argv[3], run_name="__main__", alter_sys=True)'
LIST = [
    {"method": "GET", "path": "/radio-drama/series"},
    {"method": "GET", "path": "/radio-drama/series/{slug}"},
    {"method": "POST", "path": "/radio-drama/episodes/{id24}/play"},
]
EP = "0123456789abcdef01234567"


async def run_app(backend):
    async with FakeLamp(app=True, app_name="radio-drama", app_grants=("speak", "account"), app_account=LIST) as fake:
        fake.account_backend = backend
        env = {"LAMP_APP_SOCKET": fake.app_path, "PATH": "/usr/bin:/bin"}
        proc = await asyncio.create_subprocess_exec(
            sys.executable, "-I", "-c", RUN, str(HERE / "src"), str(SDK), "radio_drama.app", env=env,
            stderr=asyncio.subprocess.PIPE)
        try:
            for _ in range(100):
                if fake.asked("say") and len(fake.account_calls) >= 1:
                    break
                await asyncio.sleep(0.1)
            await asyncio.sleep(0.2)
            return fake.asked("say"), list(fake.account_calls)
        finally:
            proc.terminate()
            await proc.wait()


def test_it_says_the_first_series_and_asks_for_the_episodes_play_link():
    def backend(method, path, body):
        if path == "/radio-drama/series":
            return {"status": 200, "body": {"series": [{"slug": "the-lighthouse", "title": "The Lighthouse"}]}}
        if path == "/radio-drama/series/the-lighthouse":
            return {"status": 200, "body": {"episodes": [{"id": EP}]}}
        return {"status": 200, "body": {"url": "https://example.invalid/play"}}

    said, calls = asyncio.run(asyncio.wait_for(run_app(backend), 30))
    assert [s["text"] for s in said] == ["Tonight: The Lighthouse."]
    assert [(c["method"], c["path"], c["body"]) for c in calls] == [
        ("GET", "/radio-drama/series", None),
        ("GET", "/radio-drama/series/the-lighthouse", None),
        ("POST", f"/radio-drama/episodes/{EP}/play", None),
    ]


def test_with_no_series_it_says_so_and_plays_nothing():
    said, calls = asyncio.run(asyncio.wait_for(run_app(lambda *_: {"status": 404, "body": {"error": "none"}}), 30))
    assert [s["text"] for s in said] == ["There is nothing to play tonight."]
    assert [c["method"] for c in calls] == ["GET"]
