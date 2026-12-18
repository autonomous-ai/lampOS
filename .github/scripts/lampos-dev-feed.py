"""Keep the development lamps' feed granted: the rolling lamp-voice release's
newest signed build, for the lamps named in LAMPOS_DEV_LAMPS. Writes only
the grant on that rolling release; never a manifest, a pinned build or stable."""
import hashlib
import json
import os
from pathlib import Path
import re
import runpy
import sys
import tempfile
import time

HERE = Path(__file__).resolve().parent
G = runpy.run_path(str(HERE / "lampos-gate-grant.py"))
R, S, require = G["R"], G["S"], G["require"]
REPO, ASSET, MANIFEST = G["REPO"], G["ASSET"], G["MANIFEST"]
HEAD = "lampos-lamp-voice"
WINDOW = 21600
# The hourly run renews the live grant once this little of it is left.
RENEW = 5400
# Earlier grants kept on the rolling release, newest first; older ones are deleted.
KEEP = 4
KEPT = re.compile(r"lampos-rollout-([1-9][0-9]*)-r([1-9][0-9]*)\.json\Z")


def gh(*args):
    return G["gh"](*args)


def api(path):
    return json.loads(gh("api", f"repos/{REPO}/{path}"))


def download(tag, name):
    return gh("release", "download", tag, "--repo", REPO, "--pattern", name, "--output", "-")


def lamps(value):
    hosts = sorted({h.strip() for h in value.split(",") if h.strip()})
    require(1 <= len(hosts) <= 32, "LAMPOS_DEV_LAMPS names 1 to 32 lamps")
    return [R["gate_id"](h) for h in hosts]


def newest(public):
    """The rolling release's head, verified as a pinned, published main build."""
    envelope = download(HEAD, MANIFEST)
    m = S["verified"](json.loads(envelope), public)
    seq, commit = m["sequence"], m["commit"]
    require(type(seq) is int and seq > 21525, "21525 and earlier builds are closed")
    tag = f"lampos-lamp-voice-{seq}"
    require(download(tag, MANIFEST) == envelope, "the feed's head is not its pinned build's manifest")
    release = api(f"releases/tags/{tag}")
    require(release["tag_name"] == tag and release["target_commitish"] == commit
            and release["prerelease"] and not release["draft"]
            and api(f"commits/{tag}")["sha"] == commit, "wrong pinned build")
    runs = [r for r in api(f"actions/workflows/lampos-arm64.yml/runs?event=push&branch=main&head_sha={commit}&per_page=20")["workflow_runs"]
            if r["run_number"] == seq]
    require(len(runs) == 1, "no single main push for this build")
    run = runs[0]
    require(run["path"] == ".github/workflows/lampos-arm64.yml" and run["event"] == "push"
            and run["head_branch"] == "main" and run["head_sha"] == commit
            and G["published"](run["id"], run), "not a successful main ARM64 push")
    require(m["channel"] == "lamp-voice"
            and m["files_url"] == f"https://github.com/{REPO}/releases/download/{tag}/"
            and m["min_updater"] == 17 and m["rollout_bps"] == 1000
            and any(f["name"] == "lamp-update" for f in m["files"]), "wrong signed build policy")
    return seq, hashlib.sha256(envelope).hexdigest()


def plan(gate_ids, now, public):
    """The grant to sign, or None when the live one already covers these lamps for long enough."""
    seq, digest = newest(public)
    release = api(f"releases/tags/{HEAD}")
    names = {a["name"] for a in release["assets"]}
    # The live grant; with none in place (a run cut between its renames), the
    # newest one kept, so the revision still only goes up.
    kept = sorted(((int(m[1]), int(m[2]), a["name"]) for a in release["assets"]
                   if (m := KEPT.fullmatch(a["name"]))), reverse=True)
    source = ASSET if ASSET in names else kept[0][2] if kept else None
    revision = 1
    if source:
        live = G["verified_grant"](download(HEAD, source), public)
        require(live["channel"] == "lamp-voice" and live["audience"] == "gate", "live feed grant is not a Gate grant")
        if live["sequence"] == seq and live["github_envelope_sha256"] == live["cdn_envelope_sha256"] == digest:
            # Never narrows: a lamp mid-switch keeps its admission. A lamp leaves
            # the feed by its own drop-in, not by this list.
            require(set(live["gate_ids"]) <= set(gate_ids), "a later feed grant keeps every lamp")
            if source == ASSET and set(live["gate_ids"]) == set(gate_ids) and live["expires_at"] - now > RENEW:
                return seq, None
            revision = live["revision"] + 1
        else:
            require(live["sequence"] < seq, "live feed grant is for a newer build")
    fields = dict(channel="lamp-voice", sequence=seq, github_envelope_sha256=digest,
                  cdn_envelope_sha256=digest, revision=revision, audience="gate", share_bps=10000,
                  gate_ids=gate_ids, not_before=now, expires_at=now + WINDOW)
    R["payload"](**fields)
    return seq, fields


def rename(asset, name):
    gh("api", "-X", "PATCH", f"repos/{REPO}/releases/assets/{asset}", "-f", f"name={name}")


def publish(fields, public, key):
    grant = G["signed_grant"](fields, public, key)
    name = f"lampos-rollout-{fields['sequence']}-r{fields['revision']}.json"
    left = {a["name"]: a["id"] for a in api(f"releases/tags/{HEAD}")["assets"]}.get(name)
    if left:
        # Left by a run cut after its upload, never put in place: this build's
        # grant, deleted and uploaded again (no --clobber).
        old = G["verified_grant"](download(HEAD, name), public)
        require(old["sequence"] == fields["sequence"] and old["revision"] == fields["revision"]
                and old["github_envelope_sha256"] == fields["github_envelope_sha256"], "an unexpected grant holds the name")
        gh("api", "-X", "DELETE", f"repos/{REPO}/releases/assets/{left}")
    with tempfile.TemporaryDirectory() as tmp:
        path = Path(tmp, name)
        path.write_bytes(grant)
        require(int(time.time()) < fields["expires_at"], "expired before upload")
        gh("release", "upload", HEAD, str(path), "--repo", REPO)
    require(download(HEAD, name) == grant, "uploaded grant differs")
    assets = {a["name"]: a["id"] for a in api(f"releases/tags/{HEAD}")["assets"]}
    if ASSET in assets:
        # The live grant is renamed aside under its own build and revision, then
        # the new one into its name: lamps find no grant only between the two.
        old = G["verified_grant"](download(HEAD, ASSET), public)
        rename(assets[ASSET], f"lampos-rollout-{old['sequence']}-r{old['revision']}.json")
    rename(assets[name], ASSET)
    require(download(HEAD, ASSET) == grant, "uploaded grant differs")
    print("Verified feed grant SHA-256", hashlib.sha256(grant).hexdigest())
    # Earlier grants have expired or name another build; keep the newest few.
    kept = sorted(((int(m[1]), int(m[2]), a["id"]) for a in api(f"releases/tags/{HEAD}")["assets"]
                   if (m := KEPT.fullmatch(a["name"]))), reverse=True)
    for _, _, asset in kept[KEEP:]:
        gh("api", "-X", "DELETE", f"repos/{REPO}/releases/assets/{asset}")


def main(mode):
    env = os.environ
    key = env.pop("LAMPOS_UPDATE_KEY", "")
    require(mode in ("preview", "publish") and env["GITHUB_EVENT_NAME"] in ("push", "schedule", "workflow_dispatch")
            and env["GITHUB_REPOSITORY"] == REPO and env["GITHUB_REF"] == "refs/heads/main", "wrong context")
    if not env.get("LAMPOS_DEV_LAMPS", "").strip():
        print("No development lamps named: nothing granted.")
        return
    public = S["TRUST_FILE"].read_bytes()
    seq, fields = plan(lamps(env["LAMPOS_DEV_LAMPS"]), int(time.time()), public)
    if fields is None:
        print(f"lampos-lamp-voice-{seq}: the live feed grant covers these lamps for over {RENEW // 60} min.")
        return
    print(f"### Feed grant for lampos-lamp-voice-{seq}\n\n```json")
    print(json.dumps(fields, indent=2), "\n```")
    if mode == "publish":
        require(env["LAMPOS_UPDATE_PUBLISH"] == "on" and key, "signing disabled")
        publish(fields, public, key)


if __name__ == "__main__":
    main(sys.argv[1])
