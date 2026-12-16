#!/usr/bin/env python3
"""Preview a branch against a renamed target without changing the caller's checkout.

Use the copy of this tool at the integration landing. Supply the old PR target
(or old parent for a stack) and the corresponding new target. With --accept
DIGEST --out PATH, materialize the reviewed delta in a new detached worktree.
A conflicted preview shows the mapped input. Accept it to resolve the conflicts
in the new worktree. The original branch, refs and index stay untouched. No fetch, commit or push.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve()
OLD_ROOT = "lampOS"
script = runpy.run_path(str(HERE.with_name("rename-installed.py")))



def git(*args, data=None, index=None):
    env = dict(os.environ)
    if index:
        env["GIT_INDEX_FILE"] = str(index)
    return subprocess.run(["git", *args], input=data, stdout=subprocess.PIPE,
                          env=env, check=True).stdout


def commit(ref):
    return git("rev-parse", "--verify", "--end-of-options", ref + "^{commit}").decode().strip()


def branch_agents(ref):
    path = script["TAP_REGISTRY"]
    if not git("ls-tree", ref, "--", path):
        path = OLD_ROOT + "/" + path.removeprefix("os/")
        if not git("ls-tree", ref, "--", path):
            return set()
    return script["tap_agents"](git("show", f"{ref}:{path}").decode())


def landing_path(source):
    # Some stacks still fork before the workspace and skills moved.
    root, separator, path = source.partition("/")
    if root == OLD_ROOT and separator:
        if path.startswith("skills/"):
            return path
        if path.startswith(("crates/", "docs/", "deploy/", "tools/", "fixtures/")):
            return "os/" + path
        raise ValueError(f"resolve the earlier layout first: {source}")
    return source


def normalized(ref, paths, index, owners, rules):
    entries = []
    for item in git("--literal-pathspecs", "ls-tree", "-rz", ref, "--", *paths).split(b"\0"):
        if not item:
            continue
        info, raw = item.split(b"\t", 1)
        mode, kind, oid = info.split()
        source = raw.decode()
        if kind != b"blob":
            raise ValueError(f"resolve the submodule first: {source}")
        path = landing_path(source)
        if mode == b"120000" and path != source:
            raise ValueError(f"review mapped link: {source}")
        target = path
        # Only normalize the two sides of the branch delta. The landing's
        # edited prose and the historical recordings must stay as they are.
        live_doc = path.startswith("os/docs/") and path.endswith(".md") and not script["is_record"](path)
        if live_doc or script["selected"](path):
            target = rules.destination(path)
            if mode == b"120000":
                if target != path:
                    raise ValueError(f"review mapped link: {path}")
            else:
                original = git("cat-file", "blob", oid)
                result = rules.rewrite(path, original.decode()).encode()
                if result != original:
                    oid = git("hash-object", "-w", "--stdin", data=result).strip()
        if owners.setdefault(target, source) != source:
            raise ValueError(f"multiple sources for {target}")
        entries.append(mode + b" " + oid + b"\t" + target.encode() + b"\0")
    git("read-tree", "--empty", index=index)
    git("update-index", "-z", "--index-info", data=b"".join(entries), index=index)
    return git("write-tree", index=index).strip()


def modified_after_deletion(before, after, onto):
    """A parent-only file edited by the feature needs a modify/delete conflict."""
    def entries(tree, paths):
        result = {}
        for row in git("--literal-pathspecs", "ls-tree", "-rz", tree, "--", *paths).split(b"\0"):
            if row:
                meta, path = row.split(b"\t", 1)
                mode, _, oid = meta.split()
                result[path] = mode + b" " + oid
        return result

    changed = git("diff", "--no-renames", "--diff-filter=M", "--name-only", "-z",
                  before, after).split(b"\0")[:-1]
    if not changed:
        return {}
    missing = set(changed) - entries(onto, changed).keys()
    if not missing:
        return {}
    base, feature = entries(before, missing), entries(after, missing)
    return {path: (base[path], feature[path]) for path in sorted(missing)}


def apply_delta(patch, missing, *, index=None, out=None):
    """Run the same merge in the preview index or the new review worktree."""
    where = ("-C", str(out)) if out else ()
    if patch:
        try:
            git(*where, "apply", "--index" if out else "--cached", "--3way",
                "--whitespace=nowarn", data=patch, index=index)
        except subprocess.CalledProcessError as exc:
            if exc.returncode != 1 or not git(*where, "ls-files", "-u", "-z", index=index):
                raise
    if missing:
        # git apply rejects a missing preimage. Keep stage 2 absent (deleted
        # on the landing) and show the feature's version for human resolution.
        stages = b"".join(meta + stage + path + b"\0" for path, pair in missing.items()
                          for meta, stage in zip(pair, (b" 1\t", b" 3\t")))
        git(*where, "update-index", "-z", "--index-info", data=stages, index=index)
        if out:
            git(*where, "checkout-index", "--stage=3", "-z", "--stdin",
                data=b"\0".join(missing) + b"\0")


def preview(head, old, onto):
    bases = git("merge-base", "--all", old, head).decode().splitlines()
    if len(bases) != 1:
        raise ValueError("expected a unique merge base")
    base, = bases
    if not git("ls-tree", onto, "--", "os/deploy/product/pai-voice.service"):
        raise ValueError("target does not contain the installed-name change")
    paths = git("diff", "--no-renames", "--name-only", "-z", base, head).decode().split("\0")[:-1]
    if not paths:
        raise ValueError("no branch delta")
    opts = ("diff", "--no-renames", "--binary", "--full-index", "--no-ext-diff", "--no-textconv")
    with tempfile.TemporaryDirectory() as directory:
        index = Path(directory) / "index"
        owners = {}
        rules = script["Replay"](json.loads(script["MAP"].read_bytes()), branch_agents(base) | branch_agents(head))
        before = normalized(base, paths, index, owners, rules)
        after = normalized(head, paths, index, owners, rules)
        delta = git(*opts, before, after)
        if not delta:
            raise ValueError("mapping erased the full delta")
        git("read-tree", onto, index=index)
        missing = modified_after_deletion(before, after, onto)
        applicable = delta
        if missing:
            remaining = sorted(set(owners) - {path.decode() for path in missing})
            applicable = git("--literal-pathspecs", *opts, before, after, "--", *remaining) if remaining else b""
            for path in missing:
                print("Deleted on landing, modified on branch:", path.decode())
        apply_delta(applicable, missing, index=index)
        conflicts = git("ls-files", "-u", "-z", index=index)
        changed = set(git("diff", "--cached", "--no-renames", "--name-only", "-z",
                          onto, index=index).decode().split("\0")[:-1])
        if changed != set(owners):
            raise ValueError(f"review missing or unexpected edits: {sorted(changed ^ set(owners))}")
        if conflicts:
            # An unmerged index has no tree. Bind every stage, including
            # clean paths, and replay the same input in the accepted worktree.
            tree = None
            patch = delta
            print("Conflicts: review the mapped input patch, then resolve in --out")
        else:
            tree = git("write-tree", index=index).decode().strip()
            patch = git(*opts, onto, tree)
        digest = hashlib.sha256()
        stages = git("ls-files", "--stage", "-z", index=index)
        digest.update(stages)
        digest.update(patch)
        for value in (base, head, old, onto, tree or "conflicts"):
            digest.update(value.encode())
        for name in ("resume-installed.py", "rename-installed.py", "rename-installed.json", "rename_records.py"):
            digest.update(hashlib.sha256(HERE.with_name(name).read_bytes()).digest())
        for dest, source in sorted(owners.items()):
            print(f"{source} -> {dest}")
        print(git("diff", "--cached", "--stat", "--no-renames", onto, index=index).decode(), end="")
        return digest.hexdigest(), tree, patch, stages, applicable, missing


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--head", default="HEAD")
    parser.add_argument("--old-target", required=True)
    parser.add_argument("--onto", required=True)
    parser.add_argument("--patch", type=Path, help="write review diff (mapped input on conflict) to a new file")
    parser.add_argument("--accept")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if bool(args.accept) != bool(args.out):
        parser.error("supply both --accept and --out")
    if any(v in os.environ for v in ("GIT_INDEX_FILE", "GIT_DIR", "GIT_WORK_TREE", "GIT_COMMON_DIR")):
        parser.error("run outside a Git hook")
    if args.patch:
        args.patch = args.patch.absolute()
    if args.out:
        args.out = args.out.absolute()
    os.chdir(git("rev-parse", "--show-toplevel").decode().strip())
    head, old, onto = map(commit, (args.head, args.old_target, args.onto))
    digest, tree, patch, stages, applicable, missing = preview(head, old, onto)
    print("Review digest", digest)
    if args.patch:
        with args.patch.open("xb") as target:
            target.write(patch)
    if args.accept:
        out = args.out
        if args.accept != digest or out.exists() or out.is_symlink():
            parser.error("digest changed or output path exists")
        git("worktree", "add", "--detach", str(out), onto)
        if tree is None:
            apply_delta(applicable, missing, out=out)
            if git("-C", str(out), "ls-files", "--stage", "-z") != stages:
                raise ValueError("materialized conflict stages differ from preview")
            print("Resolve conflicts and stage the resolutions in", out)
            return
        git("-C", str(out), "apply", "--index", "--whitespace=nowarn", data=patch)
        if git("-C", str(out), "write-tree").decode().strip() != tree:
            raise ValueError("materialized tree differs from preview")
        print("Review and test the staged changes in", out)


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError) as exc:
        sys.exit(str(exc))
