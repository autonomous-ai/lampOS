"""Each camera frame's size, sampling and restart interval (DRI), counted.

    python3 -I restart_intervals.py PATH...

A PATH is a folder (every .jpg under it) or a frames.bin (`u64 at_us`, `u32
length`, a JPEG, repeated). Only each JPEG's header is read, up to its scan:
nothing of the picture. Prints one line per (size, sampling, DRI) with its
count, numbers only.
"""
import collections
import os
import struct
import sys


def header(jpeg):
    """(width, height), the components' sampling factors and the DRI."""
    at, size, sampling, dri = 2, None, None, 0
    while at + 4 <= len(jpeg) and jpeg[at] == 0xFF:
        marker = jpeg[at + 1]
        length = struct.unpack(">H", jpeg[at + 2:at + 4])[0]
        segment = jpeg[at + 4:at + 2 + length]
        if 0xC0 <= marker <= 0xCF and marker not in (0xC4, 0xC8, 0xCC):
            height, width = struct.unpack(">HH", segment[1:5])
            size = (marker - 0xC0, width, height)
            sampling = tuple((segment[7 + 3 * k] >> 4, segment[7 + 3 * k] & 15) for k in range(segment[5]))
        elif marker == 0xDD:
            dri = struct.unpack(">H", segment[:2])[0]
        elif marker == 0xDA:
            break
        at += 2 + length
    return size, sampling, dri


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
        for (size, sampling, dri), n in sorted(counts.items(), key=lambda item: -item[1]):
            name = os.path.basename(path.rstrip("/"))
            if size is None:
                print(f"{name}: {n} frames with no frame header (a broken frame)")
                continue
            sof, width, height = size
            print(f"{name}: {n} frames, SOF{sof} {width}x{height}, sampling {sampling}, DRI {dri}")


if __name__ == "__main__":
    main(sys.argv[1:])
