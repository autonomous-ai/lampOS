"""Every topic of the reference, by name, from Python against the simulated lamp, and what the
reference names that no client may reach."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

import lamp
import lamp.api
from lamp import testing
from lamp._catalog import catalog

REFERENCE = Path(__file__).resolve().parents[2] / "reference"
TOPICS = catalog()["topics"]


def headings(page: str, mark: str) -> set[str]:
    text = (REFERENCE / page).read_text(encoding="utf-8").split("\n## Shared types\n")[0]
    return set(re.findall(rf"^{mark} `([^`]+)`$", text, re.M))


@pytest.fixture(scope="module")
def whole():
    bridge = testing.lamp_bridge(fast=True)
    testing.FakeBody(bridge)
    testing.FakeRing(bridge)
    testing.FakeAgent(bridge)
    testing.seed_catalog(bridge)
    yield bridge
    bridge.close()


@pytest.fixture
def sim(whole):
    """The simulated lamp with the library connected to it, as a program is."""
    with lamp.connect(f"127.0.0.1:{whole.port}"):
        yield whole


def test_the_catalog_is_the_reference_but_what_stays_on_the_lamp():
    named = headings("topics.md", "###")
    kept_home = named - set(TOPICS)
    assert set(TOPICS) <= named
    assert len(kept_home) == catalog()["stays_on_the_lamp"] == 2
    assert set(catalog()["services"]) == headings("services.md", "##")


def test_the_sim_does_not_serve_what_stays_on_the_lamp(sim):
    kept_home = headings("topics.md", "###") - set(TOPICS)
    assert not kept_home & {channel["topic"] for channel in sim.channels.values()}


def test_every_name_has_its_entry_in_lamp_api():
    for kind, entries in (("topics", lamp.api.topics), ("services", lamp.api.services)):
        made = {value.name for key, value in vars(entries).items() if not key.startswith("_")}
        assert made == set(catalog()[kind])


@pytest.mark.parametrize("name", sorted(TOPICS))
def test_a_topic_is_reached_by_name(sim, name):
    topic = getattr(lamp.api.topics, re.sub(r"[^a-z0-9]+", "_", name).strip("_"))
    assert topic.name == name
    if TOPICS[name]["kind"] == "latest" and TOPICS[name]["example"] is not None:
        assert topic.latest(timeout=3) is not None
        return
    # Nothing kept: a listener gets what is said from then on.
    said = {"heard": name}
    with topic.listen(timeout=3) as heard:
        sim.wait_for(lambda: name in sim.subscribed())
        topic.publish(said)
        assert next(iter(heard)) == said


def test_no_catalog_text_has_half_a_code_mark():
    """A backtick the generator dropped or a cut left open shows in `lm info` as broken text."""
    for kind in ("topics", "services"):
        for name, entry in catalog()[kind].items():
            texts = [entry["summary"]]
            for table in ("fields", "request"):
                texts += [text for field in entry.get(table) or [] for text in field.values()]
            assert not [text for text in texts if text.count("`") % 2], name


def test_a_flattened_part_is_in_the_catalog_as_its_own_fields():
    """`lm info` and coverage.py read these names: each must be one a message has."""
    for name, topic in catalog()["topics"].items():
        assert not [field["name"] for field in topic["fields"] if field["name"].startswith("(")], name
    assert {"turn", "state", "held"} <= {field["name"] for field in catalog()["topics"]["voice/progress"]["fields"]}


def test_tracked_faces_exposes_the_optional_frame_capture_time():
    topic = TOPICS["humans/faces/tracked"]
    fields = {field["name"]: field for field in topic["fields"]}
    assert topic["type"] == "lamp_msgs/Faces"
    assert "faces" in fields and "tracked" not in fields
    stamp = fields["frame_capture_monotonic_us"]
    assert stamp["type"] == "integer (may be absent)"
    assert stamp["unit"] == "µs"
