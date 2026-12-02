"""Real local subprocess tests; no device, model or external network calls."""
import asyncio
import base64
import json
import os
import signal
import time

import pytest
from lamp_kit_sim import apps as module
from lamp_kit_sim.apps import MOST_BYTES, MOST_LINE, NOTE, Apps


def deploy(source, name="demo", **extra):
    return {"name": name, "entry": "main.py", "files": {
        "main.py": base64.b64encode(source.encode()).decode()}, **extra}


async def until(predicate, timeout=5):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = predicate()
        if result:
            return result
        await asyncio.sleep(0.01)
    raise AssertionError("condition did not become true")


async def make(root, callback=None):
    apps = Apps(root, "localhost:49999", callback or (lambda *_: None))
    await apps.start_all()
    return apps


def test_exit_zero_start_again_and_persistence(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            result = await apps.call("apps/deploy", deploy("print('hello')"))
            assert set(result) == {"name", "state", "pid", "started", "restarts", "last_exit"}
            await until(lambda: apps.apps["demo"].state == "finished")
            first = apps.apps["demo"].started
            finished = (await apps.call("apps/list", {}))[0]
            assert finished["pid"] is None and finished["restarts"] == 0
            assert finished["last_exit"]["code"] == 0
            assert finished["last_exit"]["signal"] is None
            assert json.loads((tmp_path / "demo" / NOTE).read_text())["finished"]
            await apps.call("apps/start", {"name": "demo"})
            await until(lambda: apps.apps["demo"].state == "finished")
            assert apps.apps["demo"].started > first
        finally:
            await apps.close()
        again = await make(tmp_path)
        try:
            result = await again.call("apps/list", {})
            assert result == [{"name": "demo", "state": "finished", "pid": None,
                               "started": None, "restarts": 0, "last_exit": None}]
        finally:
            await again.close()
    asyncio.run(run())


def test_isolated_environment_sdk_import_and_logs(tmp_path, monkeypatch):
    monkeypatch.setenv("OPENAI_API_KEY", "must-not-reach-app")
    monkeypatch.setenv("LAMP_SIM_OPENAI_KEY", "must-not-reach-app")
    monkeypatch.setenv("PYTHONPATH", "/not/a/library")
    events = []

    async def run():
        apps = await make(tmp_path, lambda topic, value: events.append((topic, value)))
        source = """import os, sys, json, lamp, websockets, helper
print(json.dumps({'lamp': os.environ['LAMP'], 'app': lamp.deployed(),
'isolated': sys.flags.isolated, 'helper': helper.VALUE,
'key': os.getenv('OPENAI_API_KEY'), 'simkey': os.getenv('LAMP_SIM_OPENAI_KEY'),
'pythonpath': os.getenv('PYTHONPATH')}))
print('error line', file=sys.stderr)
"""
        request = deploy(source)
        request["files"]["helper.py"] = base64.b64encode(b"VALUE = 42").decode()
        try:
            await apps.call("apps/deploy", request)
            await until(lambda: apps.apps["demo"].state == "finished")
            lines = (await apps.call("apps/logs", {"name": "demo"}))["lines"]
            output = json.loads(next(line["line"] for line in lines if line["stream"] == "stdout"))
            assert output == {"lamp": "127.0.0.1:49999", "app": "demo", "isolated": 1,
                              "helper": 42, "key": None, "simkey": None, "pythonpath": None}
            assert any(line["stream"] == "stderr" and line["line"] == "error line" for line in lines)
            assert all(set(line) == {"stream", "line", "ts"} for line in lines)
            await until(lambda: len(events) == len(lines))
            assert all(topic == "apps/demo/log" for topic, _ in events)
        finally:
            await apps.close()
    asyncio.run(run())


def test_real_first_retry_is_one_second_and_stop_interrupts_backoff(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("raise SystemExit(3)"))
            await until(lambda: apps.apps["demo"].restarts >= 1)
            lines = (await apps.call("apps/logs", {"name": "demo"}))["lines"]
            first_wait = next(line for line in lines if line["line"] == "restarting in 1 s")
            starts = [line for line in lines if line["line"].startswith("started, pid")]
            await until(lambda: len([line for line in apps.apps["demo"].lines if line["line"].startswith("started, pid")]) >= 2)
            starts = [line for line in apps.apps["demo"].lines if line["line"].startswith("started, pid")]
            assert 0.98 <= starts[1]["ts"] - first_wait["ts"] < 2.0
            await until(lambda: apps.apps["demo"].state == "restarting")
            assert apps.apps["demo"].last_exit["code"] == 3
            began = time.monotonic()
            stopped = await apps.call("apps/stop", {"name": "demo"})
            assert time.monotonic() - began < 0.5
            assert stopped["state"] == "stopped" and stopped["pid"] is None
        finally:
            await apps.close()
    asyncio.run(run())


def test_always_backoff_doubles_caps_and_long_run_resets_scaled(tmp_path, monkeypatch):
    # Scaled timing only here: 1, 2, 4, 8..30 seconds become .01,.02,.04.. .05.
    monkeypatch.setattr(module, "FIRST_WAIT", 0.01)
    monkeypatch.setattr(module, "MOST_WAIT", 0.05)
    monkeypatch.setattr(module, "RAN_WELL", 0.3)
    source = """from pathlib import Path
import time
p = Path('count'); n = int(p.read_text()) + 1 if p.exists() else 1
p.write_text(str(n))
if n == 5: time.sleep(.35)
"""
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy(source, restart="always"))
            await until(lambda: apps.apps["demo"].restarts >= 5)
            waits = [line["line"] for line in apps.apps["demo"].lines if line["line"].startswith("restarting in")]
            assert waits[:5] == [f"restarting in {n} s" for n in ("0.01", "0.02", "0.04", "0.05", "0.01")]
            assert apps.apps["demo"].last_exit["code"] == 0
        finally:
            await apps.close()
    asyncio.run(run())


def test_logs_last_200_and_line_bound(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("for n in range(250): print(n)\nprint('x' * 100000)"))
            await until(lambda: apps.apps["demo"].state == "finished")
            lines = (await apps.call("apps/logs", {"name": "demo"}))["lines"]
            assert len(lines) == 200
            assert all(len(line["line"].encode()) <= MOST_LINE for line in lines)
            assert any(line["line"] == "249" for line in lines)
            assert any(line["line"] == "x" * MOST_LINE for line in lines)
        finally:
            await apps.close()
    asyncio.run(run())


@pytest.mark.parametrize("bad", ["../escape", "/absolute", "a/../b", "a\\b", "a\0b", NOTE, NOTE + ".new", "./a", "a//b", "a/"])
def test_reject_invalid_paths(tmp_path, bad):
    async def run():
        apps = await make(tmp_path)
        try:
            request = deploy("pass")
            request["files"][bad] = ""
            with pytest.raises(ValueError):
                await apps.call("apps/deploy", request)
            assert await apps.call("apps/list", {}) == []
        finally:
            await apps.close()
    asyncio.run(run())


@pytest.mark.parametrize("change", [
    {"name": "UPPER"}, {"name": "x" * 33}, {"name": ""},
    {"restart": "never"}, {"restart": None}, {"entry": "missing.py"},
    {"files": {"main.py": "!not-base64!"}}, {"files": {"main.py": 3}},
    {"files": {"main.py": "", "main.py/nested.py": ""}},
])
def test_reject_bad_deploy(tmp_path, change):
    async def run():
        apps = await make(tmp_path)
        try:
            with pytest.raises((ValueError, TypeError)):
                await apps.call("apps/deploy", deploy("pass") | change)
            assert await apps.call("apps/list", {}) == []
        finally:
            await apps.close()
    asyncio.run(run())


def test_size_limit_counts_decoded_total_and_invalid_redeploy_keeps_old(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("import time; time.sleep(60)"))
            pid = apps.apps["demo"].pid
            request = deploy("pass")
            request["files"]["large"] = base64.b64encode(b"a" * MOST_BYTES).decode()
            with pytest.raises(ValueError, match="over"):
                await apps.call("apps/deploy", request)
            assert apps.apps["demo"].pid == pid
            assert "time.sleep" in (tmp_path / "demo/main.py").read_text()
        finally:
            await apps.close()
    asyncio.run(run())


def test_stop_remove_and_restart_persistence(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("import time; time.sleep(60)"))
            await apps.call("apps/stop", {"name": "demo"})
        finally:
            await apps.close()
        again = await make(tmp_path)
        try:
            assert again.apps["demo"].state == "stopped"
            await again.call("apps/start", {"name": "demo"})
            assert again.apps["demo"].pid is not None
            assert await again.call("apps/remove", {"name": "demo"}) == {"name": "demo", "removed": True}
            assert not (tmp_path / "demo").exists()
            assert await again.call("apps/list", {}) == []
            with pytest.raises(ValueError, match="no app"):
                await again.call("apps/logs", {"name": "demo"})
        finally:
            await again.close()
    asyncio.run(run())


def test_start_receipts_first_repeated_and_slow_script_under_one_second(tmp_path):
    async def run():
        apps = await make(tmp_path)
        elapsed = []
        try:
            began = time.monotonic()
            status = await apps.call("apps/deploy", deploy("import time; time.sleep(60)"))
            elapsed.append(time.monotonic() - began)
            assert status["state"] == "running" and status["pid"]
            for _ in range(2):
                await apps.call("apps/stop", {"name": "demo"})
                began = time.monotonic()
                result = await apps.call("apps/start", {"name": "demo"})
                elapsed.append(time.monotonic() - began)
                assert result["state"] == "running"
            assert max(elapsed) < 1
            print("start receipt seconds (deploy, restart, restart):", elapsed)
        finally:
            await apps.close()
    asyncio.run(run())


@pytest.mark.skipif(os.name != "posix", reason="process-group supervision is POSIX")
@pytest.mark.parametrize("action", ["stop", "remove", "redeploy", "close", "exit"])
def test_descendant_process_group_cleanup(tmp_path, action):
    # A child ignores TERM and inherits the app's output pipes. Leader exit must
    # still be observed; cleanup kills the group before a replacement can run.
    source = """import subprocess, sys, time
from pathlib import Path
child = subprocess.Popen([sys.executable, '-c', 'import signal,time; signal.signal(signal.SIGTERM, signal.SIG_IGN); print("child ready",flush=True); time.sleep(60)'])
Path('child.pid').write_text(str(child.pid))
""" + ("time.sleep(.2)" if action == "exit" else "time.sleep(60)")
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy(source))
            leader = apps.apps["demo"].pid
            await until(lambda: any(line["line"] == "child ready" for line in apps.apps["demo"].lines))
            child = int((tmp_path / "demo/child.pid").read_text())
            if action in ("stop", "remove"):
                await apps.call("apps/" + action, {"name": "demo"})
            elif action == "redeploy":
                await apps.call("apps/deploy", deploy("print('replacement')"))
            elif action == "close":
                await apps.close()
            else:
                await until(lambda: apps.apps["demo"].state == "finished", timeout=6)
            for pid in (leader, child):
                with pytest.raises(ProcessLookupError):
                    os.kill(pid, 0)
        finally:
            await apps.close()
    asyncio.run(run())


def test_cancelled_caller_and_close_do_not_orphan_launch(tmp_path):
    async def run():
        apps = await make(tmp_path)
        request = asyncio.create_task(apps.call("apps/deploy", deploy("import time; time.sleep(60)")))
        await until(lambda: "demo" in apps.apps)
        request.cancel()
        await asyncio.gather(request, return_exceptions=True)
        await until(lambda: apps.apps["demo"].pid is not None)
        pid = apps.apps["demo"].pid
        closing = asyncio.create_task(apps.close())
        await asyncio.sleep(0)
        closing.cancel()
        await asyncio.gather(closing, return_exceptions=True)
        await apps.close()
        with pytest.raises(ProcessLookupError):
            os.kill(pid, 0)
        with pytest.raises(RuntimeError, match="stopping"):
            await apps.call("apps/start", {"name": "demo"})
    asyncio.run(run())


def test_slow_async_publisher_does_not_block_app_exit(tmp_path):
    async def slow(*_):
        await asyncio.sleep(60)
    async def run():
        apps = await make(tmp_path, slow)
        try:
            await apps.call("apps/deploy", deploy("print('done')"))
            await until(lambda: apps.apps["demo"].state == "finished", timeout=1)
        finally:
            await apps.close()
    asyncio.run(run())


def test_cancel_supervisor_during_spawn_cleans_created_process(tmp_path, monkeypatch):
    async def run():
        apps = await make(tmp_path)
        original = asyncio.create_subprocess_exec
        spawned = asyncio.Event()
        release = asyncio.Event()
        children = []

        async def delayed(*args, **kwargs):
            process = await original(*args, **kwargs)
            children.append(process)
            spawned.set()
            await release.wait()
            return process

        monkeypatch.setattr(asyncio, "create_subprocess_exec", delayed)
        caller = asyncio.create_task(apps.call("apps/deploy", deploy("import time; time.sleep(60)")))
        try:
            await asyncio.wait_for(spawned.wait(), 2)
            apps.apps["demo"].task.cancel()
            release.set()
            await caller
            await apps.close()
            assert children[0].returncode is not None
            with pytest.raises(ProcessLookupError):
                os.kill(children[0].pid, 0)
            assert not [task for task in asyncio.all_tasks() if task is not asyncio.current_task() and not task.done()]
        finally:
            release.set()
            await apps.close()
    asyncio.run(run())


def test_cancel_running_supervisor_cleans_process_and_readers(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("import time; time.sleep(60)"))
            pid = apps.apps["demo"].pid
            apps.apps["demo"].task.cancel()
            await apps.close()
            with pytest.raises(ProcessLookupError):
                os.kill(pid, 0)
            assert not [task for task in asyncio.all_tasks() if task is not asyncio.current_task() and not task.done()]
        finally:
            await apps.close()
    asyncio.run(run())


def test_concurrent_deploys_obey_app_bound_and_same_name_lock(tmp_path, monkeypatch):
    monkeypatch.setattr(module, "MOST_APPS", 2)
    async def run():
        apps = await make(tmp_path)
        try:
            results = await asyncio.gather(*(apps.call("apps/deploy", deploy("import time; time.sleep(60)", name=name))
                                             for name in ("a", "b", "c")), return_exceptions=True)
            assert sum(isinstance(value, ValueError) for value in results) == 1
            assert len(apps.apps) == 2
            old_pid = apps.apps["a"].pid
            await asyncio.gather(*(apps.call("apps/deploy", deploy(f"print({n})", name="a")) for n in range(3)))
            await until(lambda: apps.apps["a"].state == "finished")
            assert (tmp_path / "a/main.py").read_text() == "print(2)"
            with pytest.raises(ProcessLookupError):
                os.kill(old_pid, 0)
        finally:
            await apps.close()
    asyncio.run(run())


def test_running_app_restarts_after_clean_supervisor_restart(tmp_path):
    async def run():
        apps = await make(tmp_path)
        await apps.call("apps/deploy", deploy("import time; time.sleep(60)"))
        first = apps.apps["demo"].pid
        await apps.close()
        again = await make(tmp_path)
        try:
            await until(lambda: again.apps["demo"].state == "running")
            assert again.apps["demo"].pid != first
            assert not json.loads((tmp_path / "demo" / NOTE).read_text())["stopped"]
        finally:
            await again.close()
    asyncio.run(run())


def test_interrupted_swap_restores_whole_staged_version(tmp_path):
    old = tmp_path / ".replaced-demo"
    new = tmp_path / ".deploying-demo"
    for folder, text in ((old, "print('old')"), (new, "print('new')")):
        folder.mkdir()
        (folder / "main.py").write_text(text)
        (folder / NOTE).write_text(json.dumps({"entry": "main.py", "stopped": True}))
    async def run():
        apps = await make(tmp_path)
        try:
            assert apps.apps["demo"].state == "stopped"
            assert (tmp_path / "demo/main.py").read_text() == "print('new')"
            assert not old.exists() and not new.exists()
        finally:
            await apps.close()
    asyncio.run(run())


def test_signal_exit_has_native_last_exit_shape(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("import os,signal; os.kill(os.getpid(), signal.SIGTERM)"))
            await until(lambda: apps.apps["demo"].state == "restarting")
            last = apps.apps["demo"].last_exit
            assert set(last) == {"code", "signal", "at"}
            assert last["code"] is None and last["signal"] == signal.SIGTERM
        finally:
            await apps.close()
    asyncio.run(run())


def test_stdout_flood_keeps_event_loop_responsive_and_queue_bounded(tmp_path):
    async def run():
        apps = await make(tmp_path)
        try:
            await apps.call("apps/deploy", deploy("while True: print('x' * 1000)"))
            await until(lambda: len(apps.apps["demo"].lines) == 200)
            began = time.monotonic()
            await apps.call("apps/list", {})
            await asyncio.sleep(0.01)
            assert time.monotonic() - began < 0.5
            assert apps._events.qsize() <= 1024
        finally:
            await apps.close()
    asyncio.run(run())


def test_slow_note_writes_do_not_block_event_loop_or_lose_stop(tmp_path, monkeypatch):
    import threading

    writing = threading.Event()
    original = module._write_note

    def delayed(*args):
        writing.set()
        time.sleep(0.15)
        return original(*args)

    monkeypatch.setattr(module, "_write_note", delayed)

    async def responsive_while(task):
        await until(writing.is_set)
        began = time.monotonic()
        await asyncio.sleep(0.01)
        assert time.monotonic() - began < 0.1
        assert not task.done()
        return await task

    async def run():
        apps = await make(tmp_path)
        try:
            await responsive_while(asyncio.create_task(apps.call("apps/deploy", deploy("import time; time.sleep(.05)"))))
            # The natural-finish write and stop write can overlap. The last
            # durable note must preserve the explicit stop across a restart.
            writing.clear()
            stop = asyncio.create_task(apps.call("apps/stop", {"name": "demo"}))
            await responsive_while(stop)
            note = json.loads((tmp_path / "demo" / NOTE).read_text())
            assert note["stopped"] is True
        finally:
            await apps.close()
    asyncio.run(run())


def test_spawn_failure_reports_error_and_retries_without_counting_a_run(tmp_path, monkeypatch):
    monkeypatch.setattr(module, "FIRST_WAIT", 0.01)  # Scaled spawn-failure retry only.
    calls = []

    async def unavailable(*args, **kwargs):
        calls.append(args)
        raise FileNotFoundError("test interpreter unavailable")

    monkeypatch.setattr(asyncio, "create_subprocess_exec", unavailable)

    async def run():
        apps = await make(tmp_path)
        try:
            result = await apps.call("apps/deploy", deploy("pass"))
            assert result["state"] == "restarting"
            assert result["pid"] is None and result["started"] is None
            assert set(result["last_exit"]) == {"error", "at"}
            await until(lambda: len(calls) >= 2)
            assert apps.apps["demo"].restarts == 0
        finally:
            await apps.close()
    asyncio.run(run())


def test_permission_on_group_probe_does_not_claim_cleanup(monkeypatch):
    def denied(*_):
        raise PermissionError("group still exists")
    monkeypatch.setattr(module.os, "killpg", denied)
    assert Apps._group_exists(12345) is True
