#!/usr/bin/env python3
"""Check the team and hardware layout. Replay from a clean post-#10943 root with --apply.

The script may itself be the only modified file. Review the staged diff.
For the earlier nine-folder move use the version at 1313848029.
"""
import re
import subprocess
import sys
from pathlib import Path

SELF = ".github/scripts/move-layout.py"
MOVES = {
    "training": "models/training",
    "goals": "team/goals",
    "builders": "team/builders",
    "production": "os/crates/station/production",
    "scripts/imager": "robots/lamp/imager",
}
# Match repository paths, not bus topics (goals/set, goals/state), CDN
# production URLs, V1 attribution or the names of programs and packages.
OLD = re.compile(
    r"(?<![\w/-])(?P<up>(?:\.\./)*)"
    r"(?P<root>training(?=/(?:name|stop|memory-embed|npu-yunet|mouth|[`)'\"\s]))"
    r"|builders(?=/)|goals(?=/(?:Goals\.md|index\.html|[`)]))"
    r"|production(?=/(?:matrix-|[`)'\"\s]))"
    r"|scripts/imager(?!/build-orangepi\.sh))"
)
SKIP = ("dev/", "os/crates/update/tests/fixtures/", "os/docs/verification/", "os/docs/vi/verification/", "os/third_party/",
        "os/vendor/", "os/tools/guide-parity/runs/", "os/tools/reply-eval/data/", "dev/tests/", "dev/mirror/dist/")


def git(*args):
    return subprocess.check_output(["git", *args])


def ci(name, text):
    if name.startswith(".github/workflows/"):
        # Already covered by dev/**, models/** and os/**.
        for folder in ("training", "production"):
            text = text.replace(f"      - '{folder}/**'\n", "").replace(f"'{folder}/**', ", "")
        text = text.replace("dev training examples models production skill-creator lamp-school builders",
                            "dev examples models skill-creator lamp-school team/builders")
        if name.endswith("lampos-doc-links.yml"):
            text = text.replace("      - 'os/docs/**'", """      - 'team/builders/**'
      - 'os/crates/station/production/**'
      - 'os/docs/**'""")
    if name.endswith("docs-links/check.mjs"):
        text = re.sub(r"const siblings = .*;", "const siblings = ['skills', 'dev', 'examples', 'models', 'skill-creator', 'lamp-school', 'team', 'robots'];", text)
    if name.endswith("lampos-source-times.py"):
        text = re.sub(r'"skills", "dev", "training".*?\]', '"skills", "dev", "examples", "models", "skill-creator", "lamp-school"]', text)
    if name.endswith("lampos-pr-crates.py"):
        text = re.sub(r'SHARED_INPUTS = \([^)]*\)', 'SHARED_INPUTS = ("skills/", "dev/", "examples/", "models/", "skill-creator/", "lamp-school/")', text)
        text = text.replace('"training/":', '"models/training/":')
        text = text.replace('"production/":', '"os/crates/station/production/":')
    if name.endswith("lampos-pr-crates-test.py"):
        text = text.replace("docs|builders", "docs|team/builders")
    if name.endswith("lampos-review-gate-test.py"):
        text = text.replace('"os/goals/x.html",', '"os/goals/x.html", "team/builders/x.html",')
    if name.endswith("lampos-review-gate.py"):
        text = text.replace("root goals/", "team/goals/").replace('path.startswith("goals/")', 'path.startswith("team/goals/")')
    if name.endswith(("lampos-review-gate-test.py", "lampos-required-test.py")):
        text = text.replace('"goals/', '"team/goals/')
    if name.endswith("coordination/lib.sh"):
        text = text.replace("dev/*|training/*|examples/*|models/*|production/*|skill-creator/*|lamp-school/*",
                            "dev/*|examples/*|models/*|skill-creator/*|lamp-school/*")
    return text


def rewrite(name, text):
    if name.startswith(".github/"):
        text = ci(name, text)
    if name.startswith("team/builders/"):
        text = re.sub(r"(?<!/)\.\./(?=os/|robots/|dev/|skills/|models/)", "../../", text)
    if name.startswith("models/training/"):
        text = text.replace("../../models/", "../../").replace("../../.cache/", "../../../.cache/")
        text = text.replace("../../os/", "../../../os/").replace("HERE.parent.parent", "HERE.parents[2]")
    if name == "robots/lamp/imager/Makefile":
        text = text.replace("../../robots/lamp/", "../").replace("../../os/", "../../../os/")
    if name == "os/crates/station/src/matrix.rs":
        text = text.replace("../../../../production/", "../production/")
    if name in ("team/goals/index.html", "team/goals/README.md"):
        text = text.replace("autonomous-ai/lampOS", "autonomous-ai/physical-ai").replace("lamp-voice", "main")
        text = text.replace("/main/goals/Goals.md", "/main/team/goals/Goals.md")
    if name == "os/tools/pai-packages.py":
        text = re.sub(r'"os", "scripts",\n +".*?\n +.*?"\*\.md"', '"os", "robots/lamp/imager",\n         "dev", "skills", "models", "examples",\n         "team/builders", "lamp-school", "skill-creator", "*.md"', text)
        text = text.replace('"scripts/"', '"robots/lamp/imager/"')

    def move(match):
        old, up = match["root"], match["up"]
        if up and old == "production" and name == "os/crates/station/src/matrix.rs":
            return match[0]
        if 'producer_name=' in text[max(0, match.start()-32):match.start()]:
            return match[0]
        return up + MOVES[old]

    return OLD.sub(move, text)


def files():
    # The same candidate set for replay and verification, including both
    # relative paths inside moved files and literal references elsewhere.
    paths = git("ls-files", "-z").decode().split("\0")
    for name in paths:
        if not name or name == SELF or name.startswith(SKIP) or "evidence" in Path(name).parts:
            continue
        path = Path(name)
        if path.is_symlink() or not path.is_file():
            continue
        if path.suffix not in (".md", ".sh", ".rs", ".py", ".toml", ".html", ".yml",
                               ".yaml", ".mjs", ".ts", ".js", ".json", ".gitignore", ""):
            continue
        with path.open("rb") as stream:
            if b"\0" in stream.read(8000):
                continue
        data = path.read_bytes()
        if name.startswith((".github/", "models/training/", "team/", "robots/lamp/imager/")) or any(
                token in data for token in (b"os/skills/", b"os/dev/", b"training/", b"production/", b"builders/",
                                           b"goals/", b"imager", b"pai-packages", b"lamp-school")):
            yield name, data.decode("utf8", "surrogateescape")


def main():
    apply = sys.argv[1:] == ["--apply"]
    if sys.argv[1:] and not apply:
        sys.exit("usage: python3 " + SELF + " [--apply]")
    if apply:
        if git("status", "--porcelain", "--", ".", ":!" + SELF) or re.search(rb"^S ", git("ls-files", "-t"), re.M):
            sys.exit("Use a clean, complete checkout")
        for old, new in MOVES.items():
            if not Path(old).is_dir() or Path(new).exists():
                sys.exit(f"Expected {old} and no {new}")
        for old, new in MOVES.items():
            Path(new).parent.mkdir(parents=True, exist_ok=True)
            git("mv", old, new)
        for parent in ("scripts",):
            if not any(Path(parent).iterdir()):
                Path(parent).rmdir()
    if git("ls-files", "--", *MOVES):
        sys.exit("Old team or hardware paths remain")
    for new in MOVES.values():
        if not Path(new).is_dir():
            sys.exit("Missing " + new)
    changed = []
    for name, text in files():
        if apply:
            out = rewrite(name, text)
            if out != text:
                Path(name).write_bytes(out.encode("utf8", "surrogateescape"))
                changed.append(name)
        else:
            for match in OLD.finditer(text):
                if name == "os/crates/station/src/matrix.rs" and match[0] == "../production":
                    continue
                if 'producer_name=' in text[max(0, match.start()-32):match.start()]:
                    continue
                print(name, match[0])
                changed.append(name)
            if re.search(r"(?<![\w/-])os/(?:skills|dev|builders|training|examples|models|production|skill-creator|lamp-school)/", text):
                print(name, "stale os/ path")
                changed.append(name)
    if apply:
        rust = [p for p in changed if p.endswith(".rs") and p.startswith("os/crates/")]
        if rust:
            subprocess.run(["rustfmt", "--edition", "2024", "--config", "skip_children=true", *rust], check=True)
        git("add", "--", SELF, *changed)
        print(f"Moved {len(MOVES)} folders and updated {len(changed)} files")
    elif changed:
        sys.exit("Found stale paths")
    else:
        print("Team and hardware layout OK")


if __name__ == "__main__":
    main()
