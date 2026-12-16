"""Issue one short Gate lease beside a pinned GitHub build. Never change a feed."""
import base64
from datetime import datetime
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import subprocess
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
R = runpy.run_path(str(HERE / "lampos-rollout.py"))
S = runpy.run_path(str(HERE / "stable-install.py"))
require = R["require"]
REPO = "autonomous-ai/physical-ai"
ASSET = "lampos-rollout.json"
MANIFEST = "lampos-manifest.json"
APPROVAL = "lampos-gate-approval"


def gh(*args):
    return subprocess.check_output(["gh", *args], timeout=60)


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def download(tag, name):
    return gh("release", "download", tag, "--repo", REPO, "--pattern", name, "--output", "-")


def number(value):
    require(re.fullmatch("[1-9][0-9]{0,18}", value), "expected a positive decimal integer")
    return int(value)


def plan(inputs, start, now, public):
    seq = number(inputs["sequence"])
    require(seq > 21525, "21525 and earlier builds are closed")
    end = number(inputs["expires_at"])
    require(start <= now < end <= start + 21600, "expired or oversized Gate window")
    tag = f"lampos-lamp-voice-{seq}"
    run = api(f'actions/runs/{number(inputs["build_run"])}')
    require(run["path"] == ".github/workflows/lampos-arm64.yml" and run["event"] == "push"
            and run["head_branch"] == "main" and run["run_number"] == seq
            and run["conclusion"] == "success", "not a successful main ARM64 push")
    release = api(f"releases/tags/{tag}")
    commit = run["head_sha"]
    require(release["tag_name"] == tag and release["target_commitish"] == commit
            and release["prerelease"] and not release["draft"]
            and api(f"commits/{tag}")["sha"] == commit, "wrong pinned build")
    require(all(a["name"] != ASSET for a in release["assets"]), "grant already exists")
    envelope = download(tag, MANIFEST)
    digest = hashlib.sha256(envelope).hexdigest()
    require(digest == inputs["digest"], "wrong envelope digest")
    m = S["verified"](json.loads(envelope), public)
    require(m["sequence"] == seq and m["commit"] == commit
            and m["files_url"] == f"https://github.com/{REPO}/releases/download/{tag}/"
            and m["min_updater"] == 17 and m["rollout_bps"] == 1000
            and any(f["name"] == "lamp-update" for f in m["files"]), "wrong signed build policy")
    # No distinct CDN candidate is approved. Only these identical bytes can match either slot.
    fields = dict(channel=m["channel"], sequence=seq, github_envelope_sha256=digest,
                  cdn_envelope_sha256=digest, revision=1, audience="gate", share_bps=10000,
                  gate_ids=inputs["gate_ids"].split(","), not_before=start, expires_at=end)
    R["payload"](**fields)
    return tag, commit, fields


def sign(key, public, message):
    # OpenSSL expects PKCS#8 v1. Ring's v2 adds the public half after the seed.
    der = base64.b64decode("".join(key.split()), validate=True)
    prefix = bytes.fromhex("3051020101300506032b657004220420")
    if der.startswith(prefix):
        require(der[48:] == bytes.fromhex("812100") + public, "wrong embedded public key")
        der = bytes.fromhex("302e020100300506032b657004220420") + der[16:48]
    with tempfile.TemporaryDirectory() as tmp:
        data, sig = Path(tmp, "message"), Path(tmp, "signature")
        data.write_bytes(message)
        args = ["openssl", "pkeyutl", "-rawin", "-keyform", "DER", "-inkey", "/dev/stdin",
                "-in", str(data)]
        signature = subprocess.check_output([*args, "-sign"], input=der)
        sig.write_bytes(signature)
        subprocess.check_output([*args, "-verify", "-pubin", "-sigfile", str(sig)],
                                input=bytes.fromhex("302a300506032b6570032100") + public, stderr=subprocess.PIPE)
        return signature


def publish(tag, fields, public, key):
    raw = base64.b64decode(public.strip(), validate=True)
    grant = R["grant"](raw, lambda message: sign(key, raw, message), **fields)
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp, ASSET)
        path.write_bytes(grant)
        require(int(time.time()) < fields["expires_at"], "expired before upload")
        # No --clobber, delete, retry or fallback to a moving channel.
        gh("release", "upload", tag, str(path), "--repo", REPO)
    require(download(tag, ASSET) == grant, "uploaded grant differs")
    print("Verified grant SHA-256", hashlib.sha256(grant).hexdigest())


def main(mode):
    env = os.environ
    key = env.pop("LAMPOS_UPDATE_KEY", "")
    require(mode in ("preview", "publish") and env["GITHUB_EVENT_NAME"] == "workflow_dispatch"
            and env["GITHUB_REPOSITORY"] == REPO and env["GITHUB_REF"] == "refs/heads/main"
            and env["GITHUB_RUN_ATTEMPT"] == "1", "wrong dispatch context")
    run = number(env["GITHUB_RUN_ID"])
    start = datetime.fromisoformat(api(f"actions/runs/{run}")["created_at"].replace("Z", "+00:00"))
    public = S["TRUST_FILE"].read_bytes()
    inputs = json.loads(Path(env["GITHUB_EVENT_PATH"]).read_bytes())["inputs"]
    tag, commit, fields = plan(inputs, int(start.timestamp()), int(time.time()), public)
    print(f"### {tag} at {commit}\n\n```json")
    print(json.dumps(fields, indent=2), "\n```")
    if mode == "publish":
        require(env["LAMPOS_UPDATE_PUBLISH"] == "on" and key, "signing disabled")
        reviews = api(f"actions/runs/{run}/approvals")
        require(any(r["state"] == "approved" and r["user"]["type"] == "User"
                    and type(r["user"]["id"]) is int and r["user"]["id"] != number(env["GITHUB_ACTOR_ID"])
                    and any(e["name"] == APPROVAL for e in r["environments"])
                    for r in reviews), "missing independent Gate approval")
        publish(tag, fields, public, key)


if __name__ == "__main__":
    main(sys.argv[1])
