"""Fork children of one program each open their own connection: their lights must be their own
(the Reviewer's HOLD on #9545 at b5ca25d3e2, after the kit's #9583). The bridge runs in a spawned
interpreter, so the parent starts no thread before it forks."""

from __future__ import annotations

import multiprocessing
import sys
import time

import pytest

import lampos.ros as lamp

pytestmark = pytest.mark.skipif(sys.platform == "win32", reason="no fork on Windows")


def _bridge(pipe) -> None:
    from lampos.ros.testing import FakeBody, lamp_bridge

    bridge = lamp_bridge()
    FakeBody(bridge)
    pipe.send(bridge.port)
    try:
        while (command := pipe.recv()) != "stop":
            if command == "published":
                pipe.send([(topic, payload) for topic, payload in bridge.published if topic == "light/request"])
    finally:
        bridge.close()


def _child(pipe, port: int) -> None:
    with lamp.Lamp(f"ws://127.0.0.1:{port}") as connection:
        assert connection.latest("expression/state", timeout=5) is not None
        glow = connection.light("warm", 3, source="skill:shared", wait=False)
        connection.flush(timeout=5)
        pipe.send(glow._claim["source"])
        assert pipe.recv() == "release"
        glow.release()
        connection.flush(timeout=5)
        pipe.send("released")


def test_fork_children_each_name_their_own_light_and_give_back_only_it():
    spawn, fork = multiprocessing.get_context("spawn"), multiprocessing.get_context("fork")
    here, there = spawn.Pipe()
    server = spawn.Process(target=_bridge, args=(there,))
    server.start()
    there.close()
    children = []
    try:
        assert here.poll(30), "the bridge never started"
        port = here.recv()
        for _ in range(2):
            mine, theirs = fork.Pipe()
            child = fork.Process(target=_child, args=(theirs, port))
            child.start()
            theirs.close()
            assert mine.poll(20), "a child never claimed its light"
            children.append((mine, child, mine.recv()))
        first, second = children[0][2], children[1][2]
        assert first != second, f"both children claimed {first}"
        here.send("published")
        before = len(here.recv())
        children[0][0].send("release")
        assert children[0][0].poll(20) and children[0][0].recv() == "released"
        # "released" means it went out, not that the bridge has read it yet: ask until it lands (h3's
        # gate on ffb2560102 saw an empty list once in the full run).
        after, deadline = [], time.monotonic() + 10
        while not after and time.monotonic() < deadline:
            here.send("published")
            after = here.recv()[before:]
            if not after:
                time.sleep(0.05)
        # The first child's give-back names its own light only, never its sibling's live one.
        assert after and {payload["claim"]["source"] for _, payload in after} == {first}, after
    finally:
        for mine, child, _ in children:
            if child.is_alive():
                try:
                    mine.send("release")
                except (BrokenPipeError, EOFError, OSError):
                    pass
            child.join(5)
            if child.is_alive():
                child.terminate()
                child.join()
        here.send("stop")
        server.join(5)
        if server.is_alive():
            server.terminate()
            server.join()
