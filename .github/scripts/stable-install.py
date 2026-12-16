"""Report installed file drift without checking out or executing a PR."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile


def run(*args, data=None):
    return subprocess.check_output(args, input=data, timeout=100)


# Loaded from the trusted default branch before entering any temporary Git
# repository. Never accept a key from the release or the PR merge tree.
TRUST_FILE = Path(__file__).resolve().parents[2] / "os/crates/update/stable-update.pub"


def verified(envelope, public):
    key = base64.b64decode(public.strip(), validate=True)
    if (len(key) != 32 or envelope["format"] != "lampos-update/1"
            or hashlib.sha256(key).hexdigest()[:16] != envelope["key"]):
        raise ValueError("Unexpected stable signing identity")
    payload = base64.b64decode(envelope["manifest"], validate=True)
    with tempfile.TemporaryDirectory() as tmp:
        message, sig = Path(tmp, "manifest"), Path(tmp, "signature")
        message.write_bytes(payload)
        sig.write_bytes(base64.b64decode(envelope["signature"], validate=True))
        # RFC 8410 Ed25519 SubjectPublicKeyInfo. Only the verification key enters stdin.
        run("openssl", "pkeyutl", "-verify", "-rawin", "-pubin", "-keyform", "DER",
            "-inkey", "/dev/stdin", "-in", message, "-sigfile", sig,
            data=bytes.fromhex("302a300506032b6570032100") + key)
    m = json.loads(payload)
    if (m["channel"] != "lamp-voice" or not re.fullmatch("[0-9a-f]{40}", m["commit"])
            or type(m["sequence"]) is not int or not m["units"] or not m["settings"]):
        raise ValueError("Invalid stable manifest")
    return m


RESET = "crates/setup/fixtures/reset-plan-product.json"
PRODUCT = "deploy/product/"


def signed_files(m, baseline=()):
    # publish.rs escapes @ templates. install.rs embeds settings by basename
    # except tmpfiles, the Store verification file and setup's reset plan.
    for row in m["units"]:
        unit = row["unit"].replace(".template.service", "@.service")
        yield f"deploy/{row['lamp']}/{unit}", row["sha256"]
    for row in m["settings"]:
        dest = row["path"]
        if dest in ("/etc/tmpfiles.d/lampos.conf", "/etc/tmpfiles.d/pai.conf"):
            # install.rs can embed pai.conf while retaining the old destination.
            # Resolve only against the signed commit, never the PR's files.
            name = Path(dest).name
            if name == "lampos.conf" and PRODUCT + name not in baseline and PRODUCT + "pai.conf" in baseline:
                name = "pai.conf"
        elif dest == "/var/lib/pai/skills/store-key.pub":
            # install.rs keeps STORE_KEY_SOURCE unchanged across both layouts.
            name = "settings/var/lib/lampOS/skills/store-key.pub"
        else:
            name = "settings/" + (dest[1:] if dest.startswith("/var/") else Path(dest).name)
        yield PRODUCT + name, row["sha256"]
    if m.get("reset_plan"):
        yield RESET, m["reset_plan"]["sha256"]


def source_root(commit):
    # The stable commit can predate the top-level folder rename.
    roots = run("git", "ls-tree", "--name-only", commit).decode().splitlines()
    return "os" if "os" in roots else "lampOS"


def inventory(commit):
    root = source_root(commit)
    raw = run("git", "ls-tree", "-rz", f"{commit}:{root}", "--", "deploy", RESET)
    files = {}
    for line in raw.split(b"\0"):
        if not line:
            continue
        meta, path = line.decode().split("\t", 1)
        mode, kind, oid = meta.split()
        if (path == RESET or path.startswith(PRODUCT + "settings/") or
                path.endswith((".service", ".socket", ".timer", ".path", ".slice", ".target", ".conf", ".mount"))):
            if kind != "blob" or mode not in ("100644", "100755"):
                raise ValueError("Unexpected non-file in deploy inventory")
            files[path] = oid
    if not files:
        raise ValueError("No install sources found")
    return files


def hashes(ids):
    # Read the trusted baseline once. Matching Git object IDs mean identical bytes.
    ids = sorted(set(ids))
    request = "".join(oid + "\n" for oid in ids).encode()
    raw = run("git", "cat-file", "--batch", data=request)
    result = {}
    for oid in ids:
        header, _, raw = raw.partition(b"\n")
        actual, kind, size = header.decode().split()
        if actual != oid or kind != "blob":
            raise ValueError("Invalid install source")
        result[oid] = hashlib.sha256(raw[:int(size)]).hexdigest()
        raw = raw[int(size) + 1:]
    return result


def report(m, before, after, digests):
    signed = dict(signed_files(m, before))
    for path, expected in signed.items():
        if path not in before or digests[before[path]] != expected:
            raise ValueError("Stable source does not match signed manifest: " + path)
    changes = [[], []]
    for path in sorted(before.keys() | after.keys()):
        if before.get(path) == after.get(path):
            continue
        action = "added" if path not in before else "removed" if path not in after else "modified"
        # Do not allow a contributor's filename to inject Markdown, mentions or HTML.
        safe = re.sub(r"[^a-zA-Z0-9_./@+-]", lambda c: f"%{ord(c[0]):02X}", path)
        changes[path not in signed].append(f"- {action} `os/{safe}`")
    lines = [f"Stable **{m['sequence']}** · {len(signed)} signed files checked. Comments count as bytes.",
             "Compares source bytes on the PR merge tree. Review installer or packaging logic separately."]
    for title, rows in zip(("Signed units and settings (including reset plan)",
                            "Other deploy sources and additions (installation not inferred)"), changes):
        lines += ["", f"**{title} · {len(rows)}**", *rows]
    return "\n".join(lines)


def targets(repo, event):
    # Fork runs can lack a PR link. Recheck all candidates against the live
    # source identity before reading the merge tree or updating a comment.
    if (event["event"] != "pull_request" or event["path"] != ".github/workflows/workspace-paths.yml"
            or not event["head_repository"] or not re.fullmatch("[a-f0-9]{40}", event["head_sha"])):
        return
    links = event["pull_requests"] or json.loads(run(
        "gh", "api", f"repos/{repo}/commits/{event['head_sha']}/pulls?per_page=100"))
    for link in links:
        number = int(link["number"])
        live = json.loads(run("gh", "api", f"repos/{repo}/pulls/{number}"))
        head = live["head"]
        if (live["state"] == "open" and head["repo"]
                and head["repo"]["id"] == event["head_repository"]["id"]
                and head["ref"] == event["head_branch"] and head["sha"] == event["head_sha"]):
            yield number


def compare(repo, pr, sha):
    api = f"repos/{repo}/issues/{pr}/comments"
    envelope = run("gh", "release", "download", "lampos-stable", "-R", repo,
                   "-p", "lampos-manifest.json", "-O", "-")
    m = verified(json.loads(envelope), TRUST_FILE.read_bytes())
    # Fetch only data into a bare repository. Never run a PR action, file or hook.
    with tempfile.TemporaryDirectory() as tmp:
        run("git", "init", "-q", "--bare", tmp)
        os.chdir(tmp)
        run("git", "remote", "add", "origin", f"https://github.com/{repo}.git")
        run("git", "fetch", "-q", "--filter=blob:none", "--no-tags", "--depth=1", "origin",
            f"refs/pull/{pr}/merge:refs/check/merge", m["commit"])
        parents = run("git", "cat-file", "commit", "refs/check/merge").splitlines()
        if parents[2] != b"parent " + sha.encode():
            raise ValueError("PR head changed during comparison")
        before, after = inventory(m["commit"]), inventory("refs/check/merge")
        # Let Git prefetch only the trusted baseline blobs in a single request.
        empty = run("git", "mktree", data=b"").decode().strip()
        root = source_root(m["commit"])
        paths = [p for p, _ in signed_files(m, before)]
        for path in paths:
            if path not in before:
                raise ValueError("Missing signed source: " + path)
        run("git", "diff", "--no-renames", "--no-ext-diff", "--no-textconv", "--numstat",
            empty, f"{m['commit']}:{root}", "--", *paths)
        result = report(m, before, after, hashes(before[p] for p in paths))
        os.chdir("/")
    marker = "<!-- stable-install-report -->"
    body = f"{marker}\n### Installed file comparison · `{sha[:12]}`\n\n{result}"
    Path(os.environ["GITHUB_STEP_SUMMARY"]).write_text(body + "\n")
    live = json.loads(run("gh", "api", f"repos/{repo}/pulls/{pr}"))
    if live["state"] != "open" or live["head"]["sha"] != sha:
        return
    pages = json.loads(run("gh", "api", api + "?per_page=100", "--paginate", "--slurp"))
    existing = next((c for page in pages for c in page if c["user"]["login"] == "github-actions[bot]"
                     and c["body"].startswith(marker)), None)
    if existing:
        api = f"repos/{repo}/issues/comments/{existing['id']}"
    if len(body) > 64000:
        raise ValueError("Report exceeds the comment limit. See the full job summary.")
    run("gh", "api", api, "--silent", "-X", "PATCH" if existing else "POST",
        "--input", "-", data=json.dumps({"body": body}).encode())


if __name__ == "__main__":
    repo = os.environ["GITHUB_REPOSITORY"]
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())["workflow_run"]
    for number in targets(repo, event):
        compare(repo, number, event["head_sha"])
