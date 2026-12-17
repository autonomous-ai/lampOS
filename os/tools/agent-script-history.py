"""Build the migration's recognized agent-script list from git history.

The agent scripts an old lamp keeps under /usr/local/lib/lampos and
/usr/local/bin are not files in git. Each build's updater generated them
from Rust functions and three flags (skills, tasks, one path), and an
ordinary update round never rewrites them. So a lamp keeps the bytes of
whichever build installed its agent. The migration recognizes a script
only by its exact digest (os/crates/update/src/migration/host/helpers.rs,
script()), so the list must hold what every generator version produced.

  commits  REPO          generator commits reachable from main and every
                         lampos-lamp-voice-* tag, newest first
  run      WORKTREE COMMITS OUT.jsonl TARGET_DIR
                         for each commit, check it out, add a throwaway
                         integration test that calls only the generators
                         that commit has, for every profile, and record
                         name, SHA-256 and profile of each text; resumes
  fold     SCRIPTS_TXT CURRENT_COMMIT OUT.jsonl...
                         print the new scripts.txt; problems to stderr

Nothing is picked by hand. Run commits, then run (hours: one build per
commit), then fold, and review the diff of scripts.txt.
"""
import collections, hashlib, json, os, re, shutil, subprocess, sys, tempfile
from pathlib import Path

GENERATORS = ["agent_ns/wrapper.rs", "agent_ns.rs", "hermes_install.rs", "hermes_gateway.rs",
              "openclaw_install.rs", "tap_install.rs", "claude_install.rs", "codex_install.rs"]
ORDER = ["000", "010", "011", "100", "110", "111"]
# Its wrapper's text always tells one path on from off (helpers.rs script()).
ONE_PATH_FROM_WRAPPER = {"openclaw-ns"}


def commits(repo):
    git = lambda *a: subprocess.run(["git", "-C", repo, *a], check=True, capture_output=True,
                                    text=True).stdout
    refs = ["origin/main", *git("tag", "-l", "lampos-lamp-voice-*").split()]
    paths = [f"{d}/crates/update/src/{f}" for d in ("lampOS", "os") for f in GENERATORS]
    print(git("log", "--format=%H", *refs, "--", *paths), end="")


def has(text, pattern):
    return text is not None and re.search(pattern, text, re.M) is not None


def probe(src, lib):
    """Rust test source calling only the generators present under `src`."""
    rd = lambda f: (src / f).read_text() if (src / f).exists() else None
    wrapper, agent_ns = rd("agent_ns/wrapper.rs"), rd("agent_ns.rs")
    hermes, gateway = rd("hermes_install.rs"), rd("hermes_gateway.rs")
    openclaw, tap, claude = rd("openclaw_install.rs"), rd("tap_install.rs"), rd("claude_install.rs")
    m = re.search(r"pub struct Shown \{(.*?)\n\}", hermes or "", re.S)
    fields = re.findall(r"pub ([a-z_]+):", m.group(1)) if m else []
    body = []
    put = lambda name, prof, expr: body.append(f'put("{name}", "{prof}", T::t({expr}));')
    low = lambda v: str(bool(v)).lower()
    # A flag this commit does not have yet stays off.
    for bits in range(8):
        s, t, o = bits & 4, bits & 2, bits & 1
        if (s and "skills" not in fields) or (t and "tasks" not in fields) or \
                (o and "one_path" not in fields) or not fields:
            continue
        prof = f"{int(bool(s))}{int(bool(t))}{int(bool(o))}"
        lit = ", ".join(f"{f}: {low(v)}" for f, v in (("skills", s), ("tasks", t), ("one_path", o))
                        if f in fields)
        sh = f"{lib}::hermes_install::Shown {{ {lit} }}"
        if has(wrapper, r"^pub fn ns_text\(shown: Shown\)"):
            put("agent-ns", prof, f"{lib}::agent_ns::wrapper::ns_text({sh})")
        if has(wrapper, r"^pub fn text_for\(engine: &str, shown: Shown\)"):
            for e in ("codex", "claude"):
                put(e, "generic" + prof, f'{lib}::agent_ns::wrapper::text_for("{e}", {sh})')
        if has(hermes, r"^pub fn wrapper_for\(shown: Shown\)"):
            put("hermes", prof, f"{lib}::hermes_install::wrapper_for({sh})")
        if has(gateway, r"^pub fn ns_text\(shown: Shown\)"):
            put("hermes-gateway-ns", prof, f"{lib}::hermes_gateway::ns_text({sh})")
        if has(openclaw, r"^pub fn ns_text\(shown: Shown\)"):
            put("openclaw-ns", prof, f"{lib}::openclaw_install::ns_text({sh})")
        if has(openclaw, r"^pub fn wrapper_text_for\(shown: Shown\)"):
            put("openclaw", prof, f"{lib}::openclaw_install::wrapper_text_for({sh})")
        if has(tap, r"^pub fn ns_text\(engine: &Engine, shown: Shown\)") and has(tap, r"^pub const ENGINES"):
            body.append(f'for e in {lib}::tap_install::ENGINES {{ put(&format!("{{}}-ns", e.name), '
                        f'"{prof}", T::t({lib}::tap_install::ns_text(e, {sh}))); }}')
    for s in (0, 1):
        for t in (0, 1):
            if has(hermes, r"^pub fn ns_text\(skills: bool, tasks: bool\)"):
                put("hermes-ns", f"{s}{t}0", f"{lib}::hermes_install::ns_text({low(s)}, {low(t)})")
        if has(hermes, r"^pub fn ns_text\(skills: bool\)"):
            put("hermes-ns", f"{s}00", f"{lib}::hermes_install::ns_text({low(s)})")
        if has(openclaw, r"^pub fn ns_text\(skills: bool\)"):
            put("openclaw-ns", f"{s}00", f"{lib}::openclaw_install::ns_text({low(s)})")
        if has(hermes, r"^pub fn wrapper_text\(tasks: bool\)"):
            put("hermes", f"0{s}0", f"{lib}::hermes_install::wrapper_text({low(s)})")
    for name, file, const, prof in [("hermes-ns", hermes, "hermes_install::NS_TEXT", "000"),
                                    ("hermes", hermes, "hermes_install::WRAPPER_TEXT", "000"),
                                    ("hermes-run-env.sh", hermes, "hermes_install::RUN_ENV_TEXT", "fixed"),
                                    ("openclaw", openclaw, "openclaw_install::WRAPPER_TEXT", "000"),
                                    ("harness-hook", agent_ns, "agent_ns::HOOK_SHIM_TEXT", "fixed"),
                                    ("claude", claude, "claude_install::WRAPPER_TEXT", "fixed"),
                                    ("claude", claude, "claude_install::OLD_WRAPPER_TEXT", "fixed")]:
        if has(file, rf"^pub const {const.split('::')[1]}:"):
            put(name, prof, f"{lib}::{const}")
    if has(openclaw, r"^pub fn wrapper_text\(\)"):
        put("openclaw", "000", f"{lib}::openclaw_install::wrapper_text()")
    if has(wrapper, r"^pub fn wrapper_text\(engine: &str\)"):
        for e in ("codex", "claude"):
            put(e, "generic000", f'{lib}::agent_ns::wrapper::wrapper_text("{e}")')
    if has(tap, r"^pub const ENGINES"):
        body.append(f'for e in {lib}::tap_install::ENGINES {{ put(e.name, "fixed", T::t(e.wrapper_text)); }}')
        if has(tap, r"pub old_wrappers:"):
            body.append(f'for e in {lib}::tap_install::ENGINES {{ for w in e.old_wrappers.iter() '
                        f'{{ put(e.name, "fixed", T::t(*w)); }} }}')
    return """
trait T { fn t(self) -> Option<String>; }
impl T for String { fn t(self) -> Option<String> { Some(self) } }
impl T for &str { fn t(self) -> Option<String> { Some(self.to_owned()) } }
impl<E> T for Result<String, E> { fn t(self) -> Option<String> { self.ok() } }
fn main() {
    let out = std::path::PathBuf::from(std::env::var("SCRIPT_HISTORY_OUT").unwrap());
    let mut n = 0u32;
    let mut put = |name: &str, profile: &str, text: Option<String>| {
        if let Some(text) = text {
            n += 1;
            std::fs::write(out.join(format!("{n:05}@{name}@{profile}")), text).unwrap();
        }
    };
""" + "\n".join("    " + line for line in body) + "\n}\n"


def run(worktree, commit_file, out, targets):
    wt = Path(worktree)
    done = {json.loads(l)["commit"] for l in open(out)} if Path(out).exists() else set()
    scratch = os.environ.get("TMPDIR")
    for c in open(commit_file).read().split()[::-1]:
        if c in done:
            continue
        subprocess.run(["git", "-C", worktree, "checkout", "-q", "-f", "--detach", c], check=True)
        era = "lampOS" if (wt / "lampOS" / "crates/update/Cargo.toml").exists() else "os"
        crate = wt / era / "crates/update"
        name = re.search(r'^name = "([^"]+)"', (crate / "Cargo.toml").read_text(), re.M).group(1)
        # A crate of its own inside the workspace folder (so the vendored
        # sources apply), but outside the workspace, so only the updater's
        # normal dependencies build, never its dev-dependencies.
        bin_dir = wt / era / "zz-script-history"
        (bin_dir / "src").mkdir(parents=True, exist_ok=True)
        (bin_dir / "Cargo.toml").write_text(
            f'[package]\nname = "zz-script-history"\nversion = "0.0.0"\nedition = "2021"\n'
            f'[workspace]\n[dependencies]\n{name} = {{ path = "../crates/update" }}\n')
        (bin_dir / "Cargo.lock").write_bytes((wt / era / "Cargo.lock").read_bytes())
        (bin_dir / "src/main.rs").write_text(probe(crate / "src", name.replace("-", "_")))
        with tempfile.TemporaryDirectory(dir=scratch) as tmp:
            env = dict(os.environ, SCRIPT_HISTORY_OUT=tmp, CARGO_TARGET_DIR=f"{targets}/{era}")
            r = subprocess.run(["cargo", "+1.96.0", "run", "--offline", "-q"], cwd=bin_dir, env=env,
                               capture_output=True, text=True)
            rows = [[f.name.split("@")[1], hashlib.sha256(f.read_bytes()).hexdigest(),
                     f.name.split("@")[2]] for f in sorted(Path(tmp).iterdir())] if r.returncode == 0 else []
        shutil.rmtree(bin_dir)
        rec = {"commit": c, "era": era, "ok": r.returncode == 0, "rows": rows}
        if r.returncode:
            rec["error"] = "\n".join(l for l in r.stderr.splitlines() if l.startswith(("error", "  -->")))[:2000]
        with open(out, "a") as fh:
            fh.write(json.dumps(rec) + "\n")
        print(c[:10], era, "ok" if rec["ok"] else "FAIL", len(rows), flush=True)


def rank(profile):
    bits = profile.removeprefix("generic")
    return (profile.startswith("generic"), ORDER.index(bits) if bits in ORDER else 99, profile)


def valid(profile):
    """The one run path is read only with tasks on, so x01 never ran on a lamp."""
    bits = profile.removeprefix("generic")
    return profile == "fixed" or (len(bits) == 3 and set(bits) <= {"0", "1"} and bits not in ("001", "101"))


def fold(existing, records, current_commit):
    """(lines, problems). Existing lines keep their profile. A new digest seen
    under several profiles takes the first in ORDER, but only when the current
    generator writes one text for all of them. An OpenClaw namespace that
    differs only in the one-path digit gets `w` there instead."""
    seen, current, problems = collections.defaultdict(set), None, []
    for rec in records:
        if not rec["ok"]:
            problems.append(f"FAILED {rec['commit']}")
            continue
        for name, digest, profile in rec["rows"]:
            if valid(profile):
                seen[(name, digest)].add(profile)
        if rec["commit"].startswith(current_commit):
            # The probe calls the Shown generators, which script() uses,
            # before any legacy constant, so the first row per profile is
            # what the migration writes today.
            current = {}
            for n, d, p in rec["rows"]:
                current.setdefault((n, p), d)
    if current is None:
        problems.append(f"MISSING current commit {current_commit}")
        current = {}
    out = dict(existing)
    for key, profiles in sorted(seen.items()):
        if key in existing:
            continue
        written = {current.get((key[0], p)) for p in profiles}
        stems = {p[:-1] for p in profiles}
        if len(written) > 1 and key[0] in ONE_PATH_FROM_WRAPPER and len(stems) == 1:
            # The text does not say whether the one run path was on: the
            # migration takes that digit from the lamp's own wrapper.
            out[key] = stems.pop() + "w"
            continue
        if len(written) > 1:
            problems.append(f"AMBIGUOUS {key[0]} {key[1]} {' '.join(sorted(profiles))}")
            continue
        out[key] = min(profiles, key=rank)
    problems += [f"NOT-REGENERATED {n} {d}" for n, d in existing if (n, d) not in seen]
    return [f"{n} {d} {p}" for (n, d), p in sorted(out.items())], problems


if __name__ == "__main__":
    cmd, *args = sys.argv[1:]
    if cmd == "commits":
        commits(*args)
    elif cmd == "run":
        run(*args)
    elif cmd == "fold":
        txt, current_commit, *outs = args
        existing = {tuple(l.split()[:2]): l.split()[2] for l in open(txt)}
        lines, problems = fold(existing, [json.loads(l) for o in outs for l in open(o)], current_commit)
        print(*problems, sep="\n", file=sys.stderr)
        print(*lines, sep="\n")
        sys.exit(1 if problems else 0)
    else:
        sys.exit(__doc__)
