#!/usr/bin/env python3
"""From a clean repository root run python3 .github/scripts/move-layout.py --apply.
With no arguments, check for stale paths without making changes.

Keep os/crates/skills (the Rust package), installed directories, test-local
skill trees, service topics and archived runs distinct from shipped content.
"""
from pathlib import Path
import re
import os
import runpy
import subprocess
import sys

SELF = ".github/scripts/move-layout.py"


def git(*args):
    return subprocess.check_output(["git", *args])


def rewrite(path, text):
    name = path.as_posix()
    # Explicit repository paths. Do not rewrite references to pinned trees.
    text = re.sub(r"(?<![\w-])(?<![0-9a-f]{8}/)os/skills\b", "skills", text)
    if name.startswith("os/crates/") and path.suffix == ".rs":
        # Manifest-relative paths start two levels below the workspace.
        # include_str! paths start at the source file. Exclude the sibling crate.
        def up(m):
            # Source includes can also span lines (concat! and #[path]).
            if text.startswith("/src/", m.end()):
                return m[0]
            from_source = any(marker in m[1] for marker in ("include_", "include!", "#[path"))
            base = path.parent if from_source else Path(*path.parts[:3])
            relative = m[2]
            if (base / relative).resolve() == Path("os/skills").resolve():
                relative = "../" + relative
            return m[1] + relative

        text = re.sub(r'(?m)^([^\n]*?")((?:\.\./)+skills)\b', up, text)
        # concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills/...") on two lines.
        text = text.replace('"/../../skills/', '"/../../../skills/')
        text = text.replace('lamp_os.join("skills")', 'lamp_os.join("../skills")')
        if name.endswith("/skills/tests/it/faq.rs"):
            text = text.replace('.join("skills', '.join("../skills')
    if name.startswith("skills/") and path.suffix == ".md":
        text = re.sub(r'(\]\((?:\.\./)+)docs/', r'\1os/docs/', text)
    if name.startswith("os/docs/") and path.suffix == ".md":
        text = text.replace("](../skills/", "](../../skills/")
    if name in ("os/tools/air-trace.sh", "os/tools/air-trace-test.sh",
                "os/tools/joys-scores.sh", "os/tools/trials.sh"):
        text = text.replace("../skills", "../../skills")
    if name == "os/tools/arm-hour.sh":
        text = text.replace('src=$(dirname "$t")/../skills',
                            'src=$(dirname "$t")/../skills\n'
                            '[ -d "$src" ] || src=$(dirname "$t")/../../skills')
    if name == "os/tools/native-sim-bundle.sh":
        text = text.replace('"$repo/skills"', '"$repo/../skills"')
    if name == "os/tools/virtual-lamp/Dockerfile":
        text = text.replace("COPY skills ./skills", "COPY skills /src/skills")
        text = text.replace("find crates dev deploy skills ", "find crates dev deploy ../skills ")
    if name == "os/deploy/sync-skills-test.sh":
        text = text.replace('cp -R "$REPO/skills" "$G/os/"', 'cp -R "$REPO/skills" "$G/"')
    if name == "os/deploy/sync-skills.sh":
        text = text.replace('from=$work/skills/', 'from=$work/$source_dir/')
    if name == "os/sdk/python/tests/test_skillcheck.py":
        text = text.replace('for root in ("skills", "examples")', 'for root in ("../skills", "examples")')
    if name.startswith(".github/workflows/"):
        if path.stem in ("lampos-arm64", "lampos-clippy"):
            text = text.replace("paths: ['os/**',", "paths: ['os/**', 'skills/**',")
            text = text.replace("      - 'os/**'\n", "      - 'os/**'\n      - 'skills/**'\n")
        if path.stem in ("lampos-sim", "lampos-sim-bundle", "lampos-virtual-image", "lampos-doc-links"):
            text = text.replace("    paths:\n", "    paths:\n      - 'skills/**'\n")
        if path.stem == "lampos-dev":
            text = text.replace("git archive HEAD README.md os |", "git archive HEAD README.md os skills |")
    if name == ".github/scripts/lampos-source-times.py":
        text = text.replace('"--", "os"]', '"--", "os", "skills"]').replace("under os/ with", "under os/ and skills/ with")
    if name == ".github/scripts/lampos-pr-crates.py":
        text = text.replace('if not path.startswith("os/"):', 'if path.startswith("skills/"):\n'
                            '        return "shared-input"\n    if not path.startswith("os/"):')
        text = text.replace('    if any(path.startswith("os/") for path in paths):',
                            '    bundled = any(path.startswith("skills/") for path in paths)\n'
                            '    if bundled or any(path.startswith("os/") for path in paths):')
        text = text.replace("        # The serial voice suite", '        if bundled:\n'
                            '            owners = sorted(set(owners) | {"lamp-skills", "lamp-update"})\n'
                            '        # The serial voice suite')
    if name == ".github/scripts/lampos-pr-crates-test.py":
        text = text.replace('            changes.return_value = [voice]\n',
                            '            changes.return_value = [("M", ("skills/startle/skill.toml",))]\n'
                            '            self.assertEqual(list(selector.quick_tests([])),\n'
                            '                             [("os", ["-p", "lamp-skills", "-p", "lamp-update"])])\n'
                            '            changes.return_value = [voice]\n', 1)
    if name == ".github/tools/coordination/lib.sh":
        text = text.replace('    os/*) print "an ARM64 input"', '    os/*|skills/*) print "an ARM64 input"')
    if name == ".github/scripts/docs-links/check.mjs":
        text = text.replace("      if (canonical !== root && !canonical.startsWith(", """      const skills = path.resolve(root, '../skills');
      const bundled = path.basename(root) === 'os' && target.startsWith(skills + path.sep)
        && canonical.startsWith(skills + path.sep);
      if (!bundled && canonical !== root && !canonical.startsWith(""")
    if name == "os/tools/virtual-lamp/Dockerfile.dockerignore":
        text = text.replace("!os/\n", "!os/\n!skills/\n")
    if name == "os/tools/virtual-lamp.sh":
        text = text.replace("the commit of this checkout's `os/crates` and its lock file", "a digest of the workspace and bundled skills")
        text = text.replace('  key="$(printf', '''  if [ -n "$prefix" ]; then
    bundled=$(git -C "$here" rev-parse --verify "$commit:skills") || exit 2
    tree=$(printf '%s\\n' "$tree" "$bundled" | git hash-object --stdin) || exit 2
  fi
  key="$(printf''')
    if name == "os/deploy/sync-skills.sh":
        a = text.index('git -C "$repo" archive "$commit" skills ')
        b = text.index("block() {", a)
        text = text[:a] + '''# Older releases may contain an unrelated v1 skills/ at the root.
workspace=os
if ! git -C "$repo" cat-file -e "$commit:$workspace/crates/update/src/install.rs" 2>/dev/null; then
  workspace=lampOS
fi
source_dir=skills
if git -C "$repo" cat-file -e "$commit:$workspace/skills"; then source_dir=$workspace/skills; fi
install_path=$workspace/crates/update/src/install.rs
git -C "$repo" archive "$commit" "$source_dir" "$install_path" \\
  ':(exclude,glob)**/._*' ':(exclude,glob)**/.DS_Store' | tar -x -C "$work"
install_rs=$work/$install_path
''' + text[b:]
    if name == "os/deploy/sync-skills-test.sh":
        a = text.index("# Bedtime and Morning, off")
        b = text.index("# An older build:", a)
        text = text[:a] + '''# Use the last revision before Bedtime and Morning shipped enabled.
D=$T/disabled
sync_off() { "$SYNC" --rev 43db5a8f15^ --dir "$D" --state-dir "$S" "$@" 2>&1; }
sync_off --apply >/dev/null
cp "$D/bedtime-morning/skill.toml" "$T/default-off"
''' + text[a:b].replace("$(sync", "$(sync_off").replace("$REPO/skills/bedtime-morning/skill.toml", "$T/default-off") + text[b:]
    return text


def kit(path, text):
    """Keep workspace and repository paths distinct for the relocated developer kit."""
    name = path.as_posix()
    if name == "dev/bridge/Cargo.toml":
        # External members need an explicit workspace for inherited fields.
        text = text.replace('[package]\n', '[package]\nworkspace = "../../os"\n', 1)
        text = text.replace('../../crates/', '../../os/crates/')
    elif name == "dev/root_readme.py":
        text = text.replace("ROOT = DEV.parents[1]", "ROOT = DEV.parent")
        text = text.replace('](os/{target[3:]})', ']({target[3:]})')
    elif name == "dev/reference/gen.py":
        text = text.replace('LAMPOS = HERE.parent.parent\n', 'LAMPOS = HERE.parent.parent / "os"\n')
        text = text.replace('SERVICES_RS = LAMPOS / "dev/bridge/', 'SERVICES_RS = HERE.parent / "bridge/')
        text = text.replace('](../../docs/', '](../../os/docs/')
    elif name == "dev/start.sh":
        text = text.replace('${source%/dev/python}/sdk/', '${source%/dev/python}/os/sdk/')
    elif name.startswith("dev/python/tests/"):
        text = text.replace('GUIDE.parents[2]', 'GUIDE.parents[1]')
        text = text.replace('DEV.parents[1]', 'DEV.parent')
        text = text.replace('dev.parent.parent / "README.md"', 'dev.parent / "README.md"')
        text = text.replace('parents[3] / "sdk"', 'parents[3] / "os" / "sdk"')
        text = text.replace('REPO / "sdk"', 'REPO / "os" / "sdk"')
        text = text.replace('REPO / "docs"', 'REPO / "os" / "docs"')
    return text

def tools(path, text):
    name = path.as_posix()
    if name == "os/tools/pai-packages.py":
        text = text.replace('"--", "os", "scripts", "*.md"', '"--", "os", "scripts",\n'
                            '         "dev", "training", "examples", "skills", "models", "production",\n'
                            '         "builders", "lamp-school", "skill-creator", "*.md"')
        text = text.replace('OS / "dev/bridge/Cargo.toml"', 'ROOT / "dev/bridge/Cargo.toml"')
    if name == "os/tools/guide-parity/programs.py":
        text = text.replace('parents[2] / "dev"', 'parents[3] / "dev"')
    if name == "os/tools/native-sim-bundle.sh":
        text = text.replace('$repo/dev/python/', '$repo/../dev/python/')
    if name == "os/tools/native-sim-mujoco-check.sh":
        text = text.replace('$tools/../dev/python/', '$tools/../../dev/python/')
    if name == "os/tools/virtual-lamp/smoke.sh":
        text = text.replace('$HERE/dev/python/', '$HERE/../dev/python/')
    if name == "os/tools/virtual-lamp/Dockerfile.dockerignore":
        text = text.replace('!skills/\n', '!skills/\n!dev/\n!models/policy/local-weights.json\n'
                            'dev/**/node_modules\ndev/**/__pycache__\ndev/**/.venv\n')
    if name == "os/tools/virtual-lamp/Dockerfile":
        text = text.replace(' ./dev/', ' /src/dev/').replace(' ./models/', ' /src/models/')
        text = text.replace('find crates dev deploy ../skills docs models ',
                            'find crates ../dev deploy ../skills docs ../models ')
    if name == "os/tools/virtual-lamp.sh":
        text = text.replace("a digest of the workspace and bundled skills",
                            "a digest of the workspace, bundled skills, developer kit and models")
        text = text.replace('bundled=$(git -C "$here" rev-parse --verify "$commit:skills")',
                            'bundled=$(git -C "$here" ls-tree --full-tree "$commit" -- skills dev models)')
    return text

def ci(path, text):
    """Carry workflow admission, the bridge member and the kit's source export together."""
    if path.parts[0] != ".github":
        return text
    name = path.name
    inputs = ("dev", "training", "examples", "models", "production", "skill-creator", "lamp-school")
    roots = ("skills", *inputs)
    if name in ("lampos-arm64.yml", "lampos-clippy.yml"):
        text = text.replace("'skills/**',", ", ".join(f"'{p}/**'" for p in (*roots, "builders")) + ",")
        text = text.replace("      - 'skills/**'\n", "".join(f"      - '{p}/**'\n" for p in roots))
    if name in ("lampos-sim.yml", "lampos-sim-bundle.yml", "lampos-virtual-image.yml",
                "lampos-sdk.yml", "lampos-doc-links.yml"):
        more = ("dev/bridge", "dev/product", "dev/python", "models")
        if name == "lampos-sdk.yml":
            more = ("examples",)
        if name == "lampos-doc-links.yml":
            more = inputs
        text = text.replace("      - 'dev/bridge/**'\n", "")
        text = text.replace("      - 'skills/**'\n", "".join(f"      - '{p}/**'\n" for p in ("skills", *more)))
    if name == "lampos-dev.yml":
        text = text.replace("git archive HEAD README.md os skills |",
                            "git archive HEAD README.md os " + " ".join((*roots, "builders")) + " |")
        text = text.replace("KIT_ROOT=$RUNNER_TEMP/kit-source/os", "KIT_ROOT=$RUNNER_TEMP/kit-source")
        text = text.replace('cd "$KIT_ROOT"\n          cargo', 'cd "$KIT_ROOT/os"\n          cargo')
        text = text.replace("      - 'dev/**'\n", "      - 'dev/**'\n      - 'lamp-school/**'\n")
    if name == "lampos-source-times.py":
        text = text.replace("under os/ and skills/", "in the workspace or its shared inputs")
        text = text.replace('"--", "os", "skills"]', '"--", "os",\n                          '
                            + ", ".join(f'"{p}"' for p in roots) + "]")
    if path.as_posix() == ".github/tools/coordination/lib.sh":
        text = text.replace("os/*|skills/*)", "os/*|" + "|".join(f"{p}/*" for p in roots) + ")")
    if name == "lampos-pr-crates.py":
        text = text.replace("def whole_reason(path):", '''SHARED_INPUTS = ("skills/", "dev/", "training/", "examples/", "models/", "production/",
                 "skill-creator/", "lamp-school/")


def whole_reason(path):
    if path.startswith("builders/"):
        return "read-document" if path in READ_DOCS else None''')
        text = text.replace('if path.startswith("skills/"):', 'if path.startswith(SHARED_INPUTS):')
        text = text.replace('parts[1] in ("docs", "builders")', 'parts[1] == "docs"')
        text = text.replace('        directory = manifest.resolve().parent.relative_to(root).as_posix()',
                            '''        folder = manifest.resolve().parent
        if name == "lamp-bridge" and folder == root.parent / "dev/bridge":
            directory = "../dev/bridge"
        else:
            directory = folder.relative_to(root).as_posix()''')
        text = text.replace('    bundled = any(path.startswith("skills/") for path in paths)\n    if bundled or any(path.startswith("os/") for path in paths):',
                            '''    if any(path.startswith(("os/", *SHARED_INPUTS)) for path in paths):''')
        text = text.replace('''        owners = sorted(name for directory, name in by_dir.items()
                        if any(path.startswith(f"os/{directory}/") for path in paths))
        if bundled:
            owners = sorted(set(owners) | {"lamp-skills", "lamp-update"})''',
                            '''        owners = {name for directory, name in by_dir.items()
                  if any(path.startswith(os.path.normpath(f"os/{directory}") + "/") for path in paths)}
        for prefix, readers in {
            "skills/": ("lamp-skills", "lamp-update"),
            "examples/": ("lamp-skills",),
            "training/": ("lamp-npu",),
            "production/": ("lamp-station",),
            "models/": ("lamp-name", "lamp-policy"),
            "dev/tutorials/skills/": ("lamp-skills",),
            "dev/product/": ("lamp-update",),
            "dev/python/tests/jpeg/": ("lamp-camera",),
            "dev/python/src/": ("lamp-sim",),
            "dev/mirror/": ("lamp-bridge",),
        }.items():
            if any(path.startswith(prefix) for path in paths):
                owners.update(readers)
        owners = sorted(owners)''')
    if name == "lampos-pr-crates-test.py":
        text = text.replace('reads.add("os/" + match[1])',
                            'reads.add(match[1] if match[1].startswith("builders/") else "os/" + match[1])')
        text = text.replace('if "/builders/" in path', 'if path.startswith("builders/")')
        text = text.replace('    def test_padded_similarity_scores(self):', '''    def test_bridge_outside_workspace_and_its_shared_inputs(self):
        self.meta["packages"].append(dict(id="bridge", name="lamp-bridge", dependencies=[],
                                          manifest_path=str(ROOT / "dev/bridge/Cargo.toml")))
        self.meta["workspace_members"].append("bridge")
        self.assertEqual(selector.workspace(self.meta)[0]["../dev/bridge"], "lamp-bridge")
        for prefix in selector.SHARED_INPUTS:
            self.assertEqual(selector.whole_reason(prefix + "data"), "shared-input")
            for workflow in (ARM, CLIPPY):
                self.assertIn("      - '" + prefix + "**'", workflow)
        with patch.object(selector, "changes", return_value=[("M", ("dev/bridge/src/main.rs",)),
                                                             ("M", ("production/matrix-v1.toml",))]), patch.object(
                selector.subprocess, "check_output", return_value=json.dumps(self.meta)):
            self.assertEqual(list(selector.quick_tests([])),
                             [("os", ["-p", "lamp-bridge", "-p", "lamp-station"])])

    def test_padded_similarity_scores(self):''')
    if name == "lampos-review-gate.py":
        text = text.replace('        before = api(f"repos/{REPO}/contents/{path}?ref={since}", raw=True)',
                            '''        previous = changed[path].get("previous_filename", path)
        before = api(f"repos/{REPO}/contents/{previous}?ref={since}", raw=True)''')
    return text


FOLDERS = "skills dev builders training examples models production skill-creator lamp-school".split()
STALE = re.compile(r"(?<![\w-])(?<![0-9a-f]{8}/)os/(" + "|".join(FOLDERS) + r")(?=/|[\s'\"\x60)\]]|$)")


def relocated(path):
    return path.relative_to("os") if len(path.parts) > 1 and path.parts[0] == "os" and path.parts[1] in FOLDERS else path


def links(path, text):
    # Rebase each target relative to the document's original location.
    old = Path("os") / path if path.parts[0] in FOLDERS else path
    def update(m):
        dest = m[2]
        if dest.startswith(("/", "#")) or ":" in dest:
            return m[0]
        full = Path(os.path.normpath(old.parent / dest))
        if full.parts[:1] == ("..",):
            return m[0]
        new = relocated(full)
        if full == new and old == path:
            return m[0]
        if not new.exists():
            return m[0]
        result = os.path.relpath(new, path.parent) + ("/" if dest.endswith("/") else "")
        return m[1] + result
    return re.sub(r"(\]\(|^\[[^\n\]]+\]:\s+)([^)#\s]+)", update, text, flags=re.M)


def layout(path, text):
    name = path.as_posix()
    if path.suffix == ".md":
        text = links(path, text)
    text = STALE.sub(r"\1", text)
    if name == "os/Cargo.toml":
        text = text.replace('"dev/bridge"', '"../dev/bridge"')
    if name.startswith("os/crates/") and path.suffix == ".rs":
        text = re.sub(r'(")(?:((?:\.\./)+))(?=dev/|training/|production/|models/(?:stop|policy)/|examples/relaxing-music/)', r'\1../\2', text)
        text = text.replace('crates.join("../dev")', 'crates.join("../../dev")')
        if name.endswith(("body_sounds_stay_home.rs", "lamp_did_stays_home.rs", "scratch_paths.rs", "/it/reset.rs")):
            text = text.replace('"../scripts",\n        "skills",', '"../scripts",').replace('        "examples",','        "../examples",').replace('        "training",','        "../training",')
        if name.endswith("skills/tests/it/format.rs"):
            text = text.replace('repo().join(root)', 'repo().join("..").join(root)')
        if name.endswith("render_relaxing_music.rs"):
            text = text.replace('Path::new("examples/', 'Path::new("../examples/')
        if name.endswith("ci_paths.rs"):
            text = text.replace('let expected = format!(r#""os/{path}","#);', '''let prefix = if path.starts_with("builders/") { "" } else { "os/" };
        let expected = format!(r#""{prefix}{path}","#);''')
    if name == "os/sdk/python/tests/test_skillcheck.py":
        text = text.replace('("../skills", "examples")','("../skills", "../examples")')
    if name == "lamp-school/scripts/model.mjs":
        text = text.replace("../../robots/", "../robots/").replace("root, '..', '..', 'robots'", "root, '..', 'robots'")
    if name == "training/name/quick.py":
        text = text.replace('shared.LAMPOS / "target/', 'shared.LAMPOS / "os/target/')
    if name == "training/memory-embed/bench.py":
        text = text.replace("../../crates/", "../../os/crates/")
    if name == ".github/scripts/docs-links/check.mjs":
        a = text.index("      const skills = ")
        b = text.index("      if (!bundled", a)
        text = text[:a] + """      const siblings = ['skills', 'dev', 'builders', 'training', 'examples', 'models', 'production', 'skill-creator', 'lamp-school'];
      const bundled = path.basename(root) === 'os' && siblings.some(name => {
        const folder = path.resolve(root, '..', name);
        const inside = file => file === folder || file.startsWith(folder + path.sep);
        return inside(target) && inside(canonical);
      });
""" + text[b:]
    if path.parts[0] == "dev":
        text = kit(path, text)
    if name.startswith(("os/tools/", "os/deploy/")):
        text = tools(path, text)
    return finish(path, ci(path, text))


def finish(path, text):
    name = path.as_posix()
    if name == ".github/scripts/ci-packages-test.py":
        text = text.replace('members=["crates/voice", "dev/bridge"]', 'members=["crates/voice", "../dev/bridge"]')
        text = text.replace('            self.assertEqual(list(guard', '''            (root / ".github/scripts/lampos-pr-crates.py").write_text('PATHS = {"lamp-school/": ("lamp-bridge",)}')
            self.assertEqual(list(guard''')
    if name == ".github/scripts/ci-packages.py":
        # lamp-bridge is a real member and lamp-school/ is a directory.
        text = text.replace('if re.search(r"""', 'names = re.findall(r"""').replace(
            'lamp-[\\w-]+""", line) and not line.lstrip().startswith("#"):',
            '(lamp-[\\w-]+)""", line)\n            if not line.lstrip().startswith("#") and any(name not in packages and not (name == "lamp-school" and "lamp-school/" in line) for name in names):')
    if name == "dev/js/README.md":
        text = text.replace("https://github.com/autonomous-ai/lampOS\ngit -C lampOS sparse-checkout",
                            "https://github.com/autonomous-ai/lampOS physical-ai\ngit -C physical-ai sparse-checkout")
        text = text.replace("holds `lampOS`", "holds `physical-ai`").replace("`cd lampOS`", "`cd physical-ai`")
        text = text.replace(str(Path("..") / "lampOS"), "../physical-ai")
    if name == "os/README.md":
        text = text.replace("the lamp's skills, simulator", "the skill runtime, simulator")
        text = text.replace("runtime services, skills, [developer guide](../dev/README.md) and deployment files.",
                            "runtime services, docs, SDK, tools and deployment files.")
        text = text.replace("| [`robots/`]", '''| [`dev/`](../dev/) and [`examples/`](../examples/) | Developer kit, guides and example projects. |
| [`skills/`](../skills/) and [`skill-creator/`](../skill-creator/) | Bundled skills and authoring tools. |
| [`models/`](../models/) and [`training/`](../training/) | Model files and training tools. |
| [`builders/`](../builders/) | Builder roles. |
| [`production/`](../production/) | Production station matrices. |
| [`lamp-school/`](../lamp-school/) | The lamp school site. |
| [`robots/`]''')
    if name == "os/tools/guide-parity/programs.py":
        text = text.replace("under os/" + "dev:", "under dev:")
    if name == ".github/workflows/workspace-paths.yml":
        text += "      - run: python3 .github/scripts/move-layout.py\n"
    if name in (".github/scripts/lampos-pr-crates.py", ".github/scripts/lampos-pr-crates-test.py"):
        if 'name = "pai-skills"' in Path("os/crates/skills/Cargo.toml").read_text():
            text = re.sub(r'(?<![\w-])lamp-(skills|update|npu|station|name|policy|camera|sim)\b', r'pai-\1', text)
    return text


def main():
    apply = sys.argv[1:] == ["--apply"]
    if git("rev-parse", "--show-prefix").strip():
        sys.exit("Run from the repository root")
    if apply:
        if git("status", "--porcelain", "--", ".", ":!" + SELF).strip() or re.search(rb"^S ", git("ls-files", "-t"), re.M):
            sys.exit("Start from a clean full checkout")
        for folder in FOLDERS:
            if Path(folder).exists() or not (Path("os") / folder).is_dir():
                sys.exit("Expected the original layout for " + folder)
        git("mv", *["os/" + folder for folder in FOLDERS], ".")
    names = git("ls-files", "-z", "--", ".", ":!" + SELF, ":!os/docs/verification",
                ":!os/docs/vi/verification", ":!os/crates/update/tests/fixtures",
                ":!os/vendor", ":!os/third_party", ":!os/tools/reply-eval/data")
    if not apply:
        leftovers = git("ls-files", "--", *["os/" + folder for folder in FOLDERS])
        if leftovers:
            sys.exit("Files left under old directories:\n" + leftovers.decode())
        # Only files with a possible old path need decoding in check mode.
        matches = subprocess.run(["git", "grep", "-IlzF", "os/", "--", "."], stdout=subprocess.PIPE)
        if matches.returncode not in (0, 1):
            matches.check_returncode()
        candidates = set(matches.stdout.split(b"\0"))
        names = b"\0".join(name for name in names.split(b"\0") if name in candidates)
    changed = []
    for name in names.decode().rstrip("\0").split("\0"):
        path = Path(name)
        if path.is_symlink() or not path.is_file() or "evidence" in path.parts:
            continue
        with path.open("rb") as stream:
            if b"\0" in stream.read(8000):
                continue
        data = path.read_bytes()
        text = data.decode("utf-8", "surrogateescape")
        if not apply:
            if "os/" in text and STALE.search(text):
                changed.append(name)
            continue
        result = layout(path, rewrite(path, text))
        if result != text:
            path.write_bytes(result.encode("utf-8", "surrogateescape"))
            changed.append(name)
    if not apply:
        for name in changed:
            print(name + ": stale workspace path")
        sys.exit(bool(changed))
    rust = [str(Path(name).relative_to("os")) for name in changed if name.startswith("os/crates/") and name.endswith(".rs")]
    subprocess.run(["rustfmt", "--edition", "2024", "--config", "skip_children=true", *rust], cwd="os", check=True)
    changed.extend(runpy.run_path('.github/scripts/workspace-paths.py')['kit_version']())
    log = Path("dev/CHANGELOG.md")
    log.write_text(log.read_text().replace("Update source links for the move to `os/`.", "Move the developer kit to `dev/` at the repository root.", 1))
    subprocess.run([sys.executable, "dev/root_readme.py"], check=True)
    git("add", "--", SELF, "README.md", *sorted(set(changed)))
    print(f"Moved {len(FOLDERS)} folders and updated {len(set(changed))} files")


if __name__ == "__main__":
    main()
