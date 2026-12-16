# Development capture for the reply wording ROW

#9711 needs an A/B on lamp-dbda using development requests. The cleared
[#9715 kit at 3d387dd859](https://github.com/autonomous-ai/physical-ai/pull/9715#issuecomment-7486741369)
accepts only the held-out 100-item reply slots and build 18263. This extension
adds `--profile reply-development` in a separate kit. The cleared artifact and
its baseline gates remain unchanged. No product code or device is changed here.

## Frozen inputs

Builder #3 supplied `input.json`, `references.json` and 92 clips from
`/tmp/third-9711-row`. The original 30 public development items have ten facts,
ten context and ten uncertainty requests, IDs `public-{category}-041..050`.
They were already used in both host wording experiments. Six new explicitly
synthetic warmth probes, `row-warmth-001..006`, are added. They are development
material, not a fresh held-out test or independent evidence of human preference.
Public expected answers remain provisional and require adjudication.

There are three fixed blocks of 12 per arm. Each contains ten original items in
interleaved category order, followed by two warmth probes. A and B use identical
order, input words, context and files. The profile checks the exact ordered IDs,
counts, reference projection and original public text against the pinned source.
It rejects substitutions, reordered requests, extra spoken fields and changed
public wording. The legacy reply profile still rejects this 36-item input.
No held-out playlist or audio is included in the development archive.

| Input | SHA-256 |
| --- | --- |
| Playlist | `c104d0eeb817455b21543fc9fcddaaa390af4c4e186eeadb54fb6fe2b73c6512` |
| Full references | `9ebc94653ad1327561aadd5e32171878a688ecfdcc5fe1de5cbe04bf71f5eca1` |
| Render manifest | `bda4e36d0babf4a363ec444d8b9e8950ab0523ea6db9fe5cbb3a9633e8f52918` |
| Original public development source | `3594486bb2505e0bd81b10f1e9eb788ebd06b29bef65f5b9e8861916cf8c073a` |

The producer reused `reply-eval-spoken-playlist/1` and
`reply-eval-spoken-assets/1`; the explicit development profile, separate
`development-capture-lock/1`, exact source checks and diagnostic receipt prevent
reclassification as a held-out slot. The reference hash binds the full file;
only prompt/context words and the separate wake are played, never expectations.
Samantha/Daniel alternate by request at 170 words/minute, with one voice per item.

All 92 clips independently pass the shared complete AIFF/PCM validator, text,
role, voice, rate and byte-hash checks. Input audio totals 540.975 seconds per
arm. The original manifest's pending-validation annotation is unchanged; the
separate producer and consumer validation receipts record the finished checks.
No audio was played or recorded by Fourth.

## Same found build across A and B

The kit does not assume what build will be installed at 04:15. Before arm A,
the operator freezes a supplied read-only found-build receipt with
`development_build.py`. The new `development-build-binding/1` records the source
receipt hash, trusted physical-machine digest, declared installed sequence/commit
and measured voice/name binary hashes. Its pin requires valid integer/hash fields
and matching running/installed bytes. No signature or release-verification claim
is made. No actual lamp binding is bundled; host tests use labelled synthetic data.

Use the same external binding file in every block of both arms. Runtime receipts
must match its build and physical lamp before capture and after it. A new build,
wrong executable, wrong machine, missing or malformed proof refuses. Do not
regenerate the binding between arms to hide a changed build. The ordinary KR4
and held-out reply paths still use their original approved-build rules;
development-only CLI options are rejected on those paths.

An unbound offline dry plan is allowed and explicitly says `can_run:false`.
Capture requires a binding, arm A/B, block 1–3 and explicit agent mode. Each run
copies the binding into its fresh evidence folder and adds its digest and
expected pin to the receipt. Existing before/after continuity checks remain.

The arm field is an operator label, not instruction-file proof. Builder #3 owns
A-as-found/B-instruction-file overlay and restoration, including independent
configuration receipts. This runner changes no configuration, service or file
on the lamp. It does not claim that matching executable hashes prove identical
settings. Restarts between arms have separate invocations; a changed identity
inside a block invalidates that block's continuity.

## Evidence, timing and scope

The shared agent operator, known-input/retained-reply preflight, cycle/generation
and provider-session joins, explicit wake carry, unknown handling, recorder,
journal and owned cleanup are inherited. The only clip-validator change extracts
the existing mapping/PCM checks into a shared function. Missing identity evidence
cannot become a completed answer. No observation or speech is invented.

Receipts stay `agent-diagnostic-capture/1`, with profile `reply-development`,
purpose `development_ab`, arm, binding digest and expected build pin. They always
have `context_verified:false` and `eligible_for_goal:false`. No automatic
correctness, warmth, preference or goal score is added. Builder #3's ROW audit
uses the raw evidence and reports these limits separately from goal measurements.

The full journal is retained for the specified first-text p50/p90 calculation.
This extension does not parse that metric or substitute first audio for first
text. Builder #3 owns the first-text boundaries, correctness/warmth review and
Fast capture contract. The Fast leg is not implemented by this runner.

The 30-second reply-start, 60-second completion, 50-minute application,
55-minute supervisor and cumulative 10/3/3-second cleanup bounds are unchanged.
Their maxima do not guarantee six blocks fit the PM's 04:15–06:15 window.
The outer runbook must enforce the earlier slot stop using its own supervisor
PID, retain partial evidence and leave unfinished requests unrun. First attempts
remain per arm/ID. No substitution, rushed replay or relaxed preflight is allowed.

[OPERATOR.md](OPERATOR.md) gives the exact offline binding, dry-plan and capture
interfaces for the PM's separately authorized slot. Operator use waits for Tests'
exact-kit read. Old parent protocol hashes describe the old immutable artifact;
`development-protocol/kit-lock.json` is the operative lock for this extension.

## Verification

The native shared gate passes 145 methods at nice 10 in 16.806 seconds. A final
12-method development gate passes, including one subsequently added shared-runner
A/B receipt test: 146 distinct supplied methods in total. That test checks the
actual common receipt path with synthetic device/capture dependencies, including
expected build, binding, arm and goal-ineligibility. The 31 unchanged admission
methods retain their previous passing gate; they were not rerun as new evidence.

Tests cover both arms' exact 36-ID coverage, 10+2 blocks, original-text and
held-out-substitution refusal, build changes across arms, malformed/missing pins,
agent-only capture, full PCM validation and offline CLI refusal/dry runs. All
six actual A/B dry-plan commands pass. Their measured process-start-to-parsed-plan
latencies are retained in `host-evidence/development/dry-runs.json`; they are host
planning times, not physical response latency. The caller's input/feedback path
keeps its existing bounded checks; new hash/plan validation happens before capture.

No SSH, lamp, microphone, playback, model inference, Fast request or installation
was performed. Audio/rendering was supplied by Builder #3; Fourth verified files.
Python helpers and synthetic audio remain local under Fourth's role; this PR
commits protocol and hash locks only. The separate exact archive receipt binds
the transferable helper/test/input/audio files. Review and actual ROW evidence
remain separate gates.
