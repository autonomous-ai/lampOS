#!/usr/bin/env python3
"""Replay the package-only rename. Run with --apply, then without it to check."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import tomllib

OS = Path(__file__).resolve().parents[1]
ROOT = OS.parent
MANIFESTS = sorted((OS / "crates").glob("*/Cargo.toml"))


def cargo(*args):
    return subprocess.check_output(["cargo", *args], cwd=OS)


def programs():
    data = json.loads(cargo("metadata", "--format-version", "1", "--no-deps", "--offline"))
    return sorted((t["name"], t["src_path"]) for p in data["packages"]
                  for t in p["targets"] if "bin" in t["kind"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--apply", action="store_true")
    parser.add_argument("--programs", action="store_true", help="print Cargo binary names")
    args = parser.parse_args()
    before = programs()
    if args.programs:
        print("\n".join(name for name, _ in before))
        return 0
    names = set()
    for path in MANIFESTS:
        package = tomllib.loads(path.read_text())["package"]["name"]
        if package.startswith(("lamp-", "pai-")):
            names.add("lamp-" + package.split("-", 1)[1])
    if not names:
        sys.exit("No workspace packages found")
    choices = "|".join(sorted(map(re.escape, names), key=len, reverse=True))
    crate = re.compile(r"\b(?:" + choices.replace(r"\-", "_") + r")(?=::)")
    selector = re.compile(r"(?<![\w-])(-p|--package)([ \t]+|=)(" + choices + r")(?![\w-])")
    dep = re.compile(r'(?m)(^\s*|dep:|")(' + choices + r')(?=\s*=|\??/|"(?:\]|,))')
    changes = {}
    tracked = subprocess.check_output(
        ["git", "ls-files", "-z", "--", "os", "robots/lamp/imager",
         "sdk", "skills", "models", "team/builders", "*.md"], cwd=ROOT)
    for raw in tracked.decode().split("\0"):
        if not raw or raw.startswith((".github/", "os/docs/verification/", "os/vendor/",
                                      "os/third_party/")):
            continue
        # These references are part of the skill bundle shipped to lamps.
        if raw in {"skills/head-pat/README.md", "skills/head-pat-wiggle/README.md"}:
            continue
        path = ROOT / raw
        manifest = path in MANIFESTS or path in (OS / "Cargo.toml", ROOT / "sdk/bridge/Cargo.toml")
        if not (manifest or path.suffix in {".md", ".rs", ".sh", ".py", ".bash", ".zsh"}
                or path.name in {"Dockerfile", "Makefile"} or
                (not path.suffix and raw.startswith(("robots/lamp/imager/", "os/tools/", "os/deploy/", "sdk/")))):
            continue
        if path.is_symlink() or not path.is_file() or path == Path(__file__).resolve():
            continue
        data = path.read_bytes()
        if b"lamp" not in data or b"\0" in data:
            continue
        old = data.decode()
        text = selector.sub(lambda m: m[1] + m[2] + "pai-" + m[3][5:], old)
        text = text.replace("--features lamp-voice/sim-paths", "--features pai-voice/sim-paths")
        if path.suffix in {".rs", ".md"} or manifest or raw == "sdk/reference/gen.py":
            text = crate.sub(lambda m: "pai_" + m[0][5:], text)
        if path.suffix == ".rs":
            text = re.sub(r"(?m)^(extern crate self as )lamp_body;", r"\1pai_body;", text)
        # The voice source scanner constructs Rust paths from separate tokens.
        # Restrict this exception to that scanner. Bus strings keep lamp_msgs.
        if raw == "os/crates/voice/src/process/switch_census_tests.rs":
            text = text.replace('"lamp_msgs"', '"pai_msgs"').replace("`lamp_msgs`", "`pai_msgs`")
        if manifest:
            text = dep.sub(lambda m: m[1] + "pai-" + m[2][5:], text)
            if path in MANIFESTS:
                spec = tomllib.loads(old)
                name = spec["package"]["name"]
                if name in names:
                    text = re.sub(r'(?m)^(name\s*=\s*")' + re.escape(name) + '"',
                                  r'\1pai-' + name[5:] + '"', text, count=1)
                    if (path.parent / "src/main.rs").exists() and not any(
                            t.get("name") == name or t.get("path") == "src/main.rs"
                            for t in spec.get("bin", [])):
                        text = text.rstrip() + f'\n\n[[bin]]\nname = "{name}"\npath = "src/main.rs"\n'
        if text != old:
            changes[path] = text
    print(f"{len(names)} packages, {len(before)} programs, {len(changes)} files to update")
    if not args.apply and changes:
        for path in changes:
            print(path.relative_to(ROOT))
        return 1
    for path, text in changes.items():
        path.write_bytes(text.encode())
    # Let Cargo rewrite only the changed local records, retaining external pins.
    cargo("tree", "--offline", "--workspace", "--depth", "0", *([] if args.apply else ["--locked"]))
    if args.apply and any(p.suffix == ".rs" for p in changes):
        cargo("fmt", "--all")
    after = programs()
    if before != after:
        sys.exit(f"Changed programs: {set(before) ^ set(after)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
