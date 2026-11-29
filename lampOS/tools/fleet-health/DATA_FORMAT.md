# Numeric scorecard contract

`experience.js` validates `measurements` inside the existing
`lamp-health-dashboard/1` document. `loader.js` is the sole browser loader for
file selection, local HTTP and embedded JSON. `import_measurements.mjs` uses
those same validators before atomic local writes. Malformed JSON produces a fixed content-free error;
CLI diagnostics never include rejected input excerpts or private paths. Legacy projected metrics,
controlled evaluations and health/crash sidecars remain available in drill-down.

The `lamp-scorecard-measurements/1` envelope has only `schema` and `records`.
At most 8,000 records are accepted. Every field below is required unless described
as metric-specific; unsupported fields, malformed timestamps, unsafe numbers,
extra array properties, accessors and conflicting repeated IDs are refused.
This is a local interchange contract, not a claim that the backend implements it.

| Common field | Meaning |
|---|---|
| `id` | Immutable producer measurement ID, safe token ≤160 characters |
| `metric` | One of the eight IDs in the table below |
| `lampId` | Existing dashboard inventory ID; null only for `ships` |
| `sample` | Boolean; synthetic measurements must be true |
| `channel` | `current` or `candidate`; only current contributes to headlines |
| `measuredAt` | Exact UTC ISO measurement time, or null; never the import time |
| `windowStart`, `windowEnd` | Both exact UTC ISO timestamps, or both null |
| `clockTrusted` | Boolean, justified by producer evidence; true requires a measurement time |
| `complete` | Boolean; every relevant opportunity and gap has been accounted for |
| `build` | Build/model token, or `unknown`; not a filename-derived guess |
| `cohort` | Frozen test/population/method revision token, including scoring and thresholds |
| `method` | Closed measurement-boundary enum below |
| `source` | `{kind,sha256,reference}`; input artifact SHA-256 and optional owning repository URL |

UTC timestamps use `YYYY-MM-DDTHH:mm:ss[.sss]Z`, calendar-valid years 2000–2099.
The measurement time must not precede its window end. A known exact measurement
time may have null window endpoints for count-based tests whose start was not
recorded. Null is not zero or an invented midnight. Clock trust cannot be inferred
from a host download date. Invalid future timestamps are retained but ineligible.

`source.reference` accepts only `https://github.com/autonomous-ai/lampOS/` issue,
pull, commit or actions-run URLs, with optional numeric issue-comment anchors
for issues/pulls; no query string or arbitrary host. `sha256` is 64 lower-case hex
characters. Hashing a private file does not authorize publishing its contents.

| Metric | Primary method | Source kind | Additional fields |
|---|---|---|---|
| `hey_lamp` | `through_lamp_calls_300` | `wake_test` | `passed`, `opportunities`, `unknown` |
| `quiet` | `through_lamp_room_talk_1h` | `wake_test` | `events`, `durationSeconds`, `unknown` |
| `answers_right` | `release_suite_behavior` | `release_gate` | `passed`, `opportunities`, `unknown` |
| `answers_fast` | `speech_end_to_first_sound` | `release_gate` | `medianMs`, `sampleCount`, `unknown` |
| `knows_you` | `expected_known_desk_v1` | `nightly_export` | Ratio fields plus `ageBand` |
| `setup` | `verified_setup_5m` | `setup_export` | `passed`, `opportunities`, `unknown` |
| `ghosts` | `labelled_empty_room_episodes_v1` | `nightly_export` | `events`, `durationSeconds`, `unknown` |
| `ships` | `stable_promotion` | `promotion_workflow` | `events`, `day`, `timezone`, `workingDay` |

Counts are integers from 0 through 1,000,000,000. Ratio counts must satisfy
`passed + unknown <= opportunities`; failures are the remaining opportunities.
Unknowns are retained and make a headline ineligible; they are never silently
removed from a denominator. An empty denominator is not a passing unused feature.
Median milliseconds are finite, 0–3,600,000, and need a positive sample count.

`durationSeconds` is finite 0–2,678,400, or **null** for unknown observed exposure.
It cannot exceed a supplied window. Null retains an observed positive event count
without constructing a rate. Quiet needs at least 3,600 observed seconds. The
confirmed empty-room qualification needs at least 32,400 seconds and exposure
equal to the whole labelled window; gaps do not qualify. Nine-hour nights are
normalized by `events * 43200 / durationSeconds`, not presented as 12-hour counts.

Recognition `ageBand` is `day1`, `day7`, `other` or `unknown`. It refers to the
agreed enrollment anchor, not days since this import. The latter two keep values
ungraded because no threshold has been approved for those ages. The expected-known
desk heuristic does not establish identity ground truth. Fixed cohorts must bind
working hours, timezone, stranger exceptions and score-boundary treatment.

Promotion `day` is a calendar date in the explicit IANA `timezone`, and must match
the source measurement time. `workingDay` is true, false or null; no holiday or
weekend calendar is guessed. A positive event count means successful promotions,
not builds, workflow attempts or per-lamp installation. It is fleet-wide only.
A successful promotion meets the row even on a declared nonworking day; zero
on that day is **Not a working day**. The [current source calendar](https://github.com/autonomous-ai/lampOS/issues/8793#issuecomment-7255983035)
is Monday–Friday in GMT+7, with promotions allowed 07:00–21:00. The product owner
supplies public-holiday exceptions. Producers declare `workingDay` from that
calendar; the browser still requires the explicit field and does not infer it
from an import date, a missing promotion or the viewer's timezone. The promotion
window is an operating rule, not evidence of a successful release.

The approved recorded-lamp source also permits `offline_replay_10w_bar0.9_v1`
for `hey_lamp` and `simple_call_detector_lines_bar0.9_v1` for `quiet`, with source
kind `wake_test`. The primary row explicitly says **Recorded audio replay**.
These are fixed protocols from [the source owner](https://github.com/autonomous-ai/lampOS/issues/8793#issuecomment-7254475406),
not generic offline scores; replay/live methods cannot be combined or trended.
The one-hour room-talk exposure minimum still applies.

Additional accepted methods retain evidence **without qualifying the primary
row**: `endpoint_decision_to_speaker_write`, `played_clip_end_to_speaker_write`,
`offline_detector`, `offline_person_gate`, `recognition_prediction_only`.
`offline_eval` is an accepted source kind for such evidence. Do not relabel a
software or offline boundary to force a headline to pass.

Candidate records never enter current selection. For each lamp, the newest dated
current record is selected even when incomplete. Conflicting latest-time ties
are unqualified, rather than resolved by ID ordering. Trend comparison uses the
nearest distinct prior timestamp and refuses conflicting facts at that time; it
does not fall back to an older result. Identical duplicates are one observation.
Undated evidence is retained
but cannot supersede dated history. Fleet aggregation requires compatible cohorts
and known windows. Null endpoints never establish a shared period, although
per-lamp count results remain usable. Known endpoints compare by instant, so
`Z`, `.0Z`, `.00Z` and `.000Z` spellings of the same second are equivalent.
Trends compare the same lamp population and method, and cannot
average per-lamp medians. There is no single composite quality percentage.

Example: deliberately **synthetic**, not automatically loaded by the UI:

```json
{
  "schema": "lamp-scorecard-measurements/1",
  "records": [{
    "id": "sample-300-calls",
    "metric": "hey_lamp",
    "lampId": "synthetic-lamp",
    "sample": true,
    "channel": "current",
    "measuredAt": "2026-11-29T12:00:00Z",
    "windowStart": "2026-11-29T11:00:00Z",
    "windowEnd": "2026-11-29T12:00:00Z",
    "clockTrusted": true,
    "complete": true,
    "build": "test-build",
    "cohort": "synthetic-suite-v1",
    "method": "through_lamp_calls_300",
    "source": {"kind": "wake_test", "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "reference": null},
    "passed": 285,
    "opportunities": 300,
    "unknown": 0
  }]
}
```

The optional `collect_ships.mjs` producer emits this same measurement schema,
with `cohort: github_stable_promotions_receipts_v1`, a null lamp ID, the approved
GMT+7 calendar and a cumulative midnight-to-observation window. Its separate
`lamp-ships-source/1` receipt is local audit evidence, never a dashboard payload:
it records the bounded run inventory, selected attempt receipts, stable asset,
API times, calendar exceptions and pinned contract hashes. `source.sha256`
matches its exact UTF-8 bytes, including the final newline. Raw logs and API
responses are excluded. No successful workflow status alone establishes a
promotion, and a retained-source scan does not prove deleted-run coverage or
lamp installation. Collection and import remain separate commands.

See [README.md](README.md) for targets, privacy, import commands and verification,
and [the Vietnamese contract](DATA_FORMAT_vi.md).
