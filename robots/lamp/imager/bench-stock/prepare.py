"""Prepare only public, signed stock inputs for a disposable image builder."""
import argparse
import hashlib
import json
from pathlib import Path
import runpy
import shutil

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[3]
STABLE = runpy.run_path(str(REPO / ".github/scripts/stable-install.py"))
PINS = {
    21233: "257119e9a4bbb1a9ca087a546d199952a85ca63e42e2005d16f5446731f45821",
    21434: "89c22ec7f8b1ce512bf290eee2ed2fd594b7f7339b97abfe2a7469cc84176066",
}


def sha(data):
    return hashlib.sha256(data).hexdigest()


def prepare(sequence, release, output):
    public = STABLE["TRUST_FILE"].read_bytes()
    envelope = (release / "lampos-manifest.json").read_bytes()
    if sha(envelope) != PINS[sequence]:
        raise ValueError("wrong stock envelope")
    manifest = STABLE["verified"](json.loads(envelope), public)
    if manifest["sequence"] != sequence:
        raise ValueError("wrong sequence")
    updater, = [f for f in manifest["files"] if f["name"] == "lamp-update"]
    binary = (release / "lamp-update").read_bytes()
    if len(binary) != updater["size"] or sha(binary) != updater["sha256"]:
        raise ValueError("wrong updater")
    skills, = [f for f in manifest["files"] if f["name"] == "lamp-product-skills"]
    bundle = (release / "lamp-product-skills").read_bytes()
    if len(bundle) != skills["size"] or sha(bundle) != skills["sha256"]:
        raise ValueError("wrong skills")
    output.mkdir(mode=0o700)
    (output / "lamp-product-skills").write_bytes(bundle)
    shutil.copyfile(REPO / "os/crates/memory/src/days.sql", output / "days.sql")
    shutil.copyfile(HERE / "observe.py", output / "observe.py")
    (output / "key.pub").write_bytes(public)
    (output / "lampos-manifest.json").write_bytes(envelope)
    (output / "lamp-update").write_bytes(binary)
    (output / "identity").write_text(f"{sequence} {manifest['commit']} {sha(binary)}\n")
    shutil.copyfile(HERE / "install.sh", output / "install.sh")
    sums = [f"{sha(p.read_bytes())}  {p.name}\n" for p in sorted(output.iterdir())]
    (output / "stock.sha256").write_text("".join(sums))


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("sequence", type=int, choices=PINS)
    cli.add_argument("release", type=Path)
    cli.add_argument("output", type=Path)
    args = cli.parse_args()
    prepare(args.sequence, args.release, args.output)
