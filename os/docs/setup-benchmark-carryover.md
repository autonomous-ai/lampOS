# Setup benchmark carry-over into #9013

Source: Mobile's [ten-item record](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7296639011),
with exact source `ea656385433c429abef175815b2ecca33f861d0e` from #8929.
Target begins at `b6c2f2801e37bccf3f6ec100b7d6c237bfe936aa`.
The [unattended benchmark](https://github.com/autonomous-ai/physical-ai/issues/8871#issuecomment-7296630033)
reports 60/61 and 56/61 provable points on that source. Those scores are not
measurements of this candidate. No lamp was accessed by this change.

| Item | Carry-over and verification boundary |
|---|---|
| 1: app version and asked timing | Cloud's `onboarding_step` adds version 2 and the six IDs to asked and ended events only with a nonempty v2 walk. `system.info` was already gated correctly. `the_app_is_told_a_step_asked_when_its_ask_starts_playing` ports run 12's queue/bind/play boundary; the model-turn regression rejects run 11's wrong-step words. Off and repeated polls are covered. |
| 2: closed asks and numbers | `bench_guards` covers runs 10/11/12. The runner owns completion; fixed prompts remain unnumbered. Worker snapshots include closed steps, and an accepted tool result marks its step closed before any following model words. |
| 3: premature completion | The model guard rejects the run-12 completion phrases until setup ends. The first-update playback regression now exercises v2 too: it says only that its software update finished, never "All set!". |
| 4: interrupted first ask and fixed-line guards | The run-11 first-ask regression covers dropped and cut playback after person words; the full current ask is reoffered within its existing cap. Runs 21/22 exercise trusted own asks passing the reply guards. |
| 5: optional face/name-only close | **Deliberately not carried.** The owner's 28 November required-face rule, reaffirmed by the first builder on 1 December, has no name-only close or timed escape. Required-face tests retain durable gallery receipt, Voice checkpoint, whole success playback, current person, original imported anchors, privacy and absence fences. The optional name is independent. |
| 6: stale face-save acknowledgement | #9013 never uses the optional model-save acknowledgement cache. Its receipt-bound success playback finishes before advancing. Runs 21/22 verify that the next fixed ask cannot become a stale acknowledgement. Legacy model face saves stay refused during required-face setup. |
| 7: Call Lamp unavailable after dropped prompts | The run-22 retry regression sends six unsaid prompts without completing a window. Cut/gapped/unsaid prompts return their reservation; the three-minute opportunity survives restart. Timeout, clock uncertainty (including a fresh zero clock) and missing source end incomplete, never successful or `not_available`. The existing three completed-miss limit and single accepted product call remain. |
| 8: misheard blue try | Run 17's lines route to bounded blue light calls, still under original person/walk/tool authority. Negative, quoted and translated non-command forms are excluded. A model's tool name is not completion. |
| 9: make completed before a cut; refused examples | At the native original-make return boundary, a still-current request can capture the exact installed, ready package and original face/walk/generation. A later speech cut preserves that receipt; a result first observed after cancellation remains unproved. Current matched refusal metadata selects only the fallback example without completing the step or spending its failure budget. Pending links, approval and queued work are not refusal. |
| 10: owner-selected lines | The opener says Wi-Fi is already done; touch explains tap and touch; the closing thanks the person, names the Store, invites frequent conversation and wishes fun. Fixed-line and five-language tests cover these texts. |

The make receipt is captured after the native maker returns and after the exact
producer-bound package is verified installed, on and dependency-ready, with the
original request still current. It is not inferred from `on: true` alone or from
the time a make began. If cancellation happens before that observation, the
worker cannot prove the ordering and accepts no receipt, even if an earlier
installation might have succeeded. Publishing a captured receipt rechecks the
retained original call/package, current desired state, durable walk generation,
enrolled face and installed package. Pause, privacy, person-loss, redo and
changed enrollment keep their existing invalidation fences. The existing
approval and delayed-make paths retain their own authority checks; this receipt
does not authorize new work after cancellation or survive a worker restart.

A refused original make preserves its error and explanation. Its immediate
`next` instruction and later worker note offer only “tell me to stand up every
hour”, replacing the failed water-reminder example. The bounded mailbox metadata
is `{step: make_skill, by: make_skill, example_refused: true, walk_id,
evidence_generation, face_target}`. Only a current matched original make ticket
may post it through the normal evidence validation. It has no `outcome` or
`call_key`: the runner persists `walk_v2_make_refused` and publishes
`StateLines.make_refused` so later fixed reasks use the fallback. A real native
install failure can independently consume the existing failure allowance;
metadata alone cannot. A pending approval, missing link, queued make or success
does not choose the fallback. None of this changes item 5: a name or a model's
legacy face-save answer cannot complete required-face enrollment.

Review corrections keep an `Echo::Held` line held even when it resembles the
blue exercise. Only a stripped result with residual person words may use the walk-specific
echo exemption; it retains the original person and tool checks. Fixed-ask exemptions inspect
worker notes instead of the person's direct typed or spoken line. Notes can still
include earlier raw speech or app context: a `Say exactly this` string carried
there can grant the exemption. Treating every note as trusted remains an open
P3 follow-up; the direct-input fix does not close it.

Face recovery remains person-only. After the current whole fault line,
“okay”, “sure”, “yes” or “alright” can request a fresh attempt using the original
capture proof: its first microphone-read completion must follow the playback
receipt. The coordinator separately proves every original read interval outside
playback and its tail. Cut/unsaid or stale
playback, decline, privacy, face loss and restart cannot supply that receipt.
The receipt stays subject to the current input gates after the second fault has
paused further offers. Face loss, privacy or loss of ring readiness revokes it
in the same poll; restoring those gates cannot revive it. A fresh explicit retry
request remains available under its existing proof and durable-reset checks.
Silence waits with the ring held; the two durable fault-offer ceiling and old
attempt cancellation remain. The first builder confirmed the later 30 November
[13:43](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7270897055)
and [16:20](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7274007721)
person-only rulings supersede the earlier automatic-retry proposal.

The authenticated app forget now uses Eyes' typed erasure writer without a
fresh face or camera grant. Success requires durable v2, canonical v1 and
matching searchable set-aside erasure; failures stay pending/unavailable.
Voice's typed forget keeps its proof rules. External retained copies and opaque
identifying root metadata still need the reviewed operator procedure.
Voice now reconciles the saved setup target against authenticated Eyes
inventory, including anonymous setup and a closed camera, then durably clears
its face-derived owner/names, target, receipt and checkpoint and pauses setup.
The 10-second maintenance cadence and 500 ms socket deadline are separate from
app acknowledgement. A transient marker binds crash recovery to exact setup
versions; storage conflicts stay held. Names, timeouts and old mailbox messages
are never proof. Confirmed redo durably starts a fresh, non-identifying
checkpoint state before accepting a new name; restart cannot resume the old
erasure against that new setup. Each reply process refreshes its own read-only
owner cache. Bound v2 setup needs authenticated exact-target presence and a
matching checkpoint. Unbound older setup, including missing/legacy checkpoints,
uses the legacy list for presence only; it never writes setup or proves erasure.
Face-owner consumers retain name and stable ID together. Cold/conflicting bound
IDs and unknown owner state cannot authorize anonymous attachment fallback;
independent typed-name identity keeps its existing rules. Legacy alias reuse
between polls remains indistinguishable on the unbound path.
Presence runs first on the existing background thread: 500 ms authenticated
or 3 s legacy RPC, then up to two existing auxiliary 3 s list calls and a 10 s
sleep. Socket-only cycle spacing can reach 16.5 s bound or 19 s unbound; disk
stalls are not wall-time bounded. Reply reads use memory only.
Final mailbox validation shares the cleanup lock. Owner-link/rename producers capture the original setup before
work and cannot attach a delayed name to a later target or receipt. Cleanup
preserves rows explicitly bound to another target even when names match;
all unbound identity rows (including earlier aliases and receipt-only rows),
or malformed rows, keep cleanup held. A different current name or anonymous
setup cannot establish that a legacy row belongs to someone else. Pending-marker recovery repeats
attributed cleanup and rejects delayed producers before progress is replaced.
Query failures retry on the maintenance cadence. A scrub, activation or final
acknowledgement failure holds setup until Voice restarts; restart retries
recovery and cannot bypass a persistent storage conflict.
Mailbox lock contention has a 500 ms acquisition budget. A timeout refuses
work; it never appends without the lock. Filesystem open/fsync stalls are
outside that contention budget and stay off the interaction loop.
**Switch-on remains blocked pending this separate correction's
two exact-head privacy reads.** The existing receipt guard stays intact. The operator kit runs on the lamp
and applies temporary `/run` unit drop-ins, removed on restore. A forward
wall-clock jump can end Call Lamp early as `later`; it cannot prove success.

The scoped face erasure does not include the pre-trial unconfirmed-photo
store, independent owner voice print or external trial copies. Those remain
part of the approved broader erasure procedure. Finish a pending v2 erasure
before rollback: the legacy reader does not honour its journal. If legacy
setup writes an owner while a final erased marker is retained, re-enabling v2
holds with an erased-marker setup conflict on every restart. Do not delete the
marker or restore erased identity to bypass it; keep v2 off until that conflict
has an explicitly reviewed recovery procedure.

Validation is per tested head. The [PR EVAL record](https://github.com/autonomous-ai/physical-ai/pull/9013)
provides the exact commands, pass/fail counts, source manifest and current CI
status. Source tests alone do not qualify a lamp run.

The interaction path adds bounded in-memory checks; no model-piece filesystem
read or network wait is added. Target: less than 1 ms host p95 for reply guards
and app playback bookkeeping. The reply benchmark times the closed-step guard
and blue-try predicate together on first use and over 1,000 host debug samples.
It does not time native tool I/O or a slow dependency; those receipt checks stay
on the tool worker, outside per-piece speech checks. Cloud retains its existing
one-second look.
Host checks do not prove acoustic onset, phone rendering, ARM64 timing or face
qualification. Exact commands, results and retained source hashes belong in
the PR's EVAL record after validation. Keep draft/default-off; no merge or train.

[Vietnamese](vi/setup-benchmark-carryover_vi.md)
