# One camera explanation

#9114, based on `9e264fb4e9`. The product requirement is authorized; **the
owner's approval of these exact words is still required before merge**:

> I use my camera and send pictures to the cloud to notice when you have been sitting a while. Say stop looking any time.

This is information, not a new opt-in. Existing `stop looking` / `start looking
again` behavior and consent storage are unchanged. Cloud processing is named
because Seen sends camera pictures to the server. No retention, local-only,
recognition or deletion promise is added. The canonical line is English; no
unapproved translation or model paraphrase is substituted.

## Lifetime and delivery

Voice owns `camera-disclosure.json` beside onboarding progress (in the product,
`/var/lib/lampOS/voice/onboarding/`). Setup and quiet upgrade share this one
lifetime record. It is not a `Progress` field, step, skill field or consent.

The existing bounded storage worker creates the private record with
`create_new`, writes it, syncs the file, then syncs its directory. Only that
operation's matching epoch/revision completion authorizes dispatch. A readable
file alone is insufficient. Any surviving reservation, including a partial or
unknown record, suppresses later attempts. No audio can precede the durable
acknowledgement; after it, a cut, failed binding or silent TTS can lose the
explanation, but cannot schedule another try.

`reserved` does not mean heard. The record keeps source, boot, reservation
time, optional boot/turn binding, and outcome: `reserved`, `bound`, `whole`,
`gapped`, `cut`, or `unsaid`. Whole/gapped require provider completion and
speaker retirement, plus the second route's exact-words receipt. Admission,
preparation and a say ticket's `begun` are not completion. Failed outcome
persistence leaves earlier reserved/bound evidence, whose audible outcome is
unknown. Duplicate or wrong-turn callbacks cannot change a terminal result.

Malformed, future-version, unreadable, oversized, nonregular or dangling-link
records, and an orphan temporary without its primary, fail closed. Optional
disclosure faults do not fail healthy voice or setup's privacy storage. Redo,
mute/reopen, restart, later updates, person forgetting, stop/start looking and
older Voice rewriting progress cannot remove this sibling. The existing full
device reset wipes its containing directory, beginning a new lifetime.

## Integration and gates

No new permission or switch is added. Existing onboarding storage,
`LAMP_SEEN_ACTIVITY=on` and `LAMP_NOTICING_BY_DEFAULT=on` select the product path.
Both effective noticing consents must allow it, including the old-nos migration
rule. This code never writes those permissions.

Setup's hook sits after storage, pause, model and first-update gates, before
selecting/asking the first step. While pending, even a far-face “come closer”
instruction waits. It requires a near face, three seconds without speech and
a free voice slot. The setup owner's first-update marker supplies positive
fresh-provisioning evidence, retained through that service invocation. An
explicit setup command is distinct from an empty legacy progress file.
The initial unknown disclosure observation also holds the first instruction,
so setup cannot overtake the storage result between the two runners' polls.
A known disabled feature or failed optional storage releases that hold.

Upgrade runs outside the walk tick. Positive product setup evidence and an
idle legacy walk or no active walk suffice: a modern done date, walk ID,
completed modern step IDs or installed onboarding skill are not prerequisites.
It requires 15 seconds without speech, fresh **Quiet** room evidence, known
local time outside 22:00–07:00, and a person present. Unknown is never quiet.
It neither creates nor completes a step.

This change does not import #9013's six-step candidate or its start policy.
`9e264fb4e9` retains its existing automatic walk behavior; the separate
`b6c2f2801` configured-lamp start guard is not on this base. When combining
them, keep the setup hook below that guard and upgrade outside it. Never infer
fresh setup from missing progress. Without positive fresh-provisioning evidence,
a configured blank legacy lamp uses quiet upgrade conditions, not setup's
quiet-hours exception. A lost first-update marker can therefore defer the line.

Both routes require live microphone/camera authority, retained input, no
pause/sign-out/care/day hold, no competing input/output, and the second voice
route. That route sends the canonical text to TTS without a model round or
tool calls; a reconnect cannot replay the turn.

The same worker observes consent, presence, room and time every 250 ms while
needed. Evidence is dated **before** slow preparation and expires after 500 ms.
Presence reuses the existing three-second near-face linger and 1.5-second
source freshness; recognition and sole-person checks are unnecessary. Before
each handoff the coordinator renews the bound permit and checks local quiet,
cancellation and privacy. The handoff itself checks expiry, boot/turn identity
and current controller authority. Lost eligibility silently consumes or cuts
the attempt. Cross-process consent changes follow bounded observation freshness;
physical privacy revocation never waits for the worker. A 60-second attempt
deadline bounds slow reservation/TTS preparation. No failure notice substitutes
for the explanation.

## Verification

Tests cover shared lifetime, durable reservation before admission, actual
whole/gapped/cut/unsaid output, binding failure and mismatch, restart/redo and
rollback-style progress rewriting, effective consent, malformed storage, crash
points through sync/rename, stale/negative gates, configured lamps without modern
progress, first-instruction ordering and fault isolation. Host timing tests
measure synchronous poll/eligibility while reserve or preparation is stalled;
the target is p99 below 1 ms. These do not qualify acoustic or lamp hardware
behavior. Exact commands and results belong in the task's implementation report.

## Holder-run ROW, after authorization

The holder records the candidate commit, the owner's approved exact words,
and the initial lifetime-record state before each case. Use separate prepared
fresh and already-configured test lifetimes; do not remove a real lamp's record
to manufacture another attempt. Keep any room audio or pictures local.

1. On the fresh setup lifetime, wait for a nearby person and a free voice slot.
   The canonical line precedes the first camera-dependent setup instruction.
   Record first speech, complete retirement and the resulting outcome.
2. On the configured lifetime without a disclosure record, leave the room
   quiet for 15 seconds during the allowed hours. The same line is said once
   without starting a setup walk. Include a configured lamp whose old progress
   lacks modern step IDs.
3. Restart Voice, reopen the privacy slide, redo setup and toggle stop/start
   looking: none schedules another line. Record the preserved reservation and
   outcome without collecting the person's name.
4. Close the slide or touch Stop during the line. Playback cuts, no replacement
   failure line sounds, and reopening does not replay it. The record says cut
   or unknown; it must not say the whole explanation was heard.
5. On a separate unused lifetime, exercise busy speech, unknown room state,
   quiet hours and stop-looking consent. No line starts until all applicable
   gates permit it. Measure host admission-to-first-PCM and acoustic onset
   separately; local polling measurements do not substitute for either.

Combining this hook with #9013 requires the configured-lamp start guard to
remain ahead of the setup hook, followed by the fresh/explicit/configured ROW
cases on that combined candidate. No ROW pass or owner wording approval is
implied by the source tests.
