"""Run the real first switch inside a disposable, offline S1–S7 systemd VM."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path("/opt/pai-bench")
BUILD = ROOT / "build"
CHANNEL = BUILD.as_uri() + "/"
UPDATER = Path("/opt/lampOS/update/current/lamp-update")
RECORDS = Path("/var/lib/lampos-update")
ENV = "lampos-manifest.json"
GRANT = "lampos-rollout.json"
MARKER = Path("/run/pai-guest-rollback")
LEGS = tuple("S" + str(i) for i in range(1, 8))


class UntrustedScheduleClock(ValueError):
    """The reminder fixture cannot run on this guest clock."""


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def read(path):
    return json.loads(path.read_bytes())


def digest(path):
    return sha(path.read_bytes())


def synthetic():
    require(sys.platform == "linux" and os.uname().machine == "aarch64"
            and os.getuid() == 0 and MARKER.read_text().strip() == "synthetic stores only",
            "requires a disposable synthetic ARM64 guest")
    subprocess.run(["systemd-detect-virt", "--vm", "--quiet"], check=True)
    host = Path("/etc/hostname").read_text().strip()
    require(re.fullmatch(r"lamp-[0-9a-f]{4}", host) and host == os.uname().nodename,
            "set the synthetic guest hostname before the climb")
    return host


def public_key(path):
    key = base64.b64decode(path.read_bytes().strip(), validate=True)
    require(len(key) == 32, "expected a bench Ed25519 public key")
    return key


def candidate(folder, pin):
    # The offline signer and S3 clone both use the same independently pinned input.
    data = (folder / ENV).read_bytes()
    require(sha(data) == pin, "wrong bench envelope")
    envelope = json.loads(data)
    manifest = json.loads(base64.b64decode(envelope["manifest"], validate=True))
    seq = manifest["sequence"]
    require(type(seq) is int and seq > 21525 and manifest["channel"] == "lamp-voice"
            and manifest["files_url"] == CHANNEL and re.fullmatch("[0-9a-f]{40}", manifest["commit"]),
            "expected a fresh bench build")
    return manifest


def inputs(pin):
    host = synthetic()
    manifest = candidate(BUILD, pin)
    key = public_key(Path("/etc/lampOS/update/key.pub"))
    require(read(BUILD / ENV)["key"] == sha(key)[:16], "wrong bench key id")
    return manifest, host


def check_scope(manifest, host, pin):
    # Always give production admission the first say, including negative drills.
    # Never follow a surprising acceptance with a switch for a wider audience.
    grant = read(BUILD / GRANT)
    require(grant["key"] == read(BUILD / ENV)["key"], "wrong grant signer")
    auth = json.loads(base64.b64decode(grant["authorization"], validate=True))
    require(auth["audience"] == "gate" and auth["gate_ids"] == [sha(b"lampos-rollout/1\0" + host.encode())]
            and auth["sequence"] == manifest["sequence"] and auth["github_envelope_sha256"] == pin
            and auth["cdn_envelope_sha256"] == pin, "wrong synthetic gate or release")


def retired_moves(data):
    return (data.get("version") == 2 and not data.get("legacy_parents")
            and data.get("moves") == dict(absent=[], aliases={}, parents={}, links=dict(entries=[])))


def outcome(name, pin):
    record = read(RECORDS / name)
    require(sha(record["release"].encode()) == pin
            and not os.path.lexists(RECORDS / "migration-active.json")
            and not os.path.lexists("/etc/systemd/system/.lampos-rename-fence"),
            "wrong or unfinished production migration")
    return record["old"]["installed"]


def committed(manifest, pin):
    prior = outcome("migration-kept.json", pin)
    state = read(RECORDS / "state.json")
    installed = state["installed"]
    receipt = read(RECORDS / "rename-data.json")
    require(state["previous"] == prior and installed == {k: manifest[k] for k in ("sequence", "commit")}
            and receipt.get("version") == 2 and isinstance(receipt.get("moves"), dict)
            and receipt["phase"] == "Committed" and receipt["sequence"] == installed["sequence"]
            and Path("/etc/systemd/system/pai.target").is_file(),
            "first switch not committed")
    return prior


def restore(pin):
    # S6 must also work with the release disk detached and the lease expired.
    synthetic()
    require(re.fullmatch("[0-9a-f]{64}", pin), "invalid release digest")
    subprocess.run([str(UPDATER), "migrate-back", "--release-sha256", pin], check=True)
    old = outcome("migration-reversed.json", pin)
    require(read(RECORDS / "state.json")["installed"] == old
            and Path("/etc/systemd/system/lampos.target").is_file(),
            "legacy product not restored")
    print(json.dumps(dict(leg="S6", restored=old["sequence"], envelope_sha256=pin)))


def switch(pin, manifest, host, expected=None):
    # These local checks catch staging mistakes. Only the installed updater
    # verifies signatures, lease, confirmed self and eligibility under its lock.
    state = RECORDS / "state.json"
    before = digest(state)
    current = read(state)
    prior = current["installed"]
    # The cut runner reserves stdout for one machine-readable receipt.
    options = {}
    if expected is not None:
        require(current == expected, "restored state changed before retry")
        options["stdout"] = sys.stderr
    args = ["--channel-url", CHANNEL, "--release-sha256", pin]
    subprocess.run([str(UPDATER), "migration-check", *args], check=True, **options)
    require(digest(state) == before, "installed state changed during admission")
    check_scope(manifest, host, pin)
    subprocess.run([str(UPDATER), "migrate", *args], check=True, **options)
    require(committed(manifest, pin) == prior, "unexpected migration baseline")
    return prior


def migrate(leg, pin):
    manifest, host = inputs(pin)
    prior = switch(pin, manifest, host)
    print(json.dumps(dict(leg=leg, baseline=prior["sequence"], sequence=manifest["sequence"],
                          envelope_sha256=pin, phase="Committed")))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("leg", choices=(*LEGS, "S6-back"))
    parser.add_argument("--channel-url", choices=[CHANNEL], default=CHANNEL)
    parser.add_argument("--release-sha256", required=True)
    args = parser.parse_args()
    try:
        if args.leg == "S6-back":
            restore(args.release_sha256)
        else:
            migrate(args.leg, args.release_sha256)
    except subprocess.CalledProcessError as error:
        sys.exit(error.returncode if error.returncode > 0 else 1)
    except (OSError, ValueError, KeyError, TypeError) as error:
        sys.exit(str(error))
