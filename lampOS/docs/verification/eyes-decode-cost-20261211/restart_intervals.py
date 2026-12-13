"""Each camera frame's size, sampling, colours and restart interval (DRI), counted.

    python3 -I restart_intervals.py PATH...

A PATH is a folder (every .jpg under it) or a frames.bin (`u64 at_us`, `u32
length`, a JPEG, repeated). Only each JPEG's header is read, up to its scan:
nothing of the picture. Prints one line per (size, sampling, colours, DRI)
with its count, numbers only. The colours are as libjpeg-turbo reads them
(`default_decompress_parms`) and as `asd::rows::layout` checks them: a JFIF
APP0 is YCbCr; else an Adobe APP14's transform (1 YCbCr, 0 RGB); else the
component IDs (82, 71, 66 RGB, any other YCbCr).
"""
import collections
import os
import struct
import sys


def colours(count, jfif, adobe, ids):
    """The colours libjpeg reads the components as, and why."""
    if count == 1:
        return "grey"
    if count != 3:
        return f"{count} components"
    if jfif:
        return "YCbCr (JFIF)"
    if adobe is not None:
        return f"{'YCbCr' if adobe == 1 else 'RGB' if adobe == 0 else 'not cut'} (Adobe transform {adobe})"
    return f"{'RGB' if ids == (82, 71, 66) else 'YCbCr'} (IDs {ids})"


def header(jpeg):
    """(width, height), the components' sampling factors, their colours and the DRI."""
    at, size, sampling, dri = 2, None, None, 0
    count, ids, jfif, adobe = 0, (), False, None
    while at + 4 <= len(jpeg) and jpeg[at] == 0xFF:
        marker = jpeg[at + 1]
        length = struct.unpack(">H", jpeg[at + 2:at + 4])[0]
        segment = jpeg[at + 4:at + 2 + length]
        if 0xC0 <= marker <= 0xCF and marker not in (0xC4, 0xC8, 0xCC):
            height, width = struct.unpack(">HH", segment[1:5])
            size = (marker - 0xC0, width, height)
            count = segment[5]
            sampling = tuple((segment[7 + 3 * k] >> 4, segment[7 + 3 * k] & 15) for k in range(count))
            ids = tuple(segment[6 + 3 * k] for k in range(count))
        elif marker == 0xE0 and len(segment) >= 14 and segment[:5] == b"JFIF\0":
            jfif = True
        elif marker == 0xEE and len(segment) >= 12 and segment[:5] == b"Adobe":
            adobe = segment[11]
        elif marker == 0xDD:
            dri = struct.unpack(">H", segment[:2])[0]
        elif marker == 0xDA:
            break
        at += 2 + length
    return size, sampling, colours(count, jfif, adobe, ids) if size else None, dri


def jpegs(path):
    if os.path.isdir(path):
        for folder, _, names in os.walk(path):
            for name in sorted(names):
                if name.lower().endswith(".jpg"):
                    with open(os.path.join(folder, name), "rb") as f:
                        yield f.read(4096)
        return
    with open(path, "rb") as f:
        while True:
            head = f.read(12)
            if len(head) < 12:
                return
            _, length = struct.unpack("<QI", head)
            yield f.read(length)


def main(paths):
    for path in paths:
        counts = collections.Counter(header(jpeg) for jpeg in jpegs(path))
        for (size, sampling, colour, dri), n in sorted(counts.items(), key=lambda item: -item[1]):
            name = os.path.basename(path.rstrip("/"))
            if size is None:
                print(f"{name}: {n} frames with no frame header (a broken frame)")
                continue
            sof, width, height = size
            print(f"{name}: {n} frames, SOF{sof} {width}x{height}, sampling {sampling}, {colour}, DRI {dri}")


if __name__ == "__main__":
    main(sys.argv[1:])
