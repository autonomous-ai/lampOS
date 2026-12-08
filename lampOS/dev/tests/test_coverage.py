"""coverage.py against the simulated lamp: everything listed, and what is missing said."""

import lamp
from lamp import sim_services, testing
from lamp._catalog import catalog

import coverage


def simulated():
    bridge = testing.lamp_bridge(fast=True)
    testing.FakeBody(bridge)
    testing.FakeRing(bridge)
    testing.FakeAgent(bridge)
    testing.SimApps(bridge)
    testing.seed_catalog(bridge)
    sim_services.SimServices(bridge)
    return bridge


def test_the_simulated_lamp_lists_every_name(capsys):
    bridge = simulated()
    try:
        assert coverage.main([f"127.0.0.1:{bridge.port}", "--seconds", "1"]) == 0
    finally:
        bridge.close()
    said = capsys.readouterr().out
    count = len(catalog()["topics"])
    assert f"all{'':<19}{count:>7}{count:>8}" in said
    assert f"services listed: {len(catalog()['services'])} of {len(catalog()['services'])}" in said
    assert "missing" not in said
    assert "listed but not listened to (sound, pictures, people): " in said


def test_what_carries_a_persons_words_or_face_is_never_listened_to():
    bridge = simulated()
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as client:
            asked = []
            real = client.subscribe
            client.subscribe = lambda name, *a, **k: asked.append(name) or real(name, *a, **k)
            coverage.look(client, 0.2)
    finally:
        bridge.close()
    assert asked and not [n for n in asked if coverage.personal(n) or catalog()["topics"][n]["type"] in coverage.MEDIA]
    for name in ("voice/heard", "humans/faces/tracked", "voice/said"):
        assert name not in catalog()["topics"] or coverage.personal(name)


def test_what_a_lamp_lacks_is_named():
    bridge = testing.lamp_bridge(fast=True)
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as client:
            found = coverage.look(client, 0.5)
    finally:
        bridge.close()
    assert "light/state" in found["missing_topics"]
    assert "apps/deploy" in found["services"]["missing"]
    assert sum(row["listed"] for row in found["groups"].values()) < len(catalog()["topics"])


def test_a_name_only_a_subscriber_made_is_not_said_to_be_another_type():
    bridge = testing.lamp_bridge(fast=True)
    bridge.add_topic("mood/state", "json", kind="unknown")
    try:
        with lamp.connect(f"127.0.0.1:{bridge.port}") as client:
            found = coverage.look(client, 0.2)
    finally:
        bridge.close()
    assert "mood/state" in found["untyped_and_silent"]
    assert not [line for line in found["other_type"] if line.startswith("mood/state:")]
    assert any(line.startswith("listed with no type") and "mood/state" in line for line in coverage.lines(found))
