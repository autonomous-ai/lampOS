"""Independent expectations for the signed move candidate's private store pairs."""
import hashlib
import hmac
import json
import os
from pathlib import Path
import re
import stat

from guest_migration import require


def fixed():
    result = {}
    for prefix, new, suffixes in (
        ("var/lib/lampos-", "var/lib/pai-", """
        actions locks memory eyes seen policy peek schedule tasks skills-state cloud services
        control bridge apps-state apps-staging output-caps body agents hermes hermes.old
        hermes.new hermes-gateway openclaw openclaw.old openclaw.next openclaw.interrupted
        openclaw.interrupted-id codex claude setup/done setup/first-update"""),
        ("var/lib/lampOS/", "var/lib/pai/", "voice light consent skills skills-dev selftest"),
        ("etc/lampOS/", "etc/pai/", """
        body/lamp.env person voice policy/jev.key skills/store.env zone.env setup/backend.json
        setup/display-name setup/voice setup/character setup/energy setup/language setup/quiet-hours
        setup/reports.json setup/wifi-setup.json sysstat-on skills/store-key.pub robot.toml ROBOT.md"""),
        ("etc/systemd/system/lamp-", "etc/systemd/system/pai-", """
        peek.service.d/monitor.conf cmedia-speaker.service.d/zz-factory-speaker.conf
        cmedia-speaker.service.d/zzz-loudness-boost.conf"""),
    ):
        result.update((prefix + suffix, new + suffix) for suffix in suffixes.split())
    result.update({"opt/lampOS/apps": "opt/pai/apps",
                   "etc/lampos/decisions.key": "etc/pai/decisions.key",
                   "var/lib/lamp-journal": "var/lib/pai-journal"})
    return result


def present(root, name):
    node = root
    for part in Path(name).parts:
        node /= part
        try:
            mode = node.lstat().st_mode
        except FileNotFoundError:
            return False
        require(stat.S_ISDIR(mode) or (node == root / name and stat.S_ISREG(mode)),
                "unsafe inventory path")
    return True


def public_apps(root, phase):
    # The private directory may already be gone. Scan public names independently.
    found = {}
    base = root / "var/lib"
    for link in base.iterdir():
        if not link.name.startswith(("lampapp-", "paiapp-")):
            continue
        require(re.fullmatch(r"(lamp|pai)app-[a-z][a-z0-9-]{0,23}", link.name)
                and link.is_symlink(), "invalid public app name")
        store = "var/lib/private/" + link.name
        target = os.readlink(link)
        require(target in ("/" + store, "private/" + link.name), "wrong app alias")
        if not present(root, store):
            # drive_one reconciles the source alias only after both parent syncs.
            prefix = {"Moving": "lampapp-", "Withdrawing": "paiapp-"}.get(phase)
            other = "paiapp-" if phase == "Moving" else "lampapp-"
            require(prefix and link.name.startswith(prefix)
                    and present(root, "var/lib/private/" + other + link.name[len(prefix):]),
                    "dangling app alias")
        require(phase != "Reversed" or link.name.startswith("lampapp-"), "new app alias survived")
        found[store] = target
    return found


def candidates(root):
    expected = fixed()
    if present(root, "var/lib/private"):
        for folder in (root / "var/lib/private").iterdir():
            if folder.name.startswith(("lampapp-", "paiapp-")):
                suffix = folder.name.split("-", 1)[1]
                require(re.fullmatch("[a-z][a-z0-9-]{0,23}", suffix)
                        and stat.S_ISDIR(folder.lstat().st_mode), "bad private app")
                expected["var/lib/private/lampapp-" + suffix] = "var/lib/private/paiapp-" + suffix
    return expected


def validate(root, data):
    expected = candidates(root)
    items = data["items"]
    live = {item["old"]: item["new"] for item in items}
    absent = data["moves"]["absent"]
    public_apps(root, data["phase"])
    # The return journal can remember an app removed since the forward move.
    if data["phase"] in ("Restoring", "Withdrawing", "Reversed"):
        for old in absent:
            app = re.fullmatch(r"var/lib/private/lampapp-([a-z][a-z0-9-]{0,23})", old)
            if app:
                expected[old] = "var/lib/private/paiapp-" + app[1]
    require(len(live) == len(items) and {"var/lib/lampos-memory", "var/lib/lampos-eyes"} <= live.keys()
            and all(expected.get(k) == v for k, v in live.items())
            and sorted(absent) == sorted(expected.keys() - live.keys()), "incomplete move inventory")
    for old in absent:
        require(not present(root, old) and not present(root, expected[old]), "unexpected store")
    for old, new in live.items():
        require(present(root, old) != present(root, new), "ambiguous store")


def missing(root, items):
    result = set()
    for item in items:
        for parent in Path(item["old"]).parents:
            if parent.parts and not present(root, str(parent)):
                result.add(str(parent))
    return sorted(result)

def seal(key, roots, links, aliases):
    require(len(key) == 32, "wrong proof key")
    payload = json.dumps([sorted(roots), sorted(links), sorted(aliases.items())], separators=(",", ":")).encode()
    return hmac.new(key, payload, hashlib.sha256).hexdigest()


def expected_proof(key, data):
    roots = [(item["old"], item["original"]) for item in data["items"]]
    links = [(link["path"], link["original"]) for link in data["moves"]["links"]["entries"]]
    return seal(key, roots, links, data["moves"].get("aliases", {}))


def returned_proof(key, root):
    roots, links = [], []
    for old, new in candidates(root).items():
        require(not present(root, new), "new name survived")
        if present(root, old):
            info = (root / old).lstat()
            roots.append((old, [info.st_dev, info.st_ino]))
    hermes = root / "var/lib/lampos-hermes"
    def fail(error):
        raise error
    if hermes.exists():
        for folder, dirs, files in os.walk(hermes, onerror=fail, followlinks=False):
            for name in dirs + files:
                path = Path(folder) / name
                require(not name.startswith(".pai-link-"), "staged link survived")
                if path.is_symlink():
                    target = os.readlink(path)
                    if os.path.isabs(target):
                        links.append((list(os.fsencode(path.relative_to(hermes))),
                                      list(os.fsencode(target))))
    return seal(key, roots, links, public_apps(root, "Reversed"))
