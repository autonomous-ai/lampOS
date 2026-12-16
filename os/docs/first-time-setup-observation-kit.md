# First-time setup observation kit (#8638)

This is the observation sheet for the [five-person setup study](https://github.com/autonomous-ai/physical-ai/issues/8638).
The target is **a first good answer in under 10 minutes, with nobody stuck**.
Run five independent first-time setups, fix the worst two observed stalls,
then run five more with new first-time people. Report both rounds separately;
ten attempts do not establish a population success rate.

The [lead arranges the spare lamp, holder, consenting people and window](https://github.com/autonomous-ai/physical-ai/issues/7570#issuecomment-7335817632).
Third owns this sheet, analysis and follow-up fixes. **Get this docs PR read
before round one.** Record the reviewed commit below. This document supplies
no reset, installation, capture or switch-on authorization and changes no
product behavior. No participant results have been collected with this kit.

There is no supplied Mobile kit or scored rubric. Do not report the earlier
plan's unsupported "80 and every MUST" score. Use the explicit outcomes below.
The [configured-lamp walk trial](setup-walk-trial-kit.md) tests a different
entry and requires completed setup; it cannot represent boxed first use.

## Prepare one round

The holder pins the actual approved product build and configuration, the public
app version and the ordinary customer instructions. Keep one build/configuration
through the first five attempts. Do not enable an experimental walk, change
vision behavior, warm up a participant's lamp or coach around a fault to obtain
a passing result. Any necessary change ends that configuration's cohort; retain
its attempts and identify the new cohort explicitly.

Before each attempt the authorized holder preserves prior data privately under
the project's retention rule, follows the approved reset procedure for that
build, and verifies the next person cannot see the prior person's account or
data. Record evidence of the reset and boxed, unpowered state. Do not delete
setup markers by hand, restore another person's profile, or invent a reset
command from this document. Unverified reset or leftover data blocks the attempt;
record that slot as not started. Stop and report any cross-person disclosure.

Use the public app already installed on the participant's phone, as in the
original trial plan. App download/install time is outside this measurement and
must be disclosed. Record signed-in/out state; do not pre-pair or configure the
lamp. Account creation/sign-in, pairing and ordinary setup after box opening
remain inside the clock. Supply only the credentials and printed instructions
a customer would normally have, before the run; keep credentials out of notes.
Record phone/OS, network conditions and any preparation that differs from normal
customer use. Match or disclose these conditions in the follow-up round.

Obtain consent for participation and the specified private observation/journal
retention before starting. Explain how to stop and who holds the records.
Screen, audio or video recording requires its own agreed scope; it is optional,
never silently started by this kit. A recording refusal does not remove a
participant from the study. Observe with the sheet and authorized existing
journals instead. Keep names, credentials, raw journals, quotes and recordings
out of the repository and public comments. Use anonymous case IDs; any identity
mapping stays separately with the lead/holder. A stop/forget request is handled
by the holder under the applicable erasure procedure; retention does not override
that request. Record unavailable evidence as unavailable, without reconstructing
it from memory or retaining disallowed content.

Copy this manifest into the private evidence directory and fill it before the
first participant. A blank required field means the round is not ready.

```text
round_id:                 # A baseline / B after fixes; date and configuration ID
reviewed_kit_commit:
review_links:
lead_arrangement_link:    # lamp, holder, five people, confirmed time window
holder_role / observer_role:
lamp_hostname / board:
approved_build / source_commit / artifact_reference:
installed_binary_hash_manifest:
effective_configuration_reference:
approved_reset_procedure / authorization_reference:
public_app_version / phone_OS_inventory:
network_and_customer_materials_reference:  # no passwords
private_evidence_directory / access_holder:
consent_and_retention_reference:
observation_clock / displayed_resolution:
attempt_cap_seconds: 1200
planned_case_ids:         # A01..A05, then B01..B05; new people in round B
fixed_before_first_attempt_at:
round_B_fix_PRs_and_changed_conditions:    # not applicable for A
```

The 20-minute attempt cap leaves room for consent and a short debrief in the
lead's 20–30-minute appointment. At 10 minutes mark the missed target without
helping or restarting the clock. End at the cap, an earlier participant stop,
or a necessary safety/privacy intervention. Recovery or coaching after the
attempt is a separate activity, not a continuation that can turn it into a pass.

## Observe without teaching

Read the same brief to each participant before opening the box:

> Set up the lamp as you would at home, using the public app and the supplied
> customer instructions. When you think it is ready, ask an ordinary question
> of your choice and decide whether the answer helps. I will observe without
> coaching. You can stop at any time.

Do not demonstrate a wake phrase, point to a button or select a question for
them. A request for help is an observation: record it and say only that the
observer cannot coach during this attempt and they may stop. Any practical help,
including remote actions or another person's hints, is an intervention even if
it seems small. Record its time and effect; the attempt cannot be unassisted.
Necessary safety/privacy help takes priority over the trial.

Start one observer stopwatch when the participant first opens the box, before
removing the lamp or connecting power. Keep it running through waits, retries,
network loss and reboots. Do not subtract waits to meet the target. Use that
same clock for every milestone and observation. If a mark was missed, write
`unknown`; do not replace it with a later app status or a guessed time.

App/device logs retain their original timestamps, boot/session IDs and clock
domains. Record an observed cross-system marker and alignment uncertainty if
joining them; otherwise correlate order only. Never subtract wall-clock,
device-monotonic and stopwatch values as if they shared an origin. A device
reboot creates a new boot record, not a restarted participant clock.

"First good answer" means a complete, audible response to the participant's
ordinary question after they believe setup is ready, which they confirm addressed
the question without a material error. A greeting, setup acknowledgement, name
readback, app "done" state, or first audio byte alone is not this endpoint.
Mark answer end on the stopwatch. Ask for the participant's judgement in the
debrief; do not prompt during the interaction. Record their judgement and the
observer's separately. If either identifies a material error, or correctness
cannot be established, record it as incorrect/unknown rather than a good answer.
Keep the question, answer evidence and reason privately. If they naturally try
again, retain the earlier failed answer and time the first later good answer.

## Copy one sheet per planned case

Fill the header before opening the box. Use `unknown` or `not applicable` with
a reason instead of an ambiguous empty cell. Preserve the original sheet and
append corrections with time and reason.

```text
case_id / round_id:
participant_first_time: yes / no / unknown
participation_and_private_notes_consent_reference:
optional_recording_scope: none / explicitly agreed scope and reference
lamp_build_and_configuration_match_manifest: yes / no / unknown
reset_and_prior_data_isolation_evidence:
boxed_unpowered_before_start: yes / no / unknown
phone_OS / public_app_version / initial_account_state:
normal_customer_materials_available:
observer_clock / resolution / timing_uncertainty:
planned_slot_status: started / not_started (reason)
start_and_end_wall_times:  # scheduling context only, not elapsed subtraction
```

| Milestone | Observer elapsed seconds | What was actually seen/heard; evidence reference |
| --- | --- | --- |
| Box first opened (start) | 0 | |
| Power connected | | |
| First visible/audible feedback | | |
| Wi-Fi join attempted | | |
| Wi-Fi joined, if observable | | |
| App pairing completed, if observable | | |
| App says setup complete | | |
| Lamp says setup complete, if it does | | |
| Participant's first ordinary question ends | | |
| First response begins / ends | | Record both, even if incorrect |
| First good answer ends, if established | | |
| Ten-minute boundary, if reached | 600 | No clock reset or coaching |
| Attempt ends | | Good answer / stop / cap / intervention / other |

Add rows for earlier sign-in, repeated joins, pairing retries and later questions;
do not overwrite the first milestone. App and lamp completion are distinct.

| Event ID | Start–end elapsed seconds | Kind and observed behavior | Person's reaction / help / recovery | Evidence and uncertainty |
| --- | --- | --- | --- | --- |
| | | Wait over 10 s / retry / backtrack / error / help request / intervention / other | | |

Record every continuous wait **over 10 seconds**, including ordinary provisioning
waits, and every retry, backtrack, error and intervention regardless of length.
Distinguish time spent actively doing a step from waiting for feedback. For an
unfinished wait, record the observed start, stop boundary and `still_waiting`;
its duration is a lower bound, not an invented completion time. Keep overlapping
events, but count the union of their intervals when totaling waiting time.
Observe misleading readiness, speech over the person, unexplained silence,
repeated prompts and unnatural movement, as well as helpful feedback. Do not
infer a cause from appearance alone.

After the attempt, ask: "What were you waiting for?", "Where did you feel stuck?",
"Did the answer help?" and "What felt natural or awkward?" Keep consented exact
words privately and separate them from the observer's interpretation.

```text
attempt_outcome: good_answer / no_good_answer / stopped / cap / interrupted / unknown
first_good_answer_elapsed_seconds_or_unknown:
elapsed_uncertainty_or_interval:
participant_answer_judgement / observer_answer_judgement / private_reason_ref:
practical_help_given: no / yes (event IDs) / unknown
stuck: no / yes (event IDs) / unknown
function_and_no_harm: pass / fail / unknown (evidence, not an assumption)
natural_behavior: observed examples / awkward examples / unknown
primary_result: pass / not_demonstrated (reason)
private_journal_refs_and_boot_ids:
app_observation_refs / optional_recording_refs:
missing_evidence_and_retention_or_erasure_disposition:
debrief_notes_reference:
observer_signoff_role_and_time:
```

## Decide and report consistently

A **pass** needs verified first-time/boxed conditions, a supported good-answer
endpoint strictly below **600 seconds**, no practical help, `stuck=no` and no
observed harm. If timestamp uncertainty straddles 600 seconds, the
under-10-minute result is not demonstrated: the interval's upper bound must be
strictly below 600. Exactly 600 seconds does not pass.
If the good answer is at 599 seconds, confirmed only in a later debrief, use the
observed answer-end time, not the debrief time. Unknown evidence cannot be a pass.

For this sheet, `stuck=yes` means the person could not continue a step without
outside help, abandoned the attempt because of that step, or reached the cap
without progressing past it.
Record self-recovered stalls and requests for help even if the person eventually
finishes unassisted. Report them separately; a passing time must not hide them.
Function/no-harm includes observed setup completion, correct usable response,
expected stop/privacy behavior when actually exercised, and absence of observed
cross-person exposure or unsafe behavior. Mark unexercised checks as unverified;
do not claim a privacy or hardware qualification from quiet observation alone.

Report planned slots, started attempts and not-started reasons separately.
The primary rate is **passes / all started attempts**, including assisted,
stopped, incomplete and unknown attempts. A no-show is not a tested product
failure, but cannot count toward five attempts. Add a new identified slot for
a replacement without deleting the original. Preserve any post-start protocol
deviation in the started denominator and label it; a repeat by that person is
no longer a first-time attempt. Five completed sheets are not sufficient if
they represent fewer than five independent first-time people.

Report completion counts, each observed elapsed time, and min/median/max only
for the explicitly named subset with known good-answer times. Do not assign
zero to failures or fabricate a completion duration at the cap. Provide missing,
assisted, stopped and capped counts beside timing summaries. With five people
per round, do not advertise p95 or a statistically established improvement.

Rank stalls by (1) number of attempts they block or require assistance in,
(2) number of people affected, then (3) observed waiting time. Preserve ties,
uncertain causes and the event IDs behind the ranking. Review the worst two
with First, link each to a separate fix PR, and keep all misses' journals.
An apparent cause is a hypothesis until traced to evidence. If fewer than two
distinct stalls are supported, report that rather than inventing a second fix.

Round B uses five additional first-time people after the reviewed fixes, with
its own pinned manifest. Show A and B separately, disclose changed build/app/
network/phone conditions and compare the same boundaries. Ten attempts with
reused participants, dry runs or hidden assistance do not satisfy #8638.
Round A's failures remain in its results; fixes do not relabel them as passes.
Claim the target met only when all five independent round-B attempts pass the
rule above. An incomplete cohort or remaining round-B miss means the target
is not yet demonstrated, even if a completion-only median is below 10 minutes.

The public result contains aggregates and redacted failure descriptions only.
The holder supplies the actual lamp/build and safe journal excerpts required
by the [ROW protocol](joining.md#trains-reads-and-promotes-the-first-builder-and-the-lead-3-and-4-november-2026).
Never post credentials, identities, raw transcripts or private media to make a
ROW complete. If the needed excerpt cannot be shared safely, resolve that with
the lead; do not fabricate one. A report with missing function/quality evidence
must not say PASS.

```text
ROW #8638 <actual reviewed source> on <actual lamp hostname> build <actual build>: <actual verdict/count>
Round A: planned / started / passes; stopped / capped / assisted / unknown / not-started
Round B: planned / started / passes; stopped / capped / assisted / unknown / not-started
Timing: each supported answer-end time; named subset for min/median/max
Function/no-harm: actual checks, observations and unverified boundaries
Quality: unassisted success rate; every miss's private journal reference;
         redacted wait/backtrack/miss table and natural/awkward examples
Worst two stalls: evidence IDs, fix PRs, before/after outcomes, confounders
Evidence: kit/manifests, permitted redacted journal excerpts, retention location/holder
```

This block is a template, not a ROW. Copy it only with actual results, including
the fenced redacted journal excerpts the ROW protocol requires.

## Desk rehearsal before people arrive

The observer and holder rehearse filling the sheet using invented timelines;
label them **synthetic**, store them separately and never count them as attempts.
Check at least: a good answer at 599 s; one at 600 s; an answered question after
help; a stop before an answer; a missed timestamp; overlapping waits; a reboot
with two log clocks; and a cancelled slot replaced by a new slot. Confirm both
can apply the same pass rule and denominator, and can find the private evidence.
Resolve disagreements in this reviewed kit before round one; append later
corrections visibly and preserve the original rules and sheets.

Document link checks and a desk rehearsal establish that this kit is usable as
an observation form. They do not establish product setup success, recognition
quality, privacy closure, physical latency or a completed human trial.
