"""Offline signer for one synthetic guest. Never call GitHub or dispatch a workflow."""
import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile
import time

P = runpy.run_path(str(Path(__file__).with_name("lampos-gate-grant.py")))
require = P["require"]
URL = "file:///opt/pai-bench/build/"


def issue(build, key_file, public_file, lamp, sequence, commit, digest):
    require("LAMPOS_UPDATE_KEY" not in os.environ, "remove release credentials from the bench")
    require(sequence > 21525, "use a fresh bench sequence after 21525")
    gate = P["R"]["gate_id"](lamp)
    build = build.resolve(strict=True)
    require(not key_file.resolve(strict=True).is_relative_to(build), "keep the key outside the guest export")
    target = build / P["ASSET"]
    require(not os.path.lexists(target), "grant already present")
    public = public_file.read_bytes().strip()
    raw = base64.b64decode(public, validate=True)
    release = base64.b64decode(P["S"]["TRUST_FILE"].read_bytes().strip(), validate=True)
    require(len(raw) == len(release) == 32 and raw != release, "require a disposable bench key")
    envelope = (build / P["MANIFEST"]).read_bytes()
    require(hashlib.sha256(envelope).hexdigest() == digest, "wrong envelope pin")
    m = P["S"]["verified"](json.loads(envelope), public)
    require(m["sequence"] == sequence and m["commit"] == commit and m["files_url"] == URL
            and m["min_updater"] == 17 and m["rollout_bps"] == 1000, "wrong guest manifest")
    updaters = [f for f in m["files"] if f["name"] == "lamp-update"]
    binary = (build / "lamp-update").read_bytes()
    require(len(updaters) == 1 and binary and len(binary) == updaters[0]["size"]
            and hashlib.sha256(binary).hexdigest() == updaters[0]["sha256"], "wrong staged updater")

    # Check the private half before signing anything, even if given the wrong key file.
    key = key_file.read_text(encoding="ascii")
    derived = subprocess.check_output(["openssl", "pkey", "-inform", "DER", "-pubout", "-outform", "DER"],
                                      input=P["private_der"](key, raw))
    require(derived == bytes.fromhex("302a300506032b6570032100") + raw, "wrong bench private key")
    now = int(time.time())
    fields = dict(channel=m["channel"], sequence=sequence, github_envelope_sha256=digest,
                  cdn_envelope_sha256=digest, audience="gate", gate_ids=[gate], revision=1,
                  not_before=now, expires_at=now + 21600, share_bps=10000)
    grant = P["signed_grant"](fields, public, key)
    with tempfile.TemporaryDirectory(dir=build) as tmp:
        staged = Path(tmp, P["ASSET"])
        staged.write_bytes(grant)
        require((build / P["MANIFEST"]).read_bytes() == envelope, "manifest changed during signing")
        os.link(staged, target)  # Publish complete bytes only. Never replace an existing grant.
    require(target.read_bytes() == grant, "grant readback failed")
    return dict(sequence=sequence, commit=commit, release_sha256=digest, gate_id=gate,
                expires_at=fields["expires_at"], grant_sha256=hashlib.sha256(grant).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--build", type=Path, required=True)
    parser.add_argument("--key-file", type=Path, required=True)
    parser.add_argument("--public-file", type=Path, required=True)
    parser.add_argument("--lamp", required=True)
    parser.add_argument("--sequence", type=int, required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--digest", required=True)
    print(json.dumps(issue(**vars(parser.parse_args())), sort_keys=True))
