# Goal 2 talk verdict inputs

`tools/quiet/talk_verdict.py` reads a numeric TSV, once per independently
verified build and profile. It does not read room recordings. The input's
build, profile, source provenance and valid time spans must be checked against
the run receipt before scoring; the tool cannot infer them from block codes.

```sh
python3 -B tools/quiet/talk_verdict.py ROWS.tsv
```

The required columns are `arm`, `block`, `minutes`, `replies`, `status`,
`repeat_minutes`, and `replies_in_repeat`. Arm codes are `d` (meeting), `p`
(desk call), and `m` (media). A status is `valid` or `void:<reason>`.
Optional `held_back`, `held_simple`, `ours`, and `source` retain their existing
meaning. In particular, `replies` already excludes verified test-created
lamp turns and their windows; `ours` reports those separately and is not
subtracted a second time. Listening minutes remain in the denominator.

All rows are validated before any result is printed. Empty tables, missing
or duplicate required headers, uneven rows, unknown arms, missing block codes,
invalid statuses, negative or non-finite numbers, fractional reply counts,
valid blocks with zero duration, and duplicate `(arm, source, block)` rows
are refused. Repeat minutes cannot exceed block minutes; repeat replies
cannot exceed `replies + held_back`. A missing or blank `source` means `sat`.
Block and source codes with leading or trailing whitespace are refused,
including a whitespace-only source; an empty source still means `sat`.
Different sources may reuse a block code, but the caller must verify that
they represent distinct blocks. Optional blank counts retain legacy defaults;
they do not establish that the corresponding observation was collected.

Invalid input prints `INVALID INPUT` to stderr, no verdict to stdout, and
exits 2. A valid partial table still reports its observed arms, but reports
`GOAL NOT MET missing_arms=...` (with the usual explanatory text between).
Only all three arms can meet the goal: each needs at least 1.5 hours and at
most 1 unwanted reply per hour. These thresholds are unchanged. Valid tables
exit 0 whether the goal is met or not: callers must read the verdict rather
than equating a successful process exit with MET.

Synthetic regression checks from `tools/quiet/`:

```sh
python3 -B -m unittest test_talk_verdict
```

The tests cover empty and partial exports, inflated exposure from duplicate
blocks, malformed counts, CLI exit status, and the existing exposure, repeat,
held-line and test-created-turn rules. They do not establish any lamp result.
