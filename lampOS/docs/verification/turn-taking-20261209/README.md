# Wait-words capture kit — 9 December 2026

For [#9680](https://github.com/autonomous-ai/lampOS/issues/9680). Fourth built this
host-tested diagnostic kit. No lamp, capture, playback or model run was performed
by Fourth. Tests' exact KIT READ-OK, the holder's yes on that archive and PLAYING
on #8309 remain required before the assigned operator runs it.

## Exact artifact

`turn-taking-kit-20261209-v2.tgz`: 2,095,809 bytes, 107 members.
SHA256: `b103efc5beeb082035566cc93ed01fa5e0392b37fdbcd57e8ae087bfe00ec158`.
The local artifact is in Fourth's worktree `.harness/`; [artifact.json](artifact.json)
records its lock. `CONTENTS.json` hashes every payload file. Python, speech files
and recordings are not committed to this repository. The archive contains only
code, tests, public release/source metadata, fresh synthetic speech files,
preparation outputs and protocols; no private recordings or real transcripts.

The archive's `PROTOCOL.md`, `LOCAL-COMMANDS.md`, `SCHEMA-NOTES.txt` and
`ENVIRONMENT-CONTRACT.txt` describe the full input, capture and review contract.
Use a fresh extraction; do not reuse old Python caches. The local commands are
preparation only unless the operator explicitly selects a device-read or run
entry point. The runner never changes systemd, volume, mute or arm switches.

## Frozen rows and runtime binding

The slot is lamp-dbda, 9 December 07:30–08:30 GMT+7. The actual 07:25 receipt
must identify published 18439 or 18503 with matching installed/running voice
and name bytes. The six inspected producer files are identical across those
releases. Pinned source equality does not establish installed runtime identity.

There are 48 first attempts: 30 No/Wait/cough rows (five of each per arm), six
exact scene rows, ten matched room-speech rows and two acknowledgements.
Baseline `on` precedes `words`. No retries replace a failed first attempt.
Missing cough and read-10/read-14/cc-01 assets remain null/unrun; no substitute
was made. Thirteen development speech files were rendered locally but not played.
Four local build/arm validations each retain the same 16 asset refusals.

The complete plan's worst-case budget is 2,520 seconds. Both arms share a
50-minute hard cap and absolute 08:20 end, leaving the rest of the booked slot
for restoration. The second arm does not reset that budget. Missing, late,
partial and unrun cases remain in the denominator.

Candidate launch is fixed at one second after setup player end, with at most
80 ms lateness. A fresh, unique owned pending request/provider session and
endpoint must exist; observed output or a cue refuses launch. The last metadata
snapshot may still race with product output. Player timing is not acoustic
onset; independent retained capture review must resolve actual input/answer
timing and uncertainty. Assets are checked before and after each play.

Each arm has its own invocation/PID/kernel/runtime receipt. Effective selected
switches and command-line hashes must match the frozen semantic settings.
The stable environment digest excludes only the treatment variable and five
explicit systemd identity names: INVOCATION_ID, JOURNAL_STREAM, SYSTEMD_EXEC_PID,
WATCHDOG_PID and LISTEN_PID. Invocation/PID values are validated against the
observed process; full raw environment hashes remain bound per invocation.
Every other environment change refuses the comparison. The words reader's
actual capability must appear exactly once in the fresh session before setup
and candidate playback: true for words, false for on. Its environment label
is insufficient. Missing provider turns and endpoint times before admission
refuse launch. The profile rejects inherited ASKER_FIRST=on and
CUT_IN_NEAR_ASKER=on before capture, even with matching hashes. An unchanged
record setting may remain in both arms; the kit never changes these settings.

The authorized operator supplies arm installation and rollback separately.
Restore proof is collected after capture, never pre-certified. The kit performs
read-only receipts and owns only its capture/follower/player processes.

## Results and limits

Worker closure and outer supervisor group cleanup are separate proofs. Offline
`load_run` combines them only when the supervisor receipt matches the exact
worker bytes and manifest. This proves the owned local group, not a remote
process-group inspection. The remote follower is separately time bounded.

Numeric metadata preserves ownership, provider sessions, candidates, sequence
continuity and clock coverage. No takes the turn; lone Wait stops without a
new request; cough/acknowledgement should preserve the original answer. Software
branch support requires matching cancellation/retirement and integer timestamp
order. An audio tail is valid only for user_interrupted and the first actual
successor admitted after cancellation, with cancel <= authority-issued <= tail
start. The separate authority field is required; admission time cannot replace
it. A Take tail never proves spoken Stop. The live idle guard shares this
strict predicate, so a fully evidenced retired Take allows the next row and
unresolved audio blocks it. Malformed extra records and unavailable run evidence
retain unknown rows.
Missing/invalid plans refuse globally because there is no trusted denominator.

Private review supplies actual candidate and requested-answer intervals,
resumed-speech evidence and semantic checks, bound to retained artifacts.
The setup must match the runner's retained pending owner, provider session and
admission sequence. Its setup candidate differs from the later interruption
candidate. The scorer checks retained player stamps and capture clock brackets
against the frozen timing rule and review window. A historical turn from the
same invocation cannot substitute. A hash does not authenticate an annotation.
`SUPPORTED` is offline software
support only; device verdict, acoustic qualification and fitted margin stay
unknown. No host exit code grants DEFAULT-ON or a #9660 goal result.

Asker-first's current Keep-only records are censored. The completed source audit
found no existing trace/audio path reconstructing every labeled decision window.
The nominal 45 units/6 dB remains unmeasured. PM approved a separate numeric
observer under existing `LAMP_ASKER_FIRST=record`, due Wednesday
18:00, followed by labeled trials after its read. On/cut-in changes are separate.

## Host verification

The replacement addresses Tests' five HOLD findings in [c7512743453](https://github.com/autonomous-ai/lampOS/pull/9842#issuecomment-7512743453).
159 supplied synthetic tests and four unchanged mocked cleanup tests pass,
including a fresh extraction with all 106 payload hashes verified. Two original
wrong-owner retained runs now return UNKNOWN at the launch-owner check. Four
original tail records fail the direct cancellation proof; the old positive
fixture lacks authority-issued evidence and remains unknown. New source-complete
Take, crossing-audio and live-continuation controls pass. The two old impossible
Stop+Take-tail expectations now correctly expect unknown.

All four local build/arm validations retain 48 rows, 16 asset refusals and the
2,520-second budget. The audit hook recorded zero real subprocess/network or
model/audio calls. The v1 archive and original reviewer reproducers are preserved.
These are host checks only. Tests' KIT READ-OK on this exact replacement remains
required; this document does not lift its HOLD or authorize a device run.

[Tiếng Việt](../../vi/verification/turn-taking-20261209.md).
