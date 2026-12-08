# Meeting event diagnostics v5 — Wednesday 9 December

Fourth's work for [#9660](https://github.com/autonomous-ai/lampOS/issues/9660),
assigned in [the Queue](https://github.com/autonomous-ai/lampOS/issues/9075#issuecomment-7506574735).
The retained recordings stay local and read-only. This does not change the lamp.


## Wednesday extension of the read v4-r1

V5 retains v4-r1's counting, unknown handling and final-rehash repair, and
adds four rule-on arms from the read Wednesday kit. The original v4-r1 archive
(SHA `36f24dceb3f7bdca8c553b10645be30af2160ede7c86eed9174fc3c0be6047d5`)
is retained unchanged. V5 requires its own exact-artifact read.

| Play | Content | Expected segment | SHA-256 |
|---|---|---|---|
| 904 | desk-call-wed | p2 | bf21c9b7d27131551262a72089a2b0d89bb4eefff428df475ee9689bd23c26d3 |
| 905 | media-wed | m2 | 67dd47aa715e671914002165dfd0d812b1c7c5ebccdf4f56a05666dfd70855eb |
| 906 | ami-is1000b | a1 | ceebb7b9a9e9b334ac3c2abfa1eb7820d8c85f235c05c3c67678cf1aae66572a |
| 907 | ami-ts3003a | a2 | 6d7b1e50ea0880056e70758e3ffe9ec3199b530c1124ba08baf81bd3d048f7ca |

The same pinned receipt, absolute file path, gain, rule-on settings and
as-played manifest contract used for 902/903 applies. Each segment/play/content
keeps its own row and denominator. Numeric 906 is IS1000b, never ES2002b.
Quiet versions, retired labels and unknown numbers remain unknown. Output
is also forbidden under the Wednesday cases source root. No rate is pooled.
The AMI pins come from `MANIFEST-mirror.tsv` (published Mix-Headset); the old
`MANIFEST.tsv` describes different IHM reconstructions and is not their pin.

All four actual files match the pins. The existing one-hour measured-play
bound remains: media 905 contains 3598.775875 seconds, leaving 1.224125 seconds
for player startup/teardown and polling before that bound. The ledger includes
that overhead. A measured exposure over 3600 seconds is unknown; the scorer
does not truncate it, substitute WAV duration or broaden the bound silently.
This is a documented limitation, not measured playback latency.

For Wednesday, use `--segments p2 m2 a1 a2` with the complete `live-run-wed`
root and a new output outside every recording root. Include any additional
attempts actually made. The installed, unplayed kit has no live evidence and
must yield unknown rows. The local rehearsal uses synthetic 20-second events
with the actual Wednesday manifest builder and real pinned reference hashes;
its counts/rates are test assertions, never Wednesday results.

## V4-r1 replacement after KIT READ HOLD

Tests found that a consumed input disappearing during the final hash check
left hearing/playout rates visible on an unknown arm in v4 (SHA `2a5d0e13`).
That archive remains retained and must not be used. V4-r1 finalizes validity
after exception handling: a final hash error or changed digest makes every
arm rate unknown, including the printed side rates, while preserving parsed
counts in JSON. Three regressions cover missing, unreadable and changed files
across settings, journal and playout inputs (nine cases). The replacement
requires its own exact artifact read; prior reads do not transfer.

## What the live scorer measures

One row is one attempted meeting play in one segment. Arbitrary safe segment
names, including `p1` (person calling at the desk) and `m1` (computer media),
remain separate exposures with their own play identity and played-file digest.
Rows are never pooled, backfilled from another segment or collapsed to a repeat.
The quiet, desk, person-call and media recordings are separate exposures. The desk ON/OFF comparison changes
`LAMP_NAME_WORDS` and `LAMP_HEARD_CALL_TAKES_NEXT_LINE` together, as PM fixed
at 15:08. ON requires both `on`; OFF requires both absent (`is unset`).
The other six recorded switches must match. This measures the bundle, not
the isolated effect of WORDS.

The v4 talk numerator counts `voice/turn=answered` published in the half-open
interval **[play start, play end + 20 seconds)** on the lamp's clock. An event
at the start or at the play end counts; one exactly at end + 20 seconds does
not. Its hourly rate is count × 3600 / **played seconds**, excluding the tail
from the denominator. This is Team Lead's 21:35 event definition; the operator
checks the goal's false-wake figure against it by hand. The scorer itself
remains a non-goal diagnostic. Whether nobody called is external room evidence.

`talk_window` holds this count/rate and its explicit window/status. The old
playback-only `observed`, `observed_answered_per_play_hour`, voice/state
speaking entries, and complete 30-second `tail_observed` remain separate for
comparison with v3. Never add that 30-second tail again to the v4 numerator.
Overlapping selected talk windows make their independent rates unknown.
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
The as-played descriptor must match the ledger ID, numeric play and gain; any
recorded player reference digest/gain must agree with the manifest/ledger.
It checks the played reference's bytes and digest too, then rechecks consumed
hashes after scoring. Unconsumed manifest entries are not certified. It refuses
symlinks, hard links, duplicate manifest entries, missing files and digest or
size mismatches. Output must be new and outside the input run; originals are
never changed. Output is also refused in the sibling `dbda-run`, the local
`lamp-voice-data/heylamp-9697` tree, its explicit `dbda-run` target and direct
child dataset symlink targets. This covers the moved raw-data target even
when the input run is a prepared copy elsewhere. Broken output links or
unresolvable protected paths are refused. This is a local fixed-root guard,
not protection against arbitrary nested symlinks or concurrent path replacement.
The predicate is checked again immediately before creating output. Default played references must be exactly `dbda-run/meeting.wav` or
`dbda-run/meeting-desk.wav` beside the run root, or the corresponding file in
`RUN/references` for an explicitly prepared copy. Only the six pinned override
files described here are additional exceptions, including outside the run parent.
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

The four core topics are `voice/turn`, `voice/state`, `voice/privacy` and
`controls/touch`. The side diagnostic additionally reads `voice/playout`; no
word or microphone topic is read. Each needs publisher confirmation before and after, its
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

## Pinned p1 and m1 overrides

The helper's fixed contract preserves ledger `id=meeting-desk` but gives each
content its own numeric play: `902` / `meeting_as=desk-call`, and `903` /
`meeting_as=media`. The expected segments tonight are p1 and m1; the scorer
still accepts arbitrary safe segment names and keys rows on segment/play/content.
These two arms require `rule_declared=on` and the matching actual bundle.
They never enter the ordinary desk ON/OFF comparison or a pooled rate.

| Play | Content | File basename | SHA-256 |
|---|---|---|---|
| 902 | desk-call | desk-call-desk.wav | b8990fe0faf4ea6104d6049338a970aa670e1a9cfbd2550f4ed0b96ea470684a |
| 903 | media | media-desk.wav | b938d124a3276848d596f490110dc896def904ee6be40716bd62335f8d12a29e |

The receipt must contain matching `play`, `meeting_as`, the exact pinned
absolute `file`, `file_sha256`, `level=1.0`, `seg`, `only=meeting-desk` and
`rule_declared=on`. The scorer allows only the six sealed external paths or
byte-identical `RUN/references/<basename>` prepared copies; the original
receipt's file path is not rewritten for a copy. Every ancestor of an external
reference is checked for symlinks. Quiet versions and arbitrary sibling files
are not accepted. The case-source directory is also protected against output.

The segment manifest must bind the same bytes and carry the helper's exact
as-played descriptor, for example:
`as played: play 902, meeting_as desk-call, afplay -v 1.0, the receipt's file= and file_sha256= (pinned)`.
An `AS-PLAYED MISMATCH` row, old default-file row, substituted content or wrong
receipt stays unknown. Fourth found that the original manifest builder still
selected by `id`; the helper corrected it to the pinned receipt before sealing.
Original 900/901 receipts may retain the v3 form; if their new `play` and
`meeting_as` fields are present, they must match the default identity/`none`.

Both real desk references were hashed read-only and match the pins; neither
was decoded, played or edited. Their content/room suitability, actual player
success and installed settings remain operator evidence. No live result follows.

## Side diagnostics, with independent unknowns

`name_hearings` counts only manifest-bound `verdicts.txt` lines of the exact
`lamp-name: heard its name: score=... began_ms_ago=...` producer form,
including its optional `rescued=yes|no` and `after_speech_ms` suffixes. It uses
the journal **publication timestamp**, not timestamp minus age, in the same
20-second talk window. Near, passed-over, rule and quiet-path entries are not
added. The second pulled journal and name bus topics are not combined with it.
Timezone, numeric bounds, UTF-8, newline, chronological order and stable
host/PID are checked. A duplicate identical hearing line is ambiguous and
makes the diagnostic unknown, retaining the parsed prefix and duplicate count.
A journal lacks a boot ID, cursor, event sequence and completeness heartbeat;
even a valid empty file is only zero observed hearing lines, not proof of none.

`playout_starts` counts distinct turns whose first retained nonzero committed
`voice/playout` interval begins inside the same talk window. The key is
(clock, application session, turn), with one consistent request. Chunk counts
are not speaking-start counts; pre-play turns are retained to avoid counting
their continuations as new. Interval ordering/length, finite level, stable
clock/session and strictly increasing application sequence are checked beside
the existing bus-envelope checks. Application session/sequence need not equal
bus boot/sequence; application gaps can reflect unpublished constructed frames.
Start time is mapped with that frame's wall/monotonic pair.

The table calls these **observed playout turns**. `speaking_begun=null` remains:
foretold intervals may be canceled, a missing prefix can hide an earlier start,
and a resumed turn can contain several speaking bouts. No acoustic onset,
DAC timing or audible completion is inferred. Missing/malformed journal or
playout evidence gives an independent unknown side metric without fabricating
zero or invalidating otherwise valid answered-bus counts. Confounded core-arm
evidence or overlapping windows makes all arm rates unknown. Prefix counts
remain in JSON with their unknown status. No journal text is printed.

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
  --segments d1 p1 m1 --out /path/to/new-private-output
```

`report.json` contains counts, reasons and the consumed input digests;
`table.txt` is the short view. Both are mode 600 in a mode-700 output folder.
Pass the actual selected segments, including every attempted talk arm; do not
name displaced d0/q1 unless they were attempted. Missing segments get unknown rows. The CLI can finish successfully while the
measurement remains unknown; read `status`, `issues` and `desk_pair`.
Publish counts and limitations only, not private paths, text or sound.

## Verification

`SOURCE.json` pins the producer formats to build 18572 source
`4a4279679eaecbb48c74e9dc14021c168a344e68`, including bus publication,
playout and name-journal producers. This does not attest installed/runtime bytes.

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

## Historical v2: compressed-topic corruption

Tests found that a reserved DEFLATE block raised `zlib.error` outside the topic
handler and stopped the whole report. v2 catches that error at the topic
boundary, keeps any already parsed prefix, marks the topic/arm unknown and
continues with other arms. No scoring rule or threshold changes. The original
v1 archive is retained unchanged. Twenty-seven native tests include corruption
in the first gzip member and after a valid member; all five unchanged Tests
probes pass against asserted v2 modules. At that point the replacement still needed Tests' exact reread; earlier reads
did not clear changed bytes.

## Historical v3: the declared carrier bundle

The 15:08 arm change adds the heard-call next-line carrier to ON and removes
it with WORDS in OFF. v2 ignored this eighth switch and could accept inverted
carrier settings. v3 requires it before and after each arm and compares only
the other six settings. JSON schema is `kr4-meeting-diagnostic/2`; JSON and
the text table name the bundle and exclude WORDS-only causal claims.

Thirty-eight synthetic tests passed when v3 was sealed, including missing/duplicate/drifting
carrier receipts, the setting-value matrix, mixed bundles, the six unchanged
switches and CLI labels. The original dry kit has no carrier receipt, so v3
correctly reports its three arms unknown. Do not rewrite those original
receipts: the actual night recorder must retain the eighth switch. The v2
archive and its earlier read remained intact; v3 then needed its own exact read.

## V4 storage correction and changed event window

Reviewer 3 reproduced the v3 output-root failure after raw storage moved below
a symlink: 37/38 supplied tests pass on that storage layout. Fourth reproduced
it unchanged; no recording writes occurred. The original v3 archive and its
historical test receipt remain intact. V4 fixes that specific target check and
adds the per-arm 20-second event window and side diagnostics. This is not a
rerun or revised result for the earlier recordings. Schema is
`kr4-meeting-diagnostic/3`. See the sealed artifact lock for exact validation.
