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
