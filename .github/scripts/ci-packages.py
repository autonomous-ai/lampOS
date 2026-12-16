"""Reject stale Cargo selectors without treating release binary names as packages."""
from pathlib import Path
import re
import sys
import tomllib

# Check package positions, never --bin, release URLs, unit names or the update channel.
SELECTOR = re.compile(
    r"""(?: (?<![\w-])(?:-p|--package|--exclude)(?:\s+|=)["']?
          | (?:binary_id|package)\(=?
          | select\(\.name\s*==\s*["']
          | (?:--features[=\s]+|,)(?=[\w-]+/)
          ) ((?:lamp|pai)-[\w$-]+)""", re.X)
ROOT = Path(__file__).resolve().parents[2]


def check(root):
    workspace = root / "os"
    members = tomllib.loads((workspace / "Cargo.toml").read_text())["workspace"]["members"]
    packages = set()
    for member in members:
        manifest = workspace / member / "Cargo.toml"
        name = tomllib.loads(manifest.read_text())["package"]["name"]
        if member.startswith("crates/") and name.startswith("lamp-"):
            yield f"{manifest.relative_to(root)}: stale package {name}"
        packages.add(name)

    workflows = sorted((root / ".github/workflows").glob("*.y*ml"))
    for path in [*workflows, workspace / ".config/nextest.toml"]:
        for number, line in enumerate(path.read_text().splitlines(), 1):
            for name in SELECTOR.findall(line):
                if name != "pai-$part" and name not in packages:
                    yield f"{path.relative_to(root)}:{number}: unknown workspace package {name}"

    scripts = root / ".github/scripts"
    for path in (*scripts.glob("lampos-pr-crates*.py"), scripts / "lampos-publish-artifact.py"):
        for number, line in enumerate(path.read_text().splitlines(), 1):
            if path.name == "lampos-publish-artifact.py" and not line.startswith("EXAMPLES ="):
                continue
            names = re.findall(r"""(?:["']|binary_id\(|-p )(lamp-[\w-]+)""", line)
            if not line.lstrip().startswith("#") and any(name not in packages and not (name == "lamp-school" and "sdk/apps/lamp-school/" in line) for name in names):
                yield f"{path.relative_to(root)}:{number}: stale package selector"


if __name__ == "__main__":
    errors = list(check(ROOT))
    if errors:
        sys.exit("\n".join(errors))
