"""Exercise actual released readers in private synthetic store directories."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

OS = Path(__file__).resolve().parents[2]
PINS = {
    "21233": ("0fc31b4f00d76bf4515e4f5b325a021fb2c1c261", "lampOS", "lamp"),
    "21434": ("64f4a6417b372f9798561444a19a1a70c3ed590d", "os", "pai"),
}


def build(work, version, tree, prefix):
    pkg = work / version
    pkg.mkdir(exist_ok=True)
    shutil.copy(tree / "Cargo.lock", pkg)
    shutil.copy(Path(__file__).with_name("reader.rs"), pkg)
    shutil.copy(OS / "crates/update/src/migration/snapshot_cases.rs", pkg)
    name = "reader-" + version
    manifest = f"""[workspace]
[package]
name = "{name}"
version = "0.0.0"
edition = "2024"
[[bin]]
name = "{name}"
path = "reader.rs"
[features]
guard = []
[dependencies]
serde_json = "1"
"""
    parts = ["memory", "eyes", "schedule", "tasks"]
    if version == "current":
        parts.append("update")
    for part in parts:
        path = tree / "crates" / part
        manifest += f'pai-{part} = {{ package = "{prefix}-{part}", path = {json.dumps(str(path))} }}\n'
    (pkg / "Cargo.toml").write_text(manifest)
    target = Path(os.environ.get("CARGO_TARGET_DIR", work / "target")).resolve()
    command = ["cargo", "build", "--offline", "-j4", "--manifest-path",
               pkg / "Cargo.toml", "--target-dir", target]
    if version == "current":
        command.extend(["--features", "guard"])
    subprocess.run(command, cwd=tree, check=True)
    return Path(shutil.copy(target / "debug" / name, pkg))


def exercise(root, old, current):
    base = root / "var/lib"
    for part in ("memory", "eyes"):
        (base / f"lampos-{part}").mkdir(parents=True)

    def run(binary, action):
        subprocess.run([binary, action], check=True, cwd=root)

    def move(source, dest, parts):
        for part in parts:
            src, dst = (base / f"{p}-{part}" for p in (source, dest))
            if os.path.lexists(dst):
                raise RuntimeError("unexpected duplicate fixture")
            identity = src.stat()
            src.rename(dst)
            if os.path.lexists(src) or not os.path.samestat(identity, dst.stat()):
                raise RuntimeError("fixture did not move intact")

    run(old, "snapshots")
    run(old, "seed")
    move("lampos", "pai", ("memory", "eyes"))
    # These two stores first appear under the new programs.
    for part in ("schedule", "tasks"):
        (base / f"pai-{part}/store").mkdir(parents=True)
    run(current, "write")

    def inventory(prefix):
        return {
            (part, path.relative_to(folder)): hashlib.sha256(path.read_bytes()).digest()
            for part in ("memory", "eyes", "schedule", "tasks")
            for folder in [base / f"{prefix}-{part}"]
            for path in folder.rglob("*") if path.is_file()
        }

    live = inventory("pai")
    move("pai", "lampos", ("memory", "eyes", "schedule", "tasks"))
    run(current, "guard")
    if inventory("lampos") != live:
        raise RuntimeError("returned store content changed")
    run(old, "read")
    run(old, "read")


def main():
    os.umask(0o077)
    with tempfile.TemporaryDirectory() as tmp:
        work = Path(tmp)
        current = build(work, "current", OS, "pai")
        for version, (pin, folder, prefix) in PINS.items():
            source = work / ("source-" + version)
            git = ["git", "-C", OS, "worktree"]
            subprocess.run([*git, "add", "-q", "--detach", source, pin], check=True)
            try:
                old = build(work, version, source / folder, prefix)
                exercise(work / ("fixture-" + version), old, current)
                print(f"{version} PASS twice: memories 0/2, faces 0/1, reminders 1, tasks 1")
            finally:
                subprocess.run([*git, "remove", source], check=True)


if __name__ == "__main__":
    main()
