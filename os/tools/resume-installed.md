# Carry a branch across the installed rename

## 1. Pick the three commits

Run the landing's copy of `os/tools/resume-installed.py` from a checkout that
has all three commits. Fetch them first. Use the old parent and its reviewed
replacement for a stacked branch. Carry the bottom branch first.

```sh
head=$(git rev-parse my-feature)
old=$(git rev-parse origin/main)
onto=$(git rev-parse origin/core-loop-m2/rename-installed)
```

## 2. Preview the mapped changes

```sh
review=$(mktemp -d)
preview() {
    python3 os/tools/resume-installed.py --head "$head" --old-target "$old" --onto "$onto" "$@"
}
preview --patch "$review/change.patch"
less "$review/change.patch"
```

## 3. Read the patch and accept the digest

Check the path list and patch. The tool maps both sides of the change,
including live Markdown under `os/docs` and tap installers registered in
the source revisions. It leaves verification records alone. On conflict,
the patch shows the branch's mapped input before the three-way merge.
For a clean preview it shows the resulting diff against the landing.

Copy the printed review digest after reading the patch.

```sh
printf 'Review digest? '
read -r digest
preview --accept "$digest" --out "$review/work"
cd "$review/work" || exit 1
git status --short
git diff --name-only --diff-filter=U
git diff --cc
```

## 4. Resolve each conflict

The new worktree has a detached HEAD. Clean edits are staged. For each
unmerged file, compare the landing (ours) with the mapped feature (theirs).
Resolve the markers and stage each resolution with `git add -- <path>`.
Use `git show :1:<path>`, `:2:<path>` and `:3:<path>` for the available
base, landing and feature versions of a binary or deleted file.

For branches from before the workspace move, the tool maps `crates`, `docs`,
`deploy`, `tools` and `fixtures` under `os/`. It moves `skills` to the repository
root. It stops on unknown old layouts. If status shows `DU`, the landing
lacks a file that the branch edited. The working copy shows the branch version. Compare it with
the old parent using `git diff :1:path :3:path`. Check whether the parent
has landed or the file has moved before deciding where the change belongs.

## 5. Check the result and test your branch

```sh
git ls-files -u
git diff --cached --check
git diff --cached
```

The first command must print nothing. Check the changed names and tests,
including any hand-maintained switch counts. Create a new branch before
committing. The tool never commits or pushes. If an input or the tool
changes, start with a fresh preview and a new output path.
