// Every topic and service by name, for an editor to complete: `api` from @autonomous-ai/physical-ai.
//
//   import * as pai from "@autonomous-ai/physical-ai";
//   await pai.connect("lamp-xxxx.local");
//   console.log(await pai.api.topics.room_presence.latest());
//   console.log(await pai.api.services.voice_say.call({ text: "Hello" }));
//
// Made by sdk/reference/gen.py from the same sources as the reference; do not edit by hand.

import { Service, Topic } from "./names.js";

export const topics = Object.freeze({
  /** Whether this lamp's login is no longer accepted (`signed_out`) and how long that has lasted (`for_s`), said by `pai-cloud` with `PAI_SERVICES=on` and read by the voice to remove the owner's kept vo… */
  account_state: new Topic("account/state"),
  /** Optional v2 capability and closed-prefix counters for one observation publisher boot, including loss, rejection, unknown source intervals and the quiet tail. */
  actions_coverage: new Topic("actions/coverage"),
  /** A direct socket's terminal reply or Body intake: fixed server/caller class, operation, outcome/reason, elapsed microseconds and a server-assigned request count. */
  actions_done: new Topic("actions/done"),
  /** An add-on's say past the judge's rules, put to the policy (#2530 part 2, addons.md): the proposal's number, the add-on, its `why` and how `sure` it said it was. */
  addon_ask: new Topic("addon/ask"),
  /** The add-ons' judge on one proposal (addons.md, #2530): the proposal's number, the add-on, its act, `kept` or `dropped`, `by` `rule` (or `jev` for a say, later), and why in at most 200 bytes. */
  addon_decision: new Topic("addon/decision"),
  /** A partner's add-on suggests what the lamp might do (addons.md): the proposal's number (`pai-skills`' monotonic clock in µs), the add-on's name and version as `pai-skills` loaded them, the act (`say`… */
  addon_proposal: new Topic("addon/proposal"),
  /** The air at the lamp's sensor, from pai-air (air.md): particles under 1, 2.5, 4 and 10 µm (µg/m³), humidity and temperature inside the base (warmed by the lamp, not the room's), carbon dioxide (ppm)… */
  air_state: new Topic("air/state"),
  /** A tool call the model made, as checked by the voice: the voice's own `call` id (`app-<boot>-<request>-<n>`, never reused), the `app`, the tool's `name` and its checked `args` (an object of at most… */
  apps_call: new Topic("apps/call"),
  /** A call's answer: its `call` and `app`, and exactly one of the app's `result` (an object of at most 2,048 bytes) and an `error` line (the app's own, or the lamp's word: timeout, too_long, busy, priv… */
  apps_called: new Topic("apps/called"),
  /** An installed app's live context line, checked and tidied at the door (`app`, `name`, `line` at most 120 characters, `for_ms` 1 to 600000); a clear is `line` `""`, `name` `""`, `for_ms` 0, sent too… */
  apps_context: new Topic("apps/context"),
  /** The help of every installed app with one, started or not (each manifest's `help`, by language key, `en` always there, at most 8 languages of at most 300 bytes, tidied to one line: no double quotes,… */
  apps_help: new Topic("apps/help"),
  /** Every installed app, started or not: its manifest name, its title tidied (1 to 40 characters) and, when its English `help` passes the Store's rules, a one-line summary of what it does (`app_install`… */
  apps_installed: new Topic("apps/installed"),
  /** An installed app's fact for the lamp's known person, checked and tidied at the door (`ask`, `app`, `name`, `text`, `at_unix_ms`); pai-control to the voice, which keeps it with memory's `remember_ap`… */
  apps_remember: new Topic("apps/remember"),
  /** How an `AppRemember` went (`ask`, `app`, `outcome`: `kept` or one code); the voice to pai-control, which answers the app */
  apps_remembered: new Topic("apps/remembered"),
  /** An installed app's exact `say` that played whole (`app`, `name` as `app_fact::said_name`, `words` tidied and cut at a word to at most 200 characters, `app_fact::said_words`); the voice's coordinato… */
  apps_said: new Topic("apps/said"),
  /** The app took that line (`turn`, `app`): the voice ends the request in code and says nothing; pai-control to the voice (#7415 piece 6) */
  apps_took: new Topic("apps/took"),
  /** The tools of the apps running now, each with a session open: the app's name, title, session start and its checked tools (at most 8, the Store's checks: name, plain-words description, schema subset,… */
  apps_tools: new Topic("apps/tools"),
  /** The voice holds a final line that says an app's trigger: the request (`turn`), the `app`, its `trigger`, the words heard and the time; the voice to pai-control, once per line (#7415 piece 6) */
  apps_trigger: new Topic("apps/trigger"),
  /** The spoken triggers of the apps running now (each manifest's `triggers`, at most 8 an app); written by pai-control, read by the voice; local, no audio (#7415 piece 6, apps.md) */
  apps_triggers: new Topic("apps/triggers"),
  /** Where an attachment from the app is, never its bytes: `path` (`/run/pai-attachments/<id>` on a lamp), `id` (16 lowercase hex, its SHA-256's start), `kind` (`photo` or `text`), `mime` (`image/jpeg`;… */
  attachments_arrived: new Topic("attachments/arrived"),
  /** One request: its session and number, when its sound began and ended (the lamp's monotonic clock), the room microphone's highest rise over the quiet and whether that is near, how many looks of the e… */
  attention_addressed: new Topic("attention/addressed"),
  /** How hot the board is for the work that can wait (#7879, health.md): `level` (`ok`, `warm` or `hot`, with hysteresis), `zone` (the hotter processor zone), its temperature `c` and `trip_c`, where tha… */
  board_heat: new Topic("board/heat"),
  /** The computer's numbers: each temperature by sensor (°C), load per processor, memory in use and disk free as fractions, uptime, and the Wi-Fi signal and whether the clock is set if they could be asked */
  board_state: new Topic("board/state"),
  /** body/gaze_command */
  body_gaze_command: new Topic("body/gaze_command"),
  /** What became of one of the body's gestures: its `name` (the clip's, the body's own `idle` and shifts included) and `state`, `began`, `over` (played out, let go, replaced, or the run stopped) or `dro`… */
  body_gesture: new Topic("body/gesture"),
  /** Whether a hand is pushing the lamp now, as the body feels it (`pushed`), and when that push began on the body's own clock (`since_us`, 0 when not pushed); said with every step pai-body passes on th… */
  body_hand: new Topic("body/hand"),
  /** Each joint's `name`, `position` (rad), `velocity` (rad/s), and `effort`, which here is the share of its full strength each servo reports (0 to 1), not newton metres. */
  body_joint_states: new Topic("body/joint_states"),
  /** What the body may do, joint by joint, in its servos' counts (4,096 a turn): each joint's `name` (as `JointState`'s), `min` and `max`, `home` (where it was found at start, the frame a computer's deg… */
  body_limits: new Topic("body/limits"),
  /** body/mood_command */
  body_mood_command: new Topic("body/mood_command"),
  /** The stand a person asked for by voice (#4135): `share`, 1 to 100 percent of the lamp's own stand (`StandAsked::check`); kept until the next or until the bus is made again at power-up. */
  body_stand_asked: new Topic("body/stand_asked"),
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  body_unplug_cancel: new Topic("body/unplug_cancel"),
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  body_unplug_request: new Topic("body/unplug_request"),
  /** body/unplug_state */
  body_unplug_state: new Topic("body/unplug_state"),
  /** A task handed to a brain changed (#10724 step 2, tasks.md): `store_id`, `task`, `engine`, the store's `revision` at its change, its `hand_over` (`HandOver`: `prepared`, `queued`, `attempting`, `acc`… */
  brain_events: new Topic("brain/events"),
  /** The absolute path of the newest frame's file, its width, height and encoding, and when it was captured. */
  camera_image: new Topic("camera/image"),
  /** The eyes' newest frame as a JPEG, made by the bridge from the eyes' frame file (never put on the bus). */
  camera_jpeg: new Topic("camera/jpeg"),
  /** How lively the lamp moves, 1 (as it always moved) to 5 (`level`), and whether the owner picked it or it was worked out from the character words (`chosen`), said by `pai-cloud` from `/etc/pai/setup/`… */
  character_energy: new Topic("character/energy"),
  /** A text the person sent from the Autonomous app (messages.md): the `run_id` `pai-cloud` acked it with, the app's `session_id` if it gave one, the text, and `speak` (say the reply aloud too; off unle… */
  chat_in: new Topic("chat/in"),
  /** A piece of the lamp's answer: the `run_id` it answers (none only for task news), the `session_id`, the `ChatPart` (`delta`, `final`, `error`, `task_news`) and its text */
  chat_out: new Topic("chat/out"),
  /** The lamp's yeses, as their one always-running writer reads the consent folder: `face_expressions`, `room_sounds` and `seen_activity`, each a `Consent` with `allowed` (exactly `pai_msgs::consent::al`… */
  consent_state: new Topic("consent/state"),
  /** Original release time, duration, source and gesture, with an explicit Stop, SoftwareMute or Pet intent and shadow/enabled status */
  controls_gesture: new Topic("controls/gesture"),
  /** A pet on the head (#3997) */
  controls_pet: new Topic("controls/pet"),
  /** Input freshness/fault, button holds, head/base status and independently retained latest Stop and SoftwareMute requests (the hold's wire name; since #9036 the voice takes it as sleep) */
  controls_state: new Topic("controls/state"),
  /** A touch gesture on the head or the strip, from `pai-controls --touch` */
  controls_touch: new Topic("controls/touch"),
  /** Each touch source's state now, and its events kept */
  controls_touch_state: new Topic("controls/touch_state"),
  /** The cloud's reply under the same `req_id`: `list` (the owner's devices), `state` (`height_cm`, `online`, `today_ml`, `sips_today`, `goal_ml`, each only when the cloud has it), `command` (`ok`, `ref`… */
  devices_answer: new Topic("devices/answer"),
  /** One question or command by its `req_id`: `list`, `state` of a `device_id`, or a `command` to a desk, `goto_height` (60 to 132 cm) or `stop`. */
  devices_ask: new Topic("devices/ask"),
  /** A device's own news from the cloud (`hydrate.sip`, `desk.height`): `device_id`, `device_type` (`desk` or `hydrate`), `event`, `at` and a small `data`. */
  devices_event: new Topic("devices/event"),
  /** One part's health (`diagnostics`): its level, the part, what is the matter for a person, and a few facts that explain the level. */
  diagnostics: new Topic("diagnostics"),
  /** Unavailable with no scores, or multi-label speech/music/laughter scores with original window times, completion, capture epoch, model id and own-voice evidence; Ears publishes it only with `PAI_PRIV`… */
  ears_classes: new Topic("ears/classes"),
  /** The room microphone's last 100 ms in dBFS, the room's quiet (none for the first two seconds), whether the lamp's own voice is in it */
  ears_level: new Topic("ears/level"),
  /** A sound that rose suddenly out of the quiet: its loudest 20 ms, the quiet, how long it stayed loud in 300 ms, whether that was short, how long ago it began */
  ears_sudden: new Topic("ears/sudden"),
  /** Relative radian offsets, hold or a normalized calibrated-owner gaze request */
  expression_body: new Topic("expression/body"),
  /** Face and brightness multiplier preserving the lasting `Light` setting */
  expression_light: new Topic("expression/light"),
  /** Skills' leased rest, wake or cancel intent, bound to the host clock, publisher, Expression session and episode */
  expression_rest_request: new Topic("expression/rest_request"),
  /** Expression's correlated planning receipt: idle, resting, waking, completed, cancelled or refused, a refusal with its optional `reason` (at most 160 bytes, absent otherwise) */
  expression_rest_state: new Topic("expression/rest_state"),
  /** pai-skills' live claim on the night's sleep (#940): the skill's name (`night-sleep`) and `on`; Expression treats one older than 180 s as none and sleeps by its own schedule, the fallback for one re… */
  expression_sleep_claim: new Topic("expression/sleep_claim"),
  /** Planned behaviors, shadow/enabled status, missing facts and warnings */
  expression_state: new Topic("expression/state"),
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  expression_unplug_state: new Topic("expression/unplug_state"),
  /** The eyes' receipt for a camera close the voice asked about (`close_receipt` on `voice/camera_permit`, #1802): the voice's token `close` and `released`, whether the last stop of the capture device r… */
  eyes_camera_closed: new Topic("eyes/camera_closed"),
  /** How light the camera's picture is: the mean luma (`luma`, BT.601, 0 to 255) of the picture each look is made from, said by the eyes at the first look after the camera opens, then once a second and… */
  eyes_light: new Topic("eyes/light"),
  /** The near face's height as a share of the picture's (`size`, 0 to 1), said by the eyes after each look that finds a face, with no picture, place or identity; read by the voice (someone at the lamp,… */
  eyes_near: new Topic("eyes/near"),
  /** A change to the goals asked of the policy (#9152): `set` or `clear` of `quiet_hours`, `focus` (a window; clearing without one clears all) or `nudge_budget` (`per_hour` and `per_day`, the day's at l… */
  goals_set: new Topic("goals/set"),
  /** The person's goals, kept and published by the policy with `--gate-by-rule` (the core loop, #9152, policy.md): the quiet hours and focus windows (minutes after local midnight; one ending before it b… */
  goals_state: new Topic("goals/state"),
  /** The body in view (`crates/msgs/src/bodies.rs`): `stamp`, the frame's capture time as its `camera/image` says it (wall-clock seconds), so a reader pairs a body with that frame; `bodies`, none or one… */
  humans_bodies_tracked: new Topic("humans/bodies/tracked"),
  /** What the person at the desk was last seen doing this sitting, from pictures sent to be labelled (#6543, cloud perception): `drank_s_ago`, `ate_s_ago`, `break_s_ago`, whole seconds since a drink, ea… */
  humans_doing: new Topic("humans/doing"),
  /** The sitting's other timers (#6543), a topic of its own so a skill given `humans/doing` never receives them: `tired_s_ago` (a yawn, or a stretch of an arm or a leg, which still counts as a break on… */
  humans_doing_more: new Topic("humans/doing_more"),
  /** One activity newly seen (#6543): `what` (`drinking`, `eating` or `break`, never `none`) and its `confidence`, 0 to 1. */
  humans_doing_seen: new Topic("humans/doing_seen"),
  /** A list of faces: a passing id, a box in fractions of the picture, confidence, yaw if it was estimated, whether it faces the lamp if that was judged, and with `PAI_EYES_SPEAKING=on` whether its mout… */
  humans_faces_tracked: new Topic("humans/faces/tracked"),
  /** How familiar the remembered person at the lamp is: `level` `new`, `regular` or `close`, or `null` for nobody near, someone not remembered or not recognised. */
  humans_familiar: new Topic("humans/familiar"),
  /** A gesture seen: a person near the lamp raised a hand. */
  humans_gestures: new Topic("humans/gestures"),
  /** A hand in view: the palm's centre from the picture's left and top and its width (shares of the picture, 0 to 1), whether it is open, and the tracker's confidence; never the picture or its keypoints. */
  humans_hands_tracked: new Topic("humans/hands/tracked"),
  /** Whether anyone wants a hand looked for: `true` while a paired computer's `look` at `hand` stands, `false` when it ends. */
  humans_hands_wanted: new Topic("humans/hands/wanted"),
  /** How the person at the desk has sat over the current window (#6543): `window_s`, the time the window stands for, in every value said, at most 3600 (pai-seen's: the oldest kept sample's age plus 30 s… */
  humans_posture: new Topic("humans/posture"),
  /** `Light::TOPICS` names the first two; `light/test` is the self-test's (`pai_selftest::ring::TEST_TOPIC`) and `light/drawn` the ring's drawn light (`pai_actions::light::DRAWN`). */
  light_command: new Topic("light/command"),
  /** What the ring shows now: its base setting (`light/state`) with what is drawn over it, a program's `pai.light()` included, which shows here only. */
  light_drawn: new Topic("light/drawn"),
  /** A computer seeing or hearing through the lamp (pai-control's camera or its microphone): a `claim` (its asker as `source`, the boot's clock, `until_us` at most 3 s ahead), `kind` (`camera` or `micro`… */
  light_mark: new Topic("light/mark"),
  /** The ring drew an asker's mark: its `source` (as the mark's claim named it), the boot's `clock_id` and `at_us`, said for each asker whose mark was in a frame the ring showed, at most every 250 ms each. */
  light_mark_drawn: new Topic("light/mark_drawn"),
  /** A light asked for on `light/request` that the ring holds but doesn't show: its `source` (the hidden request's `claim.source`) and `by`, the `claim.source` shown over it or `person` for the person's… */
  light_outranked: new Topic("light/outranked"),
  /** A light asked for on `light/request` that the ring has shown on resting frames for 350 ms, said then and again after each renewal while it is shown: its `source` (the request's `claim.source`) and… */
  light_reached: new Topic("light/reached"),
  /** A light asked for that lapses (#940, skills.md): a `claim` (`source`, a part or `skill:<name>`; `priority`, one of `idle`, `skill`, `conversation`, `safety`, `person`, in the order they give way; t… */
  light_request: new Topic("light/request"),
  /** The ring's base setting, the light as it was set (by voice, the app, `actions/call`); a program's `pai.light()` doesn't show here, only in `light/drawn`. */
  light_state: new Topic("light/state"),
  /** `Light::TOPICS` names the first two; `light/test` is the self-test's (`pai_selftest::ring::TEST_TOPIC`) and `light/drawn` the ring's drawn light (`pai_actions::light::DRAWN`). */
  light_test: new Topic("light/test"),
  /** One bounded operational summary. */
  logs: new Topic("logs"),
  /** One completed request on the restricted forget socket. */
  memory_forget_calls: new Topic("memory/forget_calls"),
  /** Memory has forgotten everything it kept under a person, asked by the app or by voice: the person's id only, or none for every person (memory.md). */
  memory_forgot: new Topic("memory/forgot"),
  /** What the people at the lamp asked it about speaking first, as typed facts for the policy (#813, memory.md): `person` (the memory's id `p-<hex>` of the known person, or `everyone`), `quiet` (asked n… */
  memory_rules: new Topic("memory/rules"),
  /** A short text the lamp sends unasked, for the person's phone: `from` (`skill:<name>`) and `text`, one line of at most 280 bytes; guard mode's news (messages.md, "Unasked texts"). */
  messages_out: new Topic("messages/out"),
  /** A block's header: sample rate, channels, sample format, the block's count. */
  mic1_audio: new Topic("mic1/audio"),
  /** A block's header: sample rate, channels, sample format, the block's count. */
  mic2_audio: new Topic("mic2/audio"),
  /** Legacy audio topic. */
  mic2_sleep_audio: new Topic("mic2/sleep_audio"),
  /** A kept add-on's mood for `pai-mood` (#2530): a clock stamp, the add-on, energy within ±0.1, warmth from 0 to 0.1, and `until_us` at most 10 minutes after the stamp. */
  mood_nudge: new Topic("mood/nudge"),
  /** The lamp's mood, from pai-mood (mood.md), with the optional `familiar`, `breath` and `felt`; `felt`, what the lamp felt, which a face read can start (a smile, someone low), never reaches a client:… */
  mood_state: new Topic("mood/state"),
  /** The lamp's name was heard in what its microphone hears: how sure the listener was, from 0 to 1, and how many milliseconds before this was sent the name began. */
  name_heard: new Topic("name/heard"),
  /** Diagnostic event from `pai-name --near` with the peak score and time since crossing its threshold. */
  name_near: new Topic("name/near"),
  /** The same hearing's first sign, as soon as the score reaches the listener's bar and while the name is still being said: the score so far, and how long ago it reached the bar. */
  name_rising: new Topic("name/rising"),
  /** The setup walk's open invitations (`invitations`), and `walk`, whether the walk is under way (#4367; absent from an older voice: false), and `done_at_unix_ms`, when the walk's first done line finis… */
  onboarding_pending: new Topic("onboarding/pending"),
  /** Actions session, persisted revision and up to eight source-owned light/volume ceilings */
  output_caps: new Topic("output/caps"),
  /** Whether pai-peek runs in monitor mode (`on`), said by pai-peek every 5 s while it runs (on once its words socket listens; off at start in any other mode and when it stops), read by the voice and pa… */
  peek_monitor: new Topic("peek/monitor"),
  /** What the policy decided (policy.md): what it was about, the choice, its probability, the decision model's answer to each question by the question's name, who decided, how long the asking took, whet… */
  policy_decisions: new Topic("policy/decisions"),
  /** privacy/observation */
  privacy_observation: new Topic("privacy/observation"),
  /** privacy/state */
  privacy_state: new Topic("privacy/state"),
  /** privacy/switch */
  privacy_switch: new Topic("privacy/switch"),
  /** A part asks for health and crash reports to stop: `share`, and `held` (left out when false) when the line's answer was held. */
  reports_request: new Topic("reports/request"),
  /** Whether reports are being sent (`share`: the switch on and the person's choice, on unless they kept a no), how many wait (`queued`), and how the newest choice was made: `by` (`voice`, `app`, `setup`… */
  reports_state: new Topic("reports/state"),
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  ring_unplug_state: new Topic("ring/unplug_state"),
  /** How the whole lamp is: the worst level, one sentence, every part that has reported with its level, message and age, worst first, and the parts that are expected and never reported */
  robot_health: new Topic("robot/health"),
  /** `online` true, false or absent (nobody knows), `from` the part whose link said so, `down_for_s` while offline */
  robot_online: new Topic("robot/online"),
  /** Whether the lamp is paused, as `pai-keeper pause` or `resume` last said; kept until the next, read with `latest` by each part that honours it (keeper.md, "Named states and the pause") */
  robot_pause: new Topic("robot/pause"),
  /** The self-test's newest run, kept until the next (selftest.md) */
  robot_selftest: new Topic("robot/selftest"),
  /** Turn the lamp off (#3697): `stamp` (the asker's boot clock), `source` (`button` from `controls`, the only one: the app asks through setup's change helper) and `reason`. */
  robot_shutdown_request: new Topic("robot/shutdown_request"),
  /** What the face at the desk shows, against the person's own sitting (#1678, eyes.md): `state` (`away`, `at_desk`, `leaning_in`, `head_down`; `leaning_back` and `sitting_low` were dropped after lamp-7… */
  room_activity: new Topic("room/activity"),
  /** Whether anyone is at the lamp (#1677, presence.md): `someone`, a face seen or a voice heard within 20 s (`RoomPresence::SOMEONE_WITHIN_S`), held so a reader that acts on a leaving stays calm throug… */
  room_presence: new Topic("room/presence"),
  /** Unknown, quiet or busy; and `another_voice`, only where the second worker's one-face rule tracks it (`PAI_PERSON_SCOPE_ONE_FACE=on`): `false` when the conversation has shown no other person, `true`… */
  room_state: new Topic("room/state"),
  /** Someone at the desk stood up and left (#1678): `sitting_s`, the sitting they left, and `side` (`left` or `right`, the side of the picture they were last seen at; added 2026-10-20, optional, left ou… */
  room_stood_up: new Topic("room/stood_up"),
  /** Counts and, only while enabled and ready, the oldest pending occurrence's identity and timing; no reminder text */
  schedule_due: new Topic("schedule/due"),
  /** Whether the owner's opt-in to seen activity stands as `pai-seen` holds it (#6543, seen.md): `on`, yes or no, with no name, time or word; no fresh value is no. */
  seen_opt_in: new Topic("seen/opt_in"),
  /** The voice's answer: what its microphone made of the lamp's own last speaking turn; nothing is played (speaker-check.md) */
  selftest_speaker: new Topic("selftest/speaker"),
  /** pai-selftest asks the voice for its speaker check: an `id` the answer repeats and the `occasion`, `factory` or `on_demand` (speaker-check.md) */
  selftest_speaker_request: new Topic("selftest/speaker/request"),
  /** A skill asks the policy whether the lamp may do something it would start itself (#939, policy.md): the ask's number (the asker's monotonic clock in µs, positive), the skill's name, the act (`hello`… */
  skills_ask: new Topic("skills/ask"),
  /** One stage of a run of a physical skill (skills.md): the skill's name, the `SkillStage` (`triggered`, `asked`, `answered`, `done`), why in words, and, with `answered` only, whether the Policy `allow`… */
  skills_events: new Topic("skills/events"),
  /** `pai-skills`' long held triggers and the nudges' limits kept across a short restart (#10709): its own record `{"version", "boot", "written_us", "holds", "limits"}`, or `"unknown": true` with no hol… */
  skills_holds: new Topic("skills/holds"),
  /** A skill's `do.task` run and its answer at its gate (#7873): the skill's name and a `SkillTaskStage`. */
  skills_tasks: new Topic("skills/tasks"),
  /** Where `pai-skills` keeps the skills' tool catalog (#10709): `file`, the absolute path of its `tools.json`, never the file. */
  skills_tools: new Topic("skills/tools"),
  /** A computer's sound for the lamp's speaker (`speaker.stream`, control.md "The speaker"): the same header and `json+pcm` payload as a microphone's block, 24 kHz mono S16LE, in blocks of 10 to 100 ms. */
  speaker_audio: new Topic("speaker/audio"),
  /** The mixer's owning Actions process reports host `stamp`, publisher `session_id`, monotonic `mute_generation`, optional `volume_raw` (0–100) and logical/observed `muted`; unavailable volume grants n… */
  speaker_state: new Topic("speaker/state"),
  /** The speaker's volume as everyone sees it: `volume` 0–100 of the lamp's allowed range, `muted` exactly at 0. */
  speaker_volume: new Topic("speaker/volume"),
  /** The sound the VOICE plays, put on the bus instead of into a sound card (`pai-voice --speaker-device bus:speaker1`, for a developer's computer beside pai-sim): the voice publishes it and a simulator… */
  speaker1_play: new Topic("speaker1/play"),
  /** Reserved. */
  stop_heard: new Topic("stop/heard"),
  /** The lamp's own engines' health and readiness and the engine choice (#10724 step 1, tasks.md): `default`, the lamp's default agent as last read (absent until one is read), and for each engine with a… */
  tasks_engines: new Topic("tasks/engines"),
  /** How each piece of work handed over is going (tasks.md): the store, the run of the tasks part that counted the changes (counts begin again at each run), and for each task its engine, `AgentState`, s… */
  tasks_status: new Topic("tasks/status"),
  /** One step an agent took on a task handed over (#7267): the task's number (as `tasks/status` and `voice/decision` give it), its engine, the step's number from 1, or 0 for the task's prompt (#9211), w… */
  tasks_step: new Topic("tasks/step"),
  /** Events of a job handed to the lamp's agent with `think/slow`, made by the bridge (`sdk/bridge/src/slow.rs`). */
  think_slow_events: new Topic("think/slow/events"),
  /** The app's Check for update (#4153, cloud.md): `{}`, or `{"retry": SEQUENCE}` when the owner retries a refused build (#6266): `serve` drops that refusal (if it is one) before the round. */
  update_check: new Topic("update/check"),
  /** The app's install of a missing agent (#6240, cloud.md, "The lamp's agents"): `{"engine": "hermes"}`. */
  update_engine_install: new Topic("update/engine_install"),
  /** What lamp-update is doing and last did: the running build, `now` (`idle`, `checking`, `fetching`, `switching`, `watching`, `restoring`) and the last round's outcome by name, build and time, with no… */
  update_status: new Topic("update/status"),
  /** Actual admitted human speech or pause, with session and turn */
  voice_activity: new Topic("voice/activity"),
  /** A hello is due and held for the policy: published by the voice until #2825 removed its own hello, published by nobody now; the policy puts a skill's hello ask as one (speaking-first.md): the arriva… */
  voice_arrival: new Topic("voice/arrival"),
  /** Whether the camera may be open: the voice's `allowed`, yes every 0.5 s while the microphone is permitted and no once, at once, when it is not, with `close_receipt` (the close's token) when a no ask… */
  voice_camera_permit: new Topic("voice/camera_permit"),
  /** What the lamp decided on a turn (#7267): `answered` with the functions it called (`tools`, names only, in name order, at most 8, each at most 40 bytes of lowercase letters, digits and `_`), `handed`… */
  voice_decision: new Topic("voice/decision"),
  /** A turn's exchange with the second voice's model (#9211), once the turn ends, for a turn the lamp answered or that failed on its way (never one held back or declined): `request`; `calls`, each tool… */
  voice_exchange: new Topic("voice/exchange"),
  /** Text, whether it is finished, and the locale and the request's number if known. */
  voice_heard: new Topic("voice/heard"),
  /** A line the lamp says, once, as it begins to play (a reply: once it has played out, `cut` when it was talked over or stopped, so its `text` is what the model wrote, not all of what was said; recordi… */
  voice_line: new Topic("voice/line"),
  /** Ready, or unavailable with one of seven kinds of reason */
  voice_link: new Topic("voice/link"),
  /** Whether the voice's software mute is on (`muted`), and why: `reason: "sleep"` when a hold (the head's, the button's or the base's, #9036) or a spoken "go to sleep" put the lamp to sleep, absent for… */
  voice_mute: new Topic("voice/mute"),
  /** voice/permission */
  voice_permission: new Topic("voice/permission"),
  /** Committed speaker interval and its level, with cancellation identity */
  voice_playout: new Topic("voice/playout"),
  /** Voice controller identity, microphone generation, original physical acquisition, expiry, capture permission and known/unknown physical mute */
  voice_privacy: new Topic("voice/privacy"),
  /** Optional complete timing heartbeat with a positive audio generation and explicit resumable hold */
  voice_progress: new Topic("voice/progress"),
  /** The request number of a held remark. */
  voice_remarked: new Topic("voice/remarked"),
  /** Text, whether it is finished, and the locale and the request's number if known. */
  voice_said: new Topic("voice/said"),
  /** Optional committed playout interval belonging to one matching audio generation */
  voice_sound: new Topic("voice/sound"),
  /** Resting, listening, thinking or speaking */
  voice_state: new Topic("voice/state"),
  /** Explicit voice session/turn/readiness and scheduled/terminal edges */
  voice_timing: new Topic("voice/timing"),
  /** A line's request, its arousal (calm -1 to lively +1) and how sure, from its prosody against the person's baseline, and its words' valence (down -1 to glad +1) when a word says it. */
  voice_tone: new Topic("voice/tone"),
  /** A turn's request and its verdict, `answered` or `held_back` as not said to the lamp (#1155). */
  voice_turn: new Topic("voice/turn"),
  /** The voice's account of its turn records since its epoch (#8830): turns admitted, finalized, finalized with no admission, open now (a gauge), evicted by the open-turn cap, finished after eviction; r… */
  voice_turn_accounting: new Topic("voice/turn_accounting"),
  /** One finished turn, without its words (#8726): its number, its time in whole minutes, heard to first sound in ms, its outcome (answered, stuck, refused, held, asked again, error, no answer, lost ans… */
  voice_turn_record: new Topic("voice/turn_record"),
  /** One answer's wait, end of speech decided to its first audio, in whole milliseconds (`after_ms`), for the report counters' `voice_turn_ms` (cloud.md, "Report counters") */
  voice_turn_time: new Topic("voice/turn_time"),
  /** One snapshot of the moment from pai-world (world.md, #9154): `people_in_view`, `known_in_view` (a count, never who, never more than `people_in_view`) and `facing_lamp`; `someone_talking`, `talking_`… */
  world_state: new Topic("world/state"),
  get lamp_health() { return this.robot_health; },
  get lamp_online() { return this.robot_online; },
  get lamp_pause() { return this.robot_pause; },
  get lamp_selftest() { return this.robot_selftest; },
  get lamp_shutdown_request() { return this.robot_shutdown_request; },
});

export const services = Object.freeze({
  /** Call one of the executive's functions (the light, the volume, timers…): the same calls the voice's model makes. */
  actions_call: new Service("actions/call"),
  /** The executive's functions now, from its `tools.json`. */
  actions_tools: new Service("actions/tools"),
  /** Put a program on the lamp and run it: its files replace an earlier version whole. */
  apps_deploy: new Service("apps/deploy"),
  /** The programs on the lamp and how each is. */
  apps_list: new Service("apps/list"),
  /** Up to a program's last 200 log records, including bridge notes; `apps/<name>/log` gives them as they come. */
  apps_logs: new Service("apps/logs"),
  /** Stop a program and remove it, files and all; its log channel goes too. */
  apps_remove: new Service("apps/remove"),
  /** Start a deployed program that was stopped or finished; an already running one keeps running. */
  apps_start: new Service("apps/start"),
  /** Stop a program's process group: SIGTERM, then SIGKILL if it remains after 2 s. */
  apps_stop: new Service("apps/stop"),
  /** Tell the body where a face is, as the eyes do: the body looks there while it may. */
  body_gaze: new Service("body/gaze"),
  /** Ask the body for a gesture, a mood or a move, as one datagram. */
  body_mood: new Service("body/mood"),
  /** Ask the eyes about faces they know. */
  eyes_who: new Service("eyes/who"),
  /** Not open to the kit yet: memory's socket is its own user's alone. */
  memory_call: new Service("memory/call"),
  /** One line to one of the kit's own stream sockets, and every line it answers. */
  robot_socket: new Service("robot/socket"),
  /** Ask the schedule (timers and reminders), one line and its answer. */
  schedule_call: new Service("schedule/call"),
  /** Call an installed skill's tool, as the voice does. */
  skills_call: new Service("skills/call"),
  /** Check a skill folder, installing nothing. */
  skills_check: new Service("skills/check"),
  /** The skills the developer kit pushed to this lamp, each as the running pai-skills loads it with every other skill: one whose function another took first is not on, and says why. */
  skills_list: new Service("skills/list"),
  /** Put a skill folder on the lamp, as a skill pushed from the developer kit. */
  skills_push: new Service("skills/push"),
  /** Take a skill the developer kit pushed off the lamp. */
  skills_remove: new Service("skills/remove"),
  /** The installed skills' tools now, from their `tools.json`. */
  skills_tools: new Service("skills/tools"),
  /** Ask the tasks part (work handed to an agent) on its public socket, one line and its answer: `status`, `targets`, `list`, `get_task`, `get_observation`, `get_progress`, `tasks_now`, `work`, `work_li`… */
  tasks_call: new Service("tasks/call"),
  /** Ask the voice's chat model one question, with the lamp's credential added on the lamp. */
  think_fast: new Service("think/fast"),
  /** Hand a job to the lamp's agent (OpenClaw or Hermes), through pai-tasks (`sdk/bridge/src/slow.rs`). */
  think_slow: new Service("think/slow"),
  /** Say something. */
  voice_say: new Service("voice/say"),
  get lamp_socket() { return this.robot_socket; },
});
