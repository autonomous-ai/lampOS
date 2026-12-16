"""Read-only proof for a release export and, optionally, its reused copy.

Run on the checked-out tested tree. The reuse decision itself remains in
lampos-reuse.py. This comparison never signs, uploads or executes an artifact.
"""
import argparse
import json
from pathlib import Path
import runpy
import subprocess

HERE = Path(__file__).resolve().parent
EXPORT = runpy.run_path(str(HERE / "lampos-publish-artifact.py"))
PUBLISH = runpy.run_path(str(HERE / "lampos-publish.py"))
SOURCE = HERE.parents[1]


def check(folder, metadata, source=SOURCE):
    publisher = PUBLISH["Publisher"](folder, source, {})
    publisher.sha = "HEAD"
    files = publisher.artifact_inventory()
    expected = {name for name, path in EXPORT["inventory"](metadata).values()}
    difference = expected ^ (files.keys() - {"SHA256SUMS", "TREE"})
    if difference:
        raise ValueError(f"export differs from Cargo targets: {sorted(difference)}")
    retained = publisher.release_binaries(files)
    return files, retained


def compare(first, second):
    if first != second:
        raise ValueError("cold and reused export differ: " + ", ".join(sorted(
            name for name in first.keys() | second.keys() if first.get(name) != second.get(name))))


def metadata():
    return json.loads(subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps", "--locked", "--offline"],
        cwd=SOURCE / "os", timeout=60))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("export", type=Path)
    parser.add_argument("--reused", type=Path)
    args = parser.parse_args()
    targets = metadata()
    files, release = check(args.export, targets)
    if args.reused:
        if args.reused.samefile(args.export):
            parser.error("supply two distinct exports")
        other, _ = check(args.reused, targets)
        compare(files, other)
    print(json.dumps(dict(tree=(args.export / "TREE").read_text().strip(), retained=sorted(release),
                          exported=len(files) - 2, compared_reuse=bool(args.reused))))
