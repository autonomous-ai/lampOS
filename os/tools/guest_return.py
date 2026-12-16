"""Read-only evidence for disposable signed A -> B -> C guests. See guest-return.md."""
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import subprocess
import sys

SKILLS = "/var/lib/pai/skills/"
BUNDLE = "lamp-product-skills"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def release(folder, pin):
    data = (folder / "lampos-manifest.json").read_bytes()
    require(sha(data) == pin, "envelope pin mismatch")
    manifest = json.loads(base64.b64decode(json.loads(data)["manifest"], validate=True))
    blob = (folder / BUNDLE).read_bytes()
    require([f["sha256"] for f in manifest["files"] if f["name"] == BUNDLE] == [sha(blob)],
            "wrong product skills bundle")
    files = json.loads(blob)["files"]
    skills = {SKILLS + f["path"]: sha(f["text"].encode()) for f in files}
    require(len(skills) == len(files) and skills, "missing or duplicate skills")
    return manifest, skills


def capture(folder, pin, root, active):
    manifest, skills = release(folder, pin)
    records = root / "var/lib/lampos-update"
    state = json.loads((records / "state.json").read_bytes())
    installed = {k: manifest[k] for k in ("sequence", "commit")}
    require(state["installed"] == installed, "wrong installed build")
    for name in ("journal", "self", "migration-active", "migration-held"):
        require(not os.path.lexists(records / (name + ".json")), "unfinished job")
    rename = json.loads((records / "rename-data.json").read_bytes())
    require(rename["phase"] == "Committed" and (records / "migration-kept.json").is_file(),
            "missing kept migration")
    require({"pai.target", "pai-voice.service", "pai-expression.service", "pai-body.service"}
            <= active and "lampos.target" not in active, "missing core service or wrong target")
    if installed["sequence"] != rename["sequence"]:
        receipt = json.loads((records / "rollout.json").read_bytes())["receipt"]
        require(receipt["sequence"] == installed["sequence"]
                and receipt["github_envelope_sha256"] == pin, "wrong grant receipt")
    require(not os.path.lexists(root / "etc/systemd/system/.lampos-rename-fence"),
            "migration fence still armed")
    unit = root / "etc/systemd/system/pai-health.service"
    require(unit.is_file() and not unit.is_symlink(), "missing health unit")
    health = unit.read_bytes()
    require([u["sha256"] for u in manifest["units"] if u["lamp"] == "product"
             and u["unit"] == unit.name] == [sha(health)], "wrong installed health unit")
    lines = health.splitlines(keepends=True)
    require(sum(line.startswith(b"Description=") for line in lines) == 1, "missing description")
    body = sha(b"".join(line for line in lines if not line.startswith(b"Description=")))
    for name, digest in skills.items():
        path = root / name[1:]
        require(path.resolve().is_relative_to((root / SKILLS[1:]).resolve())
                and not path.is_symlink() and sha(path.read_bytes()) == digest
                and state["settings"].get(name) == digest, "skill bytes or ownership hash differs")
    parts = dict(manifest)
    del parts["sequence"]
    payload = sha(json.dumps(parts, sort_keys=True).encode())
    parts["files"] = [f for f in parts["files"] if f["name"] != BUNDLE]
    parts["units"] = [u for u in parts["units"]
                      if (u["lamp"], u["unit"]) != ("product", unit.name)]
    return dict(pin=pin, installed=installed, previous=state.get("previous"),
                migration=rename["sequence"], active=sorted(active), skills=skills,
                health=sha(health), health_body=body, payload=payload,
                unchanged=sha(json.dumps(parts, sort_keys=True).encode()))


def compare(a, b, c, *, skills_only=False):
    first, second, third = [x["installed"]["sequence"] for x in (a, b, c)]
    require(first < second < third and all(x["migration"] == first for x in (a, b, c)),
            "wrong migration or sequence order")
    require(a["unchanged"] == b["unchanged"] == c["unchanged"]
            and a["health_body"] == b["health_body"] == c["health_body"]
            and a["health"] == c["health"], "unexpected payload change")
    if skills_only:
        require(a["health"] == b["health"]
                and a["previous"] == b["previous"] == c["previous"],
                "unexpected service switch during skills-only diagnostic")
    else:
        require(a["health"] != b["health"] and b["previous"] == a["installed"]
                and c["previous"] == b["installed"], "missing service switch or predecessor")
    require(len({a["pin"], b["pin"], c["pin"]}) == 3, "reused build pin")
    require(a["payload"] == c["payload"] and a["skills"] == c["skills"], "payload differs")
    require(a["active"] == b["active"] == c["active"], "active units changed")
    require(a["skills"].keys() == b["skills"].keys(), "skill set changed")
    changed = [k for k in a["skills"] if a["skills"][k] != b["skills"][k]]
    require(len(changed) == 1 and changed[0].endswith("/SKILL.md"), "expected exactly one changed document")
    return [(x["installed"]["sequence"], x["pin"], x["health"], x["skills"][changed[0]]) for x in (a, b, c)]


def evidence(rows):
    for row in rows:
        require(len(row) == 2, "expected two people")
        for n, faces, digest in row:
            require(type(n) is int and type(faces) is int
                    and (digest is None and n == faces == 0
                         or re.fullmatch("[0-9a-f]{64}", digest or "")), "invalid person proof")


def restore(before, written, retained, restored):
    evidence([before, written, retained, restored])
    require(before == retained and before[1][:2] == [1, 1], "retained data changed")
    require(written[0] == before[0] and written[1][:2] == [2, 1]
            and written[1][2] != before[1][2], "new memory missing")
    require(restored == written, "stale restore")
    return restored


def people(before, live, kept, forgot, backup, written, retained, restored):
    evidence([before, live, kept, forgot, backup, written, restored])
    require(before == live == kept and all(r[:2] == [1, 1] for r in before)
            and before[0][2] != before[1][2], "seed differs")
    require(forgot == backup and forgot[0][:2] == [0, 0] and forgot[1] == before[1],
            "selective forget differs")
    restore(forgot, written, retained, restored)
    return [forgot, restored]


def main(mode, *args):
    if mode == "capture":
        folder, pin = args
        receipt = Path("/opt/pai-bench/receipt.json")
        require(sys.platform == "linux" and os.uname().machine == "aarch64"
                and os.uname().nodename in ("m3-trusted-test", "lamp-f3a7")
                and os.listdir("/sys/class/net") == ["lo"]
                and receipt.is_file() and not receipt.is_symlink() and receipt.stat().st_size > 0
                and Path("/run/pai-guest-rollback").read_text().strip() == "synthetic stores only",
                "wrong guest")
        subprocess.run(["systemd-detect-virt", "--vm", "--quiet"], check=True)
        units = subprocess.check_output(["systemctl", "list-units", "--state=active", "--no-legend",
                                         "--plain", "--no-pager", "pai-*.service", "pai.target",
                                         "lampos.target"], text=True, timeout=15)
        return capture(Path(folder), pin, Path("/"), {line.split()[0] for line in units.splitlines() if line.strip()})
    files = [json.loads(Path(p).read_bytes()) for p in args]
    if mode in ("update", "skills-only"):
        return {mode: compare(*files, skills_only=mode == "skills-only")}
    if mode == "restore":
        return restore(*files)
    if mode == "people":
        return people(*files)
    raise ValueError("expected capture, update, restore or people")


if __name__ == "__main__":
    try:
        print(json.dumps(main(*sys.argv[1:])))
    except (OSError, ValueError, TypeError, KeyError, IndexError, subprocess.SubprocessError):
        sys.exit("guest evidence missing or inconsistent")
