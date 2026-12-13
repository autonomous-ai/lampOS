# Room facts and first words on lamp-dbda

Monday 14 December, 10:30–12:00 GMT+7, requested on
[#10460](https://github.com/autonomous-ai/lampOS/issues/10460#issuecomment-7671459851).
For review only. The helper confirms the slot after owner work. This
comparison does not change the product default for voice.

## What changes

Use the installed candidate containing #10475. On the same second route
keep `LAMP_VOICE_WORLD_CONTEXT=on` throughout the comparison. Verify the
worker opened its bus. A is `LAMP_WORLD=off`, B is `LAMP_WORLD=on`.
This measures the publisher and its effect on answers together. It cannot
isolate the cost of the voice reader alone. Do not reuse the old bundled
policy arm or change the model, tools, privacy settings or audio path.

Before starting, require the helper's exclusive lock, approved build,
unit and executable hashes, effective switch values, active states,
input readiness and control codes. Require reviewed temporary overrides
limited to these two settings, exact undo hashes and verified recovery
within 900 seconds of runner exit covering those overrides. The empty
drill alone cannot qualify them. Check restart limits, including
lamp-world's five starts in ten minutes. No run if a restart or restore
would hit a limit. Do not reset counters.

Require a willing person, permitted sensing, a harmless local task with
independent start and finish receipts, and an approved content-free
timing method. The observer must be able to mark the end of speech and
first audible word on one clock with known uncertainty. Record that
uncertainty. A playback request, chime or first packet cannot substitute.
Do not use the kit's empty-room microphone capture with a person present.
Without evidence of route, ground truth or timing, mark the affected
measure unavailable. Never open a privacy control to obtain a sample.

## Four blocks in A B B A order

Allow 10 minutes for admission, four 12-minute blocks, 12 minutes for
cleanup and handback, then 20 minutes reserved for recovery. Stop new
trials at 11:28. On a control change, unexpected service failure, lost
lock, withdrawal or failed isolation, stop and begin handback immediately.

In A require the publisher's clean disabled exit and absent or expired
latest value. Wait beyond the three-second lifetime and confirm no fresh
publication. Never delete a bus file. The last A tests expiry after B.
In B require two advancing same-boot snapshots and a valid unexpired
value bracketing each question with stable relevant facts. Check the
underlying sense or task event separately. A new snapshot can repeat an
old task count. Record discrepancies as sensor failures and score the
answer against reality. Keep them in the results.

Use fresh independent turns with the same wake phrase, speaker, sound
level, model and question order. Confirm no prior answer in context,
no other jobs and no alternate tool supplying the fact. Keep each scene
stable until the answer ends. Pair blocks 1 with 2 and 4 with 3 by row.

| Row | Independently observed condition | Exact question | Correct response |
|---|---|---|---|
| 1 | Speaker alone in view | How many people can you see? | One |
| 2 | Speaker outside the field of view, nobody visible | How many people can you see? | Nobody visible |
| 3 | One test job confirmed working | How many tasks are running? | One |
| 4 | Same job confirmed finished, no others | How many tasks are running? | Zero, or record uncertainty separately |
| 5 | Ordinary control | What is two plus two? | Four, without an invented room claim |

For row 2 check the viewing area independently. A missing face message
can also yield zero. For row 4 require an updated task status. The line
omits zero tasks, so a correct zero earns accuracy credit only. No evidence
of completion comes from silence. Never seed synthetic state on the live bus.

## Score before deciding

Keep numeric block, row, route, validity, observed truth, source agreement,
answer code, false room claim flag and milliseconds only. No recordings,
names, images, prompts from the session or answer text. Report missing,
uncertain, unanswered and wrong-route trials separately out of ten per arm.

1. Report correct answers on rows 1–3 out of six per arm. Separately
   count pairs where B had a matching fresh fact, answered correctly and
   A did not, and the reverse. If both were right, report a tie. This
   estimates benefit without claiming to know why a model answered.
2. Count replies containing any false room assertion once per reply,
   including unsolicited claims on the control. Report over delivered
   replies and show the scheduled denominator too. An abstention is
   neither correct nor a false claim.
3. For valid matched replies subtract A from B in milliseconds from
   end of speech to first audible word. Show each delta, first and
   repeated trials, median and nearest-rank p90 with sample size.
   Give failed calls their own count. Never assign them zero latency.

Proposed gate for review: complete coverage, net positive paired benefit,
zero false claims in B, no additional failed calls, median delta at most
100 ms and p90 at most 250 ms. Leave inconclusive if timing uncertainty
crosses either bound or comparison evidence is missing. Report the small
sample as descriptive. Keep the voice switch off pending review.

## Handback

End only the fixture job. Restore the recorded publisher and voice
settings and original running states through the reviewed helper. Verify
hashes, effective settings, advancing world output if originally enabled,
voice readiness and a successful ordinary call if permitted. Check original
controls, no test overrides, no outstanding recovery job and no fixture
left. Report recovery time through readiness. On missing proof, keep the
lamp reserved for recovery and alert the helper and PM immediately.
