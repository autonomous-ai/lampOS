"""Every topic of the reference, by name, from Python against the simulated robot, and what the
reference names that no client may reach."""

from __future__ import annotations

import re
from pathlib import Path

import pytest

import pai
import pai.api
from pai import testing
from pai._catalog import catalog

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
    """The simulated robot with the library connected to it, as a program is."""
    with pai.connect(f"127.0.0.1:{whole.port}"):
        yield whole


def test_the_catalog_is_the_reference_but_what_stays_on_the_robot():
    named = headings("topics.md", "###")
    kept_home = named - set(TOPICS)
    assert set(TOPICS) <= named
    assert len(kept_home) == catalog()["stays_on_the_robot"] == 3
    assert set(catalog()["services"]) == headings("services.md", "##")


def test_sensor_fields_explain_each_reading_and_its_unit():
    units = {
        "air/state": {
            "pm1_0": "µg/m³", "pm2_5": "µg/m³", "pm4_0": "µg/m³", "pm10": "µg/m³",
            "humidity": "%", "temperature": "°C", "co2_ppm": "ppm",
        },
        "controls/touch": {
            "began_us": "µs", "observed_us": "µs", "released_us": "µs",
            "position": "0 to 1", "distance": "strip spans", "speed": "strip spans/s",
        },
        "controls/pet": {
            "began_us": "µs", "petted_us": "µs", "observed_us": "µs",
            "swaps": "swaps", "swaps_per_second": "swaps/s",
        },
        "ears/level": {"level_db": "dBFS", "floor_db": "dBFS"},
        "ears/sudden": {"peak_db": "dBFS", "floor_db": "dBFS", "loud_ms": "ms", "ago_ms": "ms"},
        "room/presence": {"nobody_s": "s"},
        "eyes/near": {"size": "0 to 1"},
        "board/heat": {"c": "°C", "trip_c": "°C"},
    }
    for topic, expected in units.items():
        fields = TOPICS[topic]["fields"]
        assert not [f["name"] for f in fields if f["meaning"] in ("", "—")], topic
        assert {f["name"]: f["unit"] for f in fields if f["unit"] != "—"} == expected, topic


def test_the_sim_does_not_serve_what_stays_on_the_robot(sim):
    kept_home = headings("topics.md", "###") - set(TOPICS)
    assert not kept_home & {channel["topic"] for channel in sim.channels.values()}


def test_every_name_has_its_entry_in_lamp_api():
    for kind, entries in (("topics", pai.api.topics), ("services", pai.api.services)):
        made = {value.name for key, value in vars(entries).items() if not key.startswith("_")}
        assert made == set(catalog()[kind])


@pytest.mark.parametrize("name", sorted(TOPICS))
def test_a_topic_is_reached_by_name(sim, name):
    topic = getattr(pai.api.topics, re.sub(r"[^a-z0-9]+", "_", name).strip("_"))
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
    """A backtick the generator dropped or a cut left open shows in `pai info` as broken text."""
    for kind in ("topics", "services"):
        for name, entry in catalog()[kind].items():
            texts = [entry["summary"]]
            for table in ("fields", "request"):
                texts += [text for field in entry.get(table) or [] for text in field.values()]
            assert not [text for text in texts if text.count("`") % 2], name


def test_a_flattened_part_is_in_the_catalog_as_its_own_fields():
    """`pai info` and coverage.py read these names: each must be one a message has."""
    for name, topic in catalog()["topics"].items():
        assert not [field["name"] for field in topic["fields"] if field["name"].startswith("(")], name
    assert {"turn", "state", "held"} <= {field["name"] for field in catalog()["topics"]["voice/progress"]["fields"]}
