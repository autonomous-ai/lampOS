# Meeting replay and live event counts — 8 December

Fourth's work for [#9660](https://github.com/autonomous-ai/lampOS/issues/9660),
assigned in [the Queue](https://github.com/autonomous-ai/lampOS/issues/9075#issuecomment-7506574735).
The retained recordings stay local and read-only. This does not change the lamp.

## What the live scorer measures

One row is one attempted meeting play in one segment. The quiet and desk
recordings are separate exposures. The desk ON/OFF comparison changes
`LAMP_NAME_WORDS` and `LAMP_HEARD_CALL_TAKES_NEXT_LINE` together, as PM fixed
at 15:08. ON requires both `on`; OFF requires both absent (`is unset`).
The other six recorded switches must match. This measures the bundle, not
the isolated effect of WORDS.

The scorer counts `voice/turn` verdicts published during playback, and entries
into `speaking` on `voice/state`. It reports the 30-second tail separately.
An `answered` verdict is a product event, not proof that a person heard speech.
The publication window does not prove which input caused an event. It may
include replies carried from earlier speech. No word or microphone payload is
decoded. The played WAV is hashed without decoding or playing it.

Every report keeps `eligible_for_goal=false`, `audible_unwanted_replies=null`
and `side_talk_ignored_percent=null`. These diagnostics do not establish the
97% goal, the normal-desk unwanted-replies rate, acoustic latency, or the
separate #9711 Voice-source qualification. The operator's build, environment
and room receipts still need to be read alongside them.

## Inputs and refusals

Give the scorer the complete local run root and explicit segment names. A
segment must contain one meeting play. Repeated attempts are not collapsed.
An unselected meeting ledger, unreadable ledger or repeated ON/OFF arm blocks
the pair comparison. Keep every attempted arm and any unplayed receipt.

The scorer verifies the consumed files against the segment's `MANIFEST.tsv`.
It checks the played reference's bytes and digest too, then rechecks consumed
hashes after scoring. Unconsumed manifest entries are not certified. It refuses
symlinks, hard links, duplicate manifest entries, missing files and digest or
size mismatches. Output must be new and outside the input run; originals are
never changed. Output is also refused in the sibling `dbda-run` and the local
`lamp-voice-data/heylamp-9697` tree. Played references must be exactly
`dbda-run/meeting.wav` or `dbda-run/meeting-desk.wav` beside the run root,
or the corresponding file in `RUN/references` for an explicitly prepared copy.
A manifest cannot authorize reading an unrelated sibling file.
Regular files and decoded streams are bounded at 4 GiB, metadata at 16 MiB,
JSONL lines at 1 MiB, tables at 50,000 rows and a play at one hour.

The before/after settings must record actual values or `is unset` for:

```text
LAMP_SIMPLE_CALL LAMP_VOICE_ROUTE LAMP_NAME_WORDS LAMP_NAME_WORDS_BARS
LAMP_NAME_QUIET LAMP_NAME_QUIET_BARS LAMP_HEAD_TOUCH
LAMP_HEARD_CALL_TAKES_NEXT_LINE
```

Both services must be recorded active. The route must be `second` and simple
call `on`. Both bundle switches must agree with the player's receipt.
Explicit `off`, literal `=unset`, missing or duplicate carrier rows do not
prove the requested absent OFF configuration.
Any within-arm setting change or a nonzero/missing segment HTTP 429 count makes
the arm unknown. The earlier day's total is not subtracted from that segment
count: the two receipt lines have different start times.

The four read topics are `voice/turn`, `voice/state`, `voice/privacy` and
`controls/touch`. Each needs publisher confirmation before and after, its
declaration and the expected typed envelope. Sequence gaps, time regressions,
publisher restarts, conflicting repetitions and malformed records are not
skipped. Exact consecutive duplicate messages do not add counts. A request
may have only one turn verdict within its publisher epoch.

Retain state and privacy from at least five seconds before playback through
30 seconds after it. State coverage allows at most a 2.5-second gap; privacy
coverage allows at most 250 ms. The privacy lease is checked as retained data,
not as permission to capture. A closed lease, changed privacy generation,
head touch event, primary/reset control event, face flag, non-resting start/lead, insufficient carry-window
wait, unexpected gain or cut-short play makes the arm unknown or confounded.

Valid parsed prefixes remain visible when a later record fails; they are not
complete totals. A valid empty event file means **zero observed**, never
proven silence: an event topic has no heartbeat and leading/trailing event
loss can remain invisible. State coverage does not prove event delivery.

Only one clean desk ON and OFF attempt with matching played bytes, gain,
exposure (within two seconds) and other recorded switches gets
`recorded_bundle_conditions_match`. Their play, lead and tail windows must not overlap.
An unclassified selected attempt blocks comparison too. The reported difference is in observed events,
not a causal improvement or an acoustic result. Build equality is not asserted
by that status.

## Run locally

The executable is a separate sealed local artifact, recorded in `artifact.json`.
No Python runtime or recording is committed to the product. Use Python 3.12
from the extracted artifact directory, with a new output directory whose
parent already exists:

```sh
uptime
nice -n 19 env OMP_NUM_THREADS=2 OPENBLAS_NUM_THREADS=2 MKL_NUM_THREADS=2 \
  VECLIB_MAXIMUM_THREADS=2 NUMEXPR_NUM_THREADS=2 \
  python3.12 -I score_meetings.py --run /path/to/complete-local-run \
  --segments d1 d0 q1 --out /path/to/new-private-output
```

`report.json` contains counts, reasons and the consumed input digests;
`table.txt` is the short view. Both are mode 600 in a mode-700 output folder.
Missing segments get unknown rows. The CLI can finish successfully while the
measurement remains unknown; read `status`, `issues` and `desk_pair`.
Publish counts and limitations only, not private paths, text or sound.

## Verification

Host tests exercise separate playback/tail counts, repeated requests and
messages, malformed data, missing publishers/files, wrong identities,
sequence gaps/restarts, missing lead/tail, privacy contradictions, throttling,
head contacts, switch differences, file substitution and omitted attempts.
The supplied old rehearsal has no per-arm manifests for h/i/j; it correctly
produces three unknown rows, not three zero-reply arms. It is not a live proof.
The artifact lock records the final test count and source hashes.

An independent host audit found and reproduced five faults in the first draft:
missing boundary intervals in the coverage check, an unclassified selected
repeat being omitted from comparison, output allowed in the sibling raw-data
root, a too-broad reference path allowance, and a malformed object escaping as
an exception. All five were fixed before sealing. Its unchanged probes were
rerun with `__file__` assertions selecting the corrected modules; merely setting
`PYTHONPATH` would have selected the auditor's older local copies instead.
The follow-up also closed a symlink alias in the reference allowlist and an
empty malformed ledger whose missing columns had escaped row validation.

No device, audio playback or model call was performed for this scorer.

## v2: compressed-topic corruption

Tests found that a reserved DEFLATE block raised `zlib.error` outside the topic
handler and stopped the whole report. v2 catches that error at the topic
boundary, keeps any already parsed prefix, marks the topic/arm unknown and
continues with other arms. No scoring rule or threshold changes. The original
v1 archive is retained unchanged. Twenty-seven native tests include corruption
in the first gzip member and after a valid member; all five unchanged Tests
probes pass against asserted v2 modules. The replacement still needs Tests'
exact reread; earlier reads do not clear changed bytes.

## v3: the declared carrier bundle

The 15:08 arm change adds the heard-call next-line carrier to ON and removes
it with WORDS in OFF. v2 ignored this eighth switch and could accept inverted
carrier settings. v3 requires it before and after each arm and compares only
the other six settings. JSON schema is `kr4-meeting-diagnostic/2`; JSON and
the text table name the bundle and exclude WORDS-only causal claims.

Thirty-eight synthetic tests pass, including missing/duplicate/drifting
carrier receipts, the setting-value matrix, mixed bundles, the six unchanged
switches and CLI labels. The original dry kit has no carrier receipt, so v3
correctly reports its three arms unknown. Do not rewrite those original
receipts: the actual night recorder must retain the eighth switch. The v2
archive and its earlier read remain intact; v3 needs its own exact read.
