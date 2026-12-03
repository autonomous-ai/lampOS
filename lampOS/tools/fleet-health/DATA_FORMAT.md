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
[contract.json](contract.json) is the machine-readable `lamp-scorecard-contract/1`
snapshot of the vocabulary used by `experience.js`. It lists shared fields, field
types, enums, method/metric/source compatibility, qualification boundaries and
limits. `node test_contract.js` checks exact equivalence and probes the actual
validator. Backend can pin this file at the reviewed commit. Its separate
per-upload limit of 32 records / 256 KiB is **not** this UI's limit: local imports
still accept up to 8,000 measurement records and 24 MiB per input/output file.
The contract file describes records, not upload transport or cloud support.

| Common field | Meaning |
|---|---|
| `id` | Immutable producer measurement ID, safe token ≤160 characters |
| `metric` | One of the eight outcome IDs below or six diagnostic-only interaction IDs |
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
| `setup` | `verified_setup_5m` | `setup_export` | `passed`, `opportunities`, `unknown`; optional `attemptHashes` for sealed receipts |
| `ghosts` | `labelled_empty_room_episodes_v1` | `nightly_export` | `events`, `durationSeconds`, `unknown`; optional `exposureWindows` |
| `ships` | `stable_promotion` | `promotion_workflow` | `events`, `day`, `timezone`, `workingDay` |

These are the existing outcome field shapes. The three activity/sighting methods below
use their own closed field sets instead, without ratio fields, `ageBand`, or
`events`. The six interaction methods have separate metric IDs and require only
`events`, `unknown` and `durationSeconds` beyond the common fields. All common
fields remain required.

Counts are integers from 0 through 1,000,000,000. Ratio counts must satisfy
`passed + unknown <= opportunities`; failures are the remaining opportunities.
Unknowns are retained and make a headline ineligible; they are never silently
removed from a denominator. An empty denominator is not a passing unused feature.
Median milliseconds are finite, 0–3,600,000, and need a positive sample count.

`durationSeconds` is finite 0–2,678,400, or **null** for unknown observed exposure.
It cannot exceed a supplied window. Null retains an observed positive event count
without constructing a rate. Quiet needs at least 3,600 observed seconds. The
confirmed empty-room qualification needs at least 32,400 covered seconds across
explicit empty, lit windows. Without `exposureWindows`, exposure must equal the
whole outer window; gaps cannot be inferred as covered. Nine-hour observations are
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

Candidate records never enter current selection. For each lamp, the headline
keeps the newest **qualified** current measurement and its original date. Qualified
means eligible evidence, not a passing target: a valid new 0% replaces an old
passing result. Newer diagnostics, incomplete runs, unknown outcomes, untrusted,
undated or future records cannot erase or refresh that headline. With no qualified
record, the headline is **Not measured**, even when diagnostic counts are present.

The newest non-qualifying current diagnostic per lamp is shown separately with
its time, observation window and measurement boundary. Undated diagnostics stay
in history and cannot supersede dated diagnostics. Candidates stay in history;
samples remain excluded unless explicitly included. Conflicting qualified records
at the chosen timestamp block that headline; an older favorable value is not
substituted. Diagnostic ties are shown as conflicting, without choosing a value.
Identical facts with different IDs at one timestamp are one observation; repeated
IDs with different facts reject the import. A diagnostic at the same time as a
qualified measurement does not conflict with that separate headline selection.

Trends use the nearest distinct **qualified** prior timestamp and refuse
conflicting facts at that time; diagnostics are not comparison points. A previous
promotion is assessed on its own source day. Fleet coverage counts lamps with
unambiguous qualified current evidence, so a lamp with diagnostics alone cannot
fill a coverage gap. Fleet aggregation requires compatible cohorts
and known windows. Null endpoints never establish a shared period, although
per-lamp count results remain usable. Known endpoints compare by instant, so
`Z`, `.0Z`, `.00Z` and `.000Z` spellings of the same second are equivalent.
Trends compare the same lamp population and method, and cannot
average per-lamp medians. There is no single composite quality percentage.

## Journal activity diagnostics

The three activity/sighting methods require `source.kind: nightly_export`. They are
strictly diagnostic, even with `complete:true`, trusted time, zero events, or a
verified duration. They cannot establish wake accuracy, answer correctness,
recognition accuracy, fleet targets or headline trends. Counts are bounded by the
same 0–1,000,000,000 integer limit. Unknown fields, arbitrary text, words, audio,
images, names, face IDs and embeddings are refused.

| Method | Outcome beside which it appears | Required method fields |
|---|---|---|
| `journal_turn_activity_v1` | Quiet when not called (`quiet`) | `wakes`, `answeredTurns`, `heldBackTurns`, `unknown`, `durationSeconds`, `exposureVerified` |
| `journal_listening_without_answer_v1` | Answers right (`answers_right`) | `listeningShown`, `listeningWithoutAnswer`, `unknown`, `durationSeconds`, `exposureVerified` |
| `journal_face_sightings_v1` | Knows you (`knows_you`) | `knownSightings`, `unknownSightings` |

- **Wakes and turn activity:** `wakes` counts distinct recorded wake-trigger
  episodes. `answeredTurns` counts turn episodes with an explicit software
  answer-completion outcome; `heldBackTurns` counts episodes explicitly held back
  without an answer. Answered and held-back outcomes are disjoint per turn;
  `unknown` counts unresolved or unclassified turn episodes. Wake triggers and
  turn outcomes have different denominators (for example, follow-ups), so their
  counts are not forced to add up. These are activity proxies: software answer
  completion does not establish sound at the speaker, correctness, intended
  calls or false wakes.
- **Listening shown without an answer (#8875):** `listeningShown` counts episodes
  starting with a transition into the displayed Listening state within the
  observed window; repeated redraws are not new episodes. `listeningWithoutAnswer`
  counts the subset with a known closure and no software answer before closure.
  `unknown` counts episodes whose closure or answer outcome cannot be established,
  including still-open episodes at the window end. Require
  `listeningWithoutAnswer + unknown <= listeningShown`; the remainder had a
  software answer. Silence, missing logs and unknown outcomes cannot be inferred
  as no-answer closures. This is a display-to-software-outcome count, not a
  correctness or acoustic measurement.
- **Known and unknown face sightings:** `knownSightings` counts processed sightings
  classified as known, and `unknownSightings` counts those classified as unknown.
  These are observation counts, not unique people; repeated actual sightings can
  count again, duplicate copies of the same source event cannot. No identity or
  correctness claim is made. `unknownSightings` is a classification category, not
  a missing-data count, and no percentage or rate is calculated.

For the two activity methods, `durationSeconds` is the verified accumulated
observation time within the outer window, 0–2,678,400 seconds or null when unknown.
The outer endpoints alone do not establish coverage. `exposureVerified` is an
explicit boolean producer attestation of continuous counter observation during
those accumulated seconds. True requires known window endpoints and a nonnull
duration no greater than the outer span; it does not certify the attestation.
Partial coverage may have a shorter duration than the outer span. Producers must
count only events in the observed periods and bind their fixed rules in `cohort`.

Rates use `count * 3600 / durationSeconds`, independently for wakes, answered
turns, held-back turns, and Listening-without-answer episodes. They appear only
when exposure is verified and positive, time is trusted and not future, the run
is complete, and `unknown` is zero. Null, zero or unverified exposure, clock
uncertainty and incomplete observation retain counts with **Rate unavailable**.
Diagnostic rates are per lamp; they are never pooled into a fleet headline.
Rates must also be finite and no greater than `Number.MAX_SAFE_INTEGER`; a
duration too small to support that numeric range leaves **Rate unavailable**.

The existing `journal_setup_diagnostics_v1` and `journal_presence_markers_v1`
collectors remain unchanged and incomplete. This contract adds no producer,
upload, runtime, unit or default. **Lamp collectors must not emit these three
new methods until Backend confirms cloud support after the contract PR.**
Existing legacy method/metric/source combinations remain importable as before;
`methods.*.qualification` in the JSON contract identifies the specific combinations
eligible for a headline. The three new methods instead reject a different metric
or source at import time. Any future change to their meaning needs a new method
version and coordinated support.

## Journal interaction diagnostics (#9158)

Six additional metric/method pairs are diagnostic-only rows, separate from the
eight experience outcomes. Each accepts **only** `source.kind: nightly_export`
and the matching metric below. Older methods cannot be used with these new metric
IDs. The envelope and contract stay at `/1`: this is an additive vocabulary
extension, with all previously accepted records and headline selection preserved.
The local limits remain 8,000 records and 24 MiB; this does not change cloud upload
limits or claim cloud support.

| Metric | Method | Count boundary |
|---|---|---|
| `cut_ins` | `journal_cut_ins_v1` | Distinct second/provider journal records of explicit cut-in notes told to the model; not acoustic overlap or unique interruptions. The current simple-call route suppresses these legacy note paths |
| `stops` | `journal_stops_v1` | Distinct second-route journal records classifying a spoken stop **over** the answer. Physical stops and the separate just-after/quiet-run markers stay unknown; no proof the output stopped |
| `repeats` | `journal_repeats_v1` | Zero qualified associations in this journal version. Recognized call/window/call-carry admissions contribute unknowns; no safe request/answer-end join or semantic repeat label exists |
| `pull_aways` | `journal_pull_aways_v1` | Zero qualified associations in this journal version. Recognized slide-close, enabled plain-mode mute and successful volume-action records contribute unknowns; they prove neither an applied decrease nor its timing after confirmed speech |
| `false_starts` | `journal_false_starts_v1` | Distinct exact name-wake/no-answer re-sleep decisions after the 15-second guard. Held words can cause the same decision; this does not prove silence or a false wake |
| `engagement` | `journal_engagement_v1` | Distinct simple-call **begun within 20 seconds** Play decisions. A policy-admission subset using estimated audio end, not delivered audio, unique interactions or engagement quality |

Every pair has the same closed method fields:

- `events`: distinct journal-record observations of the exact subset above,
  a nonnegative integer at most 1,000,000,000. Replaying the same journal cursor
  does not count again; different cursors do not prove distinct interactions.
- `unknown`: unclassifiable matching observations and evidence gaps, with the
  same integer bounds. The current producer starts at 1 for unproved coverage
  and exposure, even on an empty scan. That floor is a coverage marker, not one
  measured missing opportunity. All current rows remain `complete:false` with
  null duration. Zero unknowns alone cannot prove complete observation. Never
  compute a success ratio from `events / (events + unknown)`, or sum these
  overlapping observations into unique people or interactions.
- `durationSeconds`: measured accumulated **hours of use, expressed in seconds**,
  finite 0–2,678,400, or **null** when hours of use are unknown. Producers must count
  events in the same observed use periods and freeze classification, grouping and
  coverage rules in `cohort`. A wall day, time since boot, journal first-to-last
  timestamp or outer window span is never substituted for measured use. A known
  duration cannot exceed supplied window endpoints; null endpoints remain valid
  when duration was measured independently. This method does not accept an
  `exposureVerified` field or `exposureWindows`.

The UI always retains event totals and unknown counts. Positive measured duration
allows `events * 3600 / durationSeconds`, labelled **Diagnostic rate: events / h
of use**, only with trusted, nonfuture measurement time, `complete:true`, zero
unknowns and a finite rate no greater than `Number.MAX_SAFE_INTEGER`. Null, zero,
incomplete, untrusted or numerically unsafe exposure keeps totals with **Rate
unavailable**. Zero events with unknown duration never becomes a zero hourly rate.
A measured duration is a producer claim, not independent verification by the UI.
The current journal producer never supplies a positive duration. These v1 count
boundaries are fixed; new live-event semantics need a new method and cohort,
not a relabelled journal record. The validator cannot establish journal coverage
or verify a producer's counting claims.
`usageDiagnosticRateRules` describes these rules in `contract.json`; the existing
`diagnosticRateRules` still describes the two activity methods with explicit
`exposureVerified` and known-window requirements.

Even complete records with trusted clocks and measured duration **never qualify
any experience headline**. They cannot change headline dates, coverage, targets
or trends. The six rows have no target, direction, pass/fail status or composite
score. They show the newest current observation per lamp without pooling rates;
candidates stay in history, samples stay excluded by default, dated observations
take precedence over undated ones, and conflicting facts at the selected time
show a conflict instead of choosing a favorable count. Identical facts with
different IDs deduplicate for display; conflicting repeated IDs reject import.
History retains counts, duration, timestamps, method, build, cohort and source hash.

Only numeric aggregates and the existing fixed metadata enter this contract.
Raw text, words, audio, images, request IDs, face IDs and account IDs are refused
as fields, including in `source`; never encode them in measurement IDs, lamp IDs,
build or cohort tokens. These are source-defined software diagnostics, without
new ground truth or collection coverage. No collector, runtime, upload or default
changes here. Producers must coordinate the pinned contract and confirm Backend
support before emitting these methods. Classification or measurement-boundary
changes require a new method version.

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


## Journal context

The local journal producers require a separate closed JSON context. It is not
uploaded as fleet telemetry and cannot certify an outcome or observation period.
All fields below are required; only optional `evidence` (ghosts) or `setupReceiptSha256` (setup), described
below, may be added. Unsupported fields are refused.

```json
{
  "schema": "lamp-scorecard-journal-context/1",
  "metric": "setup",
  "id": "synthetic-run-1",
  "lampId": "synthetic-lamp",
  "build": "unknown",
  "cohort": "synthetic-journal-v1",
  "sample": true,
  "channel": "candidate",
  "windowStart": "2026-01-01T00:00:00.000Z",
  "windowEnd": "2026-01-01T00:10:00.000Z",
  "clockTrusted": false,
  "sourceReference": null,
  "journalSha256": "REPLACE_WITH_EXACT_64_LOWERCASE_HEX_DIGITS"
}
```

The example is synthetic and its hash placeholder must be replaced. `metric`
is `setup` or `ghosts`, matching the selected CLI. IDs/build/cohort and repository
reference use the scorecard rules above; use `unknown` for an unestablished build.
`sample` and `channel` are explicit: a trial is not silently relabelled current
product evidence. UTC window endpoints must align to milliseconds, increase,
and span no more than 31 days. They select records; they do not establish camera
coverage, room emptiness, a setup start or a complete opportunity denominator.
Never derive `clockTrusted` from the import computer's date.

The generated `lamp-scorecard-journal-source/1` file contains only projected
context, source hashes, parser counts and fixed diagnostic counts/enums. It keeps
no raw journal contents. Its hash is the measurement's source identity for
journal-only and ghost collections; a setup receipt collection instead uses
the full sealed receipt hash, also bound in projected context.

| Journal method | Record fields | Why it remains unqualified |
|---|---|---|
| `journal_setup_diagnostics_v1` | `passed:0`, `opportunities:0`, `unknown:0`, `complete:false` | Journal tool/delivery diagnostics do not establish every started attempt or verified completion |
| `journal_presence_markers_v1` | Observed marker clusters in `events`, `durationSeconds:null`, `unknown:1`, `complete:false` | One unqualified observation window; no complete presence intervals or labelled exposure |

For presence diagnostics, exact repeats at the same timestamp/cause/rounded
height are deduplicated with bounded state. Consecutive markers at gaps ≤60 s
form a transitive cluster; 0/50/100 s is one cluster. Reversed timestamps start a
new diagnostic segment and remove clock trust. This is not merging occupied
intervals: rising-only logs contain no end times. It cannot prove bus delivery,
zero false presence, physical vacancy or continuous camera operation. Do not pool
these methods with `verified_setup_5m` or `labelled_empty_room_episodes_v1`.


### Optional ghost evidence

For `metric:ghosts`, `evidence` is null/absent for diagnostics or has exactly:

- `schema`: `lamp-scorecard-ghost-evidence/1` and `journalSha256`, matching context.
- `windows`: sorted non-overlapping `{start,end,operatorConfirmedEmpty,lighting,
  emptyReceiptSha256,lightingReceiptSha256,coverage}` records. `lighting` is
  `lit`, `dark` or `unknown`; confirmation is a boolean. UTC endpoints align to
  milliseconds and lie inside the context window. The two hashes bind local
  operator receipts for the full window, not just an endpoint observation.
- `coverage`: sorted non-overlapping `{start,end,eyesActive,cameraActive,
  journalComplete,receiptSha256}` records inside their labelled window. All
  flags are booleans; omitted periods and false flags are not covered exposure.

All hashes are 64 lowercase hex digits. At most 744 labelled windows and 1,488
coverage segments are allowed within 31 days; the 64 KiB context limit also
applies. Receipt files stay local and are not read by this importer. A hash
binds an operator claim; it does not independently prove that claim.

The qualified method remains `labelled_empty_room_episodes_v1`, with First's
clarification that episodes are rising-marker clusters. Only full hours from
each labelled start qualify, with confirmed vacancy, lit state and complete
camera/service coverage. Journal health transitions remove affected hours;
unparsed/unterminated input, boot/clock ambiguity, message-loss notices or
unavailable exports prevent
qualification globally. Diagnostics retain excluded hours and marker counts.
`exposureWindows` is an optional ghost-only measurement field, a sorted array
of `{start,end}` covering exactly `durationSeconds`, with no overlap and at most
744 entries. Adjacent intervals normalize into one. At least nine eligible
hours may accumulate across these windows. Without this field, the older
contract still requires exposure to fill the entire outer window. Fleet
comparisons require identical covered instants as well as existing cohort,
method and outer-period rules. No other metric accepts `exposureWindows`.


### Optional setup receipt

Set context `setupReceiptSha256` to the exact 64-character lowercase SHA-256 of
the private `lamp-setup-run-records/1` CLI output, then provide that file as the
third argument. A declared hash without a file, or a file without its declared
hash, is refused. The receipt must be regular, stable, non-symlink UTF-8 JSON
of at most 4 MiB. It must match the selected window and supported source
contract, with manifest, ledger, evaluator and producer-code hashes.

The consumer validates every fixed field, recounts up to 1,000 unique started
attempts, checks outcomes/reasons, and conserves passed/failed/unknown totals.
`complete` follows the full census; unknown/missing starts never become a
finite guessed lost count. The clock flag is the conjunction of context,
receipt and journal clock checks. Attempts verified complete in at most
300,000,000 elapsed microseconds, with a passing silent-failure observation,
pass. Wall endpoints are not subtracted to replace that elapsed duration.
A gap or unaccounted case cannot be removed by selecting passing attempts.

The measurement carries sorted `attemptHashes`: SHA-256 of each random opaque
attempt ID, exactly one per opportunity. Those hashes are optional for legacy
setup aggregates but required on this producer's receipt output. At most 1,000
per record and 100,000 across an envelope are accepted. Exact repeated records
are idempotent; setup source reuse is refused even for legacy records without
attempt hashes. A receipt source or attempt repeated under another identity is
refused, including a re-export with a different receipt hash. This validation
cannot recover absent attempt identities from older aggregates.

`source.sha256` hashes the entire sealed receipt. The adjacent `source.json`
contains projected counts, provenance and the selected receipt digest, without
original attempt IDs, observer notes, case records or file paths. The bundle
name hashes this projection; it is not a substitute receipt identity. Hashes
bind evidence, and do not independently authenticate observer claims.
