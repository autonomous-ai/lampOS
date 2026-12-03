# Missed reminders: holder-run ROW for #9067

This is a proposed product check, not a device result. The lamp holder owns
the slot, approved candidate SHA, installation, private recording and restore.
Third has no lamp. Merge waits for the product owner's yes on this ROW.

## Expected behavior

- An identical repeating request within 60 seconds returns the existing item
  and keeps its first due time. It does not create a second series. A different
  person, text or repeat specification remains a separate request.
- A repeating round missed while the slide is closed, software mute is chosen
  or absence is confirmed is let pass. The next round follows the original
  cadence. Unknown eyes or an unreadable switch never authorize discarding.
- A one-time reminder waits and is said once on return, without an apology.
  Several due together fit one short line, within the documented batch bounds.
  After two hours the line states when each was due, not the delay duration.
- A short timer within ten minutes of its due time is said plainly once;
  elapsed whole minutes may be named. After ten minutes it expires.

## Pinned setup and observation

Record the candidate and baseline SHA, board/build identity, relevant switches,
Schedule store identity/revision and the exact monotonic and wall-clock
boundaries. Use neutral test text, not a person's real tasks. Keep full raw
audio, permitted video, service journals, request/reply records and observer
marks locally under the holder's approved evidence folder, with README and
SHA-256 manifest. GitHub receives counts, timing boundaries and redacted
identities only. Keep both passes and failures; a retry is a new named trial.

Use the production fifteen-minute repeat floor. Do not lower it or change the
lamp clock. The primary run takes roughly 32 minutes:

1. At T0, ask for a reminder every fifteen minutes. Repeat the identical ask
   within twenty seconds. Confirm one stored series, an `already_set` reply
   on the second request and unchanged first due time. Retain heard-line and
   tool-call counts so duplicate capture and duplicate tool calls are distinct.
2. Before T0+13 min, set two one-time reminders due at T0+14 and T0+16 min.
   Set a short timer to expire at T0+16 min. Record the actual accepted due
   times; use those rather than assuming speech/tool latency is zero.
3. Close the slide at T0+13 min, leave it closed for five minutes, then open
   it at T0+18 min while the consenting operator is at the desk. No reminder
   speech should occur while closed. The repeat's T0+15 min round is skipped,
   with no spoken acknowledgement. The pending one-time reminders are said
   once in one short line. The timer is said plainly within its expiry.
4. Keep the lamp available through T0+31 min. The repeat's next round is still
   at its original T0+30 min cadence; opening at T0+18 must not reanchor it.
   Record the due-to-first-audible interval and completion, not merely a tool
   success or generated transcript. Cancel these test items after the run.

Run named variants for software mute and confirmed absence, plus an unknown
presence fixture. Repeat a short timer with more than ten minutes of lateness
and verify silence and expiry. Check an already-due one-time reminder older
than two hours and across midnight using retained neutral fixtures in the
local engine tests; a lamp claim for those cases needs an actually aged
reminder, not a production clock jump. If no such lamp trial ran, mark it
unmeasured rather than extending the device result to it.

## Failure and recovery checks

The local suite exercises a lost skip reply, worker restart, stale revision,
queue pressure followed by return, an older Schedule refusal, and a one-time
item ahead of a repeat. A skip must name the exact series/delivery and fixed
missed boundary; it must never become an Ack or skip a newer returned round.
Clock tests control wall and boot time independently, including corrections
between pages, trust loss, a new series after a backward correction, more than
64 availability cycles, and the actual offer of the next original-cadence round.
Qualified clock segments use at most five seconds between samples and a
500-microsecond-per-second slew bound. They do not qualify arbitrary clock
steps hidden inside or between samples; do not turn that limitation into an
on-lamp clock experiment during this ROW.
The separate missed-round journal must not alter completed-delivery proofs.
Roll out Schedule before Voice: an old Schedule still expires old one-offs.
An old server refusing `skip_repeat` must leave that repeat suppressed and
report the refusal, with unrelated one-time work still able to proceed.

The parent reminder path targets at most 2 ms per poll under slow Schedule
or storage. Measure that local boundary under fault injection. On the lamp,
also record first use, repeat use and due-to-audible latency while the provider
is slow or unavailable. A unit test of the 2 ms path does not measure acoustic
latency, provider wording or the operator's experience.
The child gives delivery its own 250 ms socket budget after background work;
owned offers defer background scans to preserve their renewals. A slow
missed-round scan must not prevent a pending one-time reminder from being
offered. The host fault-injection check measures first offer and warm renewal
separately; those intervals end at the consumer's offer, before audio.

Stop the trial for speech while privacy is closed, a replayed skipped round,
a duplicate series, an incorrect person's reminder, lost one-time work or an
unexpected restart. The holder preserves evidence and restores the approved
baseline. Post each case as PASS, FAIL or UNMEASURED with its denominator,
candidate SHA and evidence manifest hash. No merge or train follows until the
product owner has reviewed the spoken result and said yes.
