"""Seal the repaired paired driver with the verified 98c9a04d executable."""
import argparse
import hashlib
import io
from pathlib import Path
import tarfile


BINARY_SHA = "7a262230dddb233366306bb46791cae81793c1dbc574076e87281f8a96c93c68"
WRAPPER_SHA = "e86e2fee1a25ff8577b989aea5cfa050f118a8b10682d33ad8fe9c5099cdec18"
HERE = Path(__file__).resolve().parent


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def build(binary, output):
    items = {"lamp-voice": binary.read_bytes(), "http-tail-probe.sh": (HERE / "http-tail-probe.sh").read_bytes(),
             "http-tail-report.py": (HERE / "http-tail-report.py").read_bytes()}
    if digest(items["lamp-voice"]) != BINARY_SHA or digest(items["http-tail-probe.sh"]) != WRAPPER_SHA:
        raise ValueError("input differs from the cleared binary or shell wrapper")
    items["SHA256SUMS"] = "".join(f"{digest(data)}  {name}\n" for name, data in items.items()).encode()
    with output.open("xb") as f, tarfile.open(fileobj=f, mode="w", format=tarfile.USTAR_FORMAT) as archive:
        for name, data in sorted(items.items()):
            member = tarfile.TarInfo(name)
            member.mode = 0o755 if name in {"lamp-voice", "http-tail-probe.sh"} else 0o644
            member.size = len(data)
            archive.addfile(member, io.BytesIO(data))
    print(digest(output.read_bytes()))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("verified_arm64_lamp_voice", type=Path)
    parser.add_argument("new_tar", type=Path)
    args = parser.parse_args()
    build(args.verified_arm64_lamp_voice, args.new_tar)
