# Private paths between lamp programs, on a list that may only shrink

The goal "everything talks over topics" (#10152): every path between two lamp
programs goes onto the bus, or stays on a short list with its reason. This
guard holds that list, `paths.tsv`, and CI holds the code to it.

```sh
python3 os/tools/private-path-check/check.py                  # the tree against the list
python3 os/tools/private-path-check/check.py --base origin/lamp-voice   # and the list against the base's
python3 os/tools/private-path-check/check-test.py             # its own tests
```

It scans every file git tracks under `os/crates` and `os/deploy` (a
crate's `tests/`, `benches/`, `examples/` and `tests.rs` left out) for every
`/run/lampos-*` path. Each must be on the list as one of:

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
own socket, as docs/bus.md's three patterns say (lamp-npu's `faces.sock`,
c7688637392). A row goes onto `rulings.tsv` only with the PM's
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
the lamp and its brain (the agent adapter and each engine lamp-tasks runs),
with its transport, its state (`bus`, `not`, or `out` by a ruling) and code
anchors (`file:string`), each of which must still be in the code, so a stale
row fails. A `bus` row counts only when an anchor names its topic. It prints
`bus n/78` overall and per engine; the adapter's rows (`source` `branch`, not
merged) are read at `--branch-ref` (default `a1e9f0d91e`) and flagged. The
Lead's rulings (c7726772248): a mirror and a kept service that says each call
on a topic count as bus; no words on brain topics; the 5 credential rows are
out, so the denominator is 78 (83 rows). Baseline at lamp-voice `3204458d9f`:
14/78.

Not in CI yet (it needs the adapter branch's commit) and no may-only-shrink
rule yet: run it by hand on each step's head and post the line on #10724.
