# Wait-words capture kit — 9 December 2026

For [#9680](https://github.com/autonomous-ai/lampOS/issues/9680). Fourth built this
host-tested diagnostic kit. No lamp, capture, playback or model run was performed
by Fourth. Tests' exact KIT READ-OK, the holder's yes on that archive and PLAYING
on #8309 remain required before the assigned operator runs it.

## Exact artifact

`turn-taking-kit-20261209-v4.tgz`: 2,788,351 bytes, 158 members.
SHA256: `9e522eec2c8170d1e586759bac271700263366a5254cb3b46b02e8638e1c208c`.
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
must identify the scheduled published build 18572 with matching installed/running
voice and name bytes. Earlier 18439/18503/18533 bindings remain for reproduction, not
permission to silently change the booked build. The six inspected producer files
are identical across all four releases. Pinned source equality does not establish installed runtime identity.

There are 48 first attempts: 30 No/Wait/cough rows (five of each per arm), six
exact scene rows, ten matched room-speech rows and two acknowledgements.
Baseline `on` precedes `words`. No retries replace a failed first attempt.
Missing cough and read-10/read-14/cc-01 assets remain null/unrun; no substitute
was made. The thirteen development speech files are unchanged from v2; none was rendered or played for this replacement.
Eight local build/arm validations each retain the same 16 asset refusals.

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

V4 adds exact 18572 release/source pins and allowed-release membership in four
existing local Python files. Ownership, cancellation, actual reader capability,
assets, scoring and cleanup behavior otherwise match the cleared v3 bytes.
The production diff is retained in `host-audit-v4/production-diff.patch`.
The v2/v3 archives and original review evidence remain unchanged.

All six producer files were checked independently and then compared by the
parent against the exact Git commit and prior inspected source. Published
18572 is commit `4a4279679eaecbb48c74e9dc14021c168a344e68`; its manifest SHA256
is `53433901424eea8a060892c49cdb5b509091051f50546fec241fad8a7b97d96e`.
The Voice binary hash is now
`8a4503426fe9485f5347939705f0f36860ccbe61942690cf4a740a35c466e70f`.
Metadata consistency and unchanged producer source do not prove a reproducible
binary, verified signature or installed/running identity.

A fresh extraction verifies all 157 payload files and passes 175 supplied
tests plus four unchanged mocked cleanup tests. Eight new tests exercise the
18572 admission/profile/collection paths and reject old or mismatched runtime
identity, binaries, manifest/source substitution and an unapproved next build.
Eight local build/arm validations retain 48 rows, 16 missing-asset refusals and
2,520 seconds. The audit hook records zero actual subprocess/network/audio/model
execution attempts. No lamp action, acoustic or goal qualification is claimed.

[Tests cleared v3](https://github.com/autonomous-ai/lampOS/pull/9842#issuecomment-7516553784).
That read and its 18533 holder yes do not transfer to v4. Tests' exact V4 KIT
READ-OK and the holder's same-SHA yes are required before the scheduled run.
V1 remains held; v2/v3 are superseded for the slot. The record-only observer is separate.

[Tiếng Việt](../../vi/verification/turn-taking-20261209.md).
