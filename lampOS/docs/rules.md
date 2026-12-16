# Voice decisions

[Rebuild plan](https://github.com/autonomous-ai/lampOS/issues/10529#issuecomment-7738422818) · [190 original rows and deletion PRs](https://github.com/autonomous-ai/lampOS/issues/10529#issuecomment-7738546469)

One row per component. A pending location describes the builder's plan and grants no build exception.
Tests in pending rows are acceptance cases. No real-person runs are claimed here.

| Component | Decision and reason | Limits | Source under lampOS | Test |
|---|---|---|---|---|
| `for_me` | Admit a call, follow-up or touch using the speech start time | 20 s after words, 15 s after an unanswered call | `crates/voice/src/for_me.rs` | `only_an_answer_renews_the_twenty_seconds` |
| `call_name` | Match the installed robot’s opening greeting and pass the remaining command to its owner. Use the same name for speech hints, call notes and setup practice. | Hey, Hi or Hello plus the full name at the start. Missing profile or lamp ID keeps Lamp’s existing rules. | `crates/voice/src/call_name.rs` | `one_complete_opening_supplies_the_same_call_and_remainder_on_both_routes`, `a_robot_call_leaves_the_command_for_the_shared_owners`, `robot_call_name_is_taught_after_translation_and_used_for_practice` |
| `barge_in` | Interrupt playback and active work together. Stop clears the unanswered call. Audible words renew the 20 s window and sleep mutes | One path, no reply to an empty interruption | `crates/voice/src/barge_in.rs` | `stop_checks_for_work_once_over_playback_or_in_quiet` |
| `sentence` | Keep first words, end a sentence and reject playback echo using the signal | Score after 200 ms quiet, confident end 400 ms, fallback 600 ms, bound 1,200 ms, pre-roll ≤1,600 ms | `crates/voice/src/sentence.rs` | `matched_playback_is_silent_and_overlap_survives` |
| `sentence/capture` | Enforce sentence input continuity and clock recovery | Input under 100 ms, gaps at most 50 ms, drop unstarted frames only after certification | `crates/voice/src/sentence/capture.rs` | `mid_run_unstarted_frames_are_dropped_and_said_once_per_reopen` |
| `gesture` | Distinguish tap, stroke and hold so a stroke cannot trigger sleep | Qualify 20 ms, tap 120–<1,000 ms, release gap 150 ms, two pads 40 ms each, head hold 3 s, button hold 2–<5 s, setup 1–<4 s, reset ≥5 s, shutdown 5–15 s | [Pending #10837 · controls/src/gesture.rs](https://github.com/autonomous-ai/lampOS/blob/23349644284/lampOS/crates/controls/src/gesture.rs) | `slow_strokes_and_a_turn_straddling_three_seconds_never_hold` |
| `confirmation` | Check one addressed reply against the pending action, asker and conversation | 120 s service, skill or task, 60 s rename or forget, 45 s setup face save, 30 s one-face check | `crates/voice/src/consent.rs` | `a_reply_releases_the_held_action_once_across_tools` |
| `speaker_memory` | Estimate the speaker once per judged line, save on request, recall in scope and confirm one matching ID before deletion | No identity on the topic. Private-room reads can start early. A write requires an explicit request and a deletion requires a unique item and confirmation. | `crates/voice/src/speaker_memory.rs` | `another_voice_never_inherits_the_visible_person`, `speaker_topic_is_content_free`, `only_a_fresh_spoken_ask_resolves_a_forget`, `confirmation_belongs_to_one_request_person_and_id`, `recalled_id_must_match_the_spoken_subject_before_confirmation`, `private_room_prepares_the_owners_memory_before_the_final_words`, `a_shared_app_title_and_yes_cannot_select_the_first_fact`, `a_spoken_fact_and_a_model_correction_never_hold_or_replace` |
| `tool_result` | Use the tool result for confirmation so speech cannot announce a second outcome | No extra call, wait or sentence check | `crates/voice/src/confirmation.rs` | `a_tool_owns_the_line_and_every_call_needs_a_result` |
| `tool_choice` | Describe tool inputs so the model chooses the tool | 5 general sentences, no keyword routes | `crates/voice/src/tool_choice.rs` | `timers_require_a_duration` |
| `turn_snapshot` | Give the model the current context within its access scope | Read once per turn | `crates/voice/src/second_provider/turn_state.rs` | `one_note_includes_only_the_current_speakers_facts` |
| `response_budget` | Bound the wait and report failure without repeating an effect | One cue at 1.5 s without speech or 1 s after a tool lead-in, 12 s total across ≤4 rounds, one failure line | `crates/voice/src/second_provider/response_policy.rs` | `one_cue_and_one_deadline_across_rounds` |
| `output` | Speak clean text in order and revoke the speaker on stop | One owner, first clause or four whole words, then sentences | `crates/voice/src/second_provider/output.rs` | `a_reply_cut_into_two_pieces_anywhere_is_staged_as_whole` |
| `moment` | Let the model leave a skill's own note unsaid by calling `stay_quiet`. A moment is marked by its source: lamp-skills asks a note of a skill's trigger run with `"moment": true`, and only the second route frames that turn as a moment and offers `stay_quiet` on it. The call ends the turn after its round, and the say is answered `unsaid` only when none of the answer's words went out | No word match, count or timer. Never a run a person asked for, a made skill's line, a make's line, a task read-back, a reminder or an add-on's line. Structural (a source mark and a tool call, no word, count or timer on anyone's text), so no PM yes is needed (RL on #10981) | `crates/voice/src/second_provider/moment.rs` | `only_a_moments_own_call_leaves_it_unsaid`, `a_moment_the_model_leaves_unsaid_ends_unsaid`, `only_a_note_marked_moment_by_its_skill_is_a_moment`, `only_a_skills_own_note_is_asked_as_a_moment`, `a_trigger_runs_note_is_asked_as_a_moment_and_an_asked_runs_is_not`, `a_marked_note_reaches_the_route_marked_and_an_unmarked_one_does_not` |
| `interrupted` | Cancel the answer and tell the model where speech stopped | Keep only played words once per cut | `crates/voice/src/interrupted_answer.rs` | `cut_at_a_word_boundary` |
| `speak_now` | Drop an unstarted answer when a person speaks, a newer line begins or playback is busy. Quiet hours suppress unsolicited speech and news. Requested answers and due alarms still yield to the speaker. | Check before first audio. No late replay. Reminders need 1 s of quiet. Routine speech needs 15 s and respects the 60 s hold after conversation. | `crates/voice/src/coordinator/speak_now.rs` | `speak_now_name_pause_request_only_the_request_reaches_playback`, `speak_now_rechecks_photo_and_onboarding_when_night_begins_before_playback` |
| `body_skills` | Choose motion from joint state in the existing tick | 20 ms tick, 2 s name response, 10 s cooldown, 120 s presence grace, two 120 s activity steps | [Pending #10842 · skills/reflexes/src/lib.rs](https://github.com/autonomous-ai/lampOS/blob/1c068417d3/lampOS/crates/skills/reflexes/src/lib.rs) | `the_skill_preserves_the_seeded_waits_and_moves` |
| `safety` | Keep reach, speed, load and cooling limits with the body | Always active, no extra tick | [Pending #10842 · body/src/bin/lamp-body.rs](https://github.com/autonomous-ai/lampOS/blob/1c068417d3/lampOS/crates/body/src/bin/lamp-body.rs) | `the_lease_door_refuses_a_look_while_the_base_is_limp` |
| `light_skills` | Choose eye, ring and motion behaviours at existing frame boundaries | 3 s away before arrival, no extra ticks | [Pending #10840 · skills/src/reflex](https://github.com/autonomous-ai/lampOS/tree/0a1a47c10c/lampOS/crates/skills/src/reflex) | `orbit_and_decline_match_the_product_trace` |
| `status` | Map status to light or sound and restore after expiry | One wait sound per turn (1.5 s initial or 1 s lead-in gap), update cycle 10 s, save interval 1 s, refresh 10 s, hold 15 s, reset blink 500 ms | [Pending #10840 · expression/src/status.rs](https://github.com/autonomous-ai/lampOS/blob/0a1a47c10c/lampOS/crates/expression/src/status.rs) | `setup_and_reset_do_not_overlap` |
| `language_asked` | Send a language or voice change asked at the lamp to the setup helper, and tell it as done only when the helper says done. Refusal or an unreachable helper means unchanged. An unexpected or missing reply after sending means the outcome is unknown and is told as unconfirmed | Heard lines only, never typed or from a skill, not during onboarding. At most 3 changes in 10 min, counted across restarts. Helper waited 15 s. To fold into `tool_result` | `crates/voice/src/language_asked.rs` | `a_refusal_or_no_helper_is_never_told_as_done` |

The [tool-use probe](https://github.com/autonomous-ai/lampOS/pull/10833)
checks 160 requests for tools and 40 plain-chat controls. Up to 40 simulated
failures test the next answer. Report unsupported claims before the first
call, without a call and after failure separately.

In the [15 December baseline](https://github.com/autonomous-ai/lampOS/issues/10529#issuecomment-7740778889),
all 160 tool requests chose the expected function. One of 40 plain questions
triggered a skill call. None of the 40 simulated failures drew a claim of
success. This measures function names before voice corrections. A correct
name alone tells us nothing about the arguments or whether a task finished.

The [conversation proof](https://github.com/autonomous-ai/lampOS/pull/10838)
uses scripted speech and playback with the voice engine to check a call,
timer, follow-up at 19 s, room speech after 21 s, interruption, stop, confirmation and a ringing
reminder. These checks exercise the components without owning any decisions.

## Build check

The `lamp-voice` build reads the Source column. Use an exact file path such
as `crates/voice/src/for_me.rs` only after the module exists. A directory or
a pending note cannot authorize another file. Keep the decision in the
component and call it from the worker.

The check parses Rust under `crates/voice/src`. It looks for refusal and hold
verdicts, reason variants, silent returns in answer handlers, named policy
operations and edits to answer text. The migration inventory in
`crates/voice/rule-check/legacy.txt` fingerprints existing expressions by
file, function, effect and enclosing conditions. Each entry covers one
occurrence. Remove entries as their sites disappear. Never add a new
decision there. To list just the surviving entries, run
`cargo run --locked -p lamp-voice-rule-check --example prune` from
`lampOS`. Compare its output with the inventory before replacing the file.
These are syntax matches, so a rule may account for several entries and
ordinary text handling can match too.

The check cannot infer intent from arbitrary code, expand macros or follow
aliases through helpers. Reviewers must also check indirect decisions and
the code inside each component. Run `cargo test --locked -p lamp-voice-rule-check`
for the guard fixtures and `cargo check --locked -p lamp-voice` for the build.
