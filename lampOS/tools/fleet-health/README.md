# Lamp scorecard

A static, local dashboard for the owner's eight experience outcomes. Fleet and
individual lamp views use the same rows. No build step, external packages,
credentials, deployment, lamp access or data upload is involved.

Approved rows and targets: [#8793](https://github.com/autonomous-ai/lampOS/issues/8793#issuecomment-7253832078)
and [#7570](https://github.com/autonomous-ai/lampOS/issues/7570#issuecomment-7254130351).
See [Tiếng Việt](README_vi.md).

| Outcome | Target | Measurement |
|---|---|---|
| “Hey Lamp” works | ≥95% | Caught calls / 300 labelled calls played through a lamp |
| Quiet when not called | ≤1 false wake/hour | At least one observed hour of non-addressed talk |
| Answers right | ≥95% | Release-test behavior matches the reference expectation |
| Answers fast | Median ≤1.5 seconds | Speech end to first observed lamp sound |
| Knows you | ≥90% day 1; ≥85% day 7 | Provisional expected-known desk episodes |
| Setup works | 100% | Verified completion within five minutes, no silent failure |
| Never sees ghosts | 0 episodes/12 observed hours | Presence during labelled empty windows |
| Ships | Every working day | Successful stable promotion today, in the source timezone |

The primary view shows the newest qualified current result, target, its measurement
date and comparable trend. The newest unqualified diagnostic appears beside it,
with a separate date, observation window and measurement boundary. Click an outcome
for counts, dates, source hashes, measurement method, candidates and supporting
feature evaluations. The existing 12-domain,
1,748-evaluation inventory remains a **draft evaluation catalog**, not 1,748
measured or passing features. A headline success does not certify its supporting
features, privacy or safety. Catalog entries carry source pins and must be
reviewed when features change; no automatic source watcher is installed here.

The default-off six-step setup has 16 additional draft cases, reviewed against
[#9013 at `2c1447d3a`](https://github.com/autonomous-ai/lampOS/commit/2c1447d3ad368692498674722544259eb8d69233).
They cover optional names, complete prompts, actual skill effects, face
verification, recovery, privacy and timing. These append to existing contracts;
the eight rows, targets and the existing 1,745 KR IDs are unchanged. Software receipts and
setup geometry supply no new measured result. Earlier builds and trial settings
retain separate evaluation cohorts; presence and recognition still need
independent reference observations.

The 29 November source audit at
[`fb20984dbd`](https://github.com/autonomous-ai/lampOS/commit/fb20984dbdf39c09da929e8504a102028ddff125)
finds 421 registered features plus the separate 64-item hardware inventory.
The one added signal, `voice/turn_accounting`, adds three draft KRs for coverage,
fidelity and isolation; none has a target or measured result. Twenty versioned
cases cover TurnRecord v2, TurnAccounting v1 and the unchanged app v1 projection.
Earlier app/evaluator reviews and all previous KR identities and targets remain.
Updated source fingerprints describe the registry pin, not qualification of every
behavior changed since an older pin.

Both Doctor switches remain absent from product units. The accounting producer
schedules a Latest snapshot every 600 seconds and on an ordered stop; neither is
a delivery guarantee or retained history. The one-second stop wait bounds the
caller, not the publisher drain. Missing snapshots, losses, saturation, clock
jumps and pending work leave coverage unknown. Software completion is distinct
from semantic correctness and audible output; endpoint-decision-to-speaker-write
timing cannot fill the acoustic latency row. Apps receive 17 legacy data fields
plus `ev` (18 total), without v2 identity or accounting. This catalog adds no bus
consumer, recorder, importer, collection switch or upload.

## Open locally

```sh
cd lampOS/tools/fleet-health
python3 -m http.server 8766 --bind 127.0.0.1
```

Open `http://127.0.0.1:8766/`. It loads `data/local/dashboard.json` if present.
An empty checkout still shows all eight outcomes and their targets, plus six
separate journal interaction diagnostic rows without targets. You can instead
open `index.html` using `file://`, then use **Open health JSON**, or **Data → Open
health JSON**. The file is read locally; nothing is uploaded. Light/dark mode
and a stacked narrow layout are included.

The most recently requested file controls the next result and load notice, even
if startup or an earlier file finishes later. A rejected selection retains the
already displayed data; it cannot revive an older pending load.

`data/local/` and `local-review.html` are ignored. Never commit real device data,
API responses, credentials, journals, voice records or private images. Bind only
to loopback for local review. The source contains no backend key or live API
adapter. Backend integration, scheduled collection and hosting remain separate
work; this site does not make a nightly recorder exist on a lamp.

## Import numeric measurements

```sh
node import_measurements.mjs /private/path/measurements.json /private/path/dashboard.json
# Subsequent imports use the existing ignored dashboard as their base:
node import_measurements.mjs /private/path/next-measurements.json
```

The optional dashboard supplies inventory and existing projected evidence. The
CLI writes only `data/local/dashboard.json`, atomically with mode `0600`. Both
inputs and the merged result are limited to 24 MiB. It performs no network or
SSH operations. Re-importing an identical measurement is idempotent; conflicting
facts under the same metric/lamp/ID reject the entire import. Import-refusal diagnostics
never echo rejected file contents or private paths, including malformed JSON.
Invoking the CLI through a filesystem alias performs the same validation and
returns the same failure status. The previous file
is left intact. See [DATA_FORMAT.md](DATA_FORMAT.md) for the closed contract.

[contract.json](contract.json) pins the actual `experience.js` vocabulary for
Backend integration; `node test_contract.js` verifies equivalence and validation
boundaries. This local UI accepts 8,000 measurement records and 24 MiB files.
Backend's separate per-upload 32-record / 256 KiB limit does not reduce local
import capacity. The machine-readable file does not assert cloud support.

Three `nightly_export` methods add diagnostic context only: **Wakes and turn
activity**, **Listening shown without an answer**, and **Known and unknown face
sightings**. Counts do not establish wake accuracy, answer correctness or
recognition accuracy. Hourly activity rates require explicit verified exposure,
complete observation and trusted time; otherwise the UI keeps the counts and
says **Rate unavailable**. Exact versioned methods and fields are in the data
format. Existing setup/presence journal diagnostics remain incomplete and
unchanged. No collector, upload, runtime, unit or default is added here. Lamp
collectors must wait for Backend confirmation of cloud support after the contract
PR before emitting the new methods.

Six more `nightly_export` metric/method pairs (#9158) have their own **Journal
interaction diagnostics** section: **Cut-ins**, **Stops**, **Repeats**,
**Pull-aways**, **False starts** and **Engagement**. Each keeps `events` and
`unknown` integer totals and a nullable `durationSeconds` for measured hours of
use. Unknown use time stays unknown; a wall day or journal span cannot replace it.
Positive measured use can produce a labelled diagnostic hourly rate when time is
trusted, the observation is complete and unknowns are zero. All six remain
diagnostic even with `complete:true` and `clockTrusted:true`. They never qualify
the eight headlines, change headline coverage or trends, or acquire a target,
pass/fail grade or composite score. Each lamp's latest current observation stays
separate; row details retain conflicts, candidates and source history. Raw text
and request, face or account IDs are not accepted. See the
[exact methods and duration semantics](DATA_FORMAT.md#journal-interaction-diagnostics-9158).
The schema remains `/1`, prior imports remain accepted, and record/byte limits
are unchanged. These additions provide no collector or cloud support.

The six current producers count strict journal-record subsets, not unique
episodes. Repeats and pull-aways have no qualified associations yet; matching
call/control evidence stays unknown. False starts means only the exact
name-wake/no-answer re-sleep decision, which does not prove no words were spoken.
Unknowns include a coverage floor of 1, not a measured missing opportunity.
These incomplete rows carry null use time and cannot establish a success ratio.

Only numeric/enum projections may enter the measurement reader. Producers must
reduce private journal/voice inputs at their authorized source, before transport.
The browser validator is an additional guard, not proof that an export producer
established ground truth, clock trust or continuous observation. Device IDs,
builds and fixed cohort IDs are explicit local metadata, not person identifiers.

## Read setup and presence journals

Two local producers read retained `journalctl -o short-iso-precise` or JSON-lines
exports, including the setup trial kit's `posttrial/journal-*` format:

```sh
node collect_setup_journal.mjs JOURNAL CONTEXT.json
# With Tests' sealed attended-run receipt and setupReceiptSha256 in context:
node collect_setup_journal.mjs JOURNAL CONTEXT.json RUN_RECORDS.json
node collect_ghosts_journal.mjs JOURNAL CONTEXT.json
# Import the generated measurements.json with the existing importer:
node import_measurements.mjs data/local/journals/GENERATED/measurements.json
```

The closed context in [DATA_FORMAT.md](DATA_FORMAT.md#journal-context) binds one
exact journal SHA-256, lamp/build/cohort, source clock and requested UTC window.
Choose one complete export; do not concatenate the kit's overlapping copies.
Run only against an authorised retained local file, or at its authorised source.
No journal, words, hostname, PID, face height, error detail or private input path
is copied to the output. No SSH, network, service, camera or dashboard action is
performed by either producer.

Without an evidence receipt these are **journal diagnostics, not qualified
outcome scores**. Setup journals lack the complete started-attempt census and
verified completion boundary; `noted`, client handoff and broker acknowledgement
are not setup success. The setup record has zero *known* opportunities and
remains incomplete; it does not assert that nobody attempted setup.

The presence reader counts rising-marker clusters, merging consecutive markers
at most 60 seconds apart. It includes face and voice causes and keeps unknown
causes separate. Face-frame and welcome-back logs are not new episodes. Journal
silence alone has null exposure and cannot pass the ghost target. An optional
closed `evidence` object supplies operator-confirmed empty windows, each one's
lighting and explicit camera/service/journal coverage receipts. Only whole hours
of confirmed empty, lit, covered observation count. Hours start at each labelled
window's start; partial hours, dark/unknown light and gaps remain diagnostics.
A service restart, camera interruption or PID change excludes the affected hours.
Separated eligible windows may sum to nine hours; episode clusters never bridge
an uncovered gap. The measurement carries the exact `exposureWindows`, so lamps
with different covered periods cannot be pooled even when outer dates match.

Receipts are operator attestations bound by SHA-256, not independently verified
by these tools. Never set coverage from silence, first/last timestamps or the
import computer's clock. Source mismatch is refused. Unparsed or unterminated
lines, clock reversals, boot changes, journal message-loss notices and unavailable
exports prevent qualification. JSON boot identities are compared transiently;
only their change count is retained.
The existing importer remains a separate, explicit operation.

For setup, an optional third argument consumes Tests' sealed attended-run receipt
and requires its exact `setupReceiptSha256` in context. The consumer validates
the closed receipt, recounts every started attempt, checks census and aggregate
consistency, and keeps failures/unknowns in the denominator. It does not repeat
the step evaluator. The five-minute boundary is 300,000,000 microseconds on the
evaluator's elapsed clock; wall timestamps only bind the observation window.
Missing source clock, census, completion or silent-failure evidence cannot pass.
The measurement's source SHA-256 identifies the entire receipt. Hashed opaque
attempt IDs prevent repeated sources or overlapping attempt receipts from being
imported under another ID or lamp; the original IDs and observer notes are not
exported. Exactly identical imports remain idempotent. Use independent cohort
IDs for attended/scripted and first/warm runs.

The source file records counts, limitations, input/context/code hashes and the
requested measurement date. The actual journal timestamp bounds are diagnostics,
not exposure. Window selection is `[start, end)`; clock reversals override a
context's clock-trust assertion. Counts after unparseable or unavailable journal
output remain explicitly unqualified. Metadata is an operator statement, not
independently verified ground truth.

Inputs are bounded to 128 MiB per journal, 256 KiB per line, two million lines,
30 seconds of journal processing, 64 KiB of context and 4 MiB per setup receipt. Files must be regular, unchanged
while read, and not symlinks; pipes cannot block the reader. The reader streams
64 KiB chunks and keeps bounded reducer state. Outputs are projected JSON only,
in a new ignored `data/local/journals/` bundle: directory mode `0700`, files
`0600`, published together by rename after both files are written. Identical
repeats reuse the bundle; changed/conflicting output refuses without replacement.
For journal diagnostics and ghost evidence, the source SHA hashes exact
`source.json` bytes, including the final newline. Setup receipt measurements
use the entire sealed receipt hash, also retained in the projected bundle.
The existing dashboard is changed only by the separate importer.

## Refresh Ships from its public source

With Node and an existing GitHub CLI (`gh`) login, run from this directory:

```sh
node collect_ships.mjs
# On an owner-declared holiday, pass its date explicitly; flags may repeat:
node collect_ships.mjs --holiday 2026-12-25
# Import the measurements.json path printed by the collector:
node import_measurements.mjs data/local/ships/DATE-HASH/measurements.json
```

The date above illustrates an override, not an announced holiday. The collector
uses the confirmed Monday–Friday GMT+7 calendar. It performs GET requests only,
through `gh`, for today's public stable-promotion workflow. It does not run on a
lamp, schedule itself, dispatch a workflow or replace the dashboard. Collection
has a 120-second/100-read budget, a 15-second request timeout and 4 MiB responses.
The browser's input-to-render path is unchanged; collection never runs in it.

Two complete enumerations must agree, with fewer than 1,000 filtered dispatches.
Every run must be settled; at most 20 runs touched today and 10 attempts each are
supported. Each touched run's receipt/workflow source must match the pinned
contract. Its named promotion step supplies a closed numeric/hash receipt:
`promoted` counts once; `unchanged` and skipped promotions count zero. A later
job failure does not erase an already successful promotion step. Missing logs,
failed promotion steps, ambiguous receipts, unknown source changes, a stable
asset that changes during the scan or pagination races refuse the observation. See the
[GitHub workflow API](https://docs.github.com/en/rest/actions/workflow-runs) and
[step-log API](https://docs.github.com/en/rest/actions/workflow-jobs).

The observation is cumulative from local midnight to the earliest API response
time, not a verdict about the remainder of the day. It describes the retained
public workflow source, not independent coverage of deleted workflow runs,
other release mechanisms, CDN delivery or lamp installation. The latest receipt
must agree with the stable asset; an unexplained asset change cannot prove zero.
The 07:00–21:00 promotion policy is documented separately from the count: an
observed promotion is not hidden for falling outside that window.

Only selected numbers, enums, timestamps and hashes are saved to a new ignored
`data/local/ships/DATE-HASH/` directory, with `source.json` and
`measurements.json` at mode `0600`. Raw API bodies, step logs, account names and
credentials are neither saved nor printed. Existing observations remain intact.
Use the existing importer for validation and atomic dashboard replacement; a
collector refusal leaves the existing dashboard unchanged. The source hash is
the SHA-256 of the exact `source.json` bytes, including its final newline.

## Interpretation

- Older than seven days is stale, using **measurement time and the actual review
  clock**. Import time cannot refresh an old result. Unknown or future time does
  not qualify. Never use file modification time as a measurement clock.
- Candidates are retained only in detail; they cannot replace current evidence.
  The headline keeps the newest qualified record with its original date. A later
  diagnostic, incomplete run, unknown outcome or untrusted/future time stays
  separate; it cannot replace or refresh the headline. Qualified means eligible,
  not passing: a new valid 0% replaces an old passing result. With no qualified
  evidence the headline stays **Not measured**. Undated records remain in history
  and cannot replace dated evidence.
- Fleet rates pool numerators and denominators only for matching method, cohort,
  sample status and known observation window. Window endpoints are compared as
  instants, so equivalent UTC spellings match. Missing windows retain per-lamp
  count results but cannot establish a shared fleet period. Missing lamps are
  visible and prevent an “At target” fleet status. Per-lamp medians are never
  averaged. Different suites
  cannot yield an improvement trend; builds may change within the same frozen
  test cohort. The source cohort must bind thresholds and scoring rules.
  Trends use the nearest distinct qualified prior timestamp. Conflicting records
  at that timestamp suppress the trend; an older favorable result is not substituted.
  Conflicts at the newest qualified timestamp block its headline too. Diagnostic
  ties are shown explicitly without choosing a value; they do not conflict with
  a qualified headline at the same time. Identical duplicate records at one time
  are one observation. Lamps with diagnostics alone do not fill fleet coverage.
- The approved wake source also supports the explicitly labelled recorded-lamp
  replay protocols: `offline_replay_10w_bar0.9_v1` for 300 calls and
  `simple_call_detector_lines_bar0.9_v1` for voice-segmented room talk. They stay
  separate from live runs in trends and do not prove the full wake-and-answer
  path. Generic offline-detector scores still cannot populate these rows.
- Answer correctness here is **expected behavior in the release suite**, not a
  semantic correctness score. Endpoint-decision-to-speaker-write and
  played-clip-end-to-speaker-write remain separate unqualified boundaries for
  the “first sound” row. No acoustic measurement is inferred from software writes.
- The desk heuristic treats working-hours YuNet ≥0.85 episodes as expected-known
  except labelled strangers. It needs a bound desk/time window, enrollment anchor
  and day-1/day-7 age band. Rounded boundary values and unknown outcomes cannot
  establish success. Other ages have no approved target in this version.
- Empty-room episodes merge consecutive rising markers at most 60 seconds apart
  within covered windows. The [confirmed source rules](https://github.com/autonomous-ai/lampOS/issues/8971#issuecomment-7259068867)
  require at least nine hours in total across confirmed empty, lit windows,
  normalized to a 12-hour rate. Each counted hour needs complete eyes/camera
  coverage; dark, unknown-light and interrupted hours are excluded explicitly.
  Null exposure retains counts but cannot become a rate or zero-error success.
  Exact covered windows remain visible in the source bundle and measurement.
- “Ships” is global release evidence even inside a lamp view. It does not prove
  that lamp installed the release. A zero on an unknown working-day calendar is
  “Measured,” not a missed-day verdict; a known nonworking day is “Not a working
  day” when no promotion occurred. A successful weekend promotion still meets
  the row. The [source calendar](https://github.com/autonomous-ai/lampOS/issues/8793#issuecomment-7255983035)
  uses Monday–Friday in GMT+7, promotions 07:00–21:00, and owner-supplied holiday
  exceptions. Promotion checks from another local calendar day cannot pass today's row.

## Check the source

Node.js 20 or later is needed only for the importer and tests, not the website.
Run these from this folder:

```sh
node test_experience.js
node test_contract.js
node test_import_measurements.mjs
node test_collect_ships.mjs
node test_journal_source.mjs
node test_setup_journal.mjs
node test_ghost_journal.mjs
node --test test_ghost_evidence.mjs
node --test test_setup_evidence.mjs
node test_ui.js
node test_okr.js
node test_health_reports.js
node test_crash_reports.js
for file in *.js *.mjs fixtures/*.js; do node --check "$file" || exit; done
```

After a reviewed vocabulary change, regenerate the pinned JSON from this folder
and run its equivalence test:

```sh
node -e 'const fs=require("node:fs");fs.writeFileSync("contract.json",JSON.stringify(require("./experience.js").contract,null,2)+"\n")'
node test_contract.js
```

The actual-script UI test runs the declared scripts in a small DOM double. It
checks startup, navigation, detail, theme, privacy, the eight-outcome contract
and six separate diagnostic rows;
it does not prove browser layout, accessibility, paint or console behavior.
Its 7,000-record headline and usage-diagnostic workloads each target under two seconds at first load and
under 200 ms for subsequent scope changes on the review computer, excluding
network, layout and paint. Run this timing check without competing heavy work;
report observed times and contention rather than silently changing the target.
Browser review must additionally cover light, dark, narrow width, overflow and
console errors. Generate a local synthetic file for that review, then load it
with **Open health JSON** (the normal local page stays unchanged):

```sh
node <<'NODE'
const fs = require('node:fs');
const f = require('./fixtures/scorecard.js');
const records = [
  f.record('hey_lamp', {passed:203, method:'offline_replay_10w_bar0.9_v1'}),
  f.record('hey_lamp', {id:'newer-diagnostic', method:'offline_detector',
    complete:false, unknown:1, measuredAt:'2026-11-30T06:00:00Z'}),
  f.diagnostic('journal_turn_activity_v1'),
  f.diagnostic('journal_listening_without_answer_v1'),
  f.diagnostic('journal_face_sightings_v1'),
  ...['cut_ins','stops','repeats','pull_aways','false_starts','engagement'].map((metric,index)=>
    f.diagnostic(`journal_${metric}_v1`,{events:index+1,unknown:index===2?1:0,
      durationSeconds:index===0?null:1800}))
];
fs.writeFileSync('/tmp/lampos-scorecard-synthetic.json', JSON.stringify({
  schema:'lamp-health-dashboard/1', generatedAt:'2026-11-30T06:00:00Z',
  lamps:[{id:'synthetic-lamp', sample:false, timezone:'UTC',
    build:{version:'test-build', feed:'unknown'}, metrics:{}}],
  measurements:f.envelope(records)
})+'\n');
NODE
```

Every value in this file is synthetic; `sample:false` exercises the normal
headline path on the explicitly named synthetic lamp. The replay headline
stays 67.7% with its 29 November date, beside the newer diagnostic. These fixed
fixture dates can correctly become stale during a later review. Check the
three other diagnostic summaries, their outcome details and lamp selection.
Check all six interaction rows, unknown hours of use for Cut-ins, the measured
hourly rate for Stops, the retained unknown count and unavailable rate for Repeats,
and each row's history/source detail. Confirm the six rows have no target or grade.
No private dashboard or lamp export is needed for this check.
Large legacy health-report files can take longer to validate
than the headline-only fixture; no device response latency is measured here.

The report fixtures are frozen **synthetic** projections from the earlier local
prototype, not backend or device records. Health: 8 valid / 45 refusal cases,
SHA-256 `f4c85fe254b5cb016cca9ea954e13fa82b83a923a5190dccf49572db77e6377d`.
Crash: 8 valid / 32 refusal cases,
SHA-256 `fe92f66aa334a9bca25498b0aacd70becbd4314ec1761cd03bae12b272a68f8f`.
No Python test dependency is required or committed.
