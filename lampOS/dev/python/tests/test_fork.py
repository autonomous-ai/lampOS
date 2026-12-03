"""Programs a fork makes are programs of their own (Reviewer-three's P2 on #9506 at 29f34f8dc5): a parent
imported lamp and forked two children, and both named their light skill:shared#<the parent's run>-1, so
the first child's give-back took the second's light, as the ring keeps one light a claim. Each child now
has a run of its own, and none of its parent's connections: it connects again, and the parent's goes on.
Reviewer-three's fork probe, with its spawn control: the lamp in a process of its own (spawned), so the
parent forks with no bridge of its own running."""

from __future__ import annotations

import multiprocessing as mp
import os
import time

import pytest

import lamp
from lamp.testing import FakeBody, lamp_bridge

pytestmark = pytest.mark.skipif(not hasattr(os, "fork"), reason="fork is POSIX's")


def serve(pipe) -> None:
    """A lamp's bridge with its body and ring, in a process of its own: its port, then its light/request
    messages when asked."""
    bridge = lamp_bridge()
    FakeBody(bridge)
    pipe.send(bridge.port)
    try:
        while True:
            asked = pipe.recv()
            if asked == "published":
                pipe.send([request for topic, request in bridge.published if topic == "light/request"])
            elif asked == "stop":
                break
    finally:
        bridge.close()


def light_up(pipe, port: int) -> None:
    """A child, as the probe's: its own connection, a light under source skill:shared, its claim's name
    said; on the word, given back."""
    with lamp.Lamp(f"ws://127.0.0.1:{port}") as connection:
        assert connection.latest("expression/state", timeout=2) is not None
        glow = connection.light("warm", 3, source="skill:shared", wait=False)
        connection.flush(timeout=2)
        pipe.send(glow._claim["source"])
        assert pipe.recv() == "release"
        glow.release()
        connection.flush(timeout=2)
        pipe.send("released")


@pytest.mark.filterwarnings("ignore:This process .* is multi-threaded:DeprecationWarning")  # earlier tests' threads
@pytest.mark.parametrize("start", ["fork", "spawn"])
def test_two_childrens_lights_are_claimed_apart_and_one_give_back_leaves_the_other(start):
    there, here = mp.get_context("spawn").Pipe()
    server = mp.get_context("spawn").Process(target=serve, args=(here,))
    server.start()
    here.close()
    children = []
    try:
        port = there.recv()
        for _ in range(2):
            ours, theirs = mp.get_context(start).Pipe()
            child = mp.get_context(start).Process(target=light_up, args=(theirs, port))
            child.start()
            theirs.close()
            children.append((ours, child, ours.recv()))
        (first, _, first_claim), (_, _, second_claim) = children
        assert first_claim != second_claim, "two children's lights share a claim: the first's give-back names the second's"
        assert first_claim.startswith("skill:shared#") and second_claim.startswith("skill:shared#")
        first.send("release")
        assert first.recv() == "released"
        time.sleep(0.05)
        there.send("published")
        asked = there.recv()
        given_back = {request["claim"]["source"] for request in asked
                      if request["claim"]["until_us"] < min(each["claim"]["until_us"] for each in asked) + 1_000_000}
        assert second_claim not in given_back and first_claim in given_back, asked
    finally:
        for ours, child, _ in children:
            if child.is_alive():
                try:
                    ours.send("release")
                except (BrokenPipeError, EOFError, OSError):
                    pass
            child.join(5)
            if child.is_alive():
                child.terminate()
                child.join()
        there.send("stop")
        server.join(5)
        if server.is_alive():
            server.terminate()
            server.join()


def look_at_what_was_inherited(pipe, inherited) -> None:
    """A child forked while its parent held a connection: what it finds of it, and that closing it here
    sends nothing on the parent's socket."""
    said = {"default": lamp._default is None, "closed": inherited.closed}
    try:
        inherited.latest("room/presence", timeout=1)
        said["used"] = "it answered"
    except lamp.NotConnected as error:
        said["used"] = str(error)
    inherited.close()  # nothing on the wire: the parent's connection goes on
    pipe.send(said)


@pytest.mark.filterwarnings("ignore:This process .* is multi-threaded:DeprecationWarning")  # forked with its connection open
def test_a_forked_child_has_none_of_its_parents_connections_and_the_parent_goes_on():
    bridge = lamp_bridge()
    try:
        parent = lamp.connect(f"127.0.0.1:{bridge.port}")
        assert lamp._default is parent
        ours, theirs = mp.get_context("fork").Pipe()
        child = mp.get_context("fork").Process(target=look_at_what_was_inherited, args=(theirs, parent))
        child.start()
        theirs.close()
        said = ours.recv()
        child.join(10)
        assert said["default"] and said["closed"], said
        assert "was made before this process forked: it is its parent's, so connect again here" in said["used"], said
        assert parent.call("voice/say", {"text": "Still here", "exact": True}) == {"outcome": "spoken"}  # the parent's goes on
        assert not parent.closed
    finally:
        if lamp._default is not None:
            lamp._default.close()
            lamp._default = None
        bridge.close()
