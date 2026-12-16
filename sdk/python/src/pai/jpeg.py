"""A camera frame's brightness without an image library: the lamp's Python has no Pillow or numpy,
and a program deployed on it can bring no compiled ones. In a baseline JPEG each 8x8 block's DC
coefficient is that block's average, so decoding those alone (and skipping the rest) gives a small
grey picture: 40 x 30 from a 320 x 240 frame's blocks, or averaged down from a larger frame's (the
camera's own 1280 x 960, which camera/jpeg sends since #10152). All in memory: nothing is saved or
shown.

From a hackathon team's decoder (3 Dec), which matched Pillow within 3 grey levels; about 35 ms
a frame on the lamp. Every segment, table and size is checked against the data there is, as
libjpeg checks them, before anything is made for the picture: what it can't decode honestly (a
progressive, CMYK, RGB or 12-bit JPEG, one over 16 megapixels, a broken one) is a ValueError,
never another error or a wrong picture.
"""

from __future__ import annotations

import base64
import math
from collections.abc import Mapping, Sequence
from typing import Any

# Each byte's eight bits as text, for reading the entropy-coded data bit by bit.
_BITS = [format(value, "08b") for value in range(256)]
# The start-of-frame markers of every JPEG that isn't baseline (or extended sequential Huffman).
_NOT_BASELINE = frozenset({0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF})
# The most pixels decoded: 16 megapixels (4096 x 4096), some seconds of pure Python on the lamp;
# a camera frame is 1,228,800 (1280 x 960). A frame header asking for more is refused before anything is made.
_MOST_PIXELS = 4096 * 4096

# A Huffman table as the standard decodes one (F.2.2.3): each length's largest code, its first
# symbol's place and its smallest code, and the symbols.
_Table = tuple[list[int], list[int], list[int], bytes]
# A frame's component: its id, its sampling across and down (1 to 4), its quantisation table.
_Component = tuple[int, int, int, int]
# A scan's component, as decoded: whether it is the brightness, its blocks across and down a
# unit, and its DC and AC tables.
_Part = tuple[bool, int, int, _Table, _Table]


def thumbnail(jpeg: bytes | bytearray | str | Mapping[str, Any], w: int = 40, h: int = 30) -> list[list[int]]:
    """A grey picture of a JPEG: ``h`` rows of ``w`` brightness values, 0 (black) to 255, each the
    average of its part of the picture. Pure Python, for the lamp: ``camera/jpeg``'s frames are
    the camera's own baseline JPEGs (1280 x 960 on the product, since #10152), whose 8 x 8 blocks
    are averaged to ``w`` x ``h``; a 320 x 240 one's give 40 x 30 values directly. Every block's
    data is read, so a frame of more blocks takes longer. A picture is as fine as its blocks, and
    no finer.

        frame = lamp.latest("camera/jpeg") or next(lamp.listen("camera/jpeg", timeout=3))
        rows = lamp.thumbnail(frame)              # the frame as it comes, its base64 text, or its bytes
        darkest = min(min(row) for row in rows)

    ValueError for what it can't decode honestly: a JPEG that isn't baseline (a progressive one),
    isn't grey or YCbCr (CMYK, RGB) or 8-bit, has over 16 megapixels (4096 x 4096), or is broken
    (cut short, a table or header wrong or missing). TypeError for what is none of these."""
    if isinstance(jpeg, Mapping) and "data" in jpeg:  # camera/jpeg's message: {data, format, frame_id, timestamp}
        jpeg = jpeg["data"]
    if isinstance(jpeg, str):
        try:
            jpeg = base64.b64decode(jpeg)
        except ValueError:  # binascii.Error is one, as is text that isn't ASCII
            raise ValueError("not a JPEG: text, but not base64") from None
    elif not isinstance(jpeg, (bytes, bytearray, memoryview)):
        raise TypeError(f"a JPEG is a camera/jpeg message, its data's base64 text, or bytes; not {type(jpeg).__name__}")
    if not all(isinstance(each, int) and not isinstance(each, bool) and each > 0 for each in (w, h)):
        raise ValueError(f"a thumbnail is w x h values, each a whole number above 0, not {w!r} x {h!r}")
    width, height, values = _blocks(bytes(jpeg))
    columns, rows = -(-width // 8), -(-height // 8)
    grid = [values[row * columns:(row + 1) * columns] for row in range(rows)]
    return _resize(grid, width, height, w, h)


def _broken(what: str) -> ValueError:
    return ValueError(f"a broken JPEG: {what}")


def _blocks(data: bytes) -> tuple[int, int, list[int]]:
    """(width, height, values) of a baseline JPEG: its size in pixels, and its brightness, one
    0-255 value per 8 x 8 block of the picture (the last row and column may be partial), row by
    row, from its first scan. Each segment must fit in the data, and each table be whole and
    there before a scan uses it; ValueError for anything else."""
    if data[:2] != b"\xff\xd8":
        raise ValueError("not a JPEG")
    quant: dict[int, int] = {}
    huff: dict[tuple[int, int], _Table] = {}
    comps: list[_Component] = []
    width = height = restart = 0
    jfif, adobe = False, -1  # the colour markers: JFIF's APP0, and Adobe's APP14 transform (-1: none)
    i, n = 2, len(data)
    while i + 4 <= n:
        marker = data[i + 1]
        if data[i] != 0xFF or marker == 0x00:
            raise _broken("lost its markers")
        if marker == 0xFF:  # a fill byte
            i += 1
            continue
        if marker in (0x01, 0xD8) or 0xD0 <= marker <= 0xD7:  # markers with nothing after them
            i += 2
            continue
        if marker == 0xD9:
            break
        length = (data[i + 2] << 8) | data[i + 3]
        if length < 2:
            raise _broken("a segment's length is wrong")
        if i + 2 + length > n:
            raise _broken("its data ends too soon")
        seg = data[i + 4:i + 2 + length]
        if marker == 0xDB:
            _quantisation(seg, quant)
        elif marker in (0xC0, 0xC1):
            if comps:
                raise _broken("two frame headers")
            width, height, comps = _frame(seg)
        elif marker in _NOT_BASELINE:
            raise ValueError("only a baseline JPEG: this one is progressive, lossless or arithmetic-coded")
        elif marker == 0xC4:
            _tables(seg, huff)
        elif marker == 0xDD:
            if len(seg) != 2:
                raise _broken("a restart interval's length is wrong")
            restart = (seg[0] << 8) | seg[1]
        elif marker == 0xE0 and len(seg) >= 14 and seg[:5] == b"JFIF\x00":
            jfif = True
        elif marker == 0xEE and len(seg) >= 12 and seg[:5] == b"Adobe":
            adobe = seg[11]
        elif marker == 0xDA:
            if not comps:
                raise _broken("a scan before its frame header")
            _colours(comps, jfif, adobe)
            across, down, plan, step = _first_scan(seg, width, height, comps, quant, huff)
            values = _decode(_segments(data, i + 2 + length), width, height, across, down, plan, step, restart)
            return width, height, values
        i += 2 + length
    raise ValueError("a JPEG with no picture in it")


def _quantisation(seg: bytes, quant: dict[int, int]) -> None:
    """A DQT segment's tables, of which only each DC step is needed: each 8- or 16-bit, id 0 to 3,
    whole, and no step 0."""
    j = 0
    while j < len(seg):
        precision, table = seg[j] >> 4, seg[j] & 15
        end = j + 1 + (64 if precision == 0 else 128)
        if precision > 1 or table > 3 or end > len(seg):
            raise _broken("a quantisation table is wrong")
        steps = seg[j + 1:end] if precision == 0 else [(seg[k] << 8) | seg[k + 1] for k in range(j + 1, end, 2)]
        if 0 in steps:  # no step is 0 (B.2.4.1): a 0 DC step would make any picture a flat grey
            raise _broken("a quantisation table with a step of 0")
        quant[table] = steps[0]
        j = end


def _frame(seg: bytes) -> tuple[int, int, list[_Component]]:
    """A frame header's width, height and components, checked as libjpeg checks them (a size, 1
    to 4 for each sampling, tables 0 to 3, each id once), and 8-bit, 16 megapixels at most."""
    count = seg[5] if len(seg) > 5 else 0
    if not count or len(seg) != 6 + 3 * count:
        raise _broken("a frame header is wrong")
    if seg[0] != 8:  # 12 and 16 bits are real, if rare; any other precision is a broken header
        raise ValueError(f"only an 8-bit JPEG, not a {seg[0]}-bit one") if seg[0] in (12, 16) else _broken("a frame header is wrong")
    height, width = (seg[1] << 8) | seg[2], (seg[3] << 8) | seg[4]
    if not width or not height:
        raise ValueError(f"a JPEG of {width} x {height} pixels: no picture in it")
    if width * height > _MOST_PIXELS:
        raise ValueError(f"a JPEG of {width} x {height} pixels: more than this decodes, 16 megapixels (4096 x 4096) at most")
    comps = [(seg[6 + 3 * k], seg[7 + 3 * k] >> 4, seg[7 + 3 * k] & 15, seg[8 + 3 * k]) for k in range(count)]
    if any(not (1 <= across <= 4 and 1 <= down <= 4) or table > 3 for _, across, down, table in comps):
        raise _broken("a component's sampling (1 to 4) or quantisation table (0 to 3) is wrong")
    if len({each[0] for each in comps}) != count:
        raise _broken("two components with one id")
    return width, height, comps


def _tables(seg: bytes, huff: dict[tuple[int, int], _Table]) -> None:
    """A DHT segment's tables, each checked as libjpeg checks them: DC (0) or AC (1), id 0 to 3,
    16 counts and as many symbols as they say, 256 at most, and a DC one's each 15 at most."""
    j = 0
    while j < len(seg):
        kind, table = seg[j] >> 4, seg[j] & 15
        counts = seg[j + 1:j + 17]
        total = sum(counts)
        symbols = seg[j + 17:j + 17 + total]
        if kind > 1 or table > 3 or len(counts) < 16 or total > 256 or len(symbols) < total:
            raise _broken("a Huffman table is wrong")
        if kind == 0 and max(symbols, default=0) > 15:
            raise _broken("a Huffman table is wrong")
        huff[(kind, table)] = _huffman(counts, symbols)
        j += 17 + total


def _huffman(counts: bytes, symbols: bytes) -> _Table:
    """A canonical Huffman table as the JPEG standard decodes it (F.2.2.3): the largest code, the
    first symbol's place and the smallest code of each length, 1 to 16. As in libjpeg, no table
    whose codes overflow a length or take a code of all 1s (C.2), so every code read from a
    table is one of its symbols, and the 1s padding the data's end is none."""
    largest, place, smallest = [-1] * 18, [0] * 17, [0] * 17
    code = k = 0
    for length in range(1, 17):
        count = counts[length - 1]
        if count:
            place[length], smallest[length] = k, code
            code += count
            k += count
            largest[length] = code - 1
        if code >= 1 << length:
            raise _broken("a Huffman table is wrong")
        code <<= 1
    largest[17] = 1 << 30  # past 16 bits: a broken stream ends at once
    return largest, place, smallest, bytes(symbols)


def _colours(comps: list[_Component], jfif: bool, adobe: int) -> None:
    """Refuse a JPEG whose first component isn't its brightness. As libjpeg reads its colours: one
    component is grey; three are YCbCr unless marked RGB (no JFIF marker, and Adobe's transform 0,
    or with neither marker the ids R, G and B); four are CMYK, or YCCK by Adobe's transform."""
    count, ids = len(comps), [each[0] for each in comps]
    if count == 1 or (count == 3 and (jfif or adobe > 0 or (adobe < 0 and ids != [82, 71, 66]))):
        return
    if count == 3:
        kind = "an RGB one"
    elif count == 4:
        kind = "a YCCK one" if adobe > 0 else "a CMYK one"
    else:
        kind = f"one of {count} components"
    raise ValueError(f"only a grey or YCbCr JPEG, as cameras make, not {kind}")


def _first_scan(
    seg: bytes, width: int, height: int, comps: list[_Component], quant: dict[int, int], huff: dict[tuple[int, int], _Table]
) -> tuple[int, int, list[_Part], int]:
    """How to decode the first scan (its header ``seg``): its units across and down, its parts,
    and the brightness's DC step. Checked as libjpeg checks a scan (its components the frame's,
    each once; their tables there; 10 blocks a unit at most), and refused unless the brightness
    is in it, at full resolution."""
    count = seg[0] if seg else 0
    if not 1 <= count <= 4 or len(seg) != 4 + 2 * count:
        raise _broken("a scan header is wrong")
    if (seg[-3], seg[-2], seg[-1]) != (0, 63, 0):  # Ss, Se, Ah and Al: every coefficient at once (G.1.1.1.1 aside)
        raise ValueError("only a baseline JPEG: its first scan is a progressive one's (a band, or a pass, of the coefficients)")
    by_id = {each[0]: each for each in comps}
    luma, most_across, most_down = comps[0][0], max(each[1] for each in comps), max(each[2] for each in comps)
    plan: list[_Part] = []
    seen: set[int] = set()
    for k in range(count):
        cid, dc, ac = seg[1 + 2 * k], seg[2 + 2 * k] >> 4, seg[2 + 2 * k] & 15
        if cid not in by_id or cid in seen:
            raise _broken("a scan of a component its frame hasn't, or of one twice")
        seen.add(cid)
        _, across, down, table = by_id[cid]
        if table not in quant:
            raise _broken(f"no quantisation table {table}")
        if (0, dc) not in huff or (1, ac) not in huff:
            raise _broken("a scan's Huffman table is missing")
        plan.append((cid == luma, across, down, huff[(0, dc)], huff[(1, ac)]))
    if luma not in seen:
        raise ValueError("only a JPEG whose first scan has its brightness")
    if comps[0][1:3] != (most_across, most_down):
        raise ValueError("only a JPEG with its brightness at full resolution: this one's colour is finer")
    step = quant[comps[0][3]]
    if count == 1:  # the brightness alone: one block a unit, row by row over its own (A.2.2)
        _, _, _, dc_table, ac_table = plan[0]
        return -(-width // 8), -(-height // 8), [(True, 1, 1, dc_table, ac_table)], step
    if sum(across * down for _, across, down, _, _ in plan) > 10:  # B.2.3
        raise _broken("more than 10 blocks in a unit")
    return -(-width // (8 * most_across)), -(-height // (8 * most_down)), plan, step


def _segments(data: bytes, start: int) -> list[bytearray]:
    """The entropy-coded data from ``start``, unstuffed (FF 00 is FF) and split at restart
    markers; it ends at any other marker."""
    out, part, i, n = [], bytearray(), start, len(data)
    while i < n:
        byte = data[i]
        if byte != 0xFF:
            part.append(byte)
            i += 1
            continue
        following = data[i + 1] if i + 1 < n else 0xD9
        if following == 0x00:
            part.append(0xFF)
            i += 2
        elif 0xD0 <= following <= 0xD7:
            out.append(part)
            part = bytearray()
            i += 2
        elif following == 0xFF:
            i += 1
        else:
            break
    out.append(part)
    return out


def _decode(
    segments: list[bytearray], width: int, height: int, across: int, down: int, plan: list[_Part], step: int, restart: int
) -> list[int]:
    """The brightness of each 8 x 8 block of the picture, 0 to 255, row by row: the DC values of
    ``across`` x ``down`` units of ``plan``'s blocks in ``segments`` (the data between restart
    markers), each AC run skipped."""
    # Every block takes 2 bits at least (a DC code and an AC one): data too short for the blocks
    # the header says is refused before anything is made for them.
    if 2 * across * down * sum(h * v for _, h, v, _, _ in plan) > 8 * sum(len(each) for each in segments):
        raise _broken("its data ends too soon")
    # Each padded with 64 1s, which no code is (C.2): a code read into them is data ended too soon.
    texts = ["".join(_BITS[byte] for byte in each) + "1" * 64 for each in segments]
    lh, lv = next((h, v) for is_luma, h, v, _, _ in plan if is_luma)
    cols, rows = across * lh, down * lv
    out = [0] * (cols * rows)
    seg_index, bits, p = 0, texts[0], 0
    pred = [0] * len(plan)
    done = 0
    try:
        for my in range(down):
            for mx in range(across):
                if restart and done and done % restart == 0:  # a restart: the next segment, predictions anew
                    seg_index += 1
                    if seg_index == len(texts):
                        raise _broken("a restart marker is missing")
                    bits, p, pred = texts[seg_index], 0, [0] * len(plan)
                done += 1
                for k, (is_luma, h, v, dc_table, ac_table) in enumerate(plan):
                    dc_largest, dc_place, dc_smallest, dc_symbols = dc_table
                    ac_largest, ac_place, ac_smallest, ac_symbols = ac_table
                    for by in range(v):
                        for bx in range(h):
                            # DC: a Huffman code for the size, then that many bits of difference.
                            code = length = 0
                            while True:
                                code = (code << 1) | (bits[p] == "1")
                                p += 1
                                length += 1
                                if code <= dc_largest[length]:
                                    break
                            if length > 16:
                                raise _broken("its data ends too soon" if p > len(bits) - 64 else "a DC code past 16 bits")
                            size = dc_symbols[dc_place[length] + code - dc_smallest[length]]
                            difference = 0
                            if size:
                                difference = int(bits[p:p + size], 2)
                                p += size
                                if difference < (1 << (size - 1)):
                                    difference -= (1 << size) - 1
                            pred[k] += difference
                            if is_luma:
                                value = pred[k] * step / 8 + 128
                                out[(my * lv + by) * cols + mx * lh + bx] = 0 if value < 0 else 255 if value > 255 else int(value)
                            # AC: skipped, run by run, to the block's end.
                            index = 1
                            while index < 64:
                                code = length = 0
                                while True:
                                    code = (code << 1) | (bits[p] == "1")
                                    p += 1
                                    length += 1
                                    if code <= ac_largest[length]:
                                        break
                                if length > 16:
                                    raise _broken("its data ends too soon" if p > len(bits) - 64 else "an AC code past 16 bits")
                                rs = ac_symbols[ac_place[length] + code - ac_smallest[length]]
                                size = rs & 15
                                if size:
                                    index += (rs >> 4) + 1
                                    p += size
                                elif rs == 0xF0:
                                    index += 16
                                else:
                                    break  # the block's end
                            if index > 64:  # a run past the 63rd coefficient: no block has one
                                raise _broken("an AC run past the block's end")
    except IndexError:  # read past the data's end and the 1s padding it
        raise _broken("its data ends too soon") from None
    # The picture's own blocks: the last row and column of units may run past its edge.
    real_cols, real_rows = -(-width // 8), -(-height // 8)
    if (real_cols, real_rows) != (cols, rows):
        out = [out[row * cols + col] for row in range(real_rows) for col in range(real_cols)]
    return out


def _resize(grid: Sequence[Sequence[int]], width: int, height: int, w: int, h: int) -> list[list[int]]:
    """``grid``, the 8 x 8 blocks of a ``width`` x ``height`` picture, averaged to ``w`` x ``h``:
    each block weighted by how many of a cell's pixels it covers (a last, partial block's fewer)."""
    rows, cols = len(grid), len(grid[0]) if grid else 0
    if (cols, rows) == (w, h) and width == 8 * cols and height == 8 * rows:
        return [list(row) for row in grid]
    across, down = _weights(width, cols, w), _weights(height, rows, h)
    wide = [[sum(row[s] * weight for s, weight in cell) for cell in across] for row in grid]
    return [[int(round(sum(wide[s][x] * weight for s, weight in cell))) for x in range(w)] for cell in down]


def _weights(pixels: int, blocks: int, target: int) -> list[list[tuple[int, float]]]:
    """For each of ``target`` cells over ``pixels``, the 8-pixel blocks (``blocks`` of them, the last
    maybe partial) it covers, and each one's share of its pixels: shares adding to 1."""
    scale = pixels / target
    cells = []
    for t in range(target):
        start, end = t * scale, (t + 1) * scale
        cell = []
        for s in range(int(start // 8), min(blocks, math.ceil(end / 8))):
            overlap = min(end, s * 8 + 8, pixels) - max(start, s * 8)
            if overlap > 0:
                cell.append((s, overlap / (end - start)))
        cells.append(cell)
    return cells
