# Core loop A/B scoreboard

Open `core-loop.html` from the scorecard. R0 is the instrumented integration
build with the loop off, **not installed stable**. R uses the same manifest
with the loop on. No device, model or network collection runs here.
[Tiếng Việt](CORE_LOOP_vi.md).

## Import local reports

The port 8766 site is static: it cannot read an arbitrary report folder. Place
`manifest.json` alongside saved `interleave.py` reports from #9199, then run
the offline importer. Report paths must stay inside that folder, including
symlink targets. Compute each digest with `shasum -a 256 REPORT.json`.

```json
{
  "version": "core-loop-scoreboard-input/1",
  "reports": [{
    "file": "interleaved-SESSION.json",
    "sha256": "REPLACE_WITH_ACTUAL_64_CHARACTER_SHA256",
    "night": "2026-12-01",
    "lamp": "lamp-dbda"
  }],
  "reviews": []
}
```

`night` is the local date when the experiment began, including sessions crossing
midnight, not the import date. From `lampOS/tools/fleet-health`:

```sh
node import_core_loop.mjs /path/to/reports/manifest.json data/local/core-loop-scoreboard.json
node --test test_core_loop.mjs
```

The output directory must exist. Refresh reports after importing; no server
restart is needed. A failed import leaves the previous file intact; a failed
browser load keeps the displayed data. Fetch times out after five seconds.
There is no scheduled collector. Maximum input is 1,000 reports of 20 MiB each.

Do not serve raw reports. The importer projects counts, derived durations,
synthetic scene/attempt keys, hashes, closed states, dates and lamp aliases.
It drops content, names, device request/boot IDs, prints and recordings. Hashes
are checked; identical hashes count once, conflicting metadata or reserialized
duplicate contents are refused. Synthetic/not-field-evidence inputs are refused.
No example measurements ship in the data folder.

## Measurement contract

| Row | Source |
|---|---|
| Calls answered | Direct `answered` / scored scene A opportunities. |
| Questions answered | Direct `answered` / B `question`, C and E opportunities. Excludes bare calls, B legacy rows and C seeds. |
| Side lines held | Unavailable: current interleaved snapshots omit D. Never complement room answers to infer holds. |
| Lines spoken over the lamp's answer | Unavailable: the report's overlap is lamp-over-person, the opposite direction. |
| Added delay p50 / p90 | `final_to_request_ms` = `request_ns − final_ns`, over matched reliable turn attempts. Local processing, not acoustic latency. |
| Grant time p50 / p90 | R `ask_to_grant_ms` = `grant_ns − ask_ns`, after the policy join. R0 is not applicable only with explicit valid off/not-applicable clock evidence; missing clocks stay Not measured. Neither is measured zero. |

Late, held, not-heard and unknown outcomes remain separate. In incomplete
capture, not-heard also counts as unresolved; it does not prove a hold. A direct
answer does not establish correctness. Missing rows say Not measured. Capture
gaps and descriptive benchmark regressions remain visible beside the verdict.

Only complete sessions with verified build checks, one manifest, observed off/on
arms, adjacent baseline/new blocks and identical ordered unique opportunities
contribute pairs. Failed, partial, unverified or unmatched pairs count as excluded.
Source SHA-256 and status remain visible. Timing joins use pair + scene/index/
role/turn index/attempt, never device IDs. Missing, unreliable attempts and
integrity obligations remain unresolved.

The final installed-product restoration receipt is required and checked separately
from the integration-arm receipts. Its producer schema has no manifest hash:
phase/arm, restoration marker, matching build identities, staged hashes and
installed running-binary proof are checked instead. Missing or refused restoration
excludes the session; no receipt is discarded to make a session pass.

Select a lamp/build cohort, then a night or all nights. The combined view pools
counts and timing samples, never averages nightly quantiles or mixes lamps/builds.
Quantiles interpolate linearly. No independence is inferred from utterance count;
no confidence interval or acceptance claim is made.

## Tests' verdicts

The current one-night/two-pair pilot has no four-way metric enum and deliberately
reports INCONCLUSIVE. The default is **not yet sure**. Never derive a verdict
from `comparison.keep`, a favorable point-estimate sign or equal numbers. “Same”
requires equivalence evidence absent from this kit.

An actual later Tests review can be transcribed into `reviews`:

```json
{
  "by": "Tests",
  "reports": ["EXACT_REPORT_SHA256"],
  "source": "https://github.com/autonomous-ai/lampOS/issues/9199#issuecomment-123",
  "verdicts": {"calls": "better"}
}
```

This is provenance, not a signature; the importer operator must check the comment.
Keys: `calls`, `questions`, `side_lines`, `over_answer`, `delay_p50`, `delay_p90`,
`grant_p50`, `grant_p90`. Values: `better`, `same`, `worse`, `not yet sure`.
The review must cover exactly the selected report-hash set. Conflicts stay
uncertain; unavailable rows cannot receive a positive verdict. The all-night
view needs its own review over that complete set; nightly verdicts never pool.
This guard applies to every metric: zero-sample timings or entirely unknown
counts stay uncertain even with an exact-hash review. Grant comparisons also need
explicit R0 absent-path evidence. Unapplied review links remain visible separately.

## Validation

The focused Node tests cover receipts, pairing, missingness, duplicates, timing,
privacy projection, review provenance, cohort isolation and pooled quantiles.
The host computation budget is under two seconds for 100 summaries of 100 nights
(under 20 ms per summary), not a browser paint or device latency claim. No lamp
access is needed. Tonight's actual #9199 report still needs an import compatibility
check when it arrives. No device or product changes are part of this page.

`fixtures/core-loop-producer-synthetic.json` is a projection of Tests' producer
probe from #9291 comment 7311492738 (source SHA-256
`bb5c3390c601212ce47cf4698af616a72b5ff3fb20950365ed4a6d083015ab51`).
Real producer methods ran with device/subprocess I/O mocked. Build checks and
consumed block fields are preserved; unused aggregates are omitted. The fixture
is marked synthetic/not-field-evidence and the live importer rejects it. Tests
cover successful two-pair restoration, failed/missing restoration, absent/partial
R0 clock evidence, and unapplied zero-sample reviews through the actual page code.
