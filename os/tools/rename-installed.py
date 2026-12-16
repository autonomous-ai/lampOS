#!/usr/bin/env python3
"""Replay installed-name changes in a clean checkout. Default checks, --plan previews."""
import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import subprocess
import sys

from rename_records import is_record

HERE = Path(__file__).resolve()
ROOT = HERE.parents[2]
MAP = HERE.with_suffix(".json")
PRODUCT = "os/deploy/product/"
UPDATE = "os/crates/update/"
TAP_REGISTRY = UPDATE + "src/tap_install.rs"
GENERATORS = {UPDATE + "src/tap_install/tests.rs"} | {UPDATE + "src/" + stem + ".rs" for stem in (
    "tap_install", "hermes_gateway", "openclaw_install")}
UNIT_SUFFIXES = (".service", ".timer", ".socket", ".path", ".target", ".slice", ".conf")
FROZEN = ("robots/lamp/rootfs/etc/systemd/system/sysinit.target.wants/led-boot.service",
          # Surround stages signed targets by manifest name, not installed binary name.
          "os/crates/surround/src/release.rs", "os/crates/surround/tests/it/release.rs",
          "os/crates/surround/tests/it/selection.rs",
          "os/crates/update/", "os/crates/msgs/src/harness_hold.rs",
          "os/crates/pai-env/", "os/docs/verification/",
          "os/vendor/", "os/third_party/", PRODUCT + "settings/update.env")


def git(root, *args):
    return subprocess.check_output(["git", *args], cwd=root)


# In Rust help strings a single escaped line break separates words. A
# doubled backslash is literal and must not split a name.
AFTER_ESCAPE = r"(?<=(?<!\\)\\[nrt])"


def tokens(mapping, *, rust=False):
    # Longest first. Never match a shorter program inside an unrelated dashed name.
    names = "|".join(map(re.escape, sorted(mapping, key=lambda s: (-len(s), s))))
    start = r"(?<![\w-])"
    if rust:
        start = f"(?:{start}|{AFTER_ESCAPE})"
    return re.compile(start + "(" + names + r")(?![\w-])")


def tap_agents(source):
    """Use the registered modules, never every *_install.rs in the updater."""
    source = re.sub(r"//[^\n]*", "", source)
    engines = re.search(r"\bpub\s+const\s+ENGINES\s*:\s*\[\s*&Engine\s*;\s*(\d+)\s*\]"
                        r"\s*=\s*\[([^]]*)\]\s*;", source)
    if engines:
        names = re.findall(r"&crate::(\w+)_install::ENGINE\b", engines[2])
        if len(set(names)) == len(names) == int(engines[1]):
            return set(names)
    raise ValueError(f"cannot read ENGINES in {TAP_REGISTRY}")


class Replay:
    def __init__(self, data, agents=None):
        if agents is None:
            agents = tap_agents((ROOT / TAP_REGISTRY).read_text())
        self.tap_agents = {UPDATE + f"src/{name}_install.rs" for name in agents}
        self.generators = GENERATORS | self.tap_agents
        self.switches = {f"{name.upper()}_ON_LAMP" for name in agents}
        if data["version"] != 1:
            raise ValueError("unknown installed-name map")
        self.programs = data["program"]
        self.units = data["unit"]
        self.data_helpers = data["helper"]
        self.retain = set(data["retain"])
        self.names = {}
        for kind in ("program", "unit", "topic", "type", "helper"):
            for old, new in data[kind].items():
                if old in self.names or new in self.names.values() or old.startswith("lamp-update"):
                    raise ValueError(f"invalid or duplicate {kind}: {old}")
                self.names[old] = new
        if self.names.keys() & set(self.names.values()):
            raise ValueError("chained rules are not replayable")
        self.match = tokens(self.names)
        self.rust_match = tokens(self.names, rust=True)
        self.accounts = data["account"]
        self.roots = data["path"]
        self.paths = re.compile(r"(?<![\w/])(" + "|".join(
            map(re.escape, sorted([*data["keep_path"], *self.roots], key=len, reverse=True))
        ) + r")(?![\w-])")
        self.settings = data["setting_prefix"]

    def destination(self, path):
        parts = path.split("/")
        if path.startswith("os/crates/") and parts[3:5] == ["src", "bin"] and len(parts) > 5:
            stem = parts[5].removesuffix(".rs")
            if stem in self.programs:
                parts[5] = self.programs[stem] + parts[5][len(stem):]
        for i, part in enumerate(parts):
            base = part.removesuffix(".d")
            if base in self.units or base in self.data_helpers:
                parts[i] = self.names[base] + part[len(base):]
        return "/".join(parts)

    def rust_accounts(self, text):
        # UID checks must follow the account in the unit. A provider identifier,
        # script import or AI_AGENT value with the same spelling stays literal.
        def account(m):
            return m[1] + '"' + self.accounts[m[2]] + '"'

        text = re.sub(r'((?:Writer::new|uid_in|uid_in_passwd|group_id)\([^\n)]*,\s*'
                      r'|(?:uid_named|uid_of)\(|fields.next\(\) == Some\('
                      r'|(?:DEFAULT_GROUP|[A-Z_]+_GROUP|[A-Z_]+_USER): &str = '
                      r'|user: |--forget-group", |"-[og]", )"(lampos(?:-memory)?)"',
                      account, text)
        text = re.sub(r'((?:--reuid|--regid|SupplementaryGroups|User|Group)=)lampos\b(?!-)',
                      r'\1pai', text)
        text = text.replace("lampos:lampos", "pai:pai")
        text = re.sub(r'(?<=[":,])lampos(?=:x:|,agent|\\n)', 'pai', text)
        text = text.replace(r'\nlampos:x:', r'\npai:x:')
        return text

    def rewrite(self, path, text):
        if path == "robots/lamp/rootfs/etc/udev/rules.d/99-lamp-device.rules":
            return text.replace('ENV{SYSTEMD_WANTS}+="lamp-cmedia-speaker.service"',
                                'ENV{SYSTEMD_WANTS}+="pai-cmedia-speaker.service"')
        if path in self.tap_agents:
            # Keep the exact pre-namespace wrapper accepted on upgrade.
            before, marker, tail = text.partition('pub const OLD_WRAPPER_TEXT: &str = r#"')
            if marker:
                old, end, after = tail.partition('"#;')
                if not end:
                    raise ValueError(f"{path}: incomplete legacy wrapper")
                return self.rewrite(path, before) + marker + old + end + self.rewrite(path, after)
        if path.startswith(UPDATE) and path not in self.generators:
            # Keep old-layout behavior in the updater. Its compile-time inputs
            # must still point to actual files in the new source checkout.
            return re.sub(r"(deploy/(?:product|units|lamp-[0-9a-f]{4})/)([\w@.-]+)",
                          lambda m: m[1] + self.names.get(m[2], m[2]), text)
        text = re.sub(r"\bCARGO_BIN_EXE_(lamp-[\w-]+)",
                      lambda m: "CARGO_BIN_EXE_" + self.programs.get(m[1], m[1]), text)
        # Release pairs drive published binaries with their original settings,
        # paths and workflow keys. Only local Cargo selectors track this checkout.
        if re.fullmatch(r"os/crates/[^/]+/tests/(?:support/)?release_pair(?:/.*|_systemd)?\.rs", path):
            return text
        if path.startswith("sdk/bridge/") and path.endswith(".rs"):
            # Sockets::under joins relative names to --run, including the camera folder.
            text = re.sub(r"(?<![\w-])lampos-(?=(?:say|body|actions|skills(?:-manage)?|schedule|memory|eyes(?:-image)?|tasks)\b)",
                          "pai-", text)
        if path == "sdk/bridge/Cargo.toml":
            # Keep the package and library selector stable. Only its binary is installed.
            before, sep, after = text.partition("[[bin]]")
            return before + sep + self.match.sub(lambda m: self.names[m[0]], after)
        if path == "os/deploy/package-binaries.json":
            # This never-built cache sentinel would make the new layout mixed.
            text = text.replace('"lamp-apps", ', '')
            text = re.sub(r'Every lamp-\* binary.*? core:', 'Workspace executables. core:', text)
            text = re.sub(r' lamp-apps \(development\).*? lamp-bridge \(core\)',
                          ' lamp-bridge (optional)', text)
        text = self.paths.sub(lambda m: self.roots.get(m[0], m[0]), text)
        # The fixed updater's sandbox can write only the original bus.
        # Keep that directory real and give the product one root alias.
        # Rebuild the compatibility links after rewriting the original directories.
        agent_alias = "L+ /run/lampos-agent/agent.sock - - - - /run/pai-agent/agent.sock\n"
        bus_file = path in (PRODUCT + "lampos.conf", PRODUCT + "pai.conf")
        if bus_file:
            text = text.replace(agent_alias, "")
            text = text.replace("L /run/pai-bus - - - - /run/lampos-bus\n", "")
        text = re.sub(r"(/run/|/var/lib/|%S/|(?:Runtime|State)Directory=)lampos-(?!update\b)",
                      r"\1pai-", text)
        text = re.sub(r"(?<![\w-])lampapp-", "paiapp-", text)
        text = re.sub(r"(?<![\w-])lamp-(app(?:-net)?)@", r"pai-\1@", text)
        if path.endswith(".rs") and "lampos" in text:
            text = self.rust_accounts(text)
            if path in {"os/crates/memory/src/main.rs", "os/crates/control/tests/door.rs",
                        "os/crates/cloud/tests/it/switch.rs", "os/crates/setup/tests/it/reset.rs",
                        "os/crates/msgs/src/local_agent.rs"}:
                text = text.replace('"lampos"', '"pai"')
            text = re.sub(r'"lampos-(actions|body|eyes|eyes-image|services|skills|tasks)"',
                          r'"pai-\1"', text)
        if path.endswith("/lamp-journal-keep"):
            text = text.replace("lamp-kept-", "pai-kept-")
        if path.startswith("os/crates/voice/"):
            # Unit assertions also exercise systemd specifiers and split roots.
            text = text.replace("ConfigurationDirectory=lampOS/voice/", "ConfigurationDirectory=pai/voice/")
            text = text.replace("%t/lampos-", "%t/pai-").replace("/lampos-voice/look.jpg", "/pai-voice/look.jpg")
        if path.endswith(UNIT_SUFFIXES) or path in self.generators:
            text = text.replace("ConfigurationDirectory=lampOS/", "ConfigurationDirectory=pai/")
            text = text.replace("/.local/share/lampOS-", "/.local/share/pai-")
            text = re.sub(r"(?m)^SyslogIdentifier=lamp-(?!update)", "SyslogIdentifier=pai-", text)
            text = re.sub(r"(?m)(--forget-group |_(?:USER|GROUP)=)lampos$", r"\1pai", text)
            # Restrict bare account words to account fields and tmpfiles, never URLs.
            text = re.sub(r"(?m)^((?:User|Group|SupplementaryGroups|SocketGroup|SocketUser)=)"
                          r"(lampos(?:-memory)?)$", lambda m: m[1] + self.accounts[m[2]], text)
            if path.endswith("/lampos.conf"):
                text = re.sub(r"(?<= )lampos(?:-memory)?(?= )",
                              lambda m: self.accounts[m[0]], text)
        if bus_file:
            agent_dir = "d /run/pai-agent 0755 pai pai -\n"
            text = text.replace(agent_dir, agent_dir + agent_alias)
            row = "d /run/pai-bus 2770 root pai -\n"
            if text.count(row) != 1:
                raise ValueError(f"{path}: expected one bus root")
            text = text.replace(row, "d /run/lampos-bus 2770 root pai -\n"
                                     "L /run/pai-bus - - - - /run/lampos-bus\n")
        if path in {"os/crates/voice/src/process/switch_census_tests.rs",
                    "os/crates/skills/tests/it/faq.rs",
                    "os/crates/voice-eval/src/physical/session.rs"}:
            # These readers enumerate keys by prefix, including escaped
            # Rust source needles. Do not touch compatibility readers.
            text = text.replace("LAMP_", self.settings["LAMP_"])
        if path.startswith("os/crates/cloud/") or path.endswith("/lamp-cloud.service"):
            text = text.replace("LAMP_UPDATE_NOW", "PAI_UPDATE_NOW")
        start = r"(?<![\w@])(?<!\$\$)"
        if path.endswith(".rs"):
            start = f"(?:{start}|{AFTER_ESCAPE})"
        text = re.sub(start + r"LAMP_(?!UPDATE_)(?=[A-Z0-9])", self.settings["LAMP_"], text)

        if path.startswith("os/docs/"):
            # The updater's own switches keep their names, including references
            # in the translated tables and the agent instructions.
            fixed = self.switches | {"HARNESS_AT_ONBOARDING", "HERMES_SKILLS", "OPENCLAW_SKILLS"}
            text = re.sub(r"\bPAI_([A-Z0-9_]+)\b",
                          lambda m: "LAMP_" + m[1] if m[1] in fixed else m[0], text)

        # Keep the compatibility side of these exact pairs on a second pass.
        if path == "sdk/bridge/src/apps.rs":
            text = text.replace('.env("PAI_APP", name)\n        .env("PAI_APP", name)',
                                '.env("PAI_APP", name)\n        .env("LAMP_APP", name)')
        if path == "sdk/bridge/tests/bridge.rs":
            text = text.replace("os.environ['PAI_APP'] == os.environ['PAI_APP']",
                                "os.environ['PAI_APP'] == os.environ['LAMP_APP']")
        if path in {"os/crates/tasks/src/gateway.rs", "os/crates/tasks/src/skill_run.rs"}:
            for key in ("CONTROL_SOCKET", "CONTROL_TOKEN"):
                text = text.replace(f"PAI_{key}=$PAI_{key}", f"LAMP_{key}=$PAI_{key}")
        if path == "os/crates/tasks/src/skill_run.rs":
            # Only the second socket name in the private /run is historical.
            alias = r'mkdir /run/pai-control && ln -s \"$so\" /run/pai-control/control.sock'
            text = text.replace(alias, alias.replace("/run/pai-", "/run/lampos-"))
        if path in (PRODUCT + "pai-app@.service", PRODUCT + "pai-app-net@.service"):
            text = text.replace("BindReadOnlyPaths=/run/pai-apps:/run/pai-apps",
                                "BindReadOnlyPaths=/run/pai-apps:/run/lampos-apps")
        if path == "os/crates/sim/src/keys.rs":
            for suffix in ("KEY", "URL"):
                text = text.replace(f'LEGACY_RELAY_{suffix}: &str = "PAI_RELAY_{suffix}"',
                                    f'LEGACY_RELAY_{suffix}: &str = "LAMP_RELAY_{suffix}"')
        if path == "os/crates/sim/src/voice.rs":
            text = text.replace('let old = "PAI_SIM_SPEAKER";', 'let old = "LAMP_SIM_SPEAKER";')
        if path == "os/crates/tasks/src/hermes_config.rs":
            # The old token must be removed from copied .env files too.
            text = text.replace('const PREVIOUS_TOKEN_ENV: &str = "PAI_HERMES_TOKEN";',
                                'const PREVIOUS_TOKEN_ENV: &str = "LAMP_HERMES_TOKEN";')
        if path in self.tap_agents or path == UPDATE + "src/tap_install/tests.rs":
            # These switches belong to the unchanged lamp-update service.
            for switch in self.switches:
                text = text.replace("PAI_" + switch, "LAMP_" + switch)
            text = text.replace('"lampos-skill-start"', '"pai-skill-start"')
            text = text.replace('"var/lib/lampos-openclaw/', '"var/lib/pai-openclaw/')
        if path == "os/crates/tasks/src/direct/tests.rs":
            text = text.replace('"usr/local/lib/lampos"', '"usr/local/lib/pai"')

        def replace(m):
            # The privacy guard must continue to catch both spellings.
            if path == "os/crates/msgs/tests/lamp_did_stays_home.rs" and m[0].startswith("lamp/"):
                return m[0]
            # A persisted exit is keyed by the unit at the time of the crash.
            if (path == "os/crates/cloud/src/reports.rs" and m[0].endswith(".service")
                    and re.match(r"@\d+\.json", text[m.end():m.end()+32])):
                return m[0]
            if m[0] == "lamp-voice" and re.search(
                    r'(?:--channel|\bchannel|CHANNEL)["\x27]?[:=,\s"\x27]*$',
                    text[max(0, m.start()-64):m.start()]):
                return m[0]
            return self.names[m[0]]
        match = self.rust_match if path.endswith(".rs") else self.match
        return match.sub(replace, text)


def selected(path):
    if path.startswith(UPDATE) and path.endswith(".rs") and not is_record(path):
        return not path.startswith((UPDATE + "src/migration/", UPDATE + "src/rollout.rs",
                                    UPDATE + "src/unit/activation.rs", UPDATE + "src/writer_unit.rs",
                                    UPDATE + "src/harness_install"))
    if is_record(path) or path.startswith(FROZEN) or Path(path).name.startswith("lamp-update"):
        return False
    # Only live service defaults. Historical releases and signed metadata
    # also contain JSON and must retain their original spelling.
    if path in ("os/crates/tasks/src/skill_make_guide.md", "os/crates/records/records.example.json",
                PRODUCT + "settings/records.json", PRODUCT + "settings/second.json",
                PRODUCT + "settings/voice-provider.json"):
        return True
    if path == "robots/lamp/rootfs/etc/udev/rules.d/99-lamp-device.rules":
        return True
    if path.startswith("robots/"):
        return path.endswith(UNIT_SUFFIXES + ("/lamp-journal-keep", "/lamp-ramlog-postrotate"))
    if path.startswith(("os/crates/", "sdk/bridge/", "sdk/product/")):
        return path.endswith((".rs", "/Cargo.toml", ".service", ".socket", ".timer"))
    return path.startswith("os/deploy/") and path.endswith(
        (".service", ".timer", ".socket", ".path", ".target", ".slice", ".conf", ".env", "/package-binaries.json"))


@dataclass
class Edit:
    source: str
    target: str
    contents: bytes
    keep: bool


def plan(root, replay):
    paths = git(root, "ls-files", "-z").decode().split("\0")
    edits = []
    destinations = set()
    for name in filter(selected, paths):
        path = root / name
        if path.is_symlink() or not path.is_file():
            raise ValueError(f"expected tracked file: {name}")
        if path.name in replay.retain:
            paired = root / replay.destination(name)
            if paired.exists():
                if paired.is_symlink() or paired.read_bytes() != replay.rewrite(name, path.read_text()).encode():
                    raise ValueError(f"retained slice differs from mapped copy: {name}")
                continue
        dst = replay.destination(name)
        target = root / dst
        if dst in destinations or (dst != name and (target.exists() or target.is_symlink())):
            raise ValueError(f"destination collision: {dst}")
        destinations.add(dst)
        raw = path.read_bytes()
        out = replay.rewrite(name, raw.decode()).encode()
        if name != dst or raw != out:
            edits.append(Edit(name, dst, out, path.name in replay.retain))
    return edits


def apply(root, edits):
    if not edits:
        return
    if git(root, "status", "--porcelain", "--untracked-files=no"):
        raise ValueError("apply needs a clean index and tracked tree")
    for edit in edits:
        out = root / edit.target
        if edit.source != edit.target:
            out.parent.mkdir(parents=True, exist_ok=True)
            if not edit.keep:
                git(root, "mv", "--", edit.source, edit.target)
        out.write_bytes(edit.contents)
        if edit.keep:
            git(root, "add", "--", edit.target)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--apply", action="store_true")
    mode.add_argument("--plan", action="store_true")
    parser.add_argument("--root", type=Path, default=ROOT, help="checkout for branch replay")
    args = parser.parse_args()
    root = args.root.resolve()
    if Path(git(root, "rev-parse", "--show-toplevel").decode().strip()).resolve() != root:
        parser.error("expected repository root")
    edits = plan(root, Replay(json.loads(MAP.read_text()), tap_agents((root / TAP_REGISTRY).read_text())))
    for edit in edits:
        print(edit.source if edit.source == edit.target else f"{edit.source} -> {edit.target}")
    print(f"{len(edits)} files", file=sys.stderr)
    if args.apply:
        apply(root, edits)
    return int(bool(edits) and not (args.apply or args.plan))


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc))
