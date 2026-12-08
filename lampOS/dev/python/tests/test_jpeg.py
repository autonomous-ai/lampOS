"""lamp.thumbnail(): a camera frame's grey thumbnail in pure Python (the lamp has no Pillow), from
its blocks' DC coefficients, against Pillow's own averages of synthetic pictures (gradients and
shapes, no camera frame) in the shape the lamp's camera sends: baseline 320 x 240, 4:2:0, 8-bit
tables, component ids 0, 1, 2 (read from a frame's markers on 3 Dec); and its variants. Then
pictures made here, whose every block is known, and malformed ones (the Reviewer's P3 on #9479):
each is decoded, or refused with a ValueError saying why, and nothing else, never hanging."""

from __future__ import annotations

import base64
import json
import random
import re
import time
import tracemalloc
from collections.abc import Callable, Sequence
from pathlib import Path

import pytest

import lamp
from conftest import STALL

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
    assert each < 0.5 + STALL, f"{each * 1000:.0f} ms a frame"  # about 35 ms on the lamp (the team, 3 Dec)


# Pictures made here, whose every block is known: in a baseline JPEG whose AC coefficients are all
# 0 each 8 x 8 block is flat at its DC value, so any decoder's block average is exactly that.

K3 = bytes([0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0])  # the standard DC table's counts (K.3)
JFIF = b"JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00"


def codes(counts: bytes, symbols: Sequence[int]) -> dict[int, str]:
    """A Huffman table's codes as the standard gives them (C.2), each symbol's."""
    table, code, k = {}, 0, 0
    for length, count in enumerate(counts, 1):
        for _ in range(count):
            table[symbols[k]] = format(code, f"0{length}b")
            code, k = code + 1, k + 1
        code <<= 1
    return table


DC = codes(K3, range(12))


def up(a: int, b: int) -> int:
    return -(-a // b)


def segment(marker: int, payload: bytes) -> bytes:
    return bytes([0xFF, marker]) + (len(payload) + 2).to_bytes(2, "big") + payload


def entropy(bits: str) -> bytes:
    """Bits as a scan's bytes: padded with 1s, each FF stuffed with a 00."""
    bits += "1" * (-len(bits) % 8)
    return int(bits, 2).to_bytes(len(bits) // 8, "big").replace(b"\xff", b"\xff\x00") if bits else b""


def made(
    width: int,
    height: int,
    level: Callable[[int, int], int] = lambda x, y: 128,
    *,
    comps: Sequence[tuple[int, int, int]] = ((1, 2, 2), (2, 1, 1), (3, 1, 1)),
    scans: Sequence[Sequence[int]] | None = None,
    restart: int = 0,
    app: bytes = segment(0xE0, JFIF),
) -> bytes:
    """A baseline JPEG of ``width`` x ``height`` whose brightness block (x, y) is ``level(x, y)``,
    its colour grey and every AC coefficient 0: each component (id, across, down); each of
    ``scans`` (the ids in each; one of them all, by default) in turn; a restart each ``restart``
    units; ``app`` its markers before the tables (JFIF's, by default)."""
    most_across, most_down = max(c[1] for c in comps), max(c[2] for c in comps)
    sampling = {cid: (across, down) for cid, across, down in comps}
    out = bytearray(b"\xff\xd8") + app
    out += segment(0xDB, bytes([0]) + bytes([8] * 64))  # step 8: a DC value is the level less 128
    out += segment(0xC0, bytes([8]) + height.to_bytes(2, "big") + width.to_bytes(2, "big") + bytes([len(comps)])
                   + b"".join(bytes([cid, across << 4 | down, 0]) for cid, across, down in comps))
    out += segment(0xC4, bytes([0x00]) + K3 + bytes(range(12)))
    out += segment(0xC4, bytes([0x10, 1] + [0] * 15) + bytes([0]))  # AC: only a block's end, "0"
    if restart:
        out += segment(0xDD, restart.to_bytes(2, "big"))
    for ids in scans or [[cid for cid, _, _ in comps]]:
        out += segment(0xDA, bytes([len(ids)]) + b"".join(bytes([cid, 0]) for cid in ids) + bytes([0, 63, 0]))
        if len(ids) == 1:  # one component alone: its own blocks, row by row
            across, down = sampling[ids[0]]
            units = [[(ids[0], x, y)] for y in range(up(up(height * down, most_down), 8)) for x in range(up(up(width * across, most_across), 8))]
        else:
            units = [
                [(cid, mx * sampling[cid][0] + bx, my * sampling[cid][1] + by)
                 for cid in ids for by in range(sampling[cid][1]) for bx in range(sampling[cid][0])]
                for my in range(up(height, 8 * most_down)) for mx in range(up(width, 8 * most_across))
            ]
        bits: list[str] = []
        pred: dict[int, int] = {}
        for n, unit in enumerate(units):
            if restart and n and n % restart == 0:
                out += entropy("".join(bits)) + bytes([0xFF, 0xD0 + (n // restart - 1) % 8])
                bits, pred = [], {}
            for cid, x, y in unit:
                value = (level(x, y) if cid == comps[0][0] else 128) - 128
                difference, pred[cid] = value - pred.get(cid, 0), value
                size = abs(difference).bit_length()
                magnitude = difference if difference > 0 else difference + (1 << size) - 1
                bits.append(DC[size] + (format(magnitude, f"0{size}b") if size else "") + "0")
        out += entropy("".join(bits))
    return bytes(out + b"\xff\xd9")


def blocks(width: int, height: int, level: Callable[[int, int], int]) -> list[list[int]]:
    return [[level(x, y) for x in range(up(width, 8))] for y in range(up(height, 8))]


def ramp(x: int, y: int) -> int:
    return (x * 7 + y * 11) % 256


def adobe(transform: int) -> bytes:
    return segment(0xEE, b"Adobe\x00\x64\x00\x00\x00\x00" + bytes([transform]))


@pytest.mark.parametrize("data", [
    pytest.param(made(320, 240, ramp), id="4:2:0"),
    pytest.param(made(320, 240, ramp, comps=((0, 2, 2), (1, 1, 1), (2, 1, 1)), app=b""), id="the-lamps-ids-no-jfif"),
    pytest.param(made(320, 240, ramp, restart=7), id="restarts"),
    pytest.param(made(320, 240, ramp, comps=((1, 2, 1), (2, 1, 1), (3, 1, 1))), id="4:2:2"),
    pytest.param(made(320, 240, ramp, comps=((1, 1, 1),)), id="grey"),
    pytest.param(made(320, 240, ramp, comps=((1, 2, 2),), restart=5), id="grey-sampled-2x2-one-block-a-unit"),
    pytest.param(made(320, 240, ramp, scans=[[1], [2], [3]], restart=9), id="a-scan-a-component"),
    pytest.param(made(320, 240, ramp, comps=((82, 2, 2), (71, 1, 1), (66, 1, 1))), id="ids-rgb-with-jfif-is-ycbcr"),
    pytest.param(made(320, 240, ramp, app=adobe(1)), id="adobes-ycbcr"),
])
def test_a_picture_made_here_comes_back_block_for_block(data):
    assert lamp.thumbnail(data) == blocks(320, 240, ramp)


def test_a_picture_of_any_size_has_the_size_asked_for():
    for width, height in ((1, 1), (7, 3), (17, 9), (8, 300), (300, 8)):
        rows = lamp.thumbnail(made(width, height, lambda x, y: 200), w=5, h=4)
        assert rows == [[200] * 5] * 4, (width, height)
    edge = made(12, 8, lambda x, y: 0 if x == 0 else 255)  # 8 black pixels, then 4 white: 2:1
    assert lamp.thumbnail(edge, w=1, h=1) == [[85]]


def test_the_most_pixels_are_decoded_and_one_more_is_refused():
    data = made(4096, 4096, lambda x, y: 90, comps=((1, 1, 1),))
    started = time.perf_counter()
    assert lamp.thumbnail(data) == [[90] * 40] * 30
    assert time.perf_counter() - started < 5 + STALL
    frame = data.index(b"\xff\xc0")
    taller = data[:frame + 5] + (4096 + 1).to_bytes(2, "big") + data[frame + 7:]  # a row more
    with pytest.raises(ValueError, match=re.escape("a JPEG of 4096 x 4097 pixels: more than this decodes, 16 megapixels")):
        lamp.thumbnail(taller)


def test_a_header_asking_much_is_refused_before_anything_is_made_for_it():
    # The Reviewer's probe on #9479: a 16k header made ~33.6 MB before its data was found wanting.
    head = made(8, 8)
    frame = head.index(b"\xff\xc0")
    for width, height, said in ((16384, 16384, "more than this decodes"), (2048, 2048, "its data ends too soon")):
        asked = head[:frame + 5] + height.to_bytes(2, "big") + width.to_bytes(2, "big") + head[frame + 9:]
        tracemalloc.start()
        try:
            with pytest.raises(ValueError, match=said):
                lamp.thumbnail(asked)
            peak = tracemalloc.get_traced_memory()[1]
        finally:
            tracemalloc.stop()
        assert peak < 256 * 1024, f"{width} x {height}: {peak} bytes made before refusing it"


def parts(data: bytes) -> list[bytes]:
    """A JPEG's start, its segments to its first scan's header, each whole, and the rest."""
    out, i = [data[:2]], 2
    while True:
        marker, length = data[i + 1], int.from_bytes(data[i + 2:i + 4], "big")
        out.append(data[i:i + 2 + length])
        i += 2 + length
        if marker == 0xDA:
            return [*out, data[i:]]


def edited(data: bytes, marker: int, change: Callable[[bytes], bytes]) -> bytes:
    """``data`` with each of its ``marker`` segments' payloads changed (an empty one removed)."""
    out = []
    for part in parts(data):
        if part[:2] == bytes([0xFF, marker]):
            payload = change(part[4:])
            part = segment(marker, payload) if payload else b""
        out.append(part)
    return b"".join(out)


def at(index: int, value: int) -> Callable[[bytes], bytes]:
    return lambda payload: payload[:index] + bytes([value]) + payload[index + 1:]


SMALL = made(16, 16, ramp)
WHOLE = made(320, 240, ramp)
REFUSED = [
    ("not-base64", "Zm9vY", "not a JPEG: text, but not base64"),
    ("a-gif", b"GIF89a" + bytes(20), "not a JPEG"),
    ("no-quantisation-table", edited(SMALL, 0xDB, lambda p: b""), "a broken JPEG: no quantisation table 0"),
    ("no-huffman-tables", edited(SMALL, 0xC4, lambda p: b""), "a broken JPEG: a scan's Huffman table is missing"),
    ("a-scan-of-no-such-component", edited(SMALL, 0xDA, at(5, 9)), "a scan of a component its frame hasn't"),
    ("a-scan-of-one-twice", edited(SMALL, 0xDA, at(3, 1)), "a scan of a component its frame hasn't, or of one twice"),
    ("a-scan-header-cut", edited(SMALL, 0xDA, at(0, 2)), "a broken JPEG: a scan header is wrong"),
    ("0-wide", edited(SMALL, 0xC0, lambda p: p[:3] + b"\x00\x00" + p[5:]), "a JPEG of 0 x 16 pixels: no picture in it"),
    ("0-high", edited(SMALL, 0xC0, lambda p: p[:1] + b"\x00\x00" + p[3:]), "a JPEG of 16 x 0 pixels: no picture in it"),
    ("65535-square", edited(SMALL, 0xC0, lambda p: p[:1] + b"\xff\xff\xff\xff" + p[5:]), "a JPEG of 65535 x 65535 pixels: more than this decodes"),
    ("sampling-0", edited(SMALL, 0xC0, at(7, 0x02)), r"a component's sampling \(1 to 4\)"),
    ("sampling-5", edited(SMALL, 0xC0, at(7, 0x52)), r"a component's sampling \(1 to 4\)"),
    ("a-table-past-3", edited(SMALL, 0xC0, at(8, 4)), r"quantisation table \(0 to 3\)"),
    ("two-ids-alike", edited(SMALL, 0xC0, at(9, 1)), "a broken JPEG: two components with one id"),
    ("no-components", edited(SMALL, 0xC0, lambda p: p[:5] + b"\x00"), "a broken JPEG: a frame header is wrong"),
    ("12-bit", edited(SMALL, 0xC0, at(0, 12)), "only an 8-bit JPEG, not a 12-bit one"),
    # An independent pre-read's P2: a scan of a band or a pass of the coefficients (a progressive
    # one's fields in a baseline header) was decoded, and so was a 0 step, as a flat grey.
    ("a-band-from-1", edited(SMALL, 0xDA, at(7, 1)), "only a baseline JPEG: its first scan is a progressive one's"),
    ("a-band-to-5", edited(SMALL, 0xDA, at(8, 5)), "only a baseline JPEG: its first scan is a progressive one's"),
    ("a-first-pass", edited(SMALL, 0xDA, at(9, 0x01)), "only a baseline JPEG: its first scan is a progressive one's"),
    ("a-later-pass", edited(SMALL, 0xDA, at(9, 0x10)), "only a baseline JPEG: its first scan is a progressive one's"),
    ("a-dc-step-of-0", edited(SMALL, 0xDB, at(1, 0)), "a broken JPEG: a quantisation table with a step of 0"),
    ("an-ac-step-of-0", edited(SMALL, 0xDB, at(40, 0)), "a broken JPEG: a quantisation table with a step of 0"),
    ("a-16-bit-step-of-0", edited(SMALL, 0xDB, lambda p: bytes([0x10]) + bytes(2) + bytes([0, 8] * 63)),
     "a broken JPEG: a quantisation table with a step of 0"),
    ("two-frame-headers", SMALL.replace(b"\xff\xc4", parts(SMALL)[3] + b"\xff\xc4", 1), "a broken JPEG: two frame headers"),
    ("a-scan-before-its-frame", edited(SMALL, 0xC0, lambda p: b""), "a broken JPEG: a scan before its frame header"),
    ("a-segment-past-the-end", SMALL[:SMALL.index(b"\xff\xc4") + 2] + b"\xff\xff" + SMALL[SMALL.index(b"\xff\xc4") + 4:],
     "a broken JPEG: its data ends too soon"),
    ("a-length-under-2", SMALL[:SMALL.index(b"\xff\xc4") + 2] + b"\x00\x01" + SMALL[SMALL.index(b"\xff\xc4") + 4:],
     "a broken JPEG: a segment's length is wrong"),
    ("quantisation-cut", edited(SMALL, 0xDB, lambda p: p[:20]), "a broken JPEG: a quantisation table is wrong"),
    ("quantisation-id-4", edited(SMALL, 0xDB, at(0, 4)), "a broken JPEG: a quantisation table is wrong"),
    ("quantisation-precision-2", edited(SMALL, 0xDB, at(0, 0x20)), "a broken JPEG: a quantisation table is wrong"),
    ("huffman-counts-cut", edited(SMALL, 0xC4, lambda p: p[:10]), "a broken JPEG: a Huffman table is wrong"),
    ("huffman-symbols-cut", edited(SMALL, 0xC4, lambda p: p[:-1]), "a broken JPEG: a Huffman table is wrong"),
    ("huffman-id-4", edited(SMALL, 0xC4, lambda p: bytes([p[0] | 4]) + p[1:]),
     "a broken JPEG: a Huffman table is wrong"),
    ("huffman-class-2", edited(SMALL, 0xC4, lambda p: bytes([p[0] | 0x20]) + p[1:]), "a broken JPEG: a Huffman table is wrong"),
    ("huffman-all-1s-code", edited(SMALL, 0xC4, lambda p: bytes([p[0], 2] + [0] * 15) + bytes([0, 1])),
     "a broken JPEG: a Huffman table is wrong"),
    ("huffman-over-full", edited(SMALL, 0xC4, lambda p: bytes([p[0], 0, 5] + [0] * 14) + bytes(range(5))),
     "a broken JPEG: a Huffman table is wrong"),
    ("dc-symbol-16", edited(SMALL, 0xC4, lambda p: p[:-1] + b"\x10" if p[0] == 0 else p), "a broken JPEG: a Huffman table is wrong"),
    ("restart-interval-cut", made(16, 16, ramp, restart=1).replace(b"\xff\xdd\x00\x04\x00\x01", b"\xff\xdd\x00\x03\x00"),
     "a broken JPEG: a restart interval's length is wrong"),
    ("a-restart-marker-missing", re.sub(rb"\xff[\xd0-\xd7]", b"", made(32, 32, ramp, restart=1)),
     "a broken JPEG: a restart marker is missing"),
    ("cut-short", WHOLE[:len(WHOLE) // 2], "a broken JPEG: its data ends too soon"),
    ("progressive", picture("progressive-320x240"), "only a baseline JPEG: this one is progressive"),
    ("cmyk", picture("cmyk-16x16"), "only a grey or YCbCr JPEG, as cameras make, not a CMYK one"),
    ("ycck", made(16, 16, comps=((1, 1, 1), (2, 1, 1), (3, 1, 1), (4, 1, 1)), app=adobe(2)),
     "only a grey or YCbCr JPEG, as cameras make, not a YCCK one"),
    ("rgb-by-adobe", made(16, 16, comps=((1, 1, 1), (2, 1, 1), (3, 1, 1)), app=adobe(0)),
     "only a grey or YCbCr JPEG, as cameras make, not an RGB one"),
    ("rgb-by-ids", made(16, 16, comps=((82, 1, 1), (71, 1, 1), (66, 1, 1)), app=b""),
     "only a grey or YCbCr JPEG, as cameras make, not an RGB one"),
    ("2-components", made(16, 16, comps=((1, 1, 1), (2, 1, 1))), "only a grey or YCbCr JPEG, as cameras make, not one of 2 components"),
    ("colour-finer", made(16, 16, comps=((1, 1, 1), (2, 2, 2), (3, 1, 1))), "only a JPEG with its brightness at full resolution"),
    ("brightness-scanned-later", made(16, 16, scans=[[2], [1], [3]]), "only a JPEG whose first scan has its brightness"),
    ("11-blocks-a-unit", made(32, 32, comps=((1, 3, 3), (2, 1, 1), (3, 1, 1))), "a broken JPEG: more than 10 blocks in a unit"),
]


@pytest.mark.parametrize("data, said", [pytest.param(data, said, id=name) for name, data, said in REFUSED])
def test_what_it_cant_decode_honestly_is_a_value_error_saying_why(data, said):
    with pytest.raises(ValueError, match=said):
        lamp.thumbnail(data)


def test_a_camera_frame_as_it_comes_is_taken_whole():
    # The RC1 developer's run (3 Dec): thumbnail(frame), the camera/jpeg message itself, raised
    # "TypeError: 'str' object cannot be interpreted as an integer". The message as the lamp sends
    # it: base64 data, format, frame_id and timestamp.
    data = picture("camera-ids0-320x240-420")
    frame = {"data": base64.b64encode(data).decode(), "format": "jpeg", "frame_id": "camera",
             "timestamp": {"sec": 1_796_224_300, "nsec": 125_000_000}}
    assert lamp.thumbnail(frame) == lamp.thumbnail(frame["data"]) == lamp.thumbnail(data)
    assert lamp.thumbnail(frame, w=8, h=6) == lamp.thumbnail(data, w=8, h=6)


def test_what_is_no_jpeg_nor_a_frame_is_a_type_error():
    said = "a JPEG is a camera/jpeg message, its data's base64 text, or bytes; not "
    with pytest.raises(TypeError, match=re.escape(said + "dict")):
        lamp.thumbnail({"format": "jpeg"})  # a message without its data
    with pytest.raises(TypeError, match=re.escape(said + "int")):
        lamp.thumbnail(10**10)  # once a 10 GB block of zeros
    with pytest.raises(TypeError, match=re.escape(said + "list")):
        lamp.thumbnail([255, 216])


def mutants(data: bytes, rng: random.Random, count: int) -> list[tuple[str, bytes]]:
    """``data`` cut at every byte, each byte set to some telling values, and ``count`` random
    changes of a few bytes (set, put in, taken out) anywhere."""
    out = [(f"cut at {k}", data[:k]) for k in range(len(data))]
    for i, byte in enumerate(data):
        for value in {0x00, 0x01, 0x10, 0x7F, 0x80, 0xFF, byte ^ 0x01, byte ^ 0x80, (byte + 1) % 256} - {byte}:
            out.append((f"byte {i} set to {value:#04x}", data[:i] + bytes([value]) + data[i + 1:]))
    for k in range(count):
        changed = bytearray(data)
        for _ in range(rng.randint(1, 4)):
            where, kind = rng.randrange(len(changed)), rng.random()
            if kind < 0.6:
                changed[where] = rng.randrange(256)
            elif kind < 0.8:
                changed.insert(where, rng.randrange(256))
            elif len(changed) > 1:
                del changed[where]
        out.append((f"random change {k}", bytes(changed)))
    return out


@pytest.mark.parametrize("name, data", [
    ("pillows-grey-optimised-tables", picture("tiny-grey-16x16")),
    ("pillows-4:2:0-standard-tables", picture("tiny-16x16-420")),
    ("pillows-cmyk", picture("cmyk-16x16")),
    ("made-4:2:0-restarts", made(32, 16, ramp, restart=1)),
    ("made-grey-odd", made(19, 9, ramp, comps=((1, 1, 1),))),
    ("made-a-scan-a-component", made(16, 16, ramp, scans=[[1], [2], [3]])),
])
def test_a_malformed_jpeg_is_decoded_or_a_value_error_and_nothing_else(name, data):
    # The Reviewer's P3 on #9479: tiny mutations of a 381-byte JPEG raised KeyError and
    # ZeroDivisionError. Every cut, every byte set to telling values and random changes: each
    # gives h rows of w values 0 to 255, or ValueError; never another error, never a long wait.
    rng = random.Random(f"{name}-9479")
    wrong, slowest, refused = [], 0.0, 0
    for change, mutant in mutants(data, rng, 600):
        started = time.perf_counter()
        try:
            rows = lamp.thumbnail(mutant, w=4, h=3)
        except ValueError:
            refused += 1
        except Exception as error:  # noqa: BLE001 - what the test is for
            wrong.append(f"{change}: {type(error).__name__}: {error}")
        else:
            if not (len(rows) == 3 and all(len(row) == 4 and all(0 <= value <= 255 for value in row) for row in rows)):
                wrong.append(f"{change}: {rows!r}")
        slowest = max(slowest, time.perf_counter() - started)
    assert not wrong, f"{len(wrong)} wrong, as {wrong[:5]}"
    assert slowest < 0.5, f"{slowest * 1000:.0f} ms for one"
    assert refused  # the changes reached the checks



def test_an_ac_run_past_the_blocks_end_is_refused():
    # The Reviewer-lead's and Fifth's P3 on #9506 at be7f5445a1: a run of zeros that took a block
    # past its 63rd coefficient decoded, into a wrong picture, not the promised ValueError. Here
    # four runs of 15 zeros and a 1 (0xF1), the fourth ending at coefficient 64.
    out = bytearray(b"\xff\xd8") + segment(0xE0, JFIF)
    out += segment(0xDB, bytes([0]) + bytes([8] * 64))
    out += segment(0xC0, bytes([8]) + (8).to_bytes(2, "big") + (8).to_bytes(2, "big") + bytes([1, 1, 0x11, 0]))
    out += segment(0xC4, bytes([0x00]) + K3 + bytes(range(12)))
    ac = codes(bytes([1, 1] + [0] * 14), [0x00, 0xF1])  # a block's end "0", and run 15 size 1 "10"
    out += segment(0xC4, bytes([0x10, 1, 1] + [0] * 14) + bytes([0x00, 0xF1]))
    out += segment(0xDA, bytes([1, 1, 0, 0, 63, 0]))
    out += entropy(DC[0] + (ac[0xF1] + "1") * 4 + ac[0x00]) + b"\xff\xd9"
    with pytest.raises(ValueError, match="an AC run past the block's end"):
        lamp.thumbnail(bytes(out))
    start = bytes(out).index(bytes([0xFF, 0xDA]))  # the same with three runs: within the block, a picture
    head = bytes(out)[: start + 2 + 8]  # up to the scan's data: its marker and 8 bytes of header
    assert lamp.thumbnail(head + entropy(DC[0] + (ac[0xF1] + "1") * 3 + ac[0x00]) + b"\xff\xd9", w=1, h=1) == [[128]]
