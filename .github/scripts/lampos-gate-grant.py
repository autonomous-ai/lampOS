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


def gh(*args):
    return subprocess.check_output(["gh", *args], timeout=60)


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def download(tag, name):
    return gh("release", "download", tag, "--repo", REPO, "--pattern", name, "--output", "-")


def number(value):
    require(re.fullmatch("[1-9][0-9]{0,18}", value), "expected a positive decimal integer")
    return int(value)


def verified_grant(grant, public):
    """The fields of a grant this key signed, or a refusal."""
    raw = base64.b64decode(public.strip(), validate=True)
    envelope = json.loads(grant)
    require(R["encoded"](envelope) == grant and envelope["format"] == R["FORMAT"]
            and envelope["key"] == hashlib.sha256(raw).hexdigest()[:16], "unreadable live grant")
    message = base64.b64decode(envelope["authorization"], validate=True)
    with tempfile.TemporaryDirectory() as tmp:
        data, sig = Path(tmp, "message"), Path(tmp, "signature")
        data.write_bytes(R["DOMAIN"] + message)
        sig.write_bytes(base64.b64decode(envelope["signature"], validate=True))
        subprocess.check_output(["openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER",
                                 "-inkey", "/dev/stdin", "-in", str(data), "-sigfile", str(sig)],
                                input=bytes.fromhex("302a300506032b6570032100") + raw, stderr=subprocess.PIPE)
    return json.loads(message)


PUBLISH = "lampOS — sign and publish the tested lamp-voice artifact"
CACHE = "lampOS — renew the pull requests' ARM64 cache"
FEED = "lampOS — grant the development lamps' feed"


def published(run_id, run):
    """A successful push run, or one whose build is signed and published and whose only other
    jobs left are the pull requests' cache renewal, still running or passed, and the development
    lamps' feed grant, in any state: neither changes what the build is (the renewal can take 20
    minutes), and a feed grant that failed or was cancelled never stops the build's grant."""
    if run["status"] == "completed" and run["conclusion"] == "success":
        return True
    jobs = api(f"actions/runs/{run_id}/jobs?per_page=100")["jobs"]
    cache = [j for j in jobs if j["name"].startswith(CACHE)]
    feed = [j for j in jobs if j["name"].startswith(FEED)]
    rest = [j for j in jobs if j not in cache and j not in feed]
    return (bool(cache or feed)
            and [j["conclusion"] for j in rest if j["name"].startswith(PUBLISH)] == ["success"]
            and all(j["status"] == "completed" and j["conclusion"] in ("success", "skipped") for j in rest)
            and all(j["conclusion"] in (None, "success", "skipped") for j in cache))


def plan(inputs, start, now, public):
    seq = number(inputs["sequence"])
    require(seq > 21525, "21525 and earlier builds are closed")
    end = number(inputs["expires_at"])
    require(start <= now < end <= start + 21600, "expired or oversized Gate window")
    tag = f"lampos-lamp-voice-{seq}"
    run_id = number(inputs["build_run"])
    run = api(f"actions/runs/{run_id}")
    require(run["path"] == ".github/workflows/lampos-arm64.yml" and run["event"] == "push"
            and run["head_branch"] == "main" and run["run_number"] == seq
            and published(run_id, run), "not a successful main ARM64 push")
    release = api(f"releases/tags/{tag}")
    commit = run["head_sha"]
    require(release["tag_name"] == tag and release["target_commitish"] == commit
            and release["prerelease"] and not release["draft"]
            and api(f"commits/{tag}")["sha"] == commit, "wrong pinned build")
    envelope = download(tag, MANIFEST)
    digest = hashlib.sha256(envelope).hexdigest()
    require(digest == inputs["digest"], "wrong envelope digest")
    gate_ids = inputs["gate_ids"].split(",")
    revision = 1
    if any(a["name"] == ASSET for a in release["assets"]):
        # A later revision of the same build's grant: it keeps every lamp the live grant
        # admits, so a lamp mid-switch keeps its admission.
        live = verified_grant(download(tag, ASSET), public)
        require(live["channel"] == "lamp-voice" and live["sequence"] == seq
                and live["github_envelope_sha256"] == live["cdn_envelope_sha256"] == digest
                and live["audience"] == "gate", "live grant is for another build")
        # Or, once the live grant has expired, renews the same lamps: a move that could not
        # finish inside its window needs the same admission again, never a narrower one.
        require(set(live["gate_ids"]) < set(gate_ids)
                or (set(live["gate_ids"]) == set(gate_ids) and now >= live["expires_at"]),
                "a later grant keeps every lamp and adds one, or renews an expired one")
        revision = live["revision"] + 1
    m = S["verified"](json.loads(envelope), public)
    require(m["sequence"] == seq and m["commit"] == commit
            and m["files_url"] == f"https://github.com/{REPO}/releases/download/{tag}/"
            and m["min_updater"] == 17 and m["rollout_bps"] == 1000
            and any(f["name"] == "lamp-update" for f in m["files"]), "wrong signed build policy")
    # No distinct CDN candidate is approved. Only these identical bytes can match either slot.
    fields = dict(channel=m["channel"], sequence=seq, github_envelope_sha256=digest,
                  cdn_envelope_sha256=digest, revision=revision, audience="gate", share_bps=10000,
                  gate_ids=gate_ids, not_before=start, expires_at=end)
    R["payload"](**fields)
    return tag, commit, fields


def private_der(key, public):
    # OpenSSL expects PKCS#8 v1. Ring's v2 adds the public half after the seed.
    der = base64.b64decode("".join(key.split()), validate=True)
    prefix = bytes.fromhex("3051020101300506032b657004220420")
    if der.startswith(prefix):
        require(der[48:] == bytes.fromhex("812100") + public, "wrong embedded public key")
        der = bytes.fromhex("302e020100300506032b657004220420") + der[16:48]
    return der


def sign(key, public, message):
    der = private_der(key, public)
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


def signed_grant(fields, public, key):
    raw = base64.b64decode(public.strip(), validate=True)
    return R["grant"](raw, lambda message: sign(key, raw, message), **fields)


def rename(asset, name):
    gh("api", "-X", "PATCH", f"repos/{REPO}/releases/assets/{asset}", "-f", f"name={name}")


def publish(tag, fields, public, key):
    grant = signed_grant(fields, public, key)
    revision = fields["revision"]
    with tempfile.TemporaryDirectory() as tmp:
        # A first grant goes up under its own name. A later one goes up beside the live one,
        # which is then renamed aside (kept, never deleted) and the new one into its name:
        # lamps find no grant only between the two renames.
        path = Path(tmp, ASSET if revision == 1 else f"lampos-rollout-r{revision}.json")
        path.write_bytes(grant)
        require(int(time.time()) < fields["expires_at"], "expired before upload")
        # No --clobber, delete, retry or fallback to a moving channel.
        gh("release", "upload", tag, str(path), "--repo", REPO)
        if revision > 1:
            assets = {a["name"]: a["id"] for a in api(f"releases/tags/{tag}")["assets"]}
            require(download(tag, path.name) == grant, "uploaded grant differs")
            rename(assets[ASSET], f"lampos-rollout-r{revision - 1}.json")
            rename(assets[path.name], ASSET)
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
        publish(tag, fields, public, key)


if __name__ == "__main__":
    main(sys.argv[1])
