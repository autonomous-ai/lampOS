# End-of-turn detection

Status: an opt-in pilot candidate, not a default, and never run on a Lamp.
Main owns activation, device measurement and every physical cohort. This branch
(`lamp-a2-pilot`, based on `lamp-v2-chat` `892ec0a1`) carries only the
conservative `--endpoint smart-turn` path. The pilot package, its manifest,
stress evidence and acceptance/rollback rule are in
[endpoint-pilot.md](endpoint-pilot.md).

Not on this branch:

- **The early end of input** (`--endpoint smart-turn-early`, MAIN-052) stays on
  `lamp-a2-continuation`. It was parked after Main's strict continuation probe
  failed with `BarrierTimeout`
  ([result](verification/strict-continuation-20261011/README.md)) and stays
  off. The later single `kept-start` successes do not qualify an early end.
- **The evaluation crate** (`lamp-endpoint-eval`: probe, replay, cohorts,
  profiling) also stays on `lamp-a2-continuation`. The numbers below were
  produced with it.

## On the lamp, 2026-10-14

Tried once on lamp-4ace with `--endpoint smart-turn` beside
`--end-silence-ms 600` (the quick profile: a verdict of "finished" ends
the turn at 400 ms, one of "clearly unfinished" holds it to 1.5 s, and
anything else is the 600 ms window).

- **It decided nothing.** Thirteen pauses in two played tests, thirteen
  decisions on the silence window: eleven because the verdict had not
  come when the window closed, two because the worker was still busy
  with the pause before. The lamp behaved as it does without it.
- **Why: the model is too slow where it ran.** The worker's own check
  (`lamp-turn-end --check-model`), on the lamp: 383 ms a verdict on the
  two fast cores (Cortex-A76, cpu6 and cpu7), 1,292 ms on the six slow
  ones (Cortex-A55). The worker is not pinned, runs at nice 10, and over
  the two tests used about 2.5 s of processor time for each request.
- **Even pinned to the fast cores it could not answer sooner as built:**
  the pause is put to it after 200 ms and its verdict would come 383 ms
  later, 17 ms before the window it is meant to beat. It could still hold
  a clearly unfinished turn open.

So it is off again. For it to make the lamp quicker, a verdict has to
take well under 100 ms on this board: a smaller or quantised model, a
faster runtime, or asking earlier than the pause.

The same day the second builder built the fast model: `lamp-turn-end
--fast`, the pinned model made 8-bit in memory and run by ONNX Runtime on
two threads on the fast cores. On the Linux ARM64 VM a verdict takes 30 ms
against 87 ms, with 3 of 1,167 held-out verdicts on the other side of 0.5;
about 130 ms on the lamp by the exact model's ratio, not measured there.
What was tried, the measurements, the cost of the native library and the
commands to run on the lamp are in [endpoint-pilot.md](endpoint-pilot.md),
"The fast model". Asking at 100 ms in place of 200 ms is measured there
too.

## Summary

- **Separate inference process.** The pinned Smart Turn v3.2 model runs only in
  `lamp-turn-end`. The interaction core links `lamp-turn-end-wire`, which
  has no model runtime. `lamp-voice` gains no third-party crate.
- **Unchanged behaviour without a usable model.** A missing executable or
  model, loading, a crash, a hang, a malformed answer or a busy worker leaves
  every pause on the existing 1,200 ms silence window. A test shows that the
  fallback ends every turn on exactly the block the baseline does.
- **Resumed speech keeps the turn.** Any speech-scored block ends a pause and
  makes its verdict obsolete. The utterance continues with its opening and
  resumed audio retained, and a late verdict can never end a later turn.
- **The parity profile** ends a confident complete verdict at 1,000 ms of
  pause, holds a clearly unfinished one to 1,500 ms and otherwise keeps
  1,200 ms. On 1,167 fresh held-out human clips (digital replay):
  - 77% of finished turns end 200 ms earlier;
  - it adds 6 cutoffs (0.5% of clips), none in 300 short-form English clips;
  - 3 finished turns wait 1,500 ms instead of 1,200 ms.
- **The gain is small.** At most 200 ms of the endpoint wait is removed. Main's
  runs measured 1.1–1.6 s from the local endpoint to the first ALSA write, in
  addition to the 1.2 s wait.
- **Audio-only endpointing cannot give 200–400 ms decisions without cutting
  people off.** At 400 ms, held-out cutoffs rise from 13 to 351.

## Architecture

| Crate | Linked by | Content |
| --- | --- | --- |
| `lamp-turn-end-wire` | `lamp-voice` (core) | Request and verdict types, the `Classifier` trait, the bounded frame format, the worker's serving loop, and the core-side supervisor `ProcessClassifier`. Depends only on `lamp-ipc`. |
| `lamp-turn-end` | the worker; lamp-eyes uses its ONNX Runtime pin and check for `--mouth-runtime` (#720) | Whisper features, pinned model loading with tract, the fast model (8-bit, ONNX Runtime loaded at run time with `--fast`), the installation self-check, `bench` and `agree`, and the `lamp-turn-end` binary. |

### Process boundary

- **Transport.** The worker's stdin and stdout are pipes carrying
  length-prefixed little-endian frames. Every frame kind has an exact size or
  an explicit bound, checked before allocation.
  - A request holds at most the last 8 s of 16 kHz PCM (256 KB).
  - An answer body is at most 523 bytes.
  - Stderr is inherited for diagnostics; the protocol never depends on it.
- **One request at a time.** `submit` refuses a second request as `Busy`.
  - Each request carries the caller's token (utterance, generation, check)
    and a request number.
  - Each worker process has an incarnation number.
  - An answer that does not match the outstanding request is a protocol
    fault.
- **Nothing waits on the caller's thread.** `submit`, `poll`, `availability`
  and `cancel` take one short lock. A writer thread copies the request into
  the pipe, a reader thread validates answers, and a supervisor thread owns
  the child process.
- **Privacy and cancellation.**
  - `cancel` drops queued audio and any unread answer. `close` does the same
    for an answer already on its way. No outcome is delivered after either.
  - The worker writes no files, and on Linux it cannot write a core file.
  - It zeroes its request and feature-extraction buffers after every answer.
    Freed allocations and the inference runtime's internal memory are not
    scrubbed.
- **Lifetime.**
  - On Linux the worker is killed if the core exits first
    (`PR_SET_PDEATHSIG`, after checking the parent PID).
  - Closing the client closes the worker's input and allows a 300 ms grace
    period. The supervisor thread then kills the worker and reaps it.
  - Runtime teardown waits within the shared shutdown bound (at least
    500 ms) for a confirmed reap. Without one, cleanup fails, so no later
    service cycle can start beside the old worker.
  - Losing the worker while running only means the silence fallback.
- **Identity.** `WorkerCommand` pins the model SHA256 the worker must report in
  `Ready`. The core refuses any other identity before sending a request.
- **Resource bounds (Linux).** Before it reads the model, the worker:
  - sets its core file limit to 0;
  - caps its address space at 256 MiB, 2.2 times the measured peak;
  - lowers its priority by 10 niceness steps.

  It never raises a limit the service manager already set lower. An
  allocation beyond the cap aborts the worker, which the core handles like
  any other worker failure.

### Failure handling

| Condition | Effect | Test |
| --- | --- | --- |
| Worker executable missing | The launch error becomes `Failed`; every pause uses the baseline window | `missing_executable_fails_at_once` |
| Worker startup held before `Ready` | `spawn` returns while the worker remains `Loading`; the caller does not wait for readiness | `spawn_returns_while_worker_startup_is_held` |
| Model missing, truncated, same-size corrupt or a different file | The worker refuses it before the ONNX parser sees it; `Failed`, never restarted | `worker_process_refuses_missing_or_wrong_models_without_blocking`, `worker_process_refuses_truncated_and_corrupt_models_once` (real binary), `missing_model_session_ends_on_the_unchanged_silence_fallback` (full session) |
| Not ready within 10 s, or a crash or protocol violation before ready | `Failed`, never restarted | `startup_failures_are_final` |
| `Ready` reports a model other than the command's pinned SHA256 | `Failed` before any request is sent; never restarted | `a_worker_reporting_another_model_is_refused_before_any_request` |
| Crash, malformed or unexpected answer, or inference error while serving | Killed if needed and reaped; the outstanding request returns an error to its own token; a replacement starts after a 1 s backoff, at most twice | `serving_failures_are_replaced_within_budget`, `protocol_violations_are_replaced`, `a_worker_failure_falls_back_through_recovery_and_then_resumes` (full session) |
| No answer within 2 s | Treated as hung: killed, reaped and replaced within the same budget. The detector has already fallen back after 500 ms | `hung_worker_never_delays_capture_endpoint_or_session_end` (full session) |
| Close during inference | The core returns at once; the worker is killed after the grace period | `close_during_inference_never_waits` |
| Cancel with an answer in flight | The answer is discarded; the slot frees when it arrives | `cancelled_answers_are_never_delivered` |
| Close with an answer on its way | Nothing is delivered after close; the answer counts as discarded or lost | `no_outcome_is_delivered_after_close_even_for_an_answer_on_its_way` |
| Worker exit not confirmed by a native wait, or not within the teardown bound (1.5 s, #6406) | No replacement starts; runtime cleanup fails, so a physical mute is not restartable | `unconfirmed_endpoint_exit_fails_mute_cleanup_and_never_reopens_service`, with the control `confirmed_endpoint_exit_keeps_the_restartable_mute` |
| Worker exit confirmed late on a requested stop (killed after its grace, then reaped, inside the 1.5 s bound) | A clean stop: the cleanup succeeds, the restart guard and the mute go back as for any clean stop. The bound was 500 ms until #6406; a slow kill, reap and last read under load overran it on lamp-52e6 and the restart exited failed. With a ring restart still starting (3 s) and the workers' shared grace (300 ms), a stop's bounded waits sum to 4.8 s, inside the unit's 5 s `TimeoutStopSec` (`every_bounded_step_of_a_stop_stays_inside_the_units_stop_timeout`) | `a_late_but_confirmed_endpoint_exit_is_a_clean_requested_stop` |
| Long idle | The worker stays ready with the same process; only a request in flight is timed | `an_idle_worker_stays_ready_across_a_long_quiet`, `worker_process_stays_ready_and_bounded_across_idle_and_repeated_checks` |

The process tests (`crates/turn-end-wire/tests/process.rs`) re-execute their
own binary as a scripted worker, using real child processes and pipes when a
worker starts. The missing-executable case checks the launch failure,
unavailable submissions and zero spawned workers without a 20 ms stopwatch.
Its companion holds a worker before `Ready` and requires both worker-entry
and spawn-return events before releasing startup. Success also requires
readiness, confirmed teardown and a successful scenario-child exit. The
parent owns the scenario's process group and private scratch directory;
long watchdogs diagnose a stuck fixture rather than measure physical latency.

The real-worker missing/wrong-model fixture keeps its failure, unavailable
submission and confirmed-reaping assertions without a 100 ms stopwatch.
`parity::spawn_returns_while_model_open_is_held` holds the real model open on
a private FIFO until spawn has returned in Loading and submission is refused.
Only then does a nonblocking writer rendezvous with the actual reader and
release it to reject the FIFO's size. Success requires no Ready, no kill,
confirmed worker reaping, completion witnesses and native scenario-child exit
zero. The scenario owns its process group for failure cleanup. Its five-second
diagnostic watchdog precedes the unchanged ten-second startup deadline;
neither this ordering fixture nor its watchdog measures physical latency.
No model asset is needed, and product timing limits are unchanged.

The six in-process classifier scenarios explicitly use the stepped peer
clock described in [Voice fixtures](voice-test-fixtures.md), including
resumed speech, delayed verdicts, recovery and answer ordering. Their original
endpoint and audio assertions remain; real process-classifier cases keep
their host clocks. Scenario timestamps do not measure lamp or host latency.

The finite real-worker ordering fixture explicitly selects a test-only
100,000 us privacy allowance and a 12-second real conversation watchdog for
missing-model, hung-worker, loading-worker and duplex missing-model cases
(also the existing ignored real-model provenance case). The allowance is
capped at the existing IPC ceiling. The six stepped cases and all three
mute/cleanup scenarios keep the default 50,000 us gate. Normal builds,
source/channel freshness, reopening and actual classifier deadlines are
unchanged. A host-clock guard runs before real child construction. No Ready
barrier hides the intentionally missing or still-loading worker. Privacy
producer diagnostics remain distinct from unmeasured coordinator consumption
age; these fixtures do not qualify the lamp's real privacy margin.
The synthetic capture source retains its scheduled 10 ms acquisition times
when a delivery thread is delayed. Fresh transport envelopes do not refresh
old audio; controlled-delay tests retain the 100 ms source-age refusal.

Endpoint authority never depends on trace metadata. Decisions come only from
detector state and the client's in-memory availability; the trace events below
are records written afterwards.

## Decision policy (`crates/voice/src/activity.rs`)

`TurnDetector::v1_baseline().with_confirmation(classifier, ConfirmPolicy::default())`

1. **Pauses.** A pause is a run of consecutive blocks scoring below 0.35,
   counted exactly as the baseline counts its 1,200 ms window. Any
   speech-scored block, including a breath or a click, ends the pause and makes
   its verdict obsolete.
2. **One request per pause.** After 200 ms of pause the detector submits the
   utterance's latest 8 s: pre-roll, opening and any resumed speech, in order.
   A busy slot is retried each block. The request always ends 200 ms into the
   pause, because the model's verdict drifts as trailing silence grows.
3. **Three bands** (defaults in parentheses):
   - complete (probability ≥ 0.9): the turn ends at 1,000 ms of pause, or on
     the verdict's arrival if later (`model_complete`);
   - clearly unfinished (< 0.01): held until 1,500 ms (`model_incomplete`);
   - anything between: ends at 1,200 ms (`model_uncertain`).
4. **No usable verdict** (missing, loading, failed, recovering, closed, busy,
   error, or no answer within 500 ms): ends at 1,200 ms (`silence_fallback`,
   with the reason).
5. **Invalidation.** These make pending verdicts obsolete and cancel the
   client's queued audio:
   - a new utterance;
   - `clear_prospective` or `reset`;
   - a capture fault;
   - a speech-scored block.

`ConfirmPolicy::responsive()` ends a complete verdict at 400 ms. It exists for
evaluation only and is not reachable from any command line.

Each `Activity::End` records an `EndpointDecision`:

- `basis`, `silence_ms`, `probability` and `fallback`;
- `verdict`: the worker incarnation and request number, the pause length at
  submission and on arrival, and the snapshot, delivery, features, inference,
  return and round-trip costs.

## Coordinator integration

- `--endpoint smart-turn` requires `--turn-taking v1-baseline`. `silence` stays
  the default; without the flag no worker is started.
- The worker and model are found beside the `lamp-voice` executable
  (`lamp-turn-end`, `smart-turn-v3.2-gpu.onnx`).
- The client starts at the beginning of `spawn_rig`, so loading overlaps the
  other workers' startup.
- Two switches for the night's A/B on lamp-4ace (22 Oct, `switches.md`),
  read as the policy is built (`coordinator/endpoint.rs`), each today's
  value unset or `off`, and said once and ignored out of its range:
  `LAMP_ENDPOINT_UNFINISHED_BELOW` (0.01 to 0.6) is the bar under which a
  verdict holds the line to the 1.5 s unfinished window
  (`incomplete_probability`, 0.01 without it), and `LAMP_ENDPOINT_UNSURE_MS`
  (600 to 1500 ms, in 10 ms steps) the silence an uncertain verdict waits
  (`uncertain_blocks`, never less than the silence window; the window
  without it). A confident verdict still ends at the commit. The
  `endpoint_policy` trace records both (`uncertain_blocks` only when set).
  Why: in the baseline round that night, of 110 Ends 36 were uncertain at
  the 600 ms window, 17 of them at p 0.2 or under, and 1 unfinished,
  while lines split at natural pauses of 0.6 to 1.4 s.
- Traces:
  - `endpoint_policy`: the policy, worker command and model hash;
  - `endpoint_worker`: each availability change, with the worker report;
  - `local_endpoint.endpoint`: the decision and its verdict provenance;
    `includes_silence_wait_ms` is the actual pause; `short_asks` on a
    line under the commit's floor sent to the model all the same, one a
    pause
    (`LAMP_ENDPOINT_SHORT_VERDICT`, `endpoint-pilot.md`); `speech_ms`, the
    line's speech as the confirmation counted it at the decision, what the
    commit's floor (`least_speech_blocks`) was held against (with
    `LAMP_ENDPOINT_LEAST_SPEECH_MS` the floor is lower and the line's start
    counts toward it, `endpoint-pilot.md`); and
    `rechecked_from`, the first verdict's probability, when an uncertain
    verdict asked again came back complete and ended the line
    (`ConfirmPolicy::recheck_uncertain`: off, with no switch, for the
    replay's `recheck` profile; `endpoint-pilot.md`, "The replay");
  - `endpoint_worker_final`: counters and the complete teardown result. Its
    top-level `reaped: false` can mean the supervisor is still waiting for the
    reader, even after a native wait confirmed the child's exit.
  - Both worker reports include current-incarnation teardown receipts:
    `kill_requested_after_us`, `native_exit_after_us`, `native_reaped`, and
    `reader_finished_after_us`. Durations are microseconds from the same spawn
    attempt (before launching the process), not wall-clock timestamps. These
    four fields reset when a replacement starts; `worker` identifies the
    incarnation. Null means that receipt has not been observed; older records
    omit these keys entirely. A kill request does not prove signal delivery.
    The legacy status-query-error path requests a kill without incrementing
    lifetime `kills`, so that counter and the kill receipt can differ.
    `native_reaped: false` means the native
    wait returned an error, not that the process is known to be alive.
  - The native wait receipt is published before the reader drain. Thus
    `native_reaped: true` with no reader receipt distinguishes confirmed exit
    from pending reader completion. Reader completion includes protocol/error
    returns and is not necessarily stdout EOF. Subtract the kill receipt from
    the native-exit receipt to measure the observed kill-to-wait tail; when
    reader completion follows it, their difference measures that later tail.
    These include thread scheduling and do not identify kernel causes.
    Existing `last_exit` remains published after drain; null there alone
    cannot identify an unreaped child. Receipt collection changes no timeout,
    privacy decision, or teardown success criterion. Lamp measurements are
    still required before choosing a different bound.

## A thinking pause joined (`LAMP_ENDPOINT_PAUSE_JOIN`, #4449)

At a thinking pause Smart Turn often scores 0.92 to 0.99, so the 400 ms
commit ends a line the person has not finished ("I need a gift for my
sister." scores 0.98) and its first half is answered before they go on.
On the desk-kit-2 replay (below) 8 of the 16 pause and long lines came
whole.

`LAMP_ENDPOINT_PAUSE_JOIN=on`, off by default, the second route only and
only with `LAMP_JOIN_CUT_WORDS=on` (`crate::pause_join::from_environment`):

- **The grace.** A line ended by a confident verdict (`model_complete`)
  keeps its answer back until `GRACE` (1.5 s) after its speech ended (the
  block that ended it less the quiet the decision waited). The coordinator
  queues `ProviderInput::PauseJoin { kept_ms }` before the line's `End`
  (`pause_join_note`), and records a `pause_join` trace. In the second
  worker the answer's first sound, its wait sound, its words and **any
  tool call of its chat** wait for the rest of the grace
  (`Shared::kept_for_the_pause`), decided once for the request. Its chat
  and speech go on meanwhile. The listening cue and the ring are not
  touched.
- **Speech in the grace.** Speech set off up to 1.4 s after the line's
  speech ended (the grace less `DECIDE_REACH_US`, 100 ms, for the Start to
  reach the worker), the line's answer still unheard, is heard as any
  sound while an answer waits (`LAMP_WAIT_KEEPS_ANSWER`,
  `LAMP_MOTION_KEEPS_ANSWER`): the body's own motors and a cough that ends
  or goes quiet are let go, and the kept answer goes on. It is decided by
  the grace's decision point (`pause_join::decide_by`, the line's speech
  end plus 1.4 s) or the wait's own 1 s, whichever comes first
  (`coordinator::in_the_grace`): quiet for 300 ms by then, it is let go;
  still talking, it takes the turn (a `pause_join_taken` trace). It then
  cuts the first line short before any of its answer was heard, so
  `LAMP_JOIN_CUT_WORDS` asks the two as one line when one person said both
  (its own same-person guards, and #9070's dictation rule below),
  drops the first chat, and takes its unplayed answer out of the thread.
  The first piece's answer never plays and its calls never run.
  A sound set off late in the grace (after about 1.1 s) cannot show 300 ms
  of quiet by the decision point, so a cough there takes the turn: the
  first line is then answered in the empty line's place, by a new chat,
  about 1.6 to 1.8 s later than its kept answer would have played. This is
  accepted, not fixed: deciding later would pass the worker's hold, which
  the coordinator cannot lengthen (Seventh's P3 on #4916), so the lamp
  check counts these late coughs.
- **Another person in the grace.** Not joined, the first line is still
  answered: the second line is asked with a note giving the first line's
  words, to be answered first (`pause_join::EARLIER_LINE`), so the asker
  still comes first, in the same answer with no extra chat round (Sixth's
  P2 on #4916). A bare name is not told so. The second line's memory scope
  is then narrowed to the room's for its whole answer
  (`ScopeLease::narrow_to_room`, Seventh's P2 on #4916): the first words
  may be a guest's, so their "remember…" is never kept as the second
  line's person's, and a chat begun early on the second line is dropped.
  The first words stay with the second line's in flight, apart, never
  joined (`Carried::earlier`), so a line that cuts the second short in
  turn, joined or not, or a held line answering it, still tells them
  first, while at most 20 s old (`CHAIN_MOST_FOR`) (Seventh's P3).
- **No speech in the grace.** The answer plays as before, no sooner than
  the grace's end. Speech after the grace is a new turn.
- **A line said in three pieces (#9070).** On lamp-c0a4 on 30 Nov "Hey
  Lamp, make a skill: / when I say desk check / say all good here" came
  with two pauses of about 1 s, each closed by a confident verdict (p 0.95
  and 0.91). Off, the 0.56 s tail, set off about 1 s after the second
  piece's speech ended, waited its 1 s for the unheard answer
  (`LAMP_WAIT_KEEPS_ANSWER`), went quiet and was let go as `policy`; the
  lamp asked what desk check should do. With the switch the tail is still
  talking at the grace's decision point, takes the turn and cuts the
  second piece, and the chain asks the three as one line carrying "make a
  skill" with `make_skill` offered. That line has three sentences, so
  `LAMP_MAKE_SKILL_ASKED`'s one-sentence rule does not force the call:
  the model decides with all the words. A pause past the grace still
  splits and its short tail is let go either way; the recovery is the
  lamp's own follow-up question, whose answer is let in (the answer has
  sounded, so the wait rule no longer holds a sound). Tests:
  `coordinator::tests::turn_taking` and `second_provider::tests::pause_join`.
- **A dictation said in the dark (#9070).** On lamp-06c1 on 1 Dec, Mac-played
  with no face in view, the same three pieces came 1252 ms and 2938 ms
  apart (each piece's end to the next one's start) and were each asked
  alone. Two causes. The product runs `LAMP_SIMPLE_CALL=on`, which sets the
  join of cut words aside, so nothing joined them; and the join's own
  verdict (`Heeding::same_speaker`) would have refused them anyway: each
  piece was too short for a voice print, no face was seen, and with no face
  its "no second person" sign needs a quiet room, while this room was
  unknown. With this switch on (the product owner's yes of 1 Dec):
  - **Under `LAMP_SIMPLE_CALL`** `serve` installs the join
    (`worker::joins_cut_words`) and the join's own reading of the voice
    (`LAMP_JOIN_SAME_VOICE`, `worker::join_reads_the_voice`; in the
    product's private room a voice check for the join alone, as before 27
    Nov). The join then joins only inside the owner's bounds
    (`Heeding::joined_at_a_cut`): the chain's first piece said "Hey Lamp"
    (lamp-name's own hearing at its start, the line let out; never a tap or
    words alone, `Attention::hey_lamp_at_the_start`), and each later piece
    joined to it carries that (`Heeding::called_chain`); no other voice or
    two faces were seen speaking in the conversation; neither piece was
    judged in a busy room; and the line was let out by the one rule (a held
    line is never joined, `joined_with_cut`). What already keeps two pieces
    apart stays: a print under 0.30 (another voice), two faces, or another
    face. Off, simple call keeps the join and its voice check out as before,
    and nothing else of simple call changes.
  - **Join-only evidence reaches the whole conversation (#9260 carry).**
    Under simple call with pause join, the current conversation keeps at most
    8 request IDs, alongside the existing room records. The join's own prints
    are polled without waiting when a line is recorded and before each join
    decision. A cosine below 0.30 between any two available prints in that
    conversation latches `another_person`, including its existing atomic
    consumer. Thus A/B/A at cosine 0.25 cannot later join A/A; a delayed B
    print also blocks that pair without another A/B comparison. A missing
    print is still no evidence. This does not turn join-only prints into an
    admission or services identity rule. A new conversation clears the IDs
    with the existing `!going_on` boundary; a privacy change clears the IDs
    and this opt-in veto, so older delayed prints cannot veto the new one.
    No additional inference or wait is introduced; at most 28 cosine
    comparisons use a fixed stack array. Switch-off behavior is unchanged.
  - **In the dark**, with simple call or without, a link joins as no sign
    of a second person (`Heeding::chain_called_the_lamp`) when **all**
    hold: the chain's first piece called the lamp (without simple call its
    name, a tap or words calling it; under it, "Hey Lamp" as above); no
    print, or one between 0.30 and 0.70 (a print under 0.30 is two people,
    one at 0.70 or over the same one, as before); no face in view at either
    piece (#8555's rule: a face leaves it to the eyes); no face seen
    speaking any line of the conversation, and no other voice or two faces
    in it; neither piece judged in a busy room (an unknown one will do);
    and, as for every such join, the line let out. The window and caps are
    the join's own: each piece begun within 3 s (`JOIN_WITHIN`) of the one
    before's end, the chain at most 60 words and 20 s (`CHAIN_MOST_WORDS`,
    `CHAIN_MOST_FOR`), a print still to come waited for up to 300 ms
    (`JOIN_WAIT`). No new limit, and the grace is unchanged.
  - The journal's join line names the rule: "the chain's first piece
    called the lamp, no voice print, no face in view and no second person
    seen in the conversation (LAMP_ENDPOINT_PAUSE_JOIN)"; a join the bounds
    refuse says why, ending "(LAMP_ENDPOINT_PAUSE_JOIN under
    LAMP_SIMPLE_CALL)".
  - Costs to measure in the switch-on row: with the join's voice check back
    under simple call, every heard line is printed (in RAM; the child's CPU
    and memory are unmeasured on a lamp), and the name's carry
    (`LAMP_SECOND_NAME_CARRIES`, which simple call keeps) reads the same
    prints.
  Off, byte for byte as before. Tests: `second_provider::worker::tests`
  (`pause_join_veto_*` for the five reviewer controls, immediate/delayed
  producer-fed vetoes, switch-off and reset boundaries;
  `with_pause_join_a_dictation_*`, `under_simple_call_*`,
  `a_link_waiting_for_a_print_is_kept_on_the_chain_until_the_print_decides`,
  `the_cut_word_join_is_installed_under_simple_call_only_with_pause_join`)
  and `second_provider::tests::pause_join` (`with_simple_call_*`,
  `under_simple_call_a_held_line_is_never_joined`).
- **A line begun with the name** set off at its start ("Lamp, can you
  tell me", "Hey Lamp, …") is never held as a short sound, however many
  words follow (`second_provider::name_at_start`). Since #7834 this holds
  with the switch off too, on both routes ([not-speech.md](not-speech.md)). The name later in a
  line, or not set off ("Lamp is broken"), is held as before. The rule
  still judges the words: a repeat of the line before's end stays no call
  with `LAMP_NAME_REPEAT_NOT_A_CALL`. `NAME_FIRST_MORE` and the name's
  carry are unchanged.

**Replay.** `turn_end_replay --pause-join on` (the product profile, the
night dials, one person assumed) joins a turn begun within the grace after
a confident end into it. Off, the output is byte for byte the run without
the flag.

| Clips | Off: whole | On: whole |
|---|---|---|
| Pause (p) and long (l) lines | 8 of 16 | 14 of 16 |
| Ask lines (a) | 7 of 10 | 9 of 10 |
| Desk lines (d) | 12 of 12 | 12 of 12 |
| Other lines (f) | 12 of 12 | 12 of 12 |

The two pause lines still split were ended by the silence window or an
unfinished verdict (`silence_fallback`, `model_incomplete`), which the
switch leaves alone.

**Added first-answer delay**, from 85 answered second-route requests in
the lamp journals under `verification/` (lamp-c0a4, 06c1 and 52e6, 15 to 30
Oct). The answer is kept 1.1 s from the `End` (1.5 s less the 400 ms
commit). Each line's own time from `End` to its first answer audio (or to
its first round's tool call) is its words heard plus the first audio (or
the round's first event):

| Lines | n | Own time, median / p90 | Added, median / p90 / most |
|---|---|---|---|
| Ask lines (more than 3 words) | 74 | 1.73 / 2.48 s | 0 / 0 / 50 ms |
| Short lines (3 words or fewer) | 9 | 1.77 / 2.46 s | 0 / 0 / 0 ms |
| Light actions (`light_on`, `light_dimmer`) | 2 | 4.63 / 6.38 s | 0 / 0 / 0 ms |
| First round called a tool | 31 | 1.57 / 2.57 s | 0 / 0 / 50 ms |

These are the journals' times put against the grace, not a played A/B.
No timer line was in them. A chat begun on early words
(`LAMP_SECOND_PREPARED`, off in the product) could call a tool sooner;
its call would then wait up to about 0.9 s.

Not yet done: a played check on a lamp, the pause lines and short
actions, on against off.

## Evidence

The cohorts are kept separate. Every result below is a digital replay on a
development host; no audio passed through Lamp microphones or a loudspeaker.

| Cohort | Status |
| --- | --- |
| Digital model-reference parity | Features within 1.2e-6 of Pipecat, probabilities within 8.7e-6 of ONNX Runtime on 829 clips; rerun through the worker process |
| Offline replay of recorded human clips | This section |
| Offline replay of synthetic `say` speech | This section |
| Synthetic loudspeaker replay, recorded-human loudspeaker replay, direct human at the Lamp | Not run; Main schedules physical cohorts |

### Recorded human clips

- **Source.** `pipecat-ai/smart-turn-data-v3.2-test`, revision
  `dfc179241fee65b0efe81ca37786f41ce26f38ec`, CC-BY-4.0. Shards were
  downloaded with SHA256 checks and decoded locally; no audio is committed.
- **Clips.** Only human clips (English and Spanish), each labelled finished or
  unfinished at its end. Each clip is replayed with 600 ms of lead-in, a
  2.5 s tail and a −63 dBFS noise floor.
- **What is measured.**
  - A split is an endpoint followed by a new speech onset in the same clip:
    the person continued.
  - The delay is the detector's pause length at the final endpoint.
  - All counts are against the unchanged baseline on the same audio.
- **Partitions.**
  - Development: shards 0 and 1 (1,180 clips). Every choice was made here.
  - Fresh held-out: shards 4 and 5 (1,167 clips), probed only after the
    profiles were frozen.
  - Shards 2 and 3 were held out from an earlier selection whose pause
    counting did not match the detector. That selection was discarded, so
    they are not reported as held-out evidence.
- **Method.** All reported numbers come from the real `TurnDetector` with the
  model in process and each verdict released 130 ms after submission.

Fresh held-out, real detector, 130 ms verdict latency:

| Profile | Splits (added) | Clips with an added split | Finished turns: mean delay | Ended before 1,200 ms | Waited longer | Unfinished ended early |
| --- | --- | --- | --- | --- | --- | --- |
| baseline (1,200 ms) | 13 | — | 1,200 ms | 0% | 0 | 0 / 569 |
| parity (default) | 19 (+6) | 6 | 1,047 ms | 77% | 3 | 19 / 569 |
| strict (≥ 0.99 at 150 ms, ends at 800 ms) | 15 (+2) | 2 | 1,136 ms | 16% | 0 | 2 / 569 |
| responsive (400 ms) | 351 (+338) | 271 | 583 ms | 77% | 4 | 23 / 569 |
| MAIN-043 candidate | 447 (+434) | 333 | 545 ms | 82% | 0 | 30 / 569 |

Development, same method:

- baseline: 20 splits;
- parity: 21 splits (+4, −3), with 76% of finished turns ending earlier and a
  mean delay of 1,049 ms;
- responsive: 408 added splits.

By source on fresh held-out data, parity versus baseline:

| Source | Clips | Added splits | Finished turns ending earlier |
| --- | --- | --- | --- |
| Short-form English (`human_5`, `midcentury_1`, `human_convcollector_1`) | 300 | 0 | 75–90% |
| Spanish (`mundo_1`) | 91 | 1 | 80% |
| Long-form English (`liva_1`, 12–16 s recordings) | 776 | 5 | 73% |

The six added held-out splits are reviewed case by case in
[endpoint-pilot.md](endpoint-pilot.md#review-of-the-six-added-held-out-splits).

**Why earlier commits cut people off.**

- At internal pauses of 0.8 s or longer, after which the person kept speaking,
  the model scores 43% as complete 200 ms in.
- At true turn ends it scores 86% complete, with a median of 0.98. At
  unfinished clip ends it scores only 5% complete.
- A pause after a finished sentence looks like a finished turn in the audio.
  On the development data, neither pause history, utterance length nor the
  early score trajectory separated the two cases.

### End-to-end turn model

The evaluation crate also applies the coordinator and provider seam as a model:
the first reply audio is ready a fixed time L after the end of input. On fresh
held-out clips (598 finished turns), L = 1.1 s as in Main's measurements:

| Profile | Whole thoughts if Gemini settles an interrupted request | if it never settles | Audible splits | Clips taking the interruption barrier | Speech end to first audio, mean / p50 |
| --- | --- | --- | --- | --- | --- |
| baseline | 592 | 586 | 4 | 9 | 2,300 / 2,300 ms |
| parity | 594 | 585 | 3 | 16 | 2,147 / 2,100 ms |

The interruption barrier is the path a person takes when they resume after
the endpoint but before the reply is audible.
- **History.** With an immediate successor Start, Main's strict
  continuation probe failed on this path with `BarrierTimeout` (11 October).
- **Since then.** With Agent 1's retained Start (`kept-start`, on
  `675c71c62`), one service-only probe settled and answered a before-output
  continuation. One native serve run superseded a pending turn before output
  with its correction. Physical continuation evidence remains limited to
  such single cases.

Parity takes this path in 7 more clips than the baseline; [endpoint-pilot.md](endpoint-pilot.md) makes that the first
rollback trigger.

### Synthetic `say` cohort

`crates/endpoint-eval/endpoint-cases.json` on `lamp-a2-continuation` holds 55
spliced macOS `say` cases, 50 of them single-turn. Their final
intonation is artificial, so they remain a stress test, not a tuning target.

| Profile | False splits | Never ended | Fragment cut by the model | Delay p50 / p90 |
| --- | --- | --- | --- | --- |
| baseline | 7 | 2 | 0 | 1,196 / 1,586 ms |
| parity | 6 (adds `planet-slnc-1200`; avoids `filler-1200`, `filler-slnc-1200`) | 2 | 1 | 1,192 / 1,519 ms |

"Never ended" means noise blips kept resetting the baseline's window within the
3 s tail. The fallback behaves identically.

## Latency and resources

Neither environment is Lamp hardware, and neither predicts the A733:

- **macOS:** M2 Max, Rust 1.96.0. tract uses Apple AMX here.
- **Linux:** an ARM64 Colima VM with 6 vCPUs on the same host, running Docker
  `rust:1.96.0-bookworm`. NEON only.

Through `ProcessClassifier` (5 cold starts, then 100 requests each for 1, 4
and 8 s windows of one recorded human clip):

| Measurement | macOS | Linux ARM64 VM |
| --- | --- | --- |
| Spawn to ready, observed by the core | 164–165 ms (the first launch of a new binary took 1,022 ms) | 241–257 ms |
| Model load (hash check included) / cold inference | 125–157 ms / 35–36 ms | 148–158 ms / 91–98 ms |
| Submit call on the core's thread, 8 s window, p50 / max | 67 / 346 µs | 72 / 148 µs |
| Features / inference, p50 | 2.8 / 34.6 ms | 3.0 / 91.2 ms |
| Round trip, p50 / p90 / max | 37.6 / 40.9 / 44.3 ms | 94.5 / 97.2 / 100.9 ms |
| Worker CPU per verdict | about 37 ms (one thread) | about 95 ms (one thread) |
| Worker memory | 169–191 MB resident after ready; 177 MB after 300 requests | 59 MB resident, 102.5 MB peak; unchanged after 300 requests |

The installation self-check (`--check-model`) and the pilot's bounded worker
are measured in [endpoint-pilot.md](endpoint-pilot.md#measured-bounds).

- **Core memory.** The core's added memory is the client: three threads per
  worker and at most one 256 KB request frame.
- **Feature reuse.** Feature extraction is 3% of each verdict's cost, and the
  parity profile does not act until 1,000 ms, so neither feature reuse nor
  streaming classification is implemented.

## Installation

```sh
cargo build --locked --release -p lamp-voice -p lamp-turn-end
curl -fsSL --max-filesize 33000000 -o target/release/smart-turn-v3.2-gpu.onnx \
  https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/smart-turn-v3.2-gpu.onnx
target/release/lamp-turn-end --check-model target/release/smart-turn-v3.2-gpu.onnx
```

- `--check-model` loads the file under the worker's own bounds and verifies
  its size (32,411,198 bytes) and SHA256 before parsing.
- It then classifies the `voiced_9s` reference signal ten times. Each result
  must match ONNX Runtime's probability within 1e-4.
- It prints one JSON line of costs and exits 0, or names the problem on
  stderr and exits 2.
- Delete the file if it reports a mismatch. The worker refuses any other
  bytes, and the core then keeps the silence window.

Model tests are ignored by default. With the model under `.cache/endpoint/` or
`LAMP_SMART_TURN_MODEL` set:

```sh
cargo test --locked --release -p lamp-turn-end -- --include-ignored
LAMP_ENDPOINT_WORKER=target/release/lamp-turn-end \
  cargo test --locked -p lamp-voice --lib endpoint_session -- --include-ignored
```

`LAMP_ENDPOINT_IDLE_SECS` sets the quiet period of the two idle tests.

The fast model (`--fast`) also needs the pinned ONNX Runtime library beside
the worker: `libonnxruntime.so.1.30.0` from Microsoft's
`onnxruntime-linux-aarch64-1.30.0.tgz` (25,135,496 bytes, SHA-256
`64e903a4…a4b`; on macOS `libonnxruntime.1.30.0.dylib` from the
`osx-arm64` archive, for development). Its tests (`tests/it/fast.rs`) read it
from `.cache/endpoint/` or `LAMP_ONNX_RUNTIME`:

```sh
cargo test --locked --release -p lamp-turn-end --test it fast:: -- --include-ignored
target/release/lamp-turn-end --check-model target/release/smart-turn-v3.2-gpu.onnx --fast
```

## Limitations

1. **No device evidence.** Startup, inference and memory on the A733 are
   unmeasured; the host and VM numbers above do not predict them. A slower
   verdict does not change the parity profile's 1,000 ms commit unless it
   exceeds the 500 ms result timeout.
2. **Digital replay only.** None of the human clips passed through the Jieli
   voice board or a loudspeaker. Physical cohorts may score differently.
3. **Labels and context.**
   - The upstream labels describe only each clip's end, and there are no
     transcripts.
   - The long-form recordings' conversational context is unknown.
   - Only English and Spanish are covered.
4. **Small gain.** The parity profile saves at most 200 ms of the endpoint
   wait. Larger gains need a continuation path that lets a person keep
   speaking after an early endpoint. That path depends on provider
   settlement. It failed with an immediate Start and has single successful
   `kept-start` cases, not a qualified rate.
5. **Memory and size.** The worker is a separate 24 MB binary with its own
   resident memory. The fast model adds ONNX Runtime, a 25 MB native library
   loaded only by the worker, and doubles the worker's peak address space
   (243.5 against 114 MiB); see [endpoint-pilot.md](endpoint-pilot.md), "The
   fast model". tract's own 8-bit path is not used: built in a Debian
   bookworm container it lacks its fast kernel.
6. **Endpointing only.** This does not identify an addressee and is not an
   interruption gate.
