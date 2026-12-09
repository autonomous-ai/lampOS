"""Seal the vetted ARM64 lamp-voice and the holder without local paths or times."""
import argparse
import hashlib
import io
import json
from pathlib import Path
import tarfile

HERE = Path(__file__).resolve().parent


def build(binary, output):
    files = {"holder.py": (HERE / "holder.py").read_bytes(), "lamp-voice": binary.read_bytes()}
    elf = files["lamp-voice"]
    if elf[:6] != b"\x7fELF\x02\x01" or int.from_bytes(elf[18:20], "little") != 183:
        raise ValueError("expected little-endian ARM64 Linux ELF")
    files["pins.json"] = (json.dumps({name: hashlib.sha256(raw).hexdigest()
                                      for name, raw in files.items()}, sort_keys=True) + "\n").encode()
    with output.open("xb") as f, tarfile.open(fileobj=f, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name, raw in sorted(files.items()):
            info = tarfile.TarInfo(name)
            info.size = len(raw)
            info.mode = 0o755 if name == "lamp-voice" else 0o644
            tar.addfile(info, io.BytesIO(raw))
    return hashlib.sha256(output.read_bytes()).hexdigest()


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("binary", type=Path)
    p.add_argument("new_tar", type=Path)
    args = p.parse_args()
    print(build(args.binary, args.new_tar))
