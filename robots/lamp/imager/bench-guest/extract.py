"""Extract the pinned Orange Pi 4 Pro partition into a disposable virtio disk."""
import argparse
import hashlib
import os
from pathlib import Path
import struct
import subprocess
import tempfile

IMAGE_SHA256 = "5d64441d94bc6e2cb6e7adebc893abada54665e06aa8d6b3d790b817909301ad"
DISK_BYTES = 32 << 30


def sha256(stream):
    digest = hashlib.sha256()
    for block in iter(lambda: stream.read(1 << 20), b""):
        digest.update(block)
    return digest.hexdigest()


def partition(stream, output):
    sector = stream.read(512)
    if sector[510:] != b"\x55\xaa" or sector[450] != 0x83 or any(sector[462:510]):
        raise ValueError("expected one Linux partition in the MBR")
    start, count = struct.unpack_from("<II", sector, 454)
    if not 0 < start <= 131072 or not 4 <= count <= DISK_BYTES // 512:
        raise ValueError("invalid root extent")
    stream.read((start - 1) * 512)
    header = stream.read(2048)
    if header[1080:1082] != b"\x53\xef" or len(header) != 2048:
        raise ValueError("missing ext superblock")
    output.write(header)
    remaining = count * 512 - len(header)
    while remaining:
        block = stream.read(min(1 << 20, remaining))
        if not block:
            raise ValueError("short partition")
        if block.count(0) == len(block):
            output.seek(len(block), os.SEEK_CUR)
        else:
            output.write(block)
        remaining -= len(block)
    output.truncate(DISK_BYTES)
    # Consume alignment padding and require xz to verify the complete stream.
    while stream.read(1 << 20):
        pass


def extract(image, destination):
    with image.open("rb") as src:
        if sha256(src) != IMAGE_SHA256:
            raise ValueError("wrong lamp-v2-image-20876 digest")
        src.seek(0)
        with tempfile.TemporaryDirectory(dir=destination.parent) as work:
            disk = Path(work) / "root.raw"
            with disk.open("xb") as out, subprocess.Popen(
                ["xz", "-dc"], stdin=src, stdout=subprocess.PIPE
            ) as xz:
                partition(xz.stdout, out)
                if xz.wait():
                    raise ValueError("invalid compressed image")
            os.link(disk, destination)  # Never replace another bench's disk.


if __name__ == "__main__":
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("image", type=Path)
    parser.add_argument("destination", type=Path)
    args = parser.parse_args()
    extract(args.image, args.destination)
