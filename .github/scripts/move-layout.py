#!/usr/bin/env python3
"""Check the workspace layout. Replay from a clean post-#10943 root with --apply.

The script may itself be the only modified file. Review the staged diff.
For the earlier nine-folder move use the version at 1313848029.
"""
import re
import subprocess
import sys
from pathlib import Path

SELF = ".github/scripts/move-layout.py"
MOVES = {
    "skill-creator": "dev/skill-creator",
    "examples/relaxing-music": "dev/examples/relaxing-music",
    "training": "models/training",
    "goals": "team/goals",
    "builders": "team/builders",
    "lamp-school": "dev/lamp-school",
    "production": "os/crates/station/production",
    "scripts/imager": "robots/lamp/imager",
}
# Match repository paths, not bus topics (goals/set, goals/state), CDN
# production URLs, V1 attribution or the names of programs and packages.
OLD = re.compile(
    r"(?<![\w/-])(?P<up>(?:\.\./)*)"
    r"(?P<root>training(?=/(?:name|stop|memory-embed|npu-yunet|mouth|[`)'\"\s]))"
    r"|builders(?=/)|goals(?=/(?:Goals\.md|index\.html|[`)]))"
    r"|production(?=/(?:matrix-|[`)'\"\s]))|lamp-school(?=/)"
    r"|skill-creator(?=/)|examples/relaxing-music\b|scripts/imager(?!/build-orangepi\.sh))"
)
SKIP = ("os/crates/tasks/script-helper/", "os/tools/sim-control/", "os/crates/update/tests/fixtures/", "os/docs/verification/", "os/docs/vi/verification/", "os/third_party/",
        "os/vendor/", "os/tools/guide-parity/runs/", "os/tools/reply-eval/data/", "sdk/tests/goal1-", "sdk/apps/mirror/dist/")



def as_shipped(name):
    """The product's unit files: a lamp installs them byte for byte, so the path in one of their comments is
    left as stable ships it. A rewritten comment rewrites the unit on every lamp and leaves the updater no way
    back to the build before it (build 21365, 16 Dec 2026)."""
    if name.startswith(("os/deploy/lamp-4ace/", "os/deploy/lamp-52e6/")) and name.endswith(".service"):
        return True
    return name.startswith("os/deploy/product/") and name.endswith((".service", ".socket", ".timer", ".path", ".slice", ".target", ".conf"))


def git(*args):
    return subprocess.check_output(["git", *args])


def ci(name, text):
    if name.endswith("/lampos-sdk.yml"):
        text = text.replace("'examples/**'", "'dev/examples/**'")
    if name.startswith(".github/workflows/"):
        text = text.replace("dev examples models skill-creator lamp-school team/builders", "dev models team/builders")
        # Already covered by dev/**, models/** and os/**.
        for folder in ("examples", "training", "production", "skill-creator", "lamp-school"):
            text = text.replace(f"      - '{folder}/**'\n", "").replace(f"'{folder}/**', ", "")
        text = text.replace("dev training examples models production skill-creator lamp-school builders",
                            "dev models team/builders")
        if name.endswith("lampos-doc-links.yml") and "team/builders/**" not in text:
            text = text.replace("      - 'os/docs/**'", """      - 'team/builders/**'
      - 'os/crates/station/production/**'
      - 'os/docs/**'""")
    if name.endswith("docs-links/check.mjs"):
        text = re.sub(r"const siblings = .*;", "const siblings = ['skills', 'dev', 'models', 'team', 'robots'];", text)
    if name.endswith("lampos-source-times.py"):
        text = re.sub(r'"skills", "dev", "(?:training|examples)".*?\]', '"skills", "dev", "models"]', text)
    if name.endswith("lampos-pr-crates.py"):
        text = re.sub(r'SHARED_INPUTS = \([^)]*\)', 'SHARED_INPUTS = ("skills/", "dev/", "models/")', text)
        text = text.replace('"examples/":', '"dev/examples/":').replace('"training/":', '"models/training/":')
        text = text.replace('"production/":', '"os/crates/station/production/":')
    if name.endswith("lampos-pr-crates-test.py"):
        text = text.replace("docs|builders", "docs|team/builders")
    if name.endswith("lampos-review-gate-test.py") and "team/builders/x.html" not in text:
        text = text.replace('"os/goals/x.html",', '"os/goals/x.html", "team/builders/x.html",')
    if name.endswith("lampos-review-gate.py"):
        text = text.replace("root goals/", "team/goals/")
    if name.endswith(("lampos-review-gate-test.py", "lampos-required-test.py")):
        text = text.replace('"goals/', '"team/goals/')
    if name.endswith("coordination/lib.sh"):
        text = text.replace("dev/*|examples/*|models/*|skill-creator/*|lamp-school/*", "dev/*|models/*")
        text = text.replace("dev/*|training/*|examples/*|models/*|production/*|skill-creator/*|lamp-school/*",
                            "dev/*|models/*")
    return text


def rewrite(name, text):
    if name.startswith(".github/"):
        text = ci(name, text)
    if name.startswith("team/builders/") and "builders" in MOVES:
        text = re.sub(r"(?<!/)\.\./(?=os/|robots/|dev/|skills/|models/)", "../../", text)
    if name.startswith("models/training/") and "training" in MOVES:
        text = text.replace("../../models/", "../../").replace("../../.cache/", "../../../.cache/")
        text = text.replace("../../os/", "../../../os/").replace("HERE.parent.parent", "HERE.parents[2]")
    if name.startswith("dev/mirror/"):
        text = text.replace("../../../lamp-school/", "../../lamp-school/") if "/src/" in name or "/scripts/" in name else text.replace("../../lamp-school/", "../lamp-school/")
    if name == "dev/lamp-school/scripts/model.mjs":
        text = text.replace("../robots/", "../../robots/").replace("root, '..', 'robots'", "root, '..', '..', 'robots'")
    if name == "robots/lamp/imager/Makefile" and "scripts/imager" in MOVES:
        text = text.replace("../../robots/lamp/", "../").replace("../../os/", "../../../os/")
    if name in ("os/crates/skills/tests/it/format.rs", "dev/python/tests/test_store_skillcheck.py"):
        text = text.replace('"skills", "examples"', '"skills", "dev/examples"').replace("`examples/*`", "`dev/examples/*`")
    if name == "os/crates/station/src/matrix.rs":
        text = text.replace("../../../../production/", "../production/")
    if name == "os/README.md":
        text = text.replace("](../dev/)", "](../sdk/)")
        text = text.replace("`examples/`](../examples/)", "`dev/examples/`](../dev/examples/)")
    if name in ("team/goals/index.html", "team/goals/README.md"):
        text = text.replace("autonomous-ai/lampOS", "autonomous-ai/physical-ai").replace("lamp-voice", "main")
        text = text.replace("/main/goals/Goals.md", "/main/team/goals/Goals.md")
    if name == "os/tools/pai-packages.py":
        text = text.replace('"models", "examples",\n         ', '"models", ').replace('"team/builders", "lamp-school", "skill-creator",', '"team/builders",')
        text = re.sub(r'"os", "scripts",\n +".*?\n +.*?"\*\.md"', '"os", "robots/lamp/imager",\n         "dev", "skills", "models", "team/builders", "*.md"', text)
        text = text.replace('"scripts/"', '"robots/lamp/imager/"')

    def move(match):
        old, up = match["root"], match["up"]
        if up and ((old == "lamp-school" and name.startswith("dev/mirror/")) or
                   (old == "production" and name == "os/crates/station/src/matrix.rs")):
            return match[0]
        if old == "training" and 'producer_name=' in text[max(0, match.start()-32):match.start()]:
            return match[0]
        return up + MOVES.get(old, old)

    return OLD.sub(move, text) if any(s in text for s in MOVES) else text


def ci_dev(name, text):
    """Follow developer sources, keeping the kit and legacy tests distinct."""
    if not name.startswith(".github/") or name.endswith("/move-layout.py"):
        return text
    if name.endswith(("/lampos-sim-bundle.yml", "/lampos-virtual-image.yml")):
        text = text.replace("      - 'dev/bridge/**'\n", "      - 'dev/bridge/**'\n      - 'dev/apps/mirror/dist/**'\n")
    if name.endswith("/lampos-dev.yml"):
        text = text.replace("folder = Path(os.environ['KIT_ROOT']) / 'dev' / suite / 'tests'",
                            "subdir = 'examples/showcase' if suite == 'showcase' else suite\n"
                            "              folder = Path(os.environ['KIT_ROOT']) / 'dev' / subdir / 'tests'")
    if name.endswith("/workspace-paths.py"):
        text = text.replace('dev / "mirror/dist"', 'dev / "apps/mirror/dist"')
    return text


def kit_dev(name, text):
    """Kit paths computed relative to source files, not to the checkout."""
    if name == "dev/bridge/build.rs":
        text = text.replace("../mirror", "../apps/mirror")
    elif name == "dev/python/setup.py":
        text = text.replace('HERE.parent / "mirror"', 'HERE.parent / "apps" / "mirror"')
        text = text.replace("../mirror/dist", "../apps/mirror/dist")
        text = text.replace('.parent.parent / "mirror" / "dist"', '.parent.parent / "apps" / "mirror" / "dist"')
    elif name in ("dev/python/src/lamp/testing.py", "dev/python/src/pai/testing.py"):
        # The wheel still serves the packaged mirror/ beside testing.py.
        text = text.replace('here.parents[2] / "mirror"', 'here.parents[2] / "apps" / "mirror"')
    elif name == "dev/python/tests/test_version.py":
        text = text.replace('HERE.parent / "mirror"', 'HERE.parent / "apps" / "mirror"')
    elif name == "dev/python/tests/test_cli_tutorials.py":
        text = text.replace('parents[2] / "tutorials"', 'parents[2] / "guide" / "tutorials"')
    elif name == "dev/python/tests/test_guide.py":
        text = text.replace('GUIDE.parent / "ideas.md"', 'GUIDE.parent / "guide" / "ideas.md"')
        text = text.replace('](ideas.md)', '](guide/ideas.md)')
    elif name == "dev/guide/tutorials/tests/test_tutorials.py":
        text = text.replace('ROOT.parent / "python"', 'ROOT.parent.parent / "python"')
    elif name == "dev/apps/mirror/tests/unit/card.test.ts":
        text = text.replace("../../../python/", "../../../../python/")
    elif name == "dev/apps/lamp-school/scripts/model.mjs":
        text = text.replace("../../robots/", "../../../robots/")
        text = text.replace("join(root, '..', '..', 'robots'", "join(root, '..', '..', '..', 'robots'")
    return text


import os
import hashlib

GUIDES = "concepts.md cli.md models.md python-setup.md think-fast.md think-slow.md ship.md start-timing.md ideas.md tutorials".split()
SDK = {
    "dev/mirror": "dev/apps/mirror",
    "dev/lamp-school": "dev/apps/lamp-school",
    "dev/showcase": "dev/examples/showcase",
    **{"dev/" + p: "dev/guide/" + p for p in GUIDES},
}


def mapped(name, mapping):
    for old, new in mapping.items():
        if name == old or name.startswith(old + "/"):
            return new + name[len(old):]
    return name


def different_links(before, after, text):
    def fix(m):
        part = m[1]
        if not part or ":" in part or part.startswith(("/", "#", "$")):
            return m[0]
        old = os.path.normpath(os.path.join(os.path.dirname(before), part))
        new = mapped(old, SDK)
        if new == old and before == after:
            return m[0]
        if old.startswith("../") or not Path(mapped(new, {"dev": "sdk"})).exists():
            return m[0]
        to = os.path.relpath(new, os.path.dirname(after) or ".")
        if part.endswith("/"):
            to += "/"
        return "](" + to
    return re.sub(r"\]\(([^#?\s)]+)", fix, text)


def tools(name, text):
    if name == "os/tools/virtual-lamp.sh":
        text = text.replace("-- skills dev models", "-- skills sdk models")
    if name == "os/tools/native-sim-bundle.sh":
        text = text.replace("LAMP=127.0.0.1:8799", "ROBOT=127.0.0.1:8799")
        text = text.replace("python3 -m lamp.cli", "python3 -m pai")
        text = text.replace("lm hello failed", "pai hello failed").replace("lm skill push failed", "pai skill push failed")
    if name.startswith("os/tools/guide-parity/"):
        text = text.replace('/ "dev"', '/ "sdk"').replace('"tutorials/', '"guide/tutorials/')
    if name == "os/tools/pai-packages.py":
        text = text.replace('"dev", "skills"', '"sdk", "skills"')
    return text


# The original recorded command must retain its historical checkout path.
RECORDED_SHOWCASE = "{recorded_workspace}/dev/showcase/"


def developer(before, name, text):
    if name == "os/tools/guide-parity/run.py":
        return RECORDED_SHOWCASE.join(developer_paths(before, name, part) for part in text.split(RECORDED_SHOWCASE))
    return developer_paths(before, name, text)


def developer_paths(before, name, text):
    if name.endswith(".md"):
        text = different_links(before, name, text)
    if name.startswith(".github/"):
        text = ci_dev(name, text)
        text = text.replace("os skills dev models", "os skills sdk models")
        text = text.replace("'dev' /", "'sdk' /").replace("Path(\"dev\")", "Path(\"sdk\")")
        text = text.replace('"skills", "dev",', '"skills", "sdk",').replace("'skills', 'dev',", "'skills', 'sdk',")
    elif name.startswith("dev/"):
        text = kit_dev(name, text)
    elif name.startswith("os/tools/"):
        text = tools(name, text)
    if name == "dev/start-test.sh":
        text = text.replace("/repo/dev", "/repo/sdk").replace("/tmp/dev", "/tmp/sdk")
    if name == "dev/start.sh":
        text = text.replace("autonomous-ai/lampOS/blob/lamp-voice/os/sdk/", "autonomous-ai/physical-ai/blob/main/os/sdk/")
        text = text.replace("autonomous-ai/lampOS/lamp-voice/dev/", "autonomous-ai/physical-ai/main/dev/")
    for source, dest in SDK.items():
        if source not in text:
            continue
        text = re.sub(r"(?<![\w-])" + re.escape(source) + r"(?![\w.-])", dest, text)
    # The original kit directory is the last move. Limit /dev substitutions
    # to kit names, leaving Unix devices, dev dependencies and /run/lamp-dev.
    text = re.sub(r"(?<![\w.-])(?<!/)dev/(?=(?:[A-Z]|python\b|js\b|guide\b|examples\b|apps\b|bridge\b|media\b|product\b|mcp\b|reference\b|tests\b|root_readme|start[.*-]|skill-creator|[`\s'\"*){]))", "sdk/", text)
    text = re.sub(r"(?<=/)(?:dev)/(?=python\b|js\b|guide\b|examples\b|apps\b|bridge\b|media/|product\b|mcp\b|reference\b|tests\b|root_readme|start[.*-]|skill-creator|README\.md|AGENTS\.md|CHANGELOG\.md)", "sdk/", text)
    text = text.replace('crates.join("../../dev")', 'crates.join("../../sdk")')
    text = text.replace("((dev/[^)#]", "((sdk/[^)#]")
    text = re.sub(r"autonomous-ai/(?:lampOS|physical-ai)/((?:blob/|tree/)?)lamp-voice/sdk/", r"autonomous-ai/physical-ai/\1main/sdk/", text)
    text = text.replace("../dev ", "../sdk ").replace("/src/dev/", "/src/sdk/")
    return text


def renew():
    # Follow test_version.py, including Mirror's source path in the digest.
    root = Path("sdk/python")
    test = root / "tests/test_version.py"
    recorded = test.read_text()
    version, previous = re.search(r'BUILD = \("([^"]+)", "([0-9a-f]+)"\)', recorded).groups()
    package = root / "src" / ("pai" if (root / "src/pai").is_dir() else "lamp")
    # This is still the same unpublished release candidate. Preserve both
    # package versions and the install pins while recording the new paths.
    sources = [root / "pyproject.toml", root / "setup.py"]
    for folder in (package, root / "vendor", Path("sdk/apps/mirror/dist")):
        sources.extend(p for p in folder.rglob("*") if p.is_file() and p.name != "_version.py"
                       and "__pycache__" not in p.parts and not p.name.startswith("."))
    digest = hashlib.sha256()
    for path in sorted(sources):
        digest.update(path.relative_to("sdk").as_posix().encode() + b"\0")
        digest.update(path.read_bytes().replace(b"\r\n", b"\n") + b"\0")
    test.write_text(recorded.replace(f'BUILD = ("{version}", "{previous}")',
                                     f'BUILD = ("{version}", "{digest.hexdigest()[:16]}")'))
    return [str(test)]



def finish(name, text):
    if name == ".github/scripts/lampos-review-gate.py":
        text = text.replace('path.startswith("goals/")', 'path.startswith("team/goals/")')
    if name.startswith("os/tools/guide-parity/"):
        text = text.replace('"showcase/', '"examples/showcase/').replace('DEV / "tutorials"', 'DEV / "guide" / "tutorials"')
    if name == "os/tools/guide-parity/run.py":
        text = text.replace('lm deploy sdk/", f"lm deploy {recorded_workspace}/dev/"',
                            'lm deploy sdk/examples/showcase/", f"lm deploy {recorded_workspace}/dev/showcase/"')
    text = text.replace("sdk/tests/conformance/", "dev/tests/conformance/")
    text = re.sub(r"([0-9a-f]{40}/lampOS[/])sdk/", r"\1dev/", text)

    return text


def files():
    # The same candidate set for replay and verification, including both
    # relative paths inside moved files and literal references elsewhere.
    paths = git("ls-files", "-z").decode().split("\0")
    for name in paths:
        if not name or name == SELF or name.startswith(SKIP) or "evidence" in Path(name).parts or as_shipped(name):
            continue
        path = Path(name)
        if path.is_symlink() or not path.is_file():
            continue
        if path.suffix not in (".md", ".sh", ".rs", ".py", ".toml", ".html", ".yml",
                               ".yaml", ".mjs", ".ts", ".js", ".json", ".gitignore", ".service", ".dockerignore", ".in", ".bash", ".tsx", ".txt", ".zsh", ""):
            continue
        with path.open("rb") as stream:
            if b"\0" in stream.read(8000):
                continue
        data = path.read_bytes()
        if name.startswith((".github/", "models/training/", "team/", "sdk/", "robots/")) or any(
                token in data for token in (b"sdk/", b"/sdk", b"dev/", b"/dev\"", b"examples/relaxing", b"training/", b"production/", b"builders/",
                                           b"goals/", b"skill-creator", b"imager", b"lamp-school", b"os/skills", b"os/dev", b"it/format.rs", b"dev", b"skills\", \"examples")):
            yield name, data.decode("utf8", "surrogateescape")


# Match repository spellings, not Unix devices, deployed locations, bus
# topics, release tags or the lamp-voice service. lamp-bridge is a kit crate.
README_OLD = re.compile(
    r"autonomous-ai/(?:lampOS|autonomous-os)\b"
    r"|(?<![\w.-])(?:lampOS[/]|os/(?:dev|sdk)(?![\w-])|dev/(?!tests/conformance/))"
    r"|(?:origin/|/(?:tree|blob)/|--(?:base|branch)[ =]|branch[ =]+|into )`?lamp-voice\b"
    r"|(?<![\w-])(?:lm|lampctl|lampos-kit)(?![\w-])"
    r"|\b(?:LAMP=|import lamp\b|from lamp import\b)"
    r"|(?:-p\s+|--package[ =])lamp-(?!bridge\b)[\w-]+"
    r"|^#\s+lampOS\b|^lampOS (?:is|provides|supports)\b"
)
DEVICE_PATH = re.compile(
    r"(?:/(?:opt|etc|var/lib|usr/local/lib|home/lamp/\.local/state)/lampOS[/]|var/lib/lampOS[/]skills/store-key\.pub|(?<![\w./-])/dev/)"
)


def readme_errors():
    # The timing reports preserve the exact commands measured at the time.
    for name in git("ls-files", "-z", "README.md", "*/README.md").decode().split("\0"):
        if not name or name.startswith(("os/docs/verification/", "os/docs/vi/verification/",
                                        "os/tools/guide-parity/runs/")):
            continue
        for number, line in enumerate(Path(name).read_text().splitlines(), 1):
            match = README_OLD.search(DEVICE_PATH.sub("/", line))
            if match:
                yield f"{name}:{number}: obsolete README reference {match[0]}"


def main():
    apply = sys.argv[1:] == ["--apply"]
    if sys.argv[1:] and not apply:
        sys.exit("usage: python3 " + SELF + " [--apply]")
    if apply:
        if git("status", "--porcelain", "--", ".", ":!" + SELF) or re.search(rb"^S ", git("ls-files", "-t"), re.M):
            sys.exit("Use a clean, complete checkout")
        if Path("team/goals").is_dir():
            for old in ("goals", "builders", "production", "training", "scripts/imager"):
                if not Path(MOVES.pop(old)).is_dir():
                    sys.exit("Incomplete team layout")
        for old, new in MOVES.items():
            if not Path(old).is_dir() or Path(new).exists():
                sys.exit(f"Expected {old} and no {new}")
        for old, new in MOVES.items():
            Path(new).parent.mkdir(parents=True, exist_ok=True)
            git("mv", old, new)
        for parent in ("examples", "scripts"):
            if Path(parent).is_dir() and not any(Path(parent).iterdir()):
                Path(parent).rmdir()
        for old, new in SDK.items():
            Path(new).parent.mkdir(parents=True, exist_ok=True)
            git("mv", old, new)
        git("mv", "dev", "sdk")
    roots = {p.split("/")[0] for p in git("ls-files").decode().splitlines()
             if "/" in p and not p.startswith(".")}
    expected = {"os", "sdk", "models", "robots", "skills", "team"}
    if not apply:  # The historical migration predates the agents directory.
        expected.add("agents")
    if roots != expected:
        sys.exit(f"Unexpected layout: {sorted(roots)}")
    for new in MOVES.values():
        if not Path(mapped(mapped(new, SDK), {"dev": "sdk"})).is_dir():
            sys.exit("Missing " + new)
    changed = []
    for name, text in files():
        if apply:
            interim = mapped(name, {"sdk": "dev"})
            before = mapped(interim, {v: k for k, v in SDK.items()})
            out = rewrite(before, text)
            if before.startswith(("dev/", "os/sdk/", ".github/", "os/tools/")) or "dev" in out or "sdk" in out:
                out = developer(before, interim, out)
            out = finish(name, out)
            if out != text:
                Path(name).write_bytes(out.encode("utf8", "surrogateescape"))
                changed.append(name)
        else:
            if name == "os/tools/guide-parity/run.py":
                text = text.replace(RECORDED_SHOWCASE, "")
            if name in ("os/tools/virtual-lamp.sh", "os/tools/native-sim-bundle.sh") and tools(name, text) != text:
                print(name, "stale simulator kit inputs")
                changed.append(name)
            if re.search(r"(?<![\w.-])(?:dev/(?:python|js|bridge|tutorials|mirror|showcase|start|README\.md|root_readme|product)|sdk/(?:mirror|tutorials|showcase)/)", text):
                print(name, "stale SDK path")
                changed.append(name)
            for match in OLD.finditer(text):
                if match["up"] and ((name.startswith("sdk/apps/mirror/") and match["root"] == "lamp-school")
                                    or (name == "os/crates/station/src/matrix.rs" and match[0] == "../production")):
                    continue
                if 'producer_name=' in text[max(0, match.start()-32):match.start()]:
                    continue
                print(name, match[0])
                changed.append(name)
            if re.search(r"(?<![\w/-])os/(?:skills|dev|builders|training|examples|models|production|skill-creator|lamp-school)/", text):
                print(name, "stale os/ path")
                changed.append(name)
    if apply:
        rust = [p for p in changed if p.endswith(".rs") and p.startswith(("os/crates/", "sdk/bridge/"))]
        if rust:
            subprocess.run(["rustfmt", "--edition", "2024", "--config", "skip_children=true", *rust], check=True)
        changed.extend(renew())
        subprocess.run([sys.executable, "sdk/root_readme.py"], check=True)
        git("add", "--", SELF, "README.md", *sorted(set(changed)))
        print(f"Updated {len(set(changed))} files for the six-folder layout")
    else:
        errors = list(readme_errors())
        for error in errors:
            print(error)
        if changed or errors:
            sys.exit("Found stale paths")
        print("Workspace layout OK")


if __name__ == "__main__":
    main()
