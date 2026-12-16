"""Verify the native simulator downloads as a set, without executing any archive."""

import hashlib
import sys
import tarfile
from pathlib import Path

PROGRAMS = """pai-sim pai-body pai-control pai-bridge pai-skills pai-actions pai-phonon
pai-ears pai-name pai-tasks pai-schedule pai-expression pai-controls lamp-forwarder""".split()


def check(folder, part, required, commit=None):
    path = folder / f"lamp-sim-{part}.tar.gz"
    with path.open("rb") as stream:
        digest = hashlib.file_digest(stream, "sha256").hexdigest()
    if Path(f"{path}.sha256").read_text().strip() != f"{digest}  {path.name}":
        raise ValueError(f"wrong digest or filename for {path.name}")
    with tarfile.open(path, "r:gz") as archive:
        for name in required:
            entry = archive.getmember(name)
            if not entry.isfile() or not entry.size or ("/" not in name and not entry.mode & 0o111):
                raise ValueError(f"invalid {name} in {path.name}")
        if commit:
            root = f"lamp-sim-{part}/"
            if archive.extractfile(root + "COMMIT").read().decode().strip() != commit:
                raise ValueError(f"wrong commit in {path.name}")
            for program in PROGRAMS:
                member = archive.getmember(root + program)
                if not member.isfile() or not member.size or not member.mode & 0o111:
                    raise ValueError(f"missing executable {program} in {path.name}")
            if not any(m.name.startswith(root + "builtin-skills/") and m.name.endswith("/skill.toml")
                       for m in archive.getmembers()):
                raise ValueError(f"missing built-in skills in {path.name}")
    print(digest, path.name)


def verify(folder, platform, commit):
    if platform not in ("linux-x64", "macos-arm64"):
        raise ValueError(platform)
    check(folder, platform, [f"lamp-sim-{platform}/agent/sdk/python/src/pai/__init__.py"], commit)
    check(folder, "voice-" + platform, ["pai-voice", "pai-same-voice"])
    check(folder, "full-" + platform, ["pai-memory", "pai-policy"])
    if platform == "linux-x64":
        check(folder, "mujoco", ["world/mujoco_body.py", "lamp/build/lamp.xml"])


if __name__ == "__main__":
    verify(Path(sys.argv[1]), sys.argv[2], sys.argv[3])
