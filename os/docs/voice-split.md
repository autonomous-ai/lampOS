# Where to split voice

Decision draft for the Vision lead, #10529. Snapshot of `pai-voice` at `d32579c63302ae1d01450662330bf835bb288066`. References start in `crates/voice/src`. The map includes optional paths. A publisher in source does not establish what was enabled on a lamp.

**Proposed boundary.** Ears report what happened. World combines observations. One Policy grants or holds a turn. Only the mind chooses the words or silence. Mouth renders the granted reply and reports what played. A tap, mute or interruption must still work with the mind offline.

## Follow one turn today

1. Capture and speaker workers share a direct echo reference (`audio_workers.rs:1`). The second route opens a listener, sends samples and finishes by request (`second_provider.rs:12016,12139,12188`). Pause results can race final words (`second_provider.rs:12205–12233`).
2. On the simple path, a call wins before the empty-line check. A line with words can follow within 20 seconds of the lamp speaking. A carried call can also qualify (`second_provider/worker.rs:9922–9969`, `follows_on.rs:29,49`). **A different voice can follow up.** Similarity is logged and cannot veto this verdict (`second_provider/worker.rs:12855–12865`, `second_provider/worker/simple_call_tests.rs:2145`). Keep this distinct from the service send check (`owner_voice.rs:1`).
3. The second route can prepare chat early, run tools and stream a reply (`second_provider.rs:16975,21989,22784`, `second_provider/net/chat.rs:1`). Long work has a separate prepare, read-back and confirm path to the tasks socket (`agent_tasks.rs:1–13`). Neither is a bus request for synthesized speech.
4. The queue can still change the answer before synthesis. The provider records text ahead of playback. A cut needs the played sample count to recover what the person heard (`second_provider.rs:29458–29542`, `said_as_heard.rs:1–15`).

## First three PRs, in order (proposal)

1. **Isolate final recognition.** At `second_provider.rs:12188–12233`, extract one request-scoped result containing final words, interim fallback and completion time. Leave speculative chat and filler handling with the caller. Add a test for a retired request finishing during the next turn. Keep late finals and soft trailing words covered by `second_provider/net/stt.rs:2985,3051,3343,3771`.
2. **Separate call evidence from permission.** Give `simple_verdict` one value with call, start time, previous speech end, carry and word-presence facts. Keep the existing verdict as the sole live decision for this PR. Test parity on tap, expiry, stop, different speaker and privacy reset (`second_provider/worker/simple_call_tests.rs:501,648,755,2145,2261`). Include the extra unclaimed-call path at `second_provider/worker.rs:12843–12855`.
3. **Extract the speech sink.** Pass request, ordered text, delivery tags and end flag across one internal boundary immediately before `start_speech` (`second_provider.rs:29537–29542`). Carry cached clips through the same cancellation check (`second_provider.rs:29547–29577`). Add a fake sink asserting exact order and no stale pieces. Guard with `coordinator/tests/playout_start.rs:169,217`, `coordinator/tests/duplex.rs:773` and `second_provider/tests/made_not_on.rs:194,322` for existing upstream wording.

These cuts keep one active path. Move each side to topics once the tests can compare its input and output. Never play two versions of a reply.

## Bus ownership

R includes latest reads and subscriptions. W means publication. Shared adapters are listed with the facts they carry. Braces expand sibling topics. **New** marks proposed topics. Keep turn IDs and privacy generations on the handoffs, discard expired or superseded work, and keep transcript text local to authorized consumers (`bus_out.rs:24–27`, `second_provider.rs:11993–12006`).

### Ears

- R `mic1/audio` for simulation (`bus_capture.rs:1,51`), `ears/level` (`room_floor.rs:230`), `name/{heard,rising}` (`coordinator.rs:7283,7420`), `name/{step,quiet}` (`name_bright.rs:775,801`), `name/near` (`second_provider/worker.rs:10433`), `body/joint_states` and `voice/sound` for caller observations (`second_provider/same_caller.rs:128,140`).
- W selected `mic1/audio` or `mic2/audio`, `voice/heard` pieces and `voice/activity` (`bus_out.rs:14,339–344,1299–1304`, `expression_out.rs:684`).
- **After** keep acoustic I/O, wake evidence and local echo reference. Read `voice/{privacy,mute}`. Add **new** `voice/utterance` once per completed line with timing and wake evidence for World. Retain the external name detector (`second_provider/name_ruler.rs:1–6`). Keep partial text out of action requests.

### Mouth

- R `stop/heard`, `speaker/{audio,state}`, `body/unplug_state`, `selftest/speaker/request` (`coordinator.rs:7413`, `speaker_stream.rs:608`, `requested_audio/runtime.rs:469`, `say/unplug_guard.rs:102`, `coordinator/speaker_tone.rs:63`).
- W `speaker1/play` on the bus device, `selftest/speaker`, `voice/{said,line,playout,progress,sound}` (`bus_speaker.rs:87`, `coordinator/speaker_tone.rs:68`, `bus_out.rs:1299–1306`, `expression_out.rs:689–699`). The text events `voice/said` and `voice/line` cannot prove completion (`bus_out.rs:20–26,1212`).
- **After** keep these ports. Read **new** `voice/speak` from the mind and match its grant on `policy/decisions`. Read `voice/{privacy,mute,activity}` and `controls/touch` for immediate local cancellation. Report completion or cut on `actions/done` and carry the last played sample in a new playout field. Keep the direct stop path independent of topic delivery.

### Mind path and skills

- R `world/state`, `room/{state,activity}`, `voice/state`, `humans/{faces/tracked,seems,doing}`, `expression/state` (`world_told.rs:219`, `bus_out.rs:558,664,701`, `desk_time.rs:87`, `second_provider/worker.rs:2759,2787,4837`).
- R `air/state`, `light/state`, `robot/health`, `body/limits`, `account/state`, `memory/forgot`, `voice/privacy` (`air_told.rs:161`, `light_told.rs:63`, `second_provider/worker.rs:14827–14829`, `owner_voice.rs:772`, `bus_out.rs:1074`, `history_privacy.rs:81`).
- R `camera/image`, `body/{joint_states,hand}`, `controls/touch`, `update/status`, `name/heard`, `ears/level` and check publishers of `eyes/camera_closed` (`look_topic.rs:958,1037`, `onboarding.rs:1662,1990,4016–4017,7682`, `onboarding/near.rs:645–647`).
- R `chat/in`, `attachments/arrived`, `tasks/status`, `policy/decisions`, `schedule/due`, `goals/state`, `reports/state`, `devices/answer`. W `chat/out`, `goals/set`, `reports/request`, `devices/ask` (`messages.rs:372–373`, `attachments.rs:302`, `task_news.rs:1075,1104`, `reminders/consumer.rs:139`, `policy_goals.rs:268,315`, `reports_stop.rs:118,132`, `devices_tools.rs:178–183`).
- R `apps/{context,said,help,tools,called,triggers,took,remember}`. W `apps/{said,call,trigger,remembered}` (`app_context.rs:184,313,351`, `app_help.rs:58`, `app_tools.rs:98–129`, `app_triggers.rs:203–244`, `app_remember.rs:115–116`). W `voice/exchange`, `onboarding/pending` (`bus_out.rs:221,1337`).
- **After** World reads observations and owns `world/state`. Mind reads that, `policy/decisions`, granted `voice/utterance`, `actions/done` and chat. It owns `voice/speak`, `chat/out` and exchange records. Move app, setup, reminder, task, device, search, weather, memory and service operations with their ports to skills. Return facts and receipts to the mind. Retain consent and audience checks at execution.

### Rules

- R `name/step`, `name/heard`, `ears/level`, `humans/faces/tracked`, `mood/state`, `eyes/near`, `skills/ask`, `policy/decisions`, `diagnostics` (`second_provider/name_ruler.rs:172`, `second_provider/worker.rs:9457,9748`, `said_scope.rs:160`, `speak_up.rs:201,204`, `reminder_waits.rs:168–169`, `body_ask.rs:133–134`).
- W `attention/addressed`, `voice/{decision,remarked}`, `memory/rules` (`addressed.rs:248`, `bus_out.rs:175,282`, `rules.rs:885`). The wording checks below run inside the provider.
- **After** no separate rules publisher in voice. World owns address evidence. Memory owns `memory/rules`. Policy reads `world/state`, `skills/ask`, goals and learned rules and writes `policy/decisions`. Retire duplicate local verdicts after consumer migration. Mind alone handles wording.

### Glue

- R `controls/{state,gesture,touch_state,touch}`, `voice/privacy`, `lamp/{pause,online}`, `update/status`. W `voice/{privacy,mute}` (`hand_controls.rs:3218–3238`, `privacy_bus.rs:40,1004,1390`, `coordinator.rs:2061,18741`, `coordinator/give_way.rs:144`).
- Ring R `light/{command,state,test,request,mark}`, `output/caps`, `controls/touch_state`, `humans/faces/tracked`, `mood/state`, `update/status`, `expression/state`, `body/{unplug_request,unplug_state}`, `expression/unplug_state`. W `light/{state,drawn,reached,outranked,mark_drawn}`, `ring/unplug_state` (`ring_light.rs:312–317,397–401`, `ring_mark.rs:57–59`, `ring_caps.rs:125`, `ring_head.rs:70`, `ring_sight.rs:56`, `ring_mood.rs:62`, `ring_update.rs:408–417`, `ring_unplug.rs:8–9,26–40,60–69`).
- W `room/state`, `diagnostics`, `voice/{state,link,turn,timing,turn_record,turn_accounting,turn_time}` (`bus_out.rs:94,148,1130,1303,1373`, `expression_out.rs:679`, `turn_ledger.rs:985,990`, `turn_time_out.rs:28`).
- **After** give controls and privacy their own mute and privacy publishers, the ring actor its light ports, World the room estimate and turn state, and a recorder the turn and timing reports. Keep diagnostics with their producers. Remove the cross-device coordinator once owners can stop independently.

### Decisions embedded in mixed modules today

| Check | Effect and source |
|---|---|
| Simple call and short replies | Remove the decline tool, hold lone words conditionally, allow a missed call to carry (`second_provider/worker.rs:790,1831,12843`). |
| Setup and recognition | Accept a pending walk answer outside the usual window, strip endpoint fillers (`second_provider/worker.rs:12675`, `second_provider.rs:12205`). |
| Distress and memory | Add a care instruction or clip, withhold from summary, check a claim that something was saved (`second_provider.rs:15350–15373,22567,29015–29021`). |
| Unsupported answer | Check personal uncertainty, live lookup needs and action claims before release (`second_provider.rs:22515,23202,26535`). |
| Tool text or decline | Detect spoken function syntax or a decline in words. Drop bare calls, decline on the special call and skip pieces without letters or digits (`second_provider.rs:25336,25359,29487–29503`). |
| Skill state | Hold a choice, ask another model about activation, replace a claim or append a correction on timeout (`second_provider.rs:22675–22733,29458–29473`). |
| Tool round ends | Force words after the cap, substitute an empty-answer line, select a short result or continue a holding answer (`second_provider.rs:24336,27026,28605,29173`). |
| Limits and setup | Answer time or matched commands locally, give setup control of reply pieces, act on a claim to stop observing (`second_provider.rs:11508–11549,29344,29503–29514`). |

## What leaves the speech queue (proposal)

- Move caller intent, continuation, silence, tool choice and recovery to the mind. Delete forced-tool phrase matching, canned waiting and completion lines, retry prompts at the call cap and empty-answer substitutions (`second_provider.rs:155,1013–1018,1374,22215,28605`). Keep nonverbal reflexes local.
- Give the mind action receipts, lookup evidence, save outcomes and current skill state. Delete the second claim judge and its timeout correction (`second_provider.rs:22556,22675–22759`). Preserve tests for refused actions and failed writes as mind and skill contracts (`second_provider/tests/action_claim.rs:214,245`).
- Move setup wording, decline handling and distress responses to the mind. Delete queue-side phrase substitution and inferred actions such as stopping observation from generated prose (`second_provider.rs:29344,29458–29514`). Use explicit skill commands. Keep authorization, privacy, cancellation and hardware limits outside language generation.

## File inventory

All 628 Rust files, 859,060 lines by `wc -l`, including inline tests. Here only, `path:N` means `path.rs` lines 1 through N. Each row groups related jobs in file order. Mixed files appear once under their primary job. The separate checks below exercise the behavior named by each path.

### Ears

| Job | File and lines |
|---|---|
| Capture and worker loops, CPU placement, busy or silent mic | `audio_workers:3890` `bus_capture:307` `capture_cores:216` `mic_holder:235` `silent_capture:156` |
| Measure speech, floor, quiet lines and pre-roll | `activity:2123` `room_floor:561` `coordinator/line_speech:202` `coordinator/quiet_line:300` `unstarted_frames:606` |
| Time pauses, confirm endpoints and request early final text | `coordinator/early_end:410` `coordinator/early_finalize:186` `coordinator/endpoint:480` |
| Prime, hold and recover the playback reference, detect returning words | `reference:1449` `reference/prime:93` `reference/hold:144` `reference/recovery:800` `second_provider/own_echo:1160` |
| Measure wake sound, wordless calls and speaker continuity | `name_bright:1837` `second_provider/wordless_call:250` `same_voice:2059` `second_provider/same_caller:403` |
| Stream recognition with vocabulary hints and level measurements | `second_provider/net/stt:3995` `second_provider/net/key_terms:361` `second_provider/net/stt/sent_level:236` |

### Mouth

| Job | File and lines |
|---|---|
| Split phrases, apply delivery tags, synthesize audio | `second_provider/net/sentences:544` `second_provider/speech_tags:536` `second_provider/net/tts:3056` `second_provider/net/gemini_tts:505` `second_provider/net/phonon_tts:482` |
| Serve speech requests, cache audio and record completion | `say:9458` `say/tts_cache:3541` `say/observe:96` |
| Check audience and unplug state before playback | `say/alone_guard:123` `say/unplug_guard:290` |
| Queue, stream and account for accepted playback | `playback:736` `speaker_stream:1206` `bus_speaker:232` `receipt_history:449` `said_as_heard:313` |
| Admit interruptions, pause and cancel locally | `admission:1663` `turn_taking:3225` `listen_gaps:385` `coordinator/hand:107` |
| Bind requested recordings to the turn | `requested_audio:571` `requested_audio/runtime:2056` `coordinator/requested_media:302` |
| Render tap cue and test tone, measure speaker response | `head_cue:520` `coordinator/speaker_tone:247` `speaker_check:305` |

### Mind path and skills

| Job | File and lines |
|---|---|
| Drive Live and second routes, bridge coordinator to provider | `provider_worker:15886` `coordinator/second:2128` `second_provider:30334` `second_provider/worker:32981` |
| Stream model calls and connect recognition, chat and speech | `second_provider/services:4322` `second_provider/net:1160` `second_provider/net/chat:3148` |
| Select relay routes, race connections, track link and stages | `second_provider/link:672` `second_provider/net/routes:470` `second_provider/net/race:562` `second_provider/net/watch:89` `second_provider/stage_clocks:61` |
| Configure model, language, voice and character | `config:912` `second_config:2759` `language:1700` `turn_language:75` `chosen_voice:162` |
| Open scoped sessions, retain rounds and recent turns | `session_fact:75` `session_person:583` `scoped_session:78` `thread:6560` `thread/recent_turn:264` `second_provider/kept_round:450` |
| Summarize, send and forget history under privacy controls | `conversation_summary:1131` `history_send:1510` `history_privacy:134` `history_forget:2155` `second_provider/net/history:579` `second_provider/after_forget:768` |
| Read account, person, place and owner identity | `person:1906` `owner_place:502` `owner_link:431` `owner_voice:1481` `known_faces:10803` `known_faces/owner_presence:301` |
| Scope memory, assign earlier words and match speakers to faces | `memory_scope:4277` `remember_speaker:1380` `follows_face:675` `early_words:331` `speaking_faces:3679` `lamp_lines_owner:296` |
| Read and write memory, retry notes and run nightly consolidation | `remember:52029` `second_provider/worker/memory_note_retries:1556` `nightly:1284` `nightly_prompt:286` `nightly_summary:102` `tiers_night:612` |
| Provide time, room, desk and world context | `local_time:1327` `room_told:2403` `desk_time:253` `world_told:499` `at_desk:493` |
| Describe activity, mood, health, air and light | `doing_told:401` `seems_told:222` `health_told:628` `air_told:354` `light_told:185` |
| Supply agent, staff, FAQ and unavailable-tool context | `agent_switch_told:55` `staff_note:200` `faq_now:112` `without_a_tool:376` |
| Route app text, photos and visual questions | `messages:1452` `attachments:381` `photo_faces:728` `sight:1040` `visual_context:461` `look_topic:1064` |
| Provide look results, track searches and hand input | `look_told:317` `coordinator/look_note:182` `search_pushed:409` |
| Expose tools and run skill exercises | `tools:10475` `session_tools:1255` `tool_turns:1276` `tools/walk_runtime:1991` `use_skill:1431` |
| Fetch search and weather results | `second_provider/net/public:1200` `second_provider/net/search:1314` `second_provider/net/weather:1853` `second_provider/net/weather/met:834` |
| Submit agent tasks, report news, stop and sign in | `agent_tasks:19408` `task_news:8177` `task_stop:2375` `sign_in:4721` |
| Call connected services and devices, retain read IDs and contacts | `services:5175` `services_told:292` `service_contacts:666` `service_read_ids:387` `devices_tools:578` |
| Store, explain, trace and redo service writes | `service_records:1190` `service_records/linked:726` `service_records/source:444` `service_records/told:951` `service_records/redo:478` |
| Record task, agent, reminder and SDK activity | `service_records/task_rows:657` `service_records/agent_rows:1054` `service_records/reminder_rows:586` `service_records/sdk_counts:554` |
| Read app context and help, exchange tools, triggers and facts | `app_context:1230` `app_help:174` `app_tools:812` `app_triggers:482` `app_remember:349` |
| Build skills from app text or uploads, locally or by agent | `app_make:2367` `upload_skill:1034` `upload_agent:1049` `make_skill_local:21400` `make_skill_agent:2345` |
| Queue and track builds, including long jobs | `make_queue:1380` `second_provider/worker/make_queue_runs:326` `long_make:1248` `made_counts:439` `just_made:1455` |
| Define, list, edit, remove, enable and run skills | `made_skill:23294` `made_list:248` `made_change:527` `made_remove:1644` `made_turn:1821` `made_run:2064` |
| Schedule, consume and deliver reminders including offline audio | `reminders:1254` `reminders/consumer:1417` `reminders/transport:1382` `reminders/scheduling:72` `offline_rings:468` `ring_clips:1041` |
| Watch conditions, stop reports, set goals and request sleep | `watches:828` `reports_stop:491` `policy_goals:815` `sleep_asked:170` |
| Run setup, walk and skill steps, persist progress | `onboarding:16904` `onboarding/walk_v2:2048` `onboarding/skill:458` `onboarding/storage:2283` `onboarding/walk_v2/bench_guards:467` |
| Check setup hardware, movement, distance and privacy | `onboarding/hardware:128` `onboarding/giving_way:781` `onboarding/near:1870` `onboarding/privacy:915` |
| Enroll faces and reconcile or forget setup state | `onboarding/required_face:1570` `onboarding/required_face/driver:2169` `onboarding/required_face/proof:3` `onboarding/required_face/store:166` `onboarding/required_face_flow:2806` `onboarding/reconcile:873` `onboarding/forget:223` |

### Rules that decide, prompt or replace words

| Job | File and lines |
|---|---|
| Judge address, gaze, priority and turns away | `attention:9593` `addressed:774` `said_to_me:1192` `turned_away:342` `asker_first:553` |
| Match name position and sound, log faint calls, join late names | `second_provider/name_rule:2634` `second_provider/name_ruler:1630` `second_provider/name_words:271` `faint_named:369` `coordinator/open_name:178` |
| Choose follow-ups by time, voice, wording and whether about the lamp | `name_or_follow_up:161` `follows_on:95` `going_on_same_one:64` `untied_going_on:921` `remark_about_it:271` `remarks:211` |
| Delay unfinished speech, join pauses, classify waiting sounds and retry silence | `unfinished_words:468` `pause_join:200` `wait_words:744` `hand_wait:665` `second_look:468` |
| Cue calls and cut-ins, recover wordless or misheard interruptions | `called:310` `cut_in_told:225` `cut_in_wordless:254` `misheard_hum:94` |
| Recognize stops, choose target and fixed acknowledgement | `stop_words:4180` `stop_scope:670` `spoken_stop:353` |
| Check output scope, policy holds, quiet hours and reminder priority | `said_scope:791` `policy_holds:1073` `second_provider/policy:430` `told_when_asked:339` `reminder_waits:472` `provider_worker/reminder_policy:486` |
| Interpret learned rules, confirm observation and handle distress | `rules:1585` `seen_yes:2785` `care_line:895` |
| Filter non-speech and unsupported actions or live figures, retry uncertainty | `not_speech:1966` `action_claim:5426` `live_fact:2339` `dont_know:494` |
| Detect holding replies, continue them, prompt more conversation or speak up | `holding_answer:566` `coordinator/holding:380` `opens_further:675` `speak_up:519` |
| Force visual lookup, insert holding words and prioritize looking | `look_asked:1204` `look_at_once:232` `look_first:253` |
| Recognize memory requests, dates, corrections and heard claims | `remember/asked:291` `remember/dates:1541` `remember/doubted:835` `remember/heard:2089` |
| Decide guest, name, face, role and sole-owner attribution | `remember/guest:248` `remember/named:416` `remember/needs_face:436` `remember/role:792` `remember/sole_owner:77` |
| Check missing saves, log counts, date events and handle past or unplaced facts | `remember/never_kept:322` `remember/noted:337` `remember/observe_past:384` `remember/on:637` `remember/unplaced_no_ask:77` |
| Fast-track or silently keep facts, isolate acknowledgement tests and hold renames | `keep_at_once:232` `keep_quietly:1602` `remember_no_wait:122` `second_provider/held_rename:1130` |
| Force schedule, reminder, scene and creation tools from words | `tools/schedule_asked:620` `tools/reminders_asked:504` `tools/skill_asked:582` `tools/make_skill_asked:856` `going_on_asks:73` |
| Choose reminder owner, recognize recurring asks and named skills | `tools/schedule_whose:543` `skill_recurring:372` `skill_named:2159` `skill_named/speech:97` |
| Explain skills, select result words, resolve clashes and correct false activation | `skill_about:1791` `skill_words:1141` `made_clash:2554` `made_not_on:345` |
| Offer existing skills, suppress questions, reroute refusals and adjust build lines | `make_core_offer:974` `make_no_asks:1233` `make_no_cannot:3024` `second_provider/worker/made_line:461` |
| Require task or write consent and report earlier writes | `skill_task_yes:2626` `skill_write_yes:2792` `run_write_yes:843` `skill_writes_told:281` |
| Choose setup wording, language and later invitations | `onboarding/in_language:4585` `onboarding/legacy_words:68` `onboarding/harness_line:250` `onboarding/learn_later:522` |
| Handle cost pressure, usage-limit words and local answers | `day_shed:302` `second_provider/usage_limit:300` `second_provider/limit_local:336` |
| Choose failure and body notices, count refusals | `coordinator/notices:1156` `coordinator/key_refusals:139` `coordinator/model_refusing:326` `body_ask:355` |

### Glue

| Job | File and lines |
|---|---|
| Declare modules, parse options, launch and supervise workers | `lib:311` `main:1089` `options:2453` `process:6356` `process/ring_startup:231` `coordinator:24870` `coordinator/service:1313` |
| Transport control and audio, track capacity and availability | `wire:1037` `transport:1600` `provider_flow:131` `provider_link:1037` `coordinator/cloud:1188` |
| Start, pace, schedule, lock and stop workers | `open_at_start:491` `quiet_pace:108` `worker_scheduling:161` `code_lock:515` `termination:167` `peer_stop:455` `coordinator/cleanup:227` `coordinator/give_way:557` |
| Manage mute, paired turns, hand input and slide wiring | `control_mute:333` `control_turn:732` `hand_controls:3393` `slide_wake:141` `slide_wiring:208` |
| Read privacy state, bridge gaps, indicate and gate restart | `physical_privacy:102` `privacy:265` `privacy_bus:4424` `privacy_gap:415` `privacy_indicator:1037` `service_privacy:804` `service_privacy_controls:2554` |
| Publish facts, timings and accounting | `bus_out:3185` `expression_out:1467` `turn_ledger:2102` `turn_time_out:69` `turn_times:942` `first_output:663` `action_evidence:256` |
| Track sessions, metadata and bounded file reads | `session_lifetime:220` `session_state:534` `session_reader:586` `service_trace:1102` `others_file:161` |
| Collect diagnostics, marks, stalls and cost | `diagnostic_control:244` `diagnostics:1733` `marked:423` `stalls:1182` `stage_cost:271` `day_tally:904` `short_turns:365` `setup_journal:309` |
| Configure, inspect, supervise and close camera | `camera_config:187` `camera_inspect:440` `camera_inspect/supervision:661` `camera_worker:672` `camera_worker/linux:74` `camera_worker/shutdown:269` `coordinator/camera:711` |
| Drive body and qualify head motion | `body_link:1209` `coordinator/motor:1059` `coordinator/motor/head:219` `head_qualification:781` |
| Run ring worker, trace and coordinate cues | `ring_worker:2077` `ring_wire:244` `choreography:1468` `coordinator/optional_ring:837` `coordinator/ring_trace:312` |
| Arbitrate light, caps, marks and requests | `ring_light:1852` `ring_caps:457` `ring_mark:332` `ring_requests:505` |
| Show face, touch, gaze, mood, sleep, night, unplug and update | `ring_face:2544` `ring_head:247` `ring_sight:205` `ring_mood:263` `ring_asleep:1351` `ring_night:518` `ring_unplug:367` `ring_update:794` |
| Run fixtures, probes, replays and route checks | `fixture_provider:1970` `scenario_clock:543` `replay:210` `transport_probe:430` `memory_probe:610` `day_tally/replay:441` `second_provider/probe:1041` `second_provider/worker/route_checks:166` |
| Retain test vocabulary and retired log hook | `test_words:75` `cut_in_prompt_log:52` |

### Separate test files, probes and examples

| Job | File and lines |
|---|---|
| Test coordinator/tests | `coordinator/tests/action_evidence:1100` `coordinator/tests/call_wait:316` `coordinator/tests/duplex:3868` `coordinator/tests/early_end:2031` `coordinator/tests/endpoint_session:3612` |
| Test coordinator/tests | `coordinator/tests/failure_notice:1646` `coordinator/tests/fixture_at:124` `coordinator/tests/hand_controls:4858` `coordinator/tests/holding_answer:344` `coordinator/tests/pilot_faults:3693` |
| Test coordinator/tests | `coordinator/tests/playout_continuity:446` `coordinator/tests/playout_start:486` `coordinator/tests/prologue_leases:245` `coordinator/tests/provider_pair:1756` `coordinator/tests/provider_terminal:1099` |
| Test coordinator/tests | `coordinator/tests/reminder_roundtrip:464` `coordinator/tests/reminders:2320` `coordinator/tests/requested_audio:2123` `coordinator/tests/say:2592` `coordinator/tests/second_route:8929` |
| Test coordinator/tests | `coordinator/tests/service:126` `coordinator/tests/service_mute:723` `coordinator/tests/speaker_lapse:190` `coordinator/tests/speaker_tone:154` `coordinator/tests/startup_cues:212` |
| Test coordinator/tests | `coordinator/tests/termination:1342` `coordinator/tests/tool_look:510` `coordinator/tests/turn_taking:3132` `coordinator/tests/wait_leases:61` |
| Test second_provider/tests | `second_provider/tests/action_claim:2105` `second_provider/tests/after_forget:201` `second_provider/tests/agent_tasks_named:864` `second_provider/tests/app_context_note:144` `second_provider/tests/app_triggers_in_code:551` |
| Test second_provider/tests | `second_provider/tests/care_turn:308` `second_provider/tests/checking_line:200` `second_provider/tests/clash_note:200` `second_provider/tests/code_yes_name_only:232` `second_provider/tests/cut_to_a_person:152` |
| Test second_provider/tests | `second_provider/tests/day_shed_held:30` `second_provider/tests/decline_silent:303` `second_provider/tests/desk_noticing_state:246` `second_provider/tests/dont_know:356` `second_provider/tests/exchange_words:105` |
| Test second_provider/tests | `second_provider/tests/face_sticky:213` `second_provider/tests/first_at_mark:62` `second_provider/tests/follow_up_verdicts:102` `second_provider/tests/forces_past_name:104` `second_provider/tests/guest_words:193` |
| Test second_provider/tests | `second_provider/tests/held_consent:274` `second_provider/tests/held_forget:2901` `second_provider/tests/held_rename:853` `second_provider/tests/held_save:762` `second_provider/tests/history_keeps_calls:567` |
| Test second_provider/tests | `second_provider/tests/just_made_note:378` `second_provider/tests/keep_whole:370` `second_provider/tests/limit_local:565` `second_provider/tests/live_fact:1643` `second_provider/tests/look_at_once:781` |
| Test second_provider/tests | `second_provider/tests/look_first:468` `second_provider/tests/made_line:141` `second_provider/tests/made_not_on:386` `second_provider/tests/made_turn_said:982` `second_provider/tests/make_begun_line:1201` |
| Test second_provider/tests | `second_provider/tests/music_current:495` `second_provider/tests/music_policy:480` `second_provider/tests/music_scope:350` `second_provider/tests/music_warm_name:131` `second_provider/tests/name_carries:2612` |
| Test second_provider/tests | `second_provider/tests/name_near:685` `second_provider/tests/name_words_rule:230` `second_provider/tests/needs_face_said:247` `second_provider/tests/not_for_me_words:295` `second_provider/tests/nudge_claim:256` |
| Test second_provider/tests | `second_provider/tests/opens_further:83` `second_provider/tests/pause_chat:290` `second_provider/tests/pause_join:792` `second_provider/tests/person_scope_seen:11033` `second_provider/tests/policy:662` |
| Test second_provider/tests | `second_provider/tests/read_back_words:237` `second_provider/tests/recall_line:147` `second_provider/tests/remember_speaker:343` `second_provider/tests/remove_words:728` `second_provider/tests/round_one_forced:187` |
| Test second_provider/tests | `second_provider/tests/schedule_change:917` `second_provider/tests/sent_write:2120` `second_provider/tests/setup_input:541` `second_provider/tests/short_done:1261` `second_provider/tests/short_sound_name:156` |
| Test second_provider/tests | `second_provider/tests/skill_claim:910` `second_provider/tests/skill_named_words:1475` `second_provider/tests/skill_yes_carry:292` `second_provider/tests/split_make:569` `second_provider/tests/stage_clocks_test:253` |
| Test second_provider/tests | `second_provider/tests/task_yes_in_code:506` `second_provider/tests/task_yes_words:318` `second_provider/tests/unplayed_join:827` `second_provider/tests/wake_not_name:423` `second_provider/tests/words_after_cap:143` |
| Test provider_worker/tests | `provider_worker/tests/catalog:378` `provider_worker/tests/desk_noticing:187` `provider_worker/tests/held_consent:346` `provider_worker/tests/holding_answer:263` `provider_worker/tests/names:79` |
| Test provider_worker/tests | `provider_worker/tests/person_name:515` `provider_worker/tests/policy_holds:1031` `provider_worker/tests/reminders:1020` `provider_worker/tests/review_2026_10_14:1303` `provider_worker/tests/sounds:434` |
| Test provider_worker/tests | `provider_worker/tests/spoken_to:2117` |
| Replay or measure second_provider/probe | `second_provider/probe/cache:377` `second_provider/probe/cut_in:562` `second_provider/probe/doubt:503` `second_provider/probe/face_question:291` `second_provider/probe/handover:373` |
| Replay or measure second_provider/probe | `second_provider/probe/held_yes:266` `second_provider/probe/keep_quietly:679` `second_provider/probe/kept_earlier:397` `second_provider/probe/make_asks:926` `second_provider/probe/nightly:823` |
| Replay or measure second_provider/probe | `second_provider/probe/quality:564` `second_provider/probe/recall_first:370` `second_provider/probe/reminders:338` `second_provider/probe/says_kept:478` `second_provider/probe/tools:1887` |
| Replay or measure second_provider/probe | `second_provider/probe/when_asked:461` `second_provider/probe/wire:2817` |
| Test onboarding | `onboarding/explicit_start_tests:436` `onboarding/giving_way_flow_tests:1101` `onboarding/near_flow_tests:3107` `onboarding/privacy_flow_tests:974` `onboarding/required_face/driver_tests:1169` |
| Test onboarding | `onboarding/required_face/tests:1499` `onboarding/required_face_flow/tests/checkpoint_reconcile_tests:1614` `onboarding/skill/tests:692` `onboarding/walk_end_to_end_tests:669` `onboarding/walk_v2/tests:1047` |
| Test second_provider/worker | `second_provider/worker/busy_follow_up_tests:405` `second_provider/worker/cut_in_said_to_me_tests:132` `second_provider/worker/kept_name_callback_tests:939` `second_provider/worker/near_lamp_name_tests:32` `second_provider/worker/recent_turn_tests:97` |
| Test second_provider/worker | `second_provider/worker/simple_call_tests:2357` |
| Integration tests | `../tests/it/admission:1019` `../tests/it/call_wait:171` `../tests/it/camera_config:110` `../tests/it/camera_runtime:1336` `../tests/it/capture_hold_worker:2237` |
| Integration tests | `../tests/it/core:242` `../tests/it/diagnostics:704` `../tests/it/disk_flush:61` `../tests/it/end_lead:329` `../tests/it/end_silence:82` |
| Integration tests | `../tests/it/endpoint_confirmation:1157` `../tests/it/expression_out:459` `../tests/it/first_control_message:86` `../tests/it/first_words:100` `../tests/it/fixture_provider:1310` |
| Integration tests | `../tests/it/light_call:93` `../tests/it/main:38` `../tests/it/music_turns:271` `../tests/it/news_told:414` `../tests/it/privacy_controls:652` |
| Integration tests | `../tests/it/privacy_pipeline:818` `../tests/it/privacy_state:72` `../tests/it/privacy_worker:1714` `../tests/it/process:241` `../tests/it/progress_news:740` |
| Integration tests | `../tests/it/provider_config:367` `../tests/it/reference_link:259` `../tests/it/reference_prime:438` `../tests/it/review_2026_10_14:168` `../tests/it/ring_worker:2270` |
| Integration tests | `../tests/it/soft_start:125` `../tests/it/spawns:34` `../tests/it/speaker_lapse_worker:665` `../tests/it/typed_memory:98` `../tests/it/unfinished_wait:259` |
| Integration tests | `../tests/it/visual_options:91` |
| Replay or measure examples | `../examples/admission_latency:82` `../examples/day_tally_replay:69` `../examples/duplex_lab:451` `../examples/head_qualification_operator:233` `../examples/hearing_replay:201` |
| Replay or measure examples | `../examples/name_rule_replay:156` `../examples/probe_handover:29` `../examples/reference_pace:254` `../examples/render_line_second:257` `../examples/ring_process_probe:231` |
| Replay or measure examples | `../examples/stop_words_stt_replay:1253` |
| Check release pairing, cache and absent probes or text | `../tests/memory_probe_absent:54` `../tests/release_pair/fixture:784` `../tests/release_pair:47` `../tests/role_cache:222` `../tests/short_line_text_absent:52` |
| Test module behavior | `agent_switch_told/tests:65` `app_help/tests:153` `app_tools/tests:734` `app_triggers/tests:544` `attachments/tests:307` |
| Test module behavior | `care_line/tests:409` `conversation_summary/tests:1475` `coordinator/long_make_walk_tests:328` `coordinator/motor/tests/native_head:543` `coordinator/motor/tests:1655` |
| Test module behavior | `coordinator/optional_ring_tests:1128` `coordinator/renewal_stall_tests:243` `coordinator/ring_trace_tests:676` `coordinator/setup_input_tests:193` `coordinator/stream_turn_tests:162` |
| Test module behavior | `day_shed/tests:101` `devices_tools/tests:745` `hand_controls/tests:5110` `history_send/tests:1209` `known_faces/owner_presence_tests:939` |
| Test module behavior | `long_make/tests:302` `look_topic/tests:1095` `made_change/tests:632` `make_no_asks/tests:1323` `memory_probe_tests:480` |
| Test module behavior | `nightly_summary_tests:392` `nightly_tests:1242` `process/ring_startup_tests:625` `process/switch_census_tests:937` `provider_flow/tests:577` |
| Test module behavior | `reference/recovery_tests:1142` `remember/guest_tests:412` `reminders/consumer/roundtrip_tests:593` `reminders/consumer/tests:2872` `reminders/tests:951` |
| Test module behavior | `say/observe/tests:445` `second_provider/tests:27871` `service_contacts/tests:471` `service_read_ids/tests:291` `service_records/redo/tests:914` |
| Test module behavior | `service_records/source/tests:479` `service_records/tests:647` `service_records/told/linked_tests:268` `service_records/told/tests:862` `session_reader/tests:1021` |
| Test module behavior | `tiers_night_tests:455` `tools/schedule_integration_tests:516` `transport_probe_tests:511` `upload_agent/tests:719` `visual_context/tests:383` |
| Test module behavior | `watches/tests:694` |
