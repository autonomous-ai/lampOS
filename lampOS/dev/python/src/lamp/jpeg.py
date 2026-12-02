"""A camera frame's brightness without an image library: the lamp's Python has no Pillow or numpy,
and a program deployed on it can bring no compiled ones. In a baseline JPEG each 8x8 block's DC
coefficient is that block's average, so decoding those alone (and skipping the rest) gives a small
grey picture: 40 x 30 for the lamp's 320 x 240 frames. All in memory: nothing is saved or shown.

From a hackathon team's decoder (3 Dec), which matched Pillow within 3 grey levels; about 35 ms
a frame on the lamp.
"""

from __future__ import annotations

import base64
import math
from collections.abc import Sequence

# Each byte's eight bits as text, for reading the entropy-coded data bit by bit.
_BITS = [format(value, "08b") for value in range(256)]
# The start-of-frame markers of every JPEG that isn't baseline (or extended sequential Huffman).
_NOT_BASELINE = frozenset({0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF})


def thumbnail(jpeg: bytes | bytearray | str, w: int = 40, h: int = 30) -> list[list[int]]:
    """A grey picture of a JPEG: ``h`` rows of ``w`` brightness values, 0 (black) to 255, each the
    average of its part of the picture. Pure Python, for the lamp: ``camera/jpeg``'s frames are
    320 x 240 baseline JPEGs, whose 8 x 8 blocks give 40 x 30 values directly; another size is
    averaged to ``w`` x ``h`` from its blocks, so it is as fine as they are, and no finer.

        frame = lamp.latest("camera/jpeg") or next(lamp.listen("camera/jpeg", timeout=3))
        rows = lamp.thumbnail(frame["data"])      # the frame's base64 text, or its bytes
        darkest = min(min(row) for row in rows)

    ValueError for what isn't a baseline JPEG (a progressive one, a broken one)."""
    if isinstance(jpeg, str):
        jpeg = base64.b64decode(jpeg)
    if not all(isinstance(each, int) and not isinstance(each, bool) and each > 0 for each in (w, h)):
        raise ValueError(f"a thumbnail is w x h values, each a whole number above 0, not {w!r} x {h!r}")
    try:
        width, height, values = _blocks(bytes(jpeg))
    except IndexError:
        raise ValueError("a broken JPEG: its data ends too soon") from None
    columns, rows = -(-width // 8), -(-height // 8)
    grid = [values[row * columns:(row + 1) * columns] for row in range(rows)]
    return _resize(grid, width, height, w, h)


def _blocks(data: bytes) -> tuple[int, int, list[int]]:
    """(width, height, values) of a baseline JPEG: its size in pixels, and its brightness, one
    0-255 value per 8 x 8 block of the picture (the last row and column may be partial), row by
    row. ValueError for anything else."""
    if data[:2] != b"\xff\xd8":
        raise ValueError("not a JPEG")
    quant: dict[int, int] = {}
    huff: dict[tuple[int, int], tuple[list[int], list[int], list[int], bytes]] = {}
    comps: list[tuple[int, int, int, int]] = []
    width = height = restart = 0
    i, n = 2, len(data)
    while i + 4 <= n:
        if data[i] != 0xFF:
            raise ValueError("a broken JPEG: lost its markers")
        marker = data[i + 1]
        if marker == 0xFF:
            i += 1
            continue
        if marker == 0xD8 or 0xD0 <= marker <= 0xD7:
            i += 2
            continue
        if marker == 0xD9:
            break
        length = (data[i + 2] << 8) | data[i + 3]
        seg = data[i + 4:i + 2 + length]
        if marker == 0xDB:  # quantisation: only each table's DC step is needed
            j = 0
            while j < len(seg):
                precision, table = seg[j] >> 4, seg[j] & 15
                quant[table] = seg[j + 1] if precision == 0 else (seg[j + 1] << 8) | seg[j + 2]
                j += 65 if precision == 0 else 129
        elif marker in (0xC0, 0xC1):
            height, width = (seg[1] << 8) | seg[2], (seg[3] << 8) | seg[4]
            comps = [(seg[6 + 3 * k], seg[7 + 3 * k] >> 4, seg[7 + 3 * k] & 15, seg[8 + 3 * k]) for k in range(seg[5])]
        elif marker in _NOT_BASELINE:
            raise ValueError("only a baseline JPEG: this one is progressive, lossless or arithmetic-coded")
        elif marker == 0xC4:
            j = 0
            while j < len(seg):
                kind, table = seg[j] >> 4, seg[j] & 15
                counts = seg[j + 1:j + 17]
                total = sum(counts)
                huff[(kind, table)] = _huffman(counts, seg[j + 17:j + 17 + total])
                j += 17 + total
        elif marker == 0xDD:
            restart = (seg[0] << 8) | seg[1]
        elif marker == 0xDA:
            scan = [(seg[1 + 2 * k], seg[2 + 2 * k] >> 4, seg[2 + 2 * k] & 15) for k in range(seg[0])]
            return _decode(_segments(data, i + 2 + length), width, height, comps, scan, quant, huff, restart)
        i += 2 + length
    raise ValueError("a JPEG with no picture in it")


def _huffman(counts: bytes, symbols: bytes) -> tuple[list[int], list[int], list[int], bytes]:
    """A canonical Huffman table as the JPEG standard decodes it (F.2.2.3): the largest code, the
    first symbol's place and the smallest code of each length, 1 to 16."""
    largest, place, smallest = [-1] * 18, [0] * 17, [0] * 17
    code = k = 0
    for length in range(1, 17):
        count = counts[length - 1]
        if count:
            place[length], smallest[length] = k, code
            code += count
            k += count
            largest[length] = code - 1
        code <<= 1
    largest[17] = 1 << 30  # past 16 bits: a broken stream ends at once
    return largest, place, smallest, bytes(symbols)


def _segments(data: bytes, start: int) -> list[str]:
    """The entropy-coded data from ``start``, unstuffed (FF 00 is FF) and split at restart
    markers, as text of 0s and 1s, each padded with 1s; it ends at any other marker."""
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
    return ["".join(_BITS[byte] for byte in each) + "1" * 64 for each in out]


def _decode(
    segments: list[str],
    width: int,
    height: int,
    comps: list[tuple[int, int, int, int]],
    scan: list[tuple[int, int, int]],
    quant: dict[int, int],
    huff: dict[tuple[int, int], tuple[list[int], list[int], list[int], bytes]],
    restart: int,
) -> tuple[int, int, list[int]]:
    if not comps or len(scan) != len(comps):
        raise ValueError("only a JPEG of one interleaved baseline scan")
    hmax, vmax = max(c[1] for c in comps), max(c[2] for c in comps)
    mcux, mcuy = -(-width // (8 * hmax)), -(-height // (8 * vmax))
    by_id = {c[0]: c for c in comps}
    luma = comps[0][0]
    lh, lv = by_id[luma][1], by_id[luma][2]
    cols, rows = mcux * lh, mcuy * lv
    out = [0] * (cols * rows)
    step = quant[by_id[luma][3]]
    plan = []  # each scan component: whether it is the brightness, its blocks and its tables
    for cid, dc, ac in scan:
        _, h, v, _ = by_id[cid]
        plan.append((cid == luma, h, v, huff[(0, dc)], huff[(1, ac)]))
    seg_index, bits, p = 0, segments[0], 0
    pred = [0] * len(plan)
    done = 0
    for my in range(mcuy):
        for mx in range(mcux):
            if restart and done and done % restart == 0:  # a restart: the next segment, predictions anew
                seg_index += 1
                bits, p, pred = segments[seg_index], 0, [0] * len(plan)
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
                            raise ValueError("a broken JPEG: a DC code past 16 bits")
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
                                raise ValueError("a broken JPEG: an AC code past 16 bits")
                            rs = ac_symbols[ac_place[length] + code - ac_smallest[length]]
                            size = rs & 15
                            if size:
                                index += (rs >> 4) + 1
                                p += size
                            elif rs == 0xF0:
                                index += 16
                            else:
                                break  # the block's end
    # The picture's own blocks: the last row and column of MCUs may run past its edge.
    real_cols, real_rows = -(-width // 8), -(-height // 8)
    if (real_cols, real_rows) != (cols, rows):
        out = [out[row * cols + col] for row in range(real_rows) for col in range(real_cols)]
    return width, height, out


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
