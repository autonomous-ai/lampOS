# Private paths between lamp programs, on a list that may only shrink

The goal "everything talks over topics" (#10152): every path between two lamp
programs goes onto the bus, or stays on a short list with its reason. This
guard holds that list, `paths.tsv`, and CI holds the code to it.

```sh
python3 os/tools/private-path-check/check.py                  # the tree against the list
python3 os/tools/private-path-check/check.py --base origin/main   # and the list against the base's
python3 os/tools/private-path-check/check-test.py             # its own tests
```

It scans every file git tracks under `os/crates` and `os/deploy` (a
crate's `tests/`, `benches/`, `examples/` and `tests.rs` left out) for every
`/run/pai-*` path. Since the installed names' rename (#10966) the old
spelling, `/run/lampos-*`, is read too and is the same entry: one path, listed
once under its new name, whichever way the code or an older list spells it.
Each must be on the list as one of:

- `move`: between two programs, to go onto the bus;
- `moved`: one that did, now gone from the code;
- `keep`: one that stays, with its reason (a root helper's socket, the
  file a topic message points to);
- `own`: one program's own (a folder, a file only it reads, an example name).

It fails on a path the list doesn't have, a `moved` one named again, or a
listed one no longer named (mark it `moved`, or take an `own` one off). On a
pull request it also fails when the list gains an entry, or an entry changes
kind other than to `moved`: the list may only shrink. It prints the goal's
number, `moved / (move + moved)`, with the keep count beside it.

One exception, the PM's alone: a new `keep` or `own` entry passes when its
reason cites `ruled c<comment id>` and `rulings.tsv` lists that comment for
that path and that kind. By the same rule a `move` entry may become `keep`
(never `own`): a service the PM ruled stays a direct ask and answer on its
own socket, as docs/bus.md's three patterns say (pai-npu's `faces.sock` was
one, c7688637392, until #10152 moved it onto the bus). A row goes onto `rulings.tsv` only with the PM's
ruling, read in the pull request that adds it (#10303, the PM's
c7648232790).

Limits: a path built at run time from parts (`format!`) isn't seen, and a
reader that uses another crate's constant isn't counted as a reader; the
first list (12 Dec) was sorted by hand from which programs name each path.

The same check counts distinct absolute `.sock` paths in tracked
`os/deploy/product/**/*.service` files, including comments and excluding
socket activation units. It fails on an increase over `--base` (locally,
`HEAD` by default). The starting count was 27 at 8b8a146f06. Each reduction
becomes the ceiling for the next pull request, even for paths already on the
private path list.

## Brain data over bus topics (#10724)

`check.py --brain` scores `brain-paths.tsv`: one row per path of data between
the lamp and its brain (each engine pai-tasks runs: OpenClaw, Hermes, Codex,
Claude Code, and the Harness path to a person's computer), with its transport,
its state (`bus`, `not`, or `out` by a ruling) and code anchors
(`file:string`), each of which must still be in the code, so a stale row fails.
A `bus` row counts only when one anchor is the topic constant
`const TOPIC: &str = "<transport>"` on a code line (not in a comment, block
comment, `#[cfg(test)]` / `#[cfg(all(test, ..))]` mod or test file) inside an
`impl X`, and a `publisher_declared` anchor calls `publisher_declared(X::TOPIC`
(a path before `X` is fine); two rows may not share engine, path and direction;
an `out` row cites `ruled c<id>` with an id listed in `brain-rulings.tsv`.
It prints `bus n/83` overall and per engine. The agent adapter (#10528) is not
adopted (Leo, 15 Dec), so it has no rows. The Lead's rulings: a mirror and a
kept service that says each call on a topic count as bus; no words on brain
topics; the 4 credential rows are out (c7726772248); on the Harness path the
lamp's own hops (hand-off, reply, result and progress back, status) are in and
the computer's session is out (c7728352461); close and readiness are in
(c7728591337). So 88 rows, 5 out, denominator 83.
Baseline at lamp-voice `3204458d9f`: 13/83 (openclaw 4/20, hermes 3/20, codex
3/17, claude 3/17, harness 0/9). The OpenClaw `tasks/step` row is monitor-only:
the topic is read only while pai-peek monitors, so it is no live product
traffic. Anchors in `not` rows may still be doc comments (they do not change the count).

Not in CI and no may-only-shrink rule yet: run it by hand on each step's head
and post the line on #10724. It prints the goal line before any problems, even
when it exits 1: post only a line from an exit-0 run.
