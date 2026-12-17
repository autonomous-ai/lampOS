> This record uses the names from the builds it describes. See [the installed names](../install.md) for current commands. The updater keeps its original names.

# ON 30 · REMOVE 146 · 176 switches reviewed on 14 December

The [21:02 decision][ruling] moved twelve voice switches from ON to REMOVE. [#10599](https://github.com/autonomous-ai/physical-ai/pull/10599) removed them. The [15 December clarification](https://github.com/autonomous-ai/physical-ai/issues/9961#issuecomment-7725689766) keeps all twelve switches removed. Only the seven-second wait for lamp-written turns may return as plain code in [#10522](https://github.com/autonomous-ai/physical-ai/pull/10522), once [#10162](https://github.com/autonomous-ai/physical-ai/issues/10162) verifies delivery.

[ruling]: https://github.com/autonomous-ai/physical-ai/issues/9075#issuecomment-7701473996

The earlier decisions to keep `LAMP_VOICE_WORLD_CONTEXT` and the privacy guard `LAMP_FACE_KNOWN_UNSURE` ON still stand.

> **Kept together:** `LAMP_HISTORY_FORGET` is removed only because `LAMP_HISTORY_SEND` is removed too; if history is ever sent to the account again, forgetting must come with it.

## Counts by program

- **lamp-actions** — ON 0, REMOVE 1
- **lamp-apps-manage@** — ON 0, REMOVE 1
- **lamp-body** — ON 0, REMOVE 3
- **lamp-cloud** — ON 2, REMOVE 3
- **lamp-control** — ON 0, REMOVE 6
- **lamp-ears** — ON 0, REMOVE 1
- **lamp-expression** — ON 0, REMOVE 2
- **lamp-eyes** — ON 5, REMOVE 14
- **lamp-health** — ON 1, REMOVE 0
- **lamp-memory** — ON 0, REMOVE 1
- **lamp-mood** — ON 1, REMOVE 0
- **lamp-name** — ON 0, REMOVE 2
- **lamp-npu** — ON 0, REMOVE 1
- **lamp-peek** — ON 0, REMOVE 1
- **lamp-play** — ON 0, REMOVE 1
- **lamp-policy** — ON 0, REMOVE 1
- **lamp-seen** — ON 2, REMOVE 1
- **lamp-setup** — ON 0, REMOVE 1
- **lamp-skills** — ON 0, REMOVE 4
- **lamp-tasks** — ON 1, REMOVE 6
- **lamp-update** — ON 1, REMOVE 2
- **lamp-voice** — ON 19, REMOVE 113

The total counts each register row once. Program counts include each participating service, so shared switches appear under more than one program.

Reviewed `os/docs/switches.md` at `fffb300d10` on 14 December 2026. The 176 rows marked `until` appear below in register order. Eight rows from the earlier 184 have already left the list. The product uses the second voice route and simple call. A prompt can inform the mind. A rule that discards speech or forces an answer needs evidence from a person at a lamp. Unresolved choices go to REMOVE.

The Linux ARM64 jobs passed for [#10518](https://github.com/autonomous-ai/physical-ai/pull/10518) at `8309030e44` and [#10551](https://github.com/autonomous-ai/physical-ai/pull/10551) at `c9389c1962`. These runs cover candidate combinations. This exact subset has not been built or tried on a lamp. The evidence includes the register, the prior TABLE, LIST, VERDICTS and STATUS reviews, and the draft discussions.

## Decisions

Paths in the table start at `os/crates/`. The last column lists the main source files to edit, including the reader. Remove only the named branch and its forwarding, clean up its dedicated tests and update the register. Preserve shared helpers, owner choices and unrelated safeguards.

| Switch | Program(s) | Verdict | Why it matters to a person | Read at | Behavior to keep and files to change for REMOVE |
|---|---|---|---|---|---|
| `LAMP_ADDRESSED` | lamp-voice | REMOVE | Simple call already decides whom to answer. An extra distance check cannot help the person speaking. | `voice/src/addressed.rs:63` | Keep simple call and its follow-up clock. `voice/src/addressed.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` `voice/src/attention.rs` |
| `LAMP_ATTENTION_NEAR_CALIBRATED` | lamp-voice | REMOVE | A volume profile from one chair could silence a visitor without a proven live benefit. | `voice/src/attention.rs:159` | Keep the existing near threshold and calibration file format. `voice/src/attention.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_SECOND_SPEECH_SOCKET` | lamp-voice | REMOVE | Ten socket trials produced no sound. A faster start means little if the person hears nothing. | `voice/src/second_provider/worker.rs:3298` | Keep HTTP synthesis. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider/services.rs` `voice/src/second_provider/net/tts.rs` |
| `LAMP_SECOND_SPEECH_SOCKET_MODEL` | lamp-voice | REMOVE | The failed socket experiment is its only use. A different model cannot rescue an inaudible reply. | `voice/src/second_provider/worker.rs:3303` | Use the configured HTTP voice model. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider/services.rs` `voice/src/second_provider/net/tts.rs` `voice/src/second_provider/probe/wire.rs` |
| `LAMP_ONSET_FADE` | lamp-voice | REMOVE | The lamp mistook stops for calls [3 times in 12 with fading and 0 in 16 without](https://github.com/autonomous-ai/physical-ai/issues/5076). People need to interrupt reliably. | `voice/src/turn_taking.rs:66` | Keep normal reply volume until the existing yield decision. `voice/src/turn_taking.rs` `voice/src/coordinator.rs` |
| `LAMP_CUT_IN_NEAR_ASKER` | lamp-voice | REMOVE | A quiet interruption could be the asker leaning back. No live evidence justifies masking it. | `voice/src/turn_taking.rs:110` | Keep ordinary duplex interruption detection. `voice/src/turn_taking.rs` `voice/src/coordinator.rs` |
| `LAMP_CUT_IN_OVER_BED` | lamp-voice | REMOVE | Requiring a special interruption over chatter could trap a listener in an answer. Continuous stop recognition is absent. | `voice/src/turn_taking.rs:125` | Keep ordinary cut-ins over background talk. `voice/src/turn_taking.rs` `voice/src/coordinator.rs` |
| `LAMP_BACKCHANNEL_DEBUG` | lamp-voice | REMOVE | Logging short reactions does nothing to help the lamp listen. | `voice/src/stop_words.rs:405` | Keep the log silent. `voice/src/stop_words.rs` `voice/src/coordinator.rs` |
| `LAMP_ASIDES_HOLD` | lamp-voice | REMOVE | The absent stop listener cannot classify asides, and a brief reaction may be a real interruption. | `voice/src/stop_words.rs:392` | Leave short sounds to normal turn taking. `voice/src/stop_words.rs` `voice/src/coordinator.rs` |
| `LAMP_CUT_INS_NOT_TALK` | lamp-voice | REMOVE | Discounting interruptions as room evidence has no measured benefit (the one comparison, #828, was within the room's own hour-to-hour noise). | `voice/src/room_told.rs:840` | Keep counting the same overlapping lines. `voice/src/room_told.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_FACE_GAP_HOLD` | lamp-voice | REMOVE | The newer no-face setting already keeps track of the person through a brief gap and takes precedence. | `voice/src/memory_scope.rs:101` | Retain the separate no-face and visible-face bounds. `voice/src/memory_scope.rs` `voice/src/process.rs` |
| `LAMP_NAME_OPENS_FLOOR_MS` | lamp-voice | REMOVE | *Original proposal.* A clear call lowers the volume threshold for three seconds so a soft question can get through. | `voice/src/room_floor.rs:71` | [Removed by the 21:02 decision][ruling] |
| `LAMP_FOLLOWS_ON` | lamp-voice | REMOVE | Simple call already admits quick follow-ups. An extra chat hint can misread a change of subject. | `voice/src/follows_on.rs:36` | Keep the call window without the additional prompt note. `voice/src/follows_on.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` `voice/src/second_provider.rs` |
| `LAMP_GOING_ON_SAME_ONE` | lamp-voice | REMOVE | A voice mismatch should never cost the caller their next question. Simple call supersedes this judge. | `voice/src/going_on_same_one.rs:31` | Keep the current follow-up window and unrelated speaker checks. `voice/src/going_on_same_one.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` `voice/src/attention.rs` |
| `LAMP_NAME_OR_FOLLOW_UP` | lamp-voice | REMOVE | The older eight-second limit would rush people. Simple call already sets the pace. | `voice/src/name_or_follow_up.rs:78` | Keep the product call window in busy rooms. `voice/src/name_or_follow_up.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` `voice/src/attention.rs` |
| `LAMP_LISTEN_GAPS` | lamp-voice | REMOVE | Forced pauses can make speech sound mechanical. The earlier listening trial was inconclusive. | `voice/src/listen_gaps.rs:38` | Keep continuous playout and normal duplex listening. `voice/src/listen_gaps.rs` `voice/src/coordinator.rs` |
| `LAMP_LIVE_SCOPED_SESSION` | lamp-voice | REMOVE | Reopening a Live session could lose a new speaker’s opening line. Product voice uses the second route. | `voice/src/scoped_session.rs:29` | Keep the second worker and normal person scoping. `voice/src/scoped_session.rs` `voice/src/coordinator.rs` `voice/src/provider_worker.rs` `voice/src/process.rs` |
| `LAMP_MISHEARD_HUM` | lamp-voice | REMOVE | Simple call bypasses the unclear-line signal. A canned hum cannot help here. | `voice/src/misheard_hum.rs:39` | Keep current language recovery without the extra hum. `voice/src/misheard_hum.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` `voice/src/second_provider.rs` |
| `LAMP_NAME_NOTE_HEARD_AS` | lamp-voice | REMOVE | Simple call discards this note. Guessing alternate names would add no recognition. | `voice/src/called.rs:64` | Keep current name detection and omit spelling hints. `voice/src/called.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` `voice/src/second_provider.rs` `voice/src/provider_worker/tests/review_2026_10_14.rs` |
| `LAMP_REACH_PROBE` | lamp-voice | ON | Distinguishing a service failure from lost internet lets the lamp explain what actually went wrong. | `voice/src/coordinator.rs:6664` | — |
| `--reach-idle` | lamp-health | ON | Checking connectivity between conversations gives the lamp a recent answer when someone needs it. | `health/src/main.rs:196` | — |
| `LAMP_END_KEEPS_REACH_BACK` | lamp-voice | REMOVE | *Original proposal.* Keeping the first word showed a small gain on lamp-75c9. ON vs OFF scored 7/8 vs 5/8 and 11/12 vs 12/12. Below target, no harm reported (Ten, Queue c7698052812, 19:02). | `voice/src/activity.rs:135` | [Removed by the 21:02 decision][ruling] |
| `LAMP_ROOM_FILE` | lamp-voice | REMOVE | Restoring a stale judgment about room noise could make the lamp ignore someone after a restart. The restart check is unproven. | `voice/src/room_told.rs:843` | Relearn room activity at startup without a saved judgment. `voice/src/room_told.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_SERVICE_DOWN_LINE` | lamp-voice | ON | A single explanation of a service outage makes a silent lamp understandable while the network still works. | `voice/src/coordinator.rs:6670` | — |
| `LAMP_OWED_SLEEP_NOTE` | lamp-voice | ON | Remembering a pending sleep request across a voice restart respects the person’s last instruction. | `voice/src/hand_controls.rs:1072` | — |
| `LAMP_PRIVACY_LATE_TOLD` | lamp-voice | ON | A late privacy reading still closes the microphones but a short delay need no longer erase the conversation. | `voice/src/privacy_gap.rs:91` | — |
| `LAMP_GUARD_SIGN` | lamp-voice | ON | A gentle amber pulse tells someone why a restarted lamp is quiet and needs a tap. | `voice/src/ring_asleep.rs:79` | — |
| `LAMP_NIGHT_ASLEEP_FACE` | lamp-voice | ON | The same warm sleeping expression at night and after a deliberate sleep makes its state easy to read. | `voice/src/ring_night.rs:34` | — |
| `LAMP_BODY_ASK` | lamp-voice | ON | When the arm needs help, a brief request explains the stillness without repeating every fault report. | `voice/src/body_ask.rs:125` | — |
| `LAMP_VOICE_DAY_SHED` | lamp-voice | REMOVE | Budget estimates can suppress room turns before the mind hears them. Live reliability is unproven. | `voice/src/day_shed.rs:43` | Keep normal requests and handle actual quota refusals. `voice/src/day_shed.rs` `voice/src/coordinator.rs` `voice/src/second_provider.rs` |
| `LAMP_LIMIT_LOCAL_ASKS` | lamp-voice | ON | At the chat limit the lamp can still handle simple English requests for light, volume or time locally. | `voice/src/second_provider/limit_local.rs:20` | — |
| `LAMP_SECOND_SPEECH` | lamp-voice | REMOVE | The installed provider already supplies the voice. Hard-coding one service can break another lamp’s setup. | `voice/src/second_provider/worker.rs:700` | Read the configured speech provider and retain model selection. `voice/src/second_provider/worker.rs` |
| `LAMP_SECOND_GEMINI_BASE_URL` | lamp-voice | REMOVE | A fixed Gemini address can misdirect even the offline check. It adds no conversational ability. | `voice/src/second_config.rs:1035` | Use the configured endpoint for service and probe. `voice/src/second_config.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_SECOND_DEEPSEEK_BASE_URL` | lamp-voice | REMOVE | Pinning the server made replies slower and yielded [36 answers in 40 instead of 38](https://github.com/autonomous-ai/physical-ai/issues/3126). | `voice/src/second_config.rs:1039` | Keep automatic relay selection. `voice/src/second_config.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_SECOND_KEY_TERMS` | lamp-voice | REMOVE | A fixed city bias could distort unrelated questions for other households. | `voice/src/second_config.rs:1091` | Keep configured and dynamic vocabulary without a unit word list. `voice/src/second_config.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_SECOND_SPEECH_WARM_SOON` | lamp-voice | ON | Warming the speech connection during a new turn reduces the chance of an awkward wait for first sound. | `voice/src/second_provider/services.rs:501` | — |
| `LAMP_SECOND_STT_SEARCH` | lamp-voice | REMOVE | This search records recognition hits without helping the person get an answer. | `voice/src/second_provider/net/stt.rs:150` | Keep ordinary transcription without phrase-search metadata. `voice/src/second_provider/net/stt.rs` `voice/src/process.rs` |
| `LAMP_SECOND_LINE_KEY_TERMS` | lamp-voice | REMOVE | Removing stop cues could make interruptions harder to hear. The paired accuracy check is missing. | `voice/src/stop_words.rs:185` | Keep the current line vocabulary including interruption terms. `voice/src/stop_words.rs` `voice/src/process.rs` `voice/src/coordinator.rs` `voice/src/second_provider.rs` `voice/src/second_provider/net/stt.rs` `voice/src/second_provider/net/key_terms.rs` |
| `LAMP_NAME_ALONE_GREETED` | lamp-voice | REMOVE | Reclassifying short greetings as calls can leave a greeting unanswered. No live comparison supports it. | `voice/src/second_provider/worker.rs:4780` | Keep the existing bare-name detector. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_MEMORY_LOOKUP_DEBUG` | lamp-voice | REMOVE | Lookup logs cannot improve what the lamp remembers for someone. | `voice/src/remember.rs:9604` | Keep normal retrieval without the extra trace. `voice/src/remember.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` Note: the ids-only lines came back always on in #10869 for the memory kit's strict scoring (#10740); the switch stays removed. |
| `LAMP_MEMORY_DONT_KNOW_RECALL_TOOL` | lamp-voice | REMOVE | This retry can hold an answer and prompt a replacement. No live result establishes the extra tool improves it. | `voice/src/dont_know.rs:102` | Keep existing personal recall checks without another tool retry. `voice/src/dont_know.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_SECOND_QUIET_HELD` | lamp-voice | REMOVE | The product sends no early-finalize pause flush. Buffering that silence cannot improve the exchange. | `voice/src/second_provider/net/stt.rs:717` | Keep ordinary audio delivery on pauses. `voice/src/second_provider/net/stt.rs` `voice/src/process.rs` |
| `LAMP_SECOND_PAUSE_CHAT` | lamp-voice | REMOVE | None of the [39 end starts or 27 pause starts](https://github.com/autonomous-ai/physical-ai/issues/9658) produced a usable early reply. Guessing wastes time. | `voice/src/second_provider/net/stt.rs:1018` | Start chat from the committed turn. `voice/src/second_provider/net/stt.rs` `voice/src/process.rs` |
| `LAMP_SECOND_PAUSE_OFFER_SOON` | lamp-voice | REMOVE | With early finalize off, no earlier pause offer can help a speaker finish naturally. | `voice/src/coordinator/early_finalize.rs:39` | Keep the original offer timing where applicable. `voice/src/coordinator/early_finalize.rs` `voice/src/process.rs` `voice/src/coordinator.rs` `voice/src/second_provider/net/stt.rs` |
| `LAMP_SECOND_PREPARED` | lamp-voice | REMOVE | The December 11 trial kept no early chats. Thinking before the question ends brought no quicker answer. | `voice/src/second_provider/worker.rs:4879` | Keep ordinary chat after recognition. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` `voice/src/second_provider/net/stt.rs` |
| `LAMP_HEARD_CALL_TAKES_NEXT_LINE` | lamp-voice | REMOVE | *Original proposal.* Linking an unanswered call to the next spoken line lets someone pause after getting the lamp’s attention. | `voice/src/second_provider/worker.rs:8531`, `voice/src/second_provider/worker.rs:12249`, `voice/src/name_bright.rs:734` | [Removed by the 21:02 decision][ruling] |
| `LAMP_NAME_WORDS` | lamp-voice | REMOVE | A second words test can reject a genuine call. Played examples do not establish safe live recognition. | `voice/src/name_bright.rs:730`, `voice/src/second_provider/worker.rs:5729` | Keep the detector and simple call without lexical veto or extra name steps. `voice/src/name_bright.rs` `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider/name_rule.rs` `voice/src/second_provider.rs` `voice/src/second_provider/name_ruler.rs` |
| `LAMP_NAME_WORDS_LATE` | lamp-voice | REMOVE | A late lexical verdict could dismiss a caller mid-line and depends on the rejected words test. | `voice/src/second_provider/worker.rs:5750` | Keep normal handling of calls inside speech. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider/name_rule.rs` `voice/src/second_provider.rs` `voice/src/second_provider/name_ruler.rs` |
| `LAMP_NAME_QUIET` | lamp-voice | REMOVE | The quiet rescue needs the discarded words rule. The softer threshold already opens after a clear call. | `voice/src/name_bright.rs:731` | Keep ordinary name detection without synthetic quiet turns. `voice/src/name_bright.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/coordinator.rs` `voice/src/second_provider.rs` `voice/src/second_provider/name_ruler.rs` |
| `LAMP_NAME_NOT_ANOTHERS` | lamp-voice | REMOVE | Simple call bypasses the similar-name filter. A guessed colleague’s name should not silence a caller. | `voice/src/second_provider/worker.rs:8538`, `voice/src/second_provider.rs:1132` | Keep start-of-line detection. `voice/src/second_provider.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/attention.rs` |
| `LAMP_NAME_REPEAT_NOT_A_CALL` | lamp-voice | REMOVE | Repeated words can be deliberate. The old text veto no longer controls simple call. | `voice/src/second_provider/worker.rs:8549` | Keep normal call recognition even on repetitions. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` `voice/src/attention.rs` |
| `LAMP_SECOND_CHECKING_LINE` | lamp-voice | REMOVE | An automatic search preamble puts stock speech ahead of the mind’s answer without live timing evidence. | `voice/src/second_provider/worker.rs:5214` | Let the model speak for itself during searches. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_ROOM_HELD_TALK` | lamp-voice | REMOVE | Inferring a busy room from rejected lines could make the lamp ignore the next person too. | `voice/src/second_provider/worker.rs:5836` | Keep existing room evidence without counting those holds. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_DECLINE_SILENT` | lamp-voice | REMOVE | Simple call offers no decline tool. Another silence rule cannot improve the reply. *Since #10684 (17 Dec), simple call offers `not_for_me` on a line let out only by the 20 s window, so words the model writes before it are said and renew the window; revisit this removal if a lamp run shows such words.* | `voice/src/second_provider/worker.rs:8583`, `voice/src/second_provider/worker.rs:5171` | Keep ordinary simple-call replies. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_REMARK_ABOUT_IT` | lamp-voice | REMOVE | Simple call supersedes the remark filter. Talking about the lamp can still be an invitation to respond. | `voice/src/remark_about_it.rs:48`, `voice/src/second_provider/worker.rs:8565` | Keep the current verdict without a remark hold. `voice/src/remark_about_it.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_REMARK_GLANCE` | lamp-expression | REMOVE | The retired remark decision cannot supply the glance signal, so nobody would see the response. | `expression/src/main.rs:308` | Keep ordinary expressive glances. `expression/src/main.rs` `expression/src/runtime.rs` |
| `LAMP_OPENS_FURTHER` | lamp-voice | REMOVE | *Original proposal.* A gentle prompt gives the mind room to show curiosity after a personal exchange while leaving commands alone. | `voice/src/opens_further.rs:49` | [Removed by the 21:02 decision][ruling] |
| `LAMP_SECOND_STAGE_CLOCKS` | lamp-voice | REMOVE | Extra timestamps cannot shorten the wait a person hears. | `voice/src/second_provider/worker.rs:5520` | Keep existing timing records only. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_SECOND_WRITTEN_WAIT` | lamp-voice | REMOVE | *Original proposal.* Giving a pending reminder or task update longer to start makes it less likely to vanish during a slow moment. | `voice/src/second_provider/worker.rs:5466` | [Removed by the 21:02 decision][ruling] |
| `LAMP_SECOND_KNOWN_NAMES` | lamp-voice | REMOVE | Extra name bias can pull unrelated words toward stored names. There is no paired accuracy result to settle the tradeoff. | `voice/src/second_provider/net/key_terms.rs:144` | Keep existing vocabulary and skill terms without adding the name list. `voice/src/second_provider/net/key_terms.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_VOICE_SHORT_LINE_SPEAKER` | lamp-voice | REMOVE | The second worker fixes short-line recognition off, so this setting cannot help identify a brief reply. | `voice/src/speaking_faces.rs:54`, `voice/src/second_provider/worker.rs:8558` | Keep the existing observation window and room attribution for insufficient evidence. `voice/src/speaking_faces.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/process.rs` |
| `LAMP_SKILL_YES_CARRY` | lamp-voice | REMOVE | A delayed affirmation might refer to something else. Extending approval without live evidence risks the wrong action. | `voice/src/second_provider/worker.rs:4498` | Keep the current skill confirmation window. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_ONE_FACE_FORGETS_ON_YES` | lamp-voice | REMOVE | A lone face does not prove who agreed to erase a memory. A synthetic face is insufficient evidence. | `voice/src/second_provider.rs:1228` | Keep existing speaker confirmation for corrections and forgetting. `voice/src/second_provider.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_VOICE_LOCK_CODE` | lamp-voice | REMOVE | Locking about 27 MiB of code might ease stalls but the cold read competes with startup. The effect on readiness is unresolved. | `voice/src/code_lock.rs:181` | Keep normal demand paging and worker startup. `voice/src/code_lock.rs` `voice/src/process.rs` |
| `LAMP_VOICE_YOUNG_BOOT_GRACE` | lamp-voice | ON | Extra startup time on a slow boot helps the lamp become responsive without repeated restarts. | `voice/src/process.rs:127` | — |
| `LAMP_STOP_HEARD` | lamp-voice | REMOVE | The product ships no dedicated stop model to supply this signal. Relying on it would leave interruptions unheard. | `voice/src/bus_out.rs:394` | Keep duplex interruption and existing spoken-stop handling. `voice/src/bus_out.rs` `voice/src/coordinator.rs` `voice/src/stop_words.rs` |
| `LAMP_STOP_WORDS` | lamp-voice | REMOVE | The parallel recognizer missed all six stop attempts over a story. People need dependable interruptions. | `voice/src/stop_words.rs:73` | Keep ordinary barge-in without a parallel stop stream. `voice/src/stop_words.rs` `voice/src/second_provider/worker.rs` `voice/src/coordinator.rs` `voice/src/process.rs` |
| `LAMP_STOP_WORDS_HOLD` | lamp-voice | REMOVE | Waiting to exclude the lamp’s own stop could delay a person. The required stop stream is absent. | `voice/src/stop_words.rs:249` | Keep existing echo handling without a stop hold. `voice/src/stop_words.rs` `voice/src/second_provider/worker.rs` `voice/src/coordinator.rs` `voice/src/process.rs` |
| `LAMP_STOP_WORDS_COMMIT_WAITS` | lamp-voice | REMOVE | Waiting on a disabled stop stream would delay yielding the floor. | `voice/src/stop_words.rs:370` | Keep normal commit timing and interruption handling. `voice/src/stop_words.rs` `voice/src/second_provider/worker.rs` `voice/src/coordinator.rs` `voice/src/process.rs` |
| `LAMP_TRANSCRIPTION_LANGUAGE` | lamp-voice | REMOVE | Only Live consumes this language hint. It cannot make second-route speech clearer. | `voice/src/not_speech.rs:809` | Keep current second-route language selection. `voice/src/not_speech.rs` `voice/src/coordinator.rs` `voice/src/provider_worker.rs` |
| `LAMP_TURNED_AWAY` | lamp-voice | REMOVE | Turning away is no reason to lose a question. Simple call replaces this gaze veto. | `voice/src/turned_away.rs:213` | Retain the normal conversational window. `voice/src/turned_away.rs` `voice/src/second_provider/worker.rs` `voice/src/provider_worker.rs` |
| `LAMP_ASKED_LOOKS` | lamp-voice | REMOVE | Requiring another look for a second quick reply would punish natural conversation and is bypassed. | `voice/src/said_to_me.rs:85`, `voice/src/second_provider/worker.rs:8570` | Keep simple call without counting looks. `voice/src/said_to_me.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/attention.rs` |
| `LAMP_ENDPOINT_PAUSE_JOIN` | lamp-voice | REMOVE | The extra wait still failed [both three-part requests](https://github.com/autonomous-ai/physical-ai/issues/9070) on the lamp and can delay whole questions. | `voice/src/pause_join.rs:56` | Keep normal endpoint decisions without reopening a finished turn. `voice/src/pause_join.rs` `voice/src/process.rs` `voice/src/coordinator.rs` |
| `LAMP_ENDPOINT_PAUSE_SHADOW` | lamp-voice | REMOVE | Measuring pauses in shadow mode changes nothing a speaker hears. | `voice/src/coordinator/endpoint.rs:193` | Keep the active endpoint without shadow logging. `voice/src/coordinator/endpoint.rs` |
| `LAMP_WORKER_SCHEDULING` | lamp-voice | REMOVE | Changing thread priorities could delay capture or controls. The paired timing check has no established gain. | `voice/src/main.rs:13`, `voice/src/process.rs:2032` | Keep inherited worker scheduling. `voice/src/main.rs` `voice/src/process.rs` `voice/src/worker_scheduling.rs` |
| `LAMP_VAD_INPUT` | lamp-voice | REMOVE | A different input could miss speech over playback. Replay alone cannot justify changing what gets heard. | `voice/src/activity.rs:172` | Keep the default speech detector input. `voice/src/activity.rs` `voice/src/process.rs` `voice/src/coordinator.rs` `voice/src/audio_workers.rs` |
| `LAMP_OWN_LINE_KEEPS` | lamp-voice | REMOVE | Protecting the lamp’s own announcement can exclude an interruption. Played trials cannot justify that. | `voice/src/coordinator.rs:243` | Keep current cancellation when someone speaks. `voice/src/coordinator.rs` |
| `LAMP_SAME_VOICE_CALLER_ONLY` | lamp-voice | REMOVE | A real caller lost follow-ups under same-caller matching. [Earlier voice checks](https://github.com/autonomous-ai/physical-ai/issues/2602) also fell from 36 to 31 replies in 38. | `voice/src/second_provider/worker.rs:10680`, `voice/src/second_provider/worker.rs:10697` | Keep caller-only mode off and preserve unrelated identity checks. `voice/src/second_provider/worker.rs` `voice/src/same_voice.rs` `voice/src/process.rs` |
| `LAMP_SPEAKER_STREAM` | lamp-voice | REMOVE | The paired speaker source is disabled in the product. Adding only its receiver gives nobody audio. | `voice/src/say.rs:2215` | Keep stream refusal and existing buffered playback. `voice/src/say.rs` `voice/src/speaker_stream.rs` `voice/src/coordinator.rs` |
| `LAMP_PLAY_URL` | lamp-play | REMOVE | The proposed player relies on streaming into voice. Without that path the listener gets no episode. | `play/src/main.rs:20` | Keep the URL player inactive and normal local playback intact. `play/src/main.rs` `play/src/accept.rs` |
| `LAMP_NO_WORDS_AGAIN` | lamp-voice | REMOVE | A forced second attempt and scripted fallback can replace intentional silence. Played calls do not resolve that ambiguity. | `voice/src/second_provider/worker.rs:5411` | Keep the current handling of empty replies. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_NAME_MOVING_LEAST` | lamp-name | REMOVE | A higher wake threshold during motion could miss someone asking the lamp to stop moving. | `name/src/main.rs:990` | Keep the regular wake threshold during gestures. `name/src/main.rs` |
| `LAMP_VOICE_WORLD_CONTEXT` | lamp-voice | ON | The product owner's own word: the lamp's own mind is told who is in the room (counts and states only), as a living companion would know. | `voice/src/world_told.rs:40` | — |
| `LAMP_VOICE_GOALS` | lamp-voice | REMOVE | These additional tools break the tested function list. Unreliable goal tracking would make promises the lamp cannot keep. | `voice/src/policy_goals.rs:70` | Keep the current tools and conversation preferences. `voice/src/policy_goals.rs` `voice/src/process.rs` `voice/src/tools.rs` |
| `LAMP_SECOND_SEEMS` | lamp-voice | REMOVE | *Original proposal.* With permission, a recent expression can help the mind choose a warmer tone for the person in sight. | `voice/src/seems_told.rs:113` | [Removed by the 21:02 decision][ruling] |
| `LAMP_SECOND_DOING` | lamp-voice | REMOVE | *Original proposal.* Fresh activity from the opted-in desk gives the mind context for a relevant reply without forcing a comment. | `voice/src/doing_told.rs:207` | [Removed by the 21:02 decision][ruling] |
| `LAMP_OWNER_AWAY_KEEP` | lamp-voice | REMOVE | The last owner seen may have left. Assigning a visitor’s words to them could produce an unsettling personal answer. | `voice/src/at_desk.rs:85` | Keep existing face and room attribution without the extended owner fallback. `voice/src/at_desk.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_LIGHT_WHILE_MUTED` | lamp-voice | ON | Someone can still adjust the light from the app while keeping the microphones closed. | `voice/src/ring_light.rs:156` | — |
| `LAMP_MADE_NOTES` | lamp-voice, lamp-control | REMOVE | The note feature also rejects generated skills for how they describe saving. No live evidence supports that veto. | `voice/src/made_skill.rs:6601`, `control/src/runs.rs:134` | Keep existing skill storage and validation without the added note calls. `voice/src/made_skill.rs` `control/src/runs.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/process.rs` |
| `LAMP_MAKE_QUEUE` | lamp-voice | REMOVE | Queued creation exceeds the tested tool size with long builds and has no successful two-request trial. | `voice/src/make_queue.rs:92` | Keep one build at a time and the existing busy response. `voice/src/make_queue.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/tools.rs` |
| `LAMP_MAKE_MAY_RUN_ON` | lamp-voice | REMOVE | The extended build alone exceeds the tool budget. An uncertain promise to finish later is worse than a clear limit. | `voice/src/long_make.rs:98` | Keep the existing creation timeout. `voice/src/long_make.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_MEMORY_EARLY_WORDS` | lamp-voice | REMOVE | Seeing a face later cannot prove who spoke earlier. A mistaken memory would follow the wrong person. | `voice/src/early_words.rs:38` | Keep earlier room turns in their original scope. `voice/src/early_words.rs` `voice/src/process.rs` `voice/src/remember.rs` |
| `LAMP_HISTORY_FORGET` | lamp-voice | REMOVE | The account deletion path lacks a verified store round trip. A person should not be promised a remote deletion. | `voice/src/history_forget.rs:90` | Keep local forgetting and omit remote history requests. `voice/src/history_forget.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/remember.rs` |
| `LAMP_MEMORY_FORGET_NEVER_KEPT` | lamp-voice | REMOVE | A recent refusal can be confused with an older saved fact. There is no clear result for that ambiguous request. | `voice/src/remember/never_kept.rs:65` | Keep the normal clarification when no matching removal is clear. `voice/src/remember/never_kept.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/remember.rs` |
| `LAMP_MEMORY_LINK_USED` | lamp-voice | ON | Linking only facts used in a turn helps the lamp forget one subject without losing an unrelated conversation. | `voice/src/remember.rs:8105` | — |
| `LAMP_KEEP_DATES` | lamp-voice | ON | Saving the calendar date alongside relative wording keeps later recollections anchored to the right day. | `voice/src/remember.rs:8055` | — |
| `LAMP_APP_MEMORY` | lamp-voice | REMOVE | The install check excludes this app context. A single paired exercise cannot establish separation across apps and people. | `voice/src/app_context.rs:70` | Keep conversation independent of live app notes and retain existing deletion support. `voice/src/app_context.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_MEMORY_NOTE_HABITS` | lamp-voice | ON | A known person’s recurring routines give the mind useful context without attributing them to everyone in the room. | `voice/src/remember.rs:8079` | — |
| `LAMP_MEMORY_NIGHTLY_SETTLE` | lamp-voice | REMOVE | The combined corpus found (no sourced figure), with more questions in the changed arm. No clear gain justifies merging memories. | `voice/src/nightly.rs:495` | Keep existing nightly summaries without automatic conflict settlement. `voice/src/nightly.rs` `voice/src/process.rs` `voice/src/remember.rs` |
| `LAMP_MEMORY_ROOM_AFTER_FORGET` | lamp-voice | ON | After someone clears their memories, leaving personal room notes out for the rest of the day helps the lamp respect that request. | `voice/src/remember.rs:15924` | — |
| `LAMP_MEMORY_DONE_IN_PLACE` | lamp-voice | REMOVE | A later affirmation could be applied to an interrupted write. The required confirmation retest is unresolved. | `voice/src/remember/heard.rs:129` | Keep current completed-write matching and confirmation scope. `voice/src/remember/heard.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/remember.rs` |
| `LAMP_MEMORY_NUMBERS_RECALL_FIT` | lamp-voice | REMOVE | Number matching also changes how partial recall is handled. The combined accuracy and privacy result is missing. | `voice/src/remember.rs:21098` | Keep existing heard-word matching and recall limits. `voice/src/remember.rs` `voice/src/process.rs` |
| `LAMP_MEMORY_UNPLACED_SOLE_OWNER` | lamp-voice | REMOVE | A single enrolled owner can still have guests. Unidentified callers must not receive that person’s memories. | `voice/src/remember/sole_owner.rs:39` | Require current attribution for private recall. `voice/src/remember/sole_owner.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/remember.rs` |
| `LAMP_MEMORY_UNPLACED_NO_ASK` | lamp-voice | REMOVE | Prescribing a denial can turn a fixable identity gap into a dead end for the speaker. | `voice/src/remember/unplaced_no_ask.rs:35` | Keep the existing identity clarification and private recall boundary. `voice/src/remember/unplaced_no_ask.rs` `voice/src/process.rs` `voice/src/remember.rs` |
| `LAMP_MEMORY_ROOM_SPEAKER` | lamp-voice | ON | Recording the one identified speaker lets a clear-all request reach their own contributions to shared conversation. | `voice/src/remember.rs:8108` | — |
| `LAMP_NAMED_AGENT_TAKES_LINE` | lamp-voice | REMOVE | Automatically starting work on a name bypasses the mind and can turn a question into an unintended task. | `voice/src/agent_tasks.rs:1911` | Keep normal model tool choice and task confirmation. `voice/src/agent_tasks.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_HISTORY_SEND` | lamp-voice | REMOVE | Remote copies add no immediate conversational benefit and deletion has no verified round trip. | `voice/src/history_send.rs:127` | Keep conversation history local without this uploader. `voice/src/history_send.rs` `voice/src/process.rs` `voice/src/second_provider/worker.rs` `voice/src/remember.rs` |
| `LAMP_CARRY_UNANSWERED_SOUND` | lamp-voice | REMOVE | The longer audio carry previously delayed words by 1 to 2.5 seconds. A hesitant speaker should not have to wait that long. | `voice/src/second_provider.rs:314` | Keep the 1.5-second unanswered audio cap. `voice/src/second_provider.rs` `voice/src/process.rs` |
| `LAMP_DOCTOR_TURNS` | lamp-voice, lamp-apps-manage@, lamp-control | REMOVE | A timing ledger helps developers inspect delays but gives the speaker no faster answer. | `voice/src/turn_ledger.rs:30`, `skills/src/app_package.rs:84` | Keep the turn ledger and its app capability disabled. `voice/src/turn_ledger.rs` `skills/src/app_package.rs` `voice/src/process.rs` `voice/src/coordinator.rs` `control/src/server.rs` `apps/src/main.rs` `apps/src/skills_reader.rs` `control/src/app_yes.rs` |
| `LAMP_APP_HELP` | lamp-voice | ON | An installed app’s own instructions let the lamp explain it accurately without opening it. | `voice/src/app_help.rs:26` | — |
| `LAMP_NAMES_RECORD_TOLD` | lamp-voice | REMOVE | *Original proposal.* After a failed face update, the caller’s own record helps the mind explain which name the lamp actually saved. | `voice/src/known_faces.rs:83` | [Removed by the 21:02 decision][ruling] |
| `LAMP_RENAME_SHORT_YES` | lamp-voice | REMOVE | A quick sound from the wrong face could rename someone. No live trial validates this extra approval path. | `voice/src/second_provider/held_rename.rs:314` | Keep normal rename speaker checks. `voice/src/second_provider/held_rename.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_FACE_NO_ASK` | lamp-voice, lamp-eyes | REMOVE | Skipping permission to remember a face would make an introduction feel intrusive and conflicts with tested enrollment. | `voice/src/known_faces.rs:130`, `eyes/src/photo.rs:537` | Keep explicit face enrollment and confirmation. `voice/src/known_faces.rs` `eyes/src/photo.rs` `voice/src/process.rs` `voice/src/onboarding.rs` |
| `LAMP_FACE_LEARN_LATER` | lamp-voice | REMOVE | A greeting should not trigger an unproven identity interview. The first-return check is missing. | `voice/src/onboarding/learn_later.rs:132` | Keep the existing name and enrollment sequence. `voice/src/onboarding/learn_later.rs` `voice/src/process.rs` `voice/src/second_provider.rs` `voice/src/onboarding.rs` |
| `LAMP_OWNER_LINK` | lamp-voice | REMOVE | Matching a spoken name to a typed one is weak evidence that this is the owner. | `voice/src/owner_link.rs:56` | Keep current owner linking without the spoken-name shortcut. `voice/src/owner_link.rs` `voice/src/process.rs` `voice/src/onboarding.rs` |
| `LAMP_ONBOARDING_NUDGE` | lamp-voice | REMOVE | This nudge can steer a finished setup answer back into another step. No live result establishes better completion. | `voice/src/onboarding.rs:1953` | Keep the existing onboarding transitions. `voice/src/onboarding.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_ONBOARDING_HARNESS_LINE` | lamp-voice | REMOVE | Adding a computer setup pitch to the closing answer makes the introduction sound scripted. | `voice/src/onboarding.rs:1960` | Keep the regular closing without the appended instructions. `voice/src/onboarding.rs` `voice/src/onboarding/harness_line.rs` |
| `LAMP_ONBOARDING_WALK_V2` | lamp-voice, lamp-eyes | REMOVE | The replay never started the new walk. Requiring face learning could strand a new user at setup. | `voice/src/onboarding/walk_v2.rs:76`, `eyes/src/main.rs:1549` | Keep the current introduction and face requirements. `voice/src/onboarding/walk_v2.rs` `eyes/src/main.rs` `voice/src/process.rs` `eyes/src/required_face/runtime.rs` `voice/src/second_provider/worker.rs` `voice/src/onboarding.rs` |
| `LAMP_FACE_EXPRESSIONS_ASK` | lamp-voice | REMOVE | *Original proposal.* Asking once gives someone a clear choice before the lamp uses expressions to adapt its tone. | `voice/src/onboarding.rs:2002` | [Removed by the 21:02 decision][ruling] |
| `LAMP_POLICY_HOLDS_ACTIONS` | lamp-voice | REMOVE | The gate blocked an intended timer and allowed a bystander’s. A second judgment can undo the person’s request. | `voice/src/policy_holds.rs:357` | Keep current action checks without the extra Policy wait. `voice/src/policy_holds.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_FOLLOWS_RUN` | lamp-voice | REMOVE | The extra follow-up exception only changes the rejected action gate. It cannot improve ordinary requests. | `voice/src/policy_holds.rs:358` | Keep normal follow-up handling and action checks. `voice/src/policy_holds.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_REMINDER_WAITS_FOR_POLICY` | lamp-policy, lamp-skills, lamp-voice | REMOVE | Product skills skip the policy check this wait requires. A due reminder should not disappear behind an inactive gate. | `voice/src/reminder_waits.rs:43`, `skills/src/main.rs:1400`, `policy/src/main.rs:541` | Keep current skill scheduling and quiet rules. `voice/src/reminder_waits.rs` `skills/src/main.rs` `policy/src/main.rs` `policy/src/moment.rs` |
| `LAMP_REMINDER_SAID_FIXED` | lamp-voice | REMOVE | Replacing the mind’s wording with a stock announcement risks a mechanical interruption. Only tests support it. | `voice/src/second_provider/worker.rs:4094` | Keep the current reminder wording path and offline fallback. `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_TASKS_ACCOUNTS` | lamp-voice | REMOVE | *Original proposal.* Giving the mind the correct distinction between personal accounts and local reminders helps it send requests to the right place. | `voice/src/agent_tasks.rs:3994` | [Removed by the 21:02 decision][ruling] |
| `LAMP_TASKS_QUESTIONS` | lamp-voice | REMOVE | Forcing a question to another agent can prevent the lamp answering a simple question itself. | `voice/src/agent_tasks.rs:4002` | Keep ordinary tool selection and handoff. `voice/src/agent_tasks.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` |
| `LAMP_TASKS_MACHINE_NAMES` | lamp-voice | REMOVE | *Original proposal.* Using the person’s computer names makes it clear where work is running. | `voice/src/agent_tasks.rs:3995` | [Removed by the 21:02 decision][ruling] |
| `LAMP_TASKS_NOW` | lamp-voice | REMOVE | The extra status function breaks the tested catalog and the two-task trial was inconclusive. | `voice/src/agent_tasks.rs:4008` | Keep existing task and Harness status tools. `voice/src/agent_tasks.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/tools.rs` |
| `Connect SDK (Tasks fast)` | lamp-tasks | REMOVE | The fast model endpoint depends on a developer opt-in. It adds no ordinary conversation. | `tasks/src/think.rs:115`, `msgs/src/kit.rs:14` | Leave fast requests unavailable and preserve the shared SDK choice for other uses. `tasks/src/think.rs` `msgs/src/kit.rs` |
| `LAMP_TASK_NEWS_RETELL` | lamp-voice | REMOVE | *Original proposal.* One retry at a quiet moment lets someone hear a task result they interrupted without restarting the job. | `voice/src/task_news.rs:1169` | [Removed by the 21:02 decision][ruling] |
| `LAMP_WEATHER_BACKUP` | lamp-voice | ON | A second forecast service lets the lamp answer when the usual source is down. | `voice/src/second_provider/worker.rs:2255` | — |
| `LAMP_WEATHER_DOH` | lamp-voice | REMOVE | The extra resolver has no demonstrated recovery on a lamp and could prolong a weather answer. | `voice/src/second_provider/net/public.rs:130` | Keep system name resolution and the forecast fallback. `voice/src/second_provider/net/public.rs` `voice/src/process.rs` `voice/src/second_provider.rs` |
| `LAMP_ACTIONS_DONE` | lamp-actions, lamp-body, lamp-tasks, lamp-voice, lamp-control | REMOVE | Recording action receipts adds work to volume changes without making the lamp respond better. | `ipc/src/actions_done.rs:58`, `ipc/src/action_evidence.rs:98` | Keep current command results without extra event publishers or probes. `ipc/src/actions_done.rs` `ipc/src/action_evidence.rs` `actions/src/main.rs` `actions/src/server.rs` `body/src/bin/lamp-body.rs` `tasks/src/runtime.rs` `voice/src/say.rs` `voice/src/action_evidence.rs` `control/src/server.rs` |
| `LAMP_OPENCLAW_GATEWAY_BY_DEFAULT` | lamp-update, lamp-tasks | REMOVE | The Hermes setting already selects the active gateway. The extra switch cannot make the chosen assistant respond sooner. | `update/src/switches.rs:328`, `update/src/main.rs:1282`, `tasks/src/gateway.rs:227` | Keep selection via LAMP_HERMES_GATEWAY (deploy/product/settings/update.env line 13) and existing launch requests. `update/src/switches.rs` `update/src/main.rs` `tasks/src/gateway.rs` `update/src/openclaw_install.rs` |
| `LAMP_TASKS_STEPS` | lamp-tasks | REMOVE | A developer’s step trace gives no spoken progress and the live transcript check is missing. | `tasks/src/steps.rs:174` | Keep ordinary task progress without continuous step collection. `tasks/src/steps.rs` `tasks/src/runtime.rs` `peek/src/page.rs` |
| `LAMP_TASKS_COMPUTER_TASKS` | lamp-tasks | REMOVE | A trusted computer could confirm work without the person speaking. The paired control path is also off by default. | `tasks/src/runtime.rs:6805` | Keep ordinary task approval and deny computer-prepared work on this route. `tasks/src/runtime.rs` `control/src/server.rs` |
| `LAMP_PEEK` | lamp-peek | REMOVE | A developer dashboard does not help the lamp pay attention to someone in the room. | `peek/src/main.rs:57` | Keep the listener closed by default and preserve the owner’s separate monitor choice. `peek/src/main.rs` `peek/src/lib.rs` `cloud/src/monitor.rs` `setup/src/change.rs` |
| `LAMP_BODY_OWN_RANGES` | lamp-body | REMOVE | Rejecting an arm position can end movement entirely. The register has no successful per-lamp range check for normal gestures. | `body/src/bin/lamp-body.rs:1838` | Keep the existing motion bounds, load checks and stops. `body/src/bin/lamp-body.rs` `body/src/body.rs` |
| `LAMP_BODY_MOVE_QUEUE` (already removed by #10535) | lamp-body | REMOVE | The body test expressly excludes queued motion. Unverified moves could keep going after the person expects a pause. | `body/src/bin/lamp-body.rs:2187` | Keep individual moves and their current stop behavior. `body/src/bin/lamp-body.rs` `body/src/moves.rs` |
| `LAMP_ENERGY_FROM_MODEL` | lamp-cloud | ON | When the owner leaves energy unset, movement can match the personality they chose. | `cloud/src/main.rs:169` | — |
| `--steady-rate` | lamp-eyes | REMOVE | Slower checks on a still face make the lamp slower to follow a small movement. | `eyes/src/main.rs:305` | Keep the current face check rate. `eyes/src/main.rs` |
| `--look-on-change` | lamp-eyes | REMOVE | Skipping checks until the picture changes could delay welcoming a quiet arrival. | `eyes/src/main.rs:312` | Keep checking for faces even when the view seems unchanged. `eyes/src/main.rs` |
| `--leave-still-faces` | lamp-eyes | REMOVE | A distant person sitting still could be treated as furniture. There is no convincing live comparison. | `eyes/src/main.rs:291` | Keep small detections in the normal recognition path. `eyes/src/main.rs` |
| `LAMP_EYES_SPEAKING_DROP_OUTLIER` | lamp-eyes | ON | Discarding one bad measurement helps the lamp keep track of who is talking when a face briefly blurs. | `eyes/src/speaking.rs:237` | — |
| `LAMP_EYES_SPEAKING_SKIP_JUMP` | lamp-eyes | ON | Ignoring a single jump in the face box recovered more talking frames in replay while still faces stayed quiet. | `eyes/src/speaking.rs:239` | — |
| `LAMP_EYES_ASD_LOG` | lamp-eyes | REMOVE | Logging lip and sound scores cannot make the lamp look at the speaker sooner. | `eyes/src/asd.rs:2477` | Keep active speaker detection without per-read traces. `eyes/src/asd.rs` |
| `LAMP_NPU_LOOKS_FIRST` | lamp-npu | REMOVE | Face tracking kept priority, but the busy accelerator rejected ten speaker checks. The benefit to a person talking is uncertain. | `npu/src/main.rs:298` | Keep ordinary accelerator scheduling, CPU fallback and the eyes’ existing look wait. `npu/src/main.rs` `npu/src/looks_first.rs` |
| `LAMP_TURN_TO_ANSWERED` | lamp-eyes | ON | The lamp turns to the one visible speaker as it answers and keeps its aim if it loses track of that face. | `eyes/src/answered.rs:41` | — |
| `--visits` | lamp-eyes, lamp-seen | ON | Remembering how familiar a visitor is makes repeat interactions feel connected. The product already enables this through lamp-seen. | `eyes/src/main.rs:298`, `seen/src/main.rs:801`, `seen/src/visits.rs:28` | — |
| `LAMP_REMEMBER_SPEAKER` | lamp-voice, lamp-eyes | REMOVE | A missed face print could reject a real introduction. The two-person test is unverified. | `voice/src/tools.rs:390`, `eyes/src/remember_speaker.rs:15` | Keep current live enrollment without a required same-line speaker print. `voice/src/tools.rs` `eyes/src/remember_speaker.rs` `voice/src/remember_speaker.rs` `voice/src/second_provider/worker.rs` `voice/src/second_provider.rs` `voice/src/onboarding.rs` `eyes/src/main.rs` |
| `LAMP_PHOTO_SPEAKER` | lamp-eyes | REMOVE | Voice does not supply the identity this new photo check needs. A genuine confirmation could fail. | `eyes/src/photo.rs:527` | Keep the current photo confirmation and expiry. `eyes/src/photo.rs` `eyes/src/main.rs` |
| `LAMP_FACES_PAGE` | lamp-cloud | ON | People can see who the lamp recognizes and remove a mistaken face and its linked memories. | `cloud/src/faces.rs:54` | — |
| `LAMP_MEMORY_EMBED_CACHE` | lamp-memory | REMOVE | Exact repeat questions are rare and the corpus has no demonstrated timing gain. Most people would hear no difference. | `memory/src/semantic.rs:107` | Embed each query as today and keep the local semantic index. `memory/src/semantic.rs` |
| `LAMP_SEEMS_BROW_LOW` | lamp-eyes | REMOVE | A lowered brow might mean concentration. Labeling it distress risks a patronizing reply. | `eyes/src/main.rs:1281` | Keep existing expression scores without this extra inference. `eyes/src/main.rs` `eyes/src/blendshapes.rs` |
| `LAMP_FACE_KNOWN_UNSURE` | lamp-eyes | ON | A privacy guard: a known face stays hidden from every reader of the known file while its print is missing. It protects a person, so it ships on. | `eyes/src/who.rs:2153` | — |
| `--seems-log` | lamp-eyes | REMOVE | Writing a file of expression scores does nothing to improve the person’s interaction. | `eyes/src/main.rs:358` | Keep normal consented expression processing without the measurement file. `eyes/src/main.rs` |
| `LAMP_PRESENCE_FAR` | lamp-eyes | REMOVE | A quiet person across the room could vanish from the count simply by sitting still. | `eyes/src/bus_out.rs:659` | Keep existing distant presence handling. `eyes/src/bus_out.rs` `eyes/src/main.rs` |
| `LAMP_EYES_PITCH_GAZE` | lamp-eyes | REMOVE | Extra head and eye measurements have no direct response here and the product test excludes them. | `eyes/src/bus_out.rs:586` | Keep existing tracked-face fields without extra gaze estimates. `eyes/src/bus_out.rs` `eyes/src/main.rs` |
| `--mouth-on-heard` | lamp-eyes | REMOVE | Waiting for speech before reading mouths may miss the first moments of a short reply. | `eyes/src/main.rs:376` | Keep mesh processing at the usual cadence. `eyes/src/main.rs` |
| `--mouth-runtime` | lamp-eyes | REMOVE | The alternative runtime has a single-crop comparison but no proven improvement in live gaze. | `eyes/src/main.rs:351` | Keep the current accelerator and CPU mesh path. `eyes/src/main.rs` |
| `--stop-least` | lamp-name | REMOVE | The product lacks the dedicated stop model. A threshold alone cannot help someone interrupt. | `name/src/main.rs:137` | Keep the current name model without a separate stop detector. `name/src/main.rs` |
| `--push-watch` | lamp-tasks | ON | The [five-minute rerun](https://github.com/autonomous-ai/physical-ai/issues/5230#issuecomment-6737739762) stayed quiet during work and announced completion exactly once. | `tasks/src/main.rs:82` | — |
| `--engines-ready` | lamp-tasks | REMOVE | A readiness check can stall handoff for eight seconds or block a task. The required live command check is unverified. | `tasks/src/main.rs:88` | Keep ordinary handoff and existing sign-in feedback. `tasks/src/main.rs` `tasks/src/runtime.rs` `tasks/src/harness.rs` |
| `LAMP_EARS_BODY_SOUNDS` | lamp-ears | REMOVE | These scores have no calibrated threshold for a visible reaction. Nobody benefits from more sound classification alone. | `ears/src/privacy_runtime.rs:689` | Keep ordinary room sound classes without extra body-sound scoring. `ears/src/privacy_runtime.rs` `ears/src/body_sounds.rs` |
| `LAMP_MOOD` | lamp-mood | ON | Matching the head and light to a shared breathing rhythm makes the lamp settle and perk up as one object. | `mood/src/main.rs:47` | — |
| `LAMP_SEEN_BURST_15S` | lamp-seen | REMOVE | Faster camera bursts conflict with the tested activity limit and bring no proven conversational gain. | `seen/src/main.rs:510` | Keep the one-minute minimum interval. `seen/src/main.rs` `seen/src/activity.rs` |
| `LAMP_HEAT_BACKOFF` | lamp-seen, lamp-update | ON | Reducing background work when hot helps the lamp stay responsive while someone is talking. | `update/src/heat.rs:33`, `seen/src/heat.rs:35` | — |
| `LAMP_MESSAGES` | lamp-cloud, lamp-voice | REMOVE | Unverified phone delivery and unsolicited news risk a broken conversation across devices. | `voice/src/messages.rs:237`, `cloud/src/chat.rs:49` | Keep existing app controls and spoken turns without the extra chat bridge. `voice/src/messages.rs` `cloud/src/chat.rs` `voice/src/second_provider/worker.rs` `voice/src/coordinator.rs` `voice/src/second_provider.rs` `voice/src/process.rs` |
| `LAMP_REPORT_COUNTERS` | lamp-cloud, lamp-voice, lamp-setup | REMOVE | Sending more counters cannot make an answer arrive sooner. | `setup/src/wifi_counts.rs:61`, `voice/src/turn_time_out.rs:16`, `cloud/src/reports/counters.rs:65` | Keep existing reporting choices and omit the additional counters. `setup/src/wifi_counts.rs` `voice/src/turn_time_out.rs` `cloud/src/reports/counters.rs` |
| `LAMP_GUARD_FROM_APP` | lamp-cloud, lamp-skills | REMOVE | An unverified app command could leave someone unsure whether the lamp is watching the room. | `cloud/src/guard.rs:41`, `skills/src/main.rs:4229` | Keep existing voice control of guard mode. `cloud/src/guard.rs` `skills/src/main.rs` `skills/src/watch.rs` |
| `LAMP_GUARD_NAMES` | lamp-skills | REMOVE | Without a verified consent trial, naming visitors in alerts could undermine trust. | `skills/src/main.rs:2513` | Keep anonymous guard alerts. `skills/src/main.rs` `skills/src/watch.rs` |
| `LAMP_REST_THROUGH_SOUNDS` | lamp-skills, lamp-expression, lamp-voice | REMOVE | The played sleep trials were encouraging, but changing which sounds count could ignore a quiet person. No live evidence resolves that. | `skills/src/main.rs:1278`, `expression/src/main.rs:388`, `voice/src/second_provider/worker.rs:4820` | Keep current rest timers and sound-triggered resets. `skills/src/main.rs` `expression/src/main.rs` `voice/src/second_provider/worker.rs` `voice/src/process.rs` `voice/src/second_provider.rs` `skills/src/lib.rs` `expression/src/runtime.rs` |
| `LAMP_AGENT_NS` | lamp-update | REMOVE | Generic engine wrapping has no demonstrated interaction gain and the named direct engines already use a fenced path. | `update/src/main.rs:1400` | Keep engine-specific installers and existing isolation without automatic wrapping rounds. `update/src/main.rs` `update/src/agent_ns/rounds.rs` |
| `LAMP_WATCH` | lamp-voice | REMOVE | The extra watch tools exceed the tested list. An unverified promise to notice something later is unreliable. | `voice/src/tools.rs:426` | Keep existing skills and notifications without the extra voice tools. `voice/src/tools.rs` `voice/src/watches.rs` `voice/src/second_provider/worker.rs` |
| `LAMP_CONTROL` | lamp-control | REMOVE | A developer server on every lamp would disregard the owner’s choice without improving conversation. | `control/src/main.rs:149` | Keep local admin and app sockets. Preserve explicit SDK opt-in through the shared kit check. `control/src/main.rs` `msgs/src/kit.rs` |
| `LAMP_CONTROL_MUTE_REHOLD` | lamp-control | REMOVE | The paired computer path is normally closed. Automatically muting again could leave the lamp unexpectedly unresponsive. | `control/src/parts.rs:364` | Keep connection-scoped mute and normal manual release. `control/src/parts.rs` |
| `LAMP_APP_REMEMBER` | lamp-control | REMOVE | The product test excludes app writes and one paired exercise does not prove reliable privacy across apps. | `control/src/app_remember.rs:62` | Keep app memory writes disabled and existing deletion rights intact. `control/src/app_remember.rs` `control/src/server.rs` |

## Eight product defaults removed by build 20876

The [15 December product review](https://github.com/autonomous-ai/physical-ai/issues/9961#issuecomment-7727277196) confirmed these eight REMOVE decisions from the [old rules audit](old-rules-audit.md). Stable build 20760 already used these settings, so they are outside the 176 waiting switches counted above. The effects below describe code changes. They do not establish how often a person will notice them.

| Setting in 20760 | Program(s) | Verdict | What changes in 20876 | Removal commit |
|---|---|---|---|---|
| `LAMP_WAIT_KEEPS_ANSWER=on` | lamp-voice | REMOVE | A correction can interrupt the first three seconds of waiting for an answer. A cough can also cut off the answer. | `d7087db399` |
| `LAMP_NAME_NEAR=on` | lamp-voice | REMOVE | The lamp leaves a similar-sounding first word as heard instead of rewriting it to “Lamp”. | `b6e25d8b72` |
| `LAMP_BODY_CALL_NEEDS_LINE=on` | lamp-body | REMOVE | A fresh name signal can turn the head before a spoken line arrives, even if nobody is there. | `56fba298b9` |
| `--faint-floor-db -28` | lamp-voice | REMOVE | A sound below −28 dB can start or interrupt a turn. This includes distant voices and motor noise. | `a633b13848` |
| `LAMP_MAKE_NO_ASKS=on` | lamp-voice | REMOVE | The lamp asks before creating or replacing a skill. | `d3eaf96621` |
| `LAMP_TASK_NO_YES=on` | lamp-control, lamp-services, lamp-skills, lamp-voice | REMOVE | A Store skill’s task or a write by a skill named aloud waits for confirmation. | `06d570503e` |
| `LAMP_PROGRESS_NEWS=still` | lamp-voice | REMOVE | Long tasks no longer trigger timed “still working” announcements. | `d3eaf96621` |
| `LAMP_ONBOARDING_FIRST_TRIES=on` | lamp-voice | REMOVE | Setup finishes without suggesting sample tasks. | `7250b6e014` |

## Product unit lines for ON

These examples record the 14 December plan after the [21:02 decision][ruling]. The current product units live in `os/deploy/product/`. Later changes made some behaviors permanent and removed their assignments.

### lamp-cloud.service

```ini
Environment=LAMP_ENERGY_FROM_MODEL=on
Environment=LAMP_FACES_PAGE=on
```

### lamp-eyes.service

```ini
Environment=LAMP_EYES_SPEAKING_DROP_OUTLIER=on
Environment=LAMP_EYES_SPEAKING_SKIP_JUMP=on
Environment=LAMP_TURN_TO_ANSWERED=on
Environment=LAMP_FACE_KNOWN_UNSURE=on
```

### lamp-health.service

```ini
ExecStart=/opt/lampOS/health/current/lamp-health serve --bus-root /run/lampos-bus --expect board --expect voice --expect eyes --expect body --expect policy --expect name --expect controls --expect expression --expect actions --expect ears --expect memory --expect schedule --expect air --expect tasks --needs tasks=/usr/local/bin/harness --judge-zone skin --online on --reach-probe on --reach-idle on
```

### lamp-mood.service

```ini
Environment=LAMP_MOOD=on
```

### lamp-seen.service

```ini
Environment=LAMP_HEAT_BACKOFF=on
```

### lamp-tasks.service

```ini
ExecStart=/opt/lampOS/tasks/current/lamp-tasks serve --enable --watch --progress --push-wait --close-told --reply-named --harness-as-person --set-up-later --targets-from-machines claude --engines-from-machines --folder-missing --sign-in-by-code --app-socket /run/lampos-tasks/app.sock --dir /var/lib/lampos-tasks/store --socket /run/lampos-tasks/request.sock --voice-socket /run/lampos-tasks/voice.sock --targets /var/lib/lampos-tasks/targets.json --harness /usr/local/bin/harness --push-watch
```

### lamp-update.service

```ini
Environment=LAMP_HEAT_BACKOFF=on
```

### lamp-voice.service

```ini
Environment=LAMP_REACH_PROBE=on
Environment=LAMP_SERVICE_DOWN_LINE=on
Environment=LAMP_OWED_SLEEP_NOTE=on
Environment=LAMP_PRIVACY_LATE_TOLD=on
Environment=LAMP_GUARD_SIGN=on
Environment=LAMP_NIGHT_ASLEEP_FACE=on
Environment=LAMP_BODY_ASK=on
Environment=LAMP_LIMIT_LOCAL_ASKS=on
Environment=LAMP_SECOND_SPEECH_WARM_SOON=on
Environment=LAMP_VOICE_YOUNG_BOOT_GRACE=on
Environment=LAMP_LIGHT_WHILE_MUTED=on
Environment=LAMP_MEMORY_LINK_USED=on
Environment=LAMP_KEEP_DATES=on
Environment=LAMP_MEMORY_NOTE_HABITS=on
Environment=LAMP_MEMORY_ROOM_AFTER_FORGET=on
Environment=LAMP_MEMORY_ROOM_SPEAKER=on
Environment=LAMP_APP_HELP=on
Environment=LAMP_WEATHER_BACKUP=on
Environment=LAMP_VOICE_WORLD_CONTEXT=on
```

### Existing visits wiring in lamp-seen.service and lamp-eyes.service

Keep these existing lines once. Seen writes `LAMP_EYES_VISITS=--visits on` to the environment file. The eyes start line already expands `$LAMP_EYES_VISITS`. Mark the register row ON and leave the fallback intact.

`lamp-seen.service`

```ini
Environment=LAMP_SEEN_ACTIVITY=on
ExecStartPre=/opt/lampOS/seen/current/lamp-seen visits --folder /run/lampos-seen
```

`lamp-eyes.service`

```ini
Environment=LAMP_EYES_VISITS=
EnvironmentFile=-/run/lampos-seen/eyes-visits.env
ExecStart=/opt/lampOS/eyes/current/lamp-eyes --lock-directory /run/lampos-locks/camera --usb 01da:5875 --model /opt/lampOS/eyes/models/face_detection_yunet_2023mar.onnx --recogniser /opt/lampOS/eyes/models/face_recognition_sface_2021dec.onnx --permit-socket /run/lampos-eyes/permit.sock --body-socket /run/lampos-body/gaze.sock --sight-file /run/lampos-eyes/sight.jpg --people /var/lib/lampos-eyes/people.json --who-socket /run/lampos-eyes/who.sock --known-file /run/lampos-eyes/known --mouth-model /opt/lampOS/eyes/models/face_mesh_v2.onnx --seems-blendshapes /opt/lampOS/eyes/models/face_blendshapes.onnx --full-look 1280x960 --sight-from-look on --camera-helper /run/lampos-eyes-camera/camera.sock --photo-dir /run/lampos-photos $LAMP_EYES_VISITS
```
