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


# CLI exit codes differ from pai_msgs::Level::rank.
LEVELS = ("ok", "warn", "error", "stale")
RANK = {"ok": 0, "stale": 1, "warn": 2, "error": 3}


def healthy_parts(data, status):
    # Keep only names. Health messages and diagnostic values are private.
    health = json.loads(data)["health"]
    require(isinstance(health, dict) and status in range(len(LEVELS))
            and health["level"] == LEVELS[status], "missing or invalid health report")
    missing = health["missing"]
    items = health["items"]
    require(isinstance(missing, list) and isinstance(items, list) and (items or missing)
            and all(isinstance(name, str) and name for name in missing)
            and len(set(missing)) == len(missing), "invalid missing parts")
    seen = set(missing)
    healthy = set()
    ranks = []
    for item in items:
        name, level, age = item["name"], item["level"], item.get("age_ms")
        require(isinstance(name, str) and name and name not in seen and level in LEVELS
                and type(age) is int and 0 <= age < 2**64, "invalid health item")
        seen.add(name)
        ranks.append(RANK[level])
        # Selftest reports time since its run, not the age of a heartbeat.
        if level == "ok" and (name == "selftest" or age <= 5000):
            healthy.add(name)
    require(ranks == sorted(ranks, reverse=True)
            and RANK[health["level"]] == max(ranks + [RANK["stale"] if missing else 0]),
            "inconsistent health report")
    return healthy


# The installer embeds paths, slices and the target independently of the
# manifest. The agent gateways and skill-start directory unit are generated.
EXTRA_UNITS = {
    "pai.target", "pai-setup-done.path", "pai-region.path",
    "pai.slice", "pai-parts.slice", "pai-voice.slice",
    "pai-hermes-gateway.service", "pai-openclaw-gateway.service",
    "pai-skill-start-dir.service",
}
UNIT_INVENTORY = "product-paths-slices-v2"


def observe():
    def query(*args):
        return subprocess.check_output(
            ["systemctl", "--no-pager", "--plain", "--no-legend", "--full", *args],
            text=True, timeout=15)

    def names(output):
        return {line.split()[0] for line in output.splitlines() if line.strip()}

    active = names(query("list-units", "--state=active", "pai-*", "pai.slice", "pai.target", "lampos.target"))
    enabled = names(query("list-unit-files", "--state=enabled,enabled-runtime", "pai-*", "pai.slice", "pai.target"))
    wanted = {name for name in query("show", "pai.target", "--property=Wants", "--value").split()
              if name.startswith("pai-") or name == "pai.slice"}
    report = subprocess.run(["/opt/pai/health/current/pai-health", "show", "--json",
                             "--bus-root", "/run/pai-bus"],
                            capture_output=True, timeout=15)
    return active, enabled, wanted, healthy_parts(report.stdout, report.returncode)


def manifest_hashes(manifest):
    parts = dict(manifest)
    del parts["sequence"]
    payload = sha(json.dumps(parts, sort_keys=True).encode())
    parts["files"] = [f for f in parts["files"] if f["name"] != BUNDLE]
    parts["units"] = [u for u in parts["units"]
                      if (u["lamp"], u["unit"]) != ("product", "pai-health.service")]
    return payload, sha(json.dumps(parts, sort_keys=True).encode())


def checked_capture(path, folder, pin):
    # The pin comes from the signer, never from the captured guest evidence.
    sample = json.loads(Path(path).read_bytes())
    manifest, skills = release(Path(folder), pin)
    require(sample["pin"] == pin and sample["installed"] ==
            {key: manifest[key] for key in ("sequence", "commit")}, "wrong signed build")
    require([unit["sha256"] for unit in manifest["units"]
             if unit["lamp"] == "product" and unit["unit"] == "pai-health.service"]
            == [sample["health"]], "wrong signed health unit")
    require(sample["skills"] == skills, "wrong signed skill digest")
    require((sample["payload"], sample["unchanged"]) == manifest_hashes(manifest),
            "wrong signed payload")
    return sample


def capture(folder, pin, root, active, enabled, wanted, healthy):
    manifest, skills = release(folder, pin)
    # Observe deployed units, excluding transient instances and outside services.
    product = {u["unit"] for u in manifest["units"] if u["lamp"] == "product"}
    product.update(EXTRA_UNITS)
    enabled = enabled & product
    wanted = wanted & product
    active = active & (product | {"lampos.target"})
    records = root / "var/lib/lampos-update"
    state = json.loads((records / "state.json").read_bytes())
    installed = {k: manifest[k] for k in ("sequence", "commit")}
    require(state["installed"] == installed, "wrong installed build")
    for name in ("journal", "self", "migration-active", "migration-held"):
        require(not os.path.lexists(records / (name + ".json")), "unfinished job")
    rename = json.loads((records / "rename-data.json").read_bytes())
    require(rename["phase"] == "Committed" and (records / "migration-kept.json").is_file(),
            "missing kept migration")
    require("pai.target" in active and "lampos.target" not in active, "wrong target")
    require("pai-health.service" in active and "pai-health.service" in enabled & wanted,
            "missing health observer")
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
    payload, unchanged = manifest_hashes(manifest)
    return dict(pin=pin, installed=installed, previous=state.get("previous"),
                unit_inventory=UNIT_INVENTORY,
                migration=rename["sequence"], active=sorted(active), skills=skills,
                enabled=sorted(enabled), wanted=sorted(wanted), healthy=sorted(healthy),
                health=sha(health), health_body=body, payload=payload,
                unchanged=unchanged)


def compare(a, b, c, *, skills_only=False):
    """Structural check only. The host CLI first verifies all three exports."""
    require(all(stage.get("unit_inventory") == UNIT_INVENTORY for stage in (a, b, c)),
            "incomplete unit inventory, recapture all stages")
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
    for key in ("enabled", "wanted"):
        require(a[key] == b[key] == c[key] and "pai-health.service" in a[key],
                "product intent changed")
    for key in ("active", "healthy"):
        require(set(a[key]) <= set(b[key]) <= set(c[key]), "product regression")
    for sample in (a, b, c):
        require({"pai.target", "pai-health.service"} <= set(sample["active"])
                and "lampos.target" not in sample["active"], "bad active target")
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
        return capture(Path(folder), pin, Path("/"), *observe())
    if mode in ("update", "skills-only"):
        require(len(args) == 9, "expected three capture, export and pin triples")
        stages = [checked_capture(*args[i:i+3]) for i in (0, 3, 6)]
        return {mode: compare(*stages, skills_only=mode == "skills-only")}
    files = [json.loads(Path(p).read_bytes()) for p in args]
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
