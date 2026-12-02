"""lamp.thumbnail(): a camera frame's grey thumbnail in pure Python (the lamp has no Pillow), from
its blocks' DC coefficients, against Pillow's own averages of synthetic pictures (gradients and
shapes, no camera frame) in the shape the lamp's camera sends: baseline 320 x 240, 4:2:0, 8-bit
tables, component ids 0, 1, 2 (read from a frame's markers on 3 Dec); and its variants."""

from __future__ import annotations

import base64
import json
import time
from pathlib import Path

import pytest

import lamp

HERE = Path(__file__).resolve().parent / "jpeg"
EXPECTED = json.loads((HERE / "expected.json").read_text())


def picture(name: str) -> bytes:
    return (HERE / f"{name}.jpg").read_bytes()


@pytest.mark.parametrize("name", ["camera-320x240-420", "camera-ids0-320x240-420", "restarts-320x240-420", "grey-320x240", "full-chroma-320x240-444"])
def test_a_320x240_frame_gives_its_40x30_block_averages(name):
    rows = lamp.thumbnail(picture(name))
    want = EXPECTED[name.replace("-ids0", "")]["blocks"]
    assert len(rows) == 30 and all(len(row) == 40 for row in rows)
    worst = max(abs(got - had) for row, had_row in zip(rows, want) for got, had in zip(row, had_row))
    assert worst <= 3, f"{name}: {worst} grey levels from Pillow's block average"


def test_another_size_is_averaged_to_the_size_asked_for():
    rows = lamp.thumbnail(picture("odd-300x200-420"))  # 38 x 25 blocks, to 40 x 30
    want = EXPECTED["odd-300x200-420"]["thumbnail_40x30"]
    assert len(rows) == 30 and all(len(row) == 40 for row in rows)
    gaps = sorted(abs(got - had) for row, had_row in zip(rows, want) for got, had in zip(row, had_row))
    # From 8 x 8 blocks, not pixels: as close as Pillow's in smooth parts, coarser at sharp edges.
    assert gaps[len(gaps) // 2] <= 3 and gaps[len(gaps) * 3 // 4] <= 10
    small = lamp.thumbnail(picture("camera-320x240-420"), w=8, h=6)
    assert len(small) == 6 and all(len(row) == 8 and all(0 <= v <= 255 for v in row) for row in small)


def test_a_frame_as_the_bus_carries_it_base64_text_works_too():
    data = picture("camera-ids0-320x240-420")
    assert lamp.thumbnail(base64.b64encode(data).decode()) == lamp.thumbnail(data)


def test_what_isnt_a_baseline_jpeg_is_a_value_error():
    with pytest.raises(ValueError, match="only a baseline JPEG"):
        lamp.thumbnail(picture("progressive-320x240"))
    with pytest.raises(ValueError, match="not a JPEG"):
        lamp.thumbnail(b"GIF89a....")
    with pytest.raises(ValueError):
        lamp.thumbnail(picture("camera-320x240-420")[:2000])  # cut short
    with pytest.raises(ValueError, match="whole number above 0"):
        lamp.thumbnail(picture("camera-320x240-420"), w=0)


def test_a_frame_takes_well_under_a_second():
    data = picture("camera-ids0-320x240-420")
    started = time.perf_counter()
    for _ in range(5):
        lamp.thumbnail(data)
    each = (time.perf_counter() - started) / 5
    assert each < 0.5, f"{each * 1000:.0f} ms a frame"  # about 35 ms on the lamp (the team, 3 Dec)
