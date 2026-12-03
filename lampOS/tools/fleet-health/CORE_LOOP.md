# Core loop A/B scoreboard

Open `core-loop.html` from the scorecard. R0 has the loop off; R has it on.
Both arms use the same verified build. An integration cohort uses the
instrumented integration build, **not installed stable**. An installed cohort
uses an attested installed release with R0/R test settings, not the untouched
shipped configuration. The selector and description distinguish the modes;
they never pool. No device, model or network collection runs here.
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
duplicate contents are refused. Inputs marked `synthetic`, `not_field_evidence`
or the installed producer's `synthetic_fixture` are refused whenever the marker
is present, even if its value is false or null.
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

For integration reports, the final installed-product restoration receipt is required and checked separately
from the integration-arm receipts. Its producer schema has no manifest hash:
phase/arm, restoration marker, matching build identities, staged hashes and
installed running-binary proof are checked instead. Missing or refused restoration
excludes the session; no receipt is discarded to make a session pass.

Installed R0/R reports instead carry `builds.installed_pair`: exactly schema
`installed-core-loop-build/1`, build sequence/commit matching `builds.installed`,
the four voice/policy/skills/world SHA-256 values, and capability `core-loop-r0-r/1`.
Mixed integration/installed/candidate identities are refused. Every block and
receipt must retain the same attestation and manifest hash.

The installed proof stream is checked in block order: `before_transition`,
`before_playback`, optional `before_diagnostics` when diagnostics are present,
then `after_block`. It begins with observed state `initial`, follows R0/R
alternation, and ends with exactly one `after_restore` marked
`initial_installed_configuration_and_world_state`. Both `measurement_failure`
and `restoration_failure` must explicitly be null. Missing proof, a refused
receipt or failed cleanup excludes the whole session. A restore-only success
cannot override a cleanup failure.

Checks require the updater lock, stable boot/controller/show hashes, installed
hashes for all five processes including lamp-name, valid process identity and
start time, expected arm flags, and matching `core-loop-show/1` observations
from the pinned show script (`c62258cd…`). Each observation checks its own
process/show binding; the producer does not prove PID continuity across playback.
The first and last receipts must agree on the initial flags and world active
state; restored processes may have new PIDs/start times. Raw unit configuration,
owned drop-ins, resolved-path hashes and final lock release are verified by the
producer but not exported as independent receipts: the importer relies on the
producer's verified status and explicit successful cleanup for those facts.
This is a consistency check of saved evidence, not a cryptographic attestation.

Installed cohort identity also retains the name-model hash, preserved
`LAMP_ENDPOINT_CALLED_QUESTION` setting, and controller/show hashes so different
settings do not silently pool. Only a closed `build_mode` label reaches the
browser alongside the cohort hash; process details and configuration stay out
of served data. Older scoreboard files without this label remain integration
cohorts.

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

`fixtures/core-loop-installed-synthetic.json` preserves the consumed block fields
and complete receipt stream from Tests' installed-mode real-method fixture at
#9199 comment 7318933329 (source SHA-256
`3574569b790442e6eb54a3f2581dc12b12882bf7add8b310ee46834f2e917284`).
Fake processes, binaries and measurements produced four blocks/two pairs;
this is not a run. Tests cover attestation, ordered evidence, process/show
agreement, initial-state restoration, cleanup failure, optional diagnostics,
cohort separation, both page labels, and refusal of its native synthetic marker.
