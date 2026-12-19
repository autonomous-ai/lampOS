// Types for `api` from @autonomous-ai/physical-ai: each topic's message as the Rust types have it, each
// service's request and (loosely: an example may be an excerpt) its answer.
// Made by sdk/reference/gen.py from the same sources as the reference; do not edit by hand.

import type { Service, Topic } from "./names.js";

export declare const topics: {
  /** Whether this lamp's login is no longer accepted (`signed_out`) and how long that has lasted (`for_s`), said by `pai-cloud` with `PAI_SERVICES=on` and read by the voice to remove the owner's kept vo… */
  readonly account_state: Topic<"account/state", AccountState>;
  /** Optional v2 capability and closed-prefix counters for one observation publisher boot, including loss, rejection, unknown source intervals and the quiet tail. */
  readonly actions_coverage: Topic<"actions/coverage", ActionCoverage>;
  /** A direct socket's terminal reply or Body intake: fixed server/caller class, operation, outcome/reason, elapsed microseconds and a server-assigned request count. */
  readonly actions_done: Topic<"actions/done", ActionDone>;
  /** An add-on's say past the judge's rules, put to the policy (#2530 part 2, addons.md): the proposal's number, the add-on, its `why` and how `sure` it said it was. */
  readonly addon_ask: Topic<"addon/ask", AddonAsk>;
  /** The add-ons' judge on one proposal (addons.md, #2530): the proposal's number, the add-on, its act, `kept` or `dropped`, `by` `rule` (or `jev` for a say, later), and why in at most 200 bytes. */
  readonly addon_decision: Topic<"addon/decision", AddonDecision>;
  /** A partner's add-on suggests what the lamp might do (addons.md): the proposal's number (`pai-skills`' monotonic clock in µs), the add-on's name and version as `pai-skills` loaded them, the act (`say`… */
  readonly addon_proposal: Topic<"addon/proposal", AddonProposal>;
  /** The air at the lamp's sensor, from pai-air (air.md): particles under 1, 2.5, 4 and 10 µm (µg/m³), humidity and temperature inside the base (warmed by the lamp, not the room's), carbon dioxide (ppm)… */
  readonly air_state: Topic<"air/state", AirState>;
  /** A tool call the model made, as checked by the voice: the voice's own `call` id (`app-<boot>-<request>-<n>`, never reused), the `app`, the tool's `name` and its checked `args` (an object of at most… */
  readonly apps_call: Topic<"apps/call", AppCall>;
  /** A call's answer: its `call` and `app`, and exactly one of the app's `result` (an object of at most 2,048 bytes) and an `error` line (the app's own, or the lamp's word: timeout, too_long, busy, priv… */
  readonly apps_called: Topic<"apps/called", AppCalled>;
  /** An installed app's live context line, checked and tidied at the door (`app`, `name`, `line` at most 120 characters, `for_ms` 1 to 600000); a clear is `line` `""`, `name` `""`, `for_ms` 0, sent too… */
  readonly apps_context: Topic<"apps/context", AppContext>;
  /** The help of every installed app with one, started or not (each manifest's `help`, by language key, `en` always there, at most 8 languages of at most 300 bytes, tidied to one line: no double quotes,… */
  readonly apps_help: Topic<"apps/help", AppHelps>;
  /** Every installed app, started or not: its manifest name, its title tidied (1 to 40 characters) and, when its English `help` passes the Store's rules, a one-line summary of what it does (`app_install`… */
  readonly apps_installed: Topic<"apps/installed", InstalledApps>;
  /** An installed app's fact for the lamp's known person, checked and tidied at the door (`ask`, `app`, `name`, `text`, `at_unix_ms`); pai-control to the voice, which keeps it with memory's `remember_ap`… */
  readonly apps_remember: Topic<"apps/remember", AppRemember>;
  /** How an `AppRemember` went (`ask`, `app`, `outcome`: `kept` or one code); the voice to pai-control, which answers the app */
  readonly apps_remembered: Topic<"apps/remembered", AppRemembered>;
  /** An installed app's exact `say` that played whole (`app`, `name` as `app_fact::said_name`, `words` tidied and cut at a word to at most 200 characters, `app_fact::said_words`); the voice's coordinato… */
  readonly apps_said: Topic<"apps/said", AppSaid>;
  /** The app took that line (`turn`, `app`): the voice ends the request in code and says nothing; pai-control to the voice (#7415 piece 6) */
  readonly apps_took: Topic<"apps/took", AppTook>;
  /** The tools of the apps running now, each with a session open: the app's name, title, session start and its checked tools (at most 8, the Store's checks: name, plain-words description, schema subset,… */
  readonly apps_tools: Topic<"apps/tools", AppTools>;
  /** The voice holds a final line that says an app's trigger: the request (`turn`), the `app`, its `trigger`, the words heard and the time; the voice to pai-control, once per line (#7415 piece 6) */
  readonly apps_trigger: Topic<"apps/trigger", AppTrigger>;
  /** The spoken triggers of the apps running now (each manifest's `triggers`, at most 8 an app); written by pai-control, read by the voice; local, no audio (#7415 piece 6, apps.md) */
  readonly apps_triggers: Topic<"apps/triggers", AppTriggers>;
  /** Where an attachment from the app is, never its bytes: `path` (`/run/pai-attachments/<id>` on a lamp), `id` (16 lowercase hex, its SHA-256's start), `kind` (`photo` or `text`), `mime` (`image/jpeg`;… */
  readonly attachments_arrived: Topic<"attachments/arrived", AttachRef>;
  /** One request: its session and number, when its sound began and ended (the lamp's monotonic clock), the room microphone's highest rise over the quiet and whether that is near, how many looks of the e… */
  readonly attention_addressed: Topic<"attention/addressed", Addressed>;
  /** How hot the board is for the work that can wait (#7879, health.md): `level` (`ok`, `warm` or `hot`, with hysteresis), `zone` (the hotter processor zone), its temperature `c` and `trip_c`, where tha… */
  readonly board_heat: Topic<"board/heat", BoardHeat>;
  /** The computer's numbers: each temperature by sensor (°C), load per processor, memory in use and disk free as fractions, uptime, and the Wi-Fi signal and whether the clock is set if they could be asked */
  readonly board_state: Topic<"board/state", BoardState>;
  /** body/gaze_command */
  readonly body_gaze_command: Topic<"body/gaze_command", unknown>;
  /** What became of one of the body's gestures: its `name` (the clip's, the body's own `idle` and shifts included) and `state`, `began`, `over` (played out, let go, replaced, or the run stopped) or `dro`… */
  readonly body_gesture: Topic<"body/gesture", BodyGesture>;
  /** Whether a hand is pushing the lamp now, as the body feels it (`pushed`), and when that push began on the body's own clock (`since_us`, 0 when not pushed); said with every step pai-body passes on th… */
  readonly body_hand: Topic<"body/hand", Hand>;
  /** Each joint's `name`, `position` (rad), `velocity` (rad/s), and `effort`, which here is the share of its full strength each servo reports (0 to 1), not newton metres. */
  readonly body_joint_states: Topic<"body/joint_states", JointState>;
  /** What the body may do, joint by joint, in its servos' counts (4,096 a turn): each joint's `name` (as `JointState`'s), `min` and `max`, `home` (where it was found at start, the frame a computer's deg… */
  readonly body_limits: Topic<"body/limits", BodyLimits>;
  /** body/mood_command */
  readonly body_mood_command: Topic<"body/mood_command", unknown>;
  /** The stand a person asked for by voice (#4135): `share`, 1 to 100 percent of the lamp's own stand (`StandAsked::check`); kept until the next or until the bus is made again at power-up. */
  readonly body_stand_asked: Topic<"body/stand_asked", StandAsked>;
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  readonly body_unplug_cancel: Topic<"body/unplug_cancel", unknown>;
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  readonly body_unplug_request: Topic<"body/unplug_request", unknown>;
  /** body/unplug_state */
  readonly body_unplug_state: Topic<"body/unplug_state", unknown>;
  /** A task handed to a brain changed (#10724 step 2, tasks.md): `store_id`, `task`, `engine`, the store's `revision` at its change, its `hand_over` (`HandOver`: `prepared`, `queued`, `attempting`, `acc`… */
  readonly brain_events: Topic<"brain/events", BrainEvent>;
  /** The absolute path of the newest frame's file, its width, height and encoding, and when it was captured. */
  readonly camera_image: Topic<"camera/image", ImageRef>;
  /** The eyes' newest frame as a JPEG, made by the bridge from the eyes' frame file (never put on the bus). */
  readonly camera_jpeg: Topic<"camera/jpeg", { timestamp: { sec: number; nsec: number }; frame_id: string; data: string; format: string }>;
  /** How lively the lamp moves, 1 (as it always moved) to 5 (`level`), and whether the owner picked it or it was worked out from the character words (`chosen`), said by `pai-cloud` from `/etc/pai/setup/`… */
  readonly character_energy: Topic<"character/energy", Energy>;
  /** A text the person sent from the Autonomous app (messages.md): the `run_id` `pai-cloud` acked it with, the app's `session_id` if it gave one, the text, and `speak` (say the reply aloud too; off unle… */
  readonly chat_in: Topic<"chat/in", ChatIn>;
  /** A piece of the lamp's answer: the `run_id` it answers (none only for task news), the `session_id`, the `ChatPart` (`delta`, `final`, `error`, `task_news`) and its text */
  readonly chat_out: Topic<"chat/out", ChatOut>;
  /** The lamp's yeses, as their one always-running writer reads the consent folder: `face_expressions`, `room_sounds` and `seen_activity`, each a `Consent` with `allowed` (exactly `pai_msgs::consent::al`… */
  readonly consent_state: Topic<"consent/state", ConsentState>;
  /** Original release time, duration, source and gesture, with an explicit Stop, SoftwareMute or Pet intent and shadow/enabled status */
  readonly controls_gesture: Topic<"controls/gesture", ControlGesture>;
  /** A pet on the head (#3997) */
  readonly controls_pet: Topic<"controls/pet", HeadPet>;
  /** Input freshness/fault, button holds, head/base status and independently retained latest Stop and SoftwareMute requests (the hold's wire name; since #9036 the voice takes it as sleep) */
  readonly controls_state: Topic<"controls/state", ControlsState>;
  /** A touch gesture on the head or the strip, from `pai-controls --touch` */
  readonly controls_touch: Topic<"controls/touch", TouchEvent>;
  /** Each touch source's state now, and its events kept */
  readonly controls_touch_state: Topic<"controls/touch_state", TouchState>;
  /** The cloud's reply under the same `req_id`: `list` (the owner's devices), `state` (`height_cm`, `online`, `today_ml`, `sips_today`, `goal_ml`, each only when the cloud has it), `command` (`ok`, `ref`… */
  readonly devices_answer: Topic<"devices/answer", DevicesAnswer>;
  /** One question or command by its `req_id`: `list`, `state` of a `device_id`, or a `command` to a desk, `goto_height` (60 to 132 cm) or `stop`. */
  readonly devices_ask: Topic<"devices/ask", DevicesAsk>;
  /** A device's own news from the cloud (`hydrate.sip`, `desk.height`): `device_id`, `device_type` (`desk` or `hydrate`), `event`, `at` and a small `data`. */
  readonly devices_event: Topic<"devices/event", DevicesEvent>;
  /** One part's health (`diagnostics`): its level, the part, what is the matter for a person, and a few facts that explain the level. */
  readonly diagnostics: Topic<"diagnostics", Diagnostic>;
  /** Unavailable with no scores, or multi-label speech/music/laughter scores with original window times, completion, capture epoch, model id and own-voice evidence; Ears publishes it only with `PAI_PRIV`… */
  readonly ears_classes: Topic<"ears/classes", SoundClasses>;
  /** The room microphone's last 100 ms in dBFS, the room's quiet (none for the first two seconds), whether the lamp's own voice is in it */
  readonly ears_level: Topic<"ears/level", RoomSound>;
  /** A sound that rose suddenly out of the quiet: its loudest 20 ms, the quiet, how long it stayed loud in 300 ms, whether that was short, how long ago it began */
  readonly ears_sudden: Topic<"ears/sudden", SuddenSound>;
  /** Relative radian offsets, hold or a normalized calibrated-owner gaze request */
  readonly expression_body: Topic<"expression/body", ExpressionBody>;
  /** Face and brightness multiplier preserving the lasting `Light` setting */
  readonly expression_light: Topic<"expression/light", ExpressionLight>;
  /** Skills' leased rest, wake or cancel intent, bound to the host clock, publisher, Expression session and episode */
  readonly expression_rest_request: Topic<"expression/rest_request", ExpressionRestRequest>;
  /** Expression's correlated planning receipt: idle, resting, waking, completed, cancelled or refused, a refusal with its optional `reason` (at most 160 bytes, absent otherwise) */
  readonly expression_rest_state: Topic<"expression/rest_state", ExpressionRestState>;
  /** pai-skills' live claim on the night's sleep (#940): the skill's name (`night-sleep`) and `on`; Expression treats one older than 180 s as none and sleeps by its own schedule, the fallback for one re… */
  readonly expression_sleep_claim: Topic<"expression/sleep_claim", ExpressionSleepClaim>;
  /** Planned behaviors, shadow/enabled status, missing facts and warnings */
  readonly expression_state: Topic<"expression/state", ExpressionState>;
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  readonly expression_unplug_state: Topic<"expression/unplug_state", unknown>;
  /** The eyes' receipt for a camera close the voice asked about (`close_receipt` on `voice/camera_permit`, #1802): the voice's token `close` and `released`, whether the last stop of the capture device r… */
  readonly eyes_camera_closed: Topic<"eyes/camera_closed", CameraClosed>;
  /** How light the camera's picture is: the mean luma (`luma`, BT.601, 0 to 255) of the picture each look is made from, said by the eyes at the first look after the camera opens, then once a second and… */
  readonly eyes_light: Topic<"eyes/light", EyesLight>;
  /** The near face's height as a share of the picture's (`size`, 0 to 1), said by the eyes after each look that finds a face, with no picture, place or identity; read by the voice (someone at the lamp,… */
  readonly eyes_near: Topic<"eyes/near", EyesNear>;
  /** A change to the goals asked of the policy (#9152): `set` or `clear` of `quiet_hours`, `focus` (a window; clearing without one clears all) or `nudge_budget` (`per_hour` and `per_day`, the day's at l… */
  readonly goals_set: Topic<"goals/set", GoalSet>;
  /** The person's goals, kept and published by the policy with `--gate-by-rule` (the core loop, #9152, policy.md): the quiet hours and focus windows (minutes after local midnight; one ending before it b… */
  readonly goals_state: Topic<"goals/state", Goals>;
  /** The body in view (`crates/msgs/src/bodies.rs`): `stamp`, the frame's capture time as its `camera/image` says it (wall-clock seconds), so a reader pairs a body with that frame; `bodies`, none or one… */
  readonly humans_bodies_tracked: Topic<"humans/bodies/tracked", Bodies>;
  /** What the person at the desk was last seen doing this sitting, from pictures sent to be labelled (#6543, cloud perception): `drank_s_ago`, `ate_s_ago`, `break_s_ago`, whole seconds since a drink, ea… */
  readonly humans_doing: Topic<"humans/doing", HumanDoing>;
  /** The sitting's other timers (#6543), a topic of its own so a skill given `humans/doing` never receives them: `tired_s_ago` (a yawn, or a stretch of an arm or a leg, which still counts as a break on… */
  readonly humans_doing_more: Topic<"humans/doing_more", HumanDoingMore>;
  /** One activity newly seen (#6543): `what` (`drinking`, `eating` or `break`, never `none`) and its `confidence`, 0 to 1. */
  readonly humans_doing_seen: Topic<"humans/doing_seen", DoingSeen>;
  /** A list of faces: a passing id, a box in fractions of the picture, confidence, yaw if it was estimated, whether it faces the lamp if that was judged, and with `PAI_EYES_SPEAKING=on` whether its mout… */
  readonly humans_faces_tracked: Topic<"humans/faces/tracked", Faces>;
  /** How familiar the remembered person at the lamp is: `level` `new`, `regular` or `close`, or `null` for nobody near, someone not remembered or not recognised. */
  readonly humans_familiar: Topic<"humans/familiar", HumanFamiliar>;
  /** A gesture seen: a person near the lamp raised a hand. */
  readonly humans_gestures: Topic<"humans/gestures", HumanGesture>;
  /** A hand in view: the palm's centre from the picture's left and top and its width (shares of the picture, 0 to 1), whether it is open, and the tracker's confidence; never the picture or its keypoints. */
  readonly humans_hands_tracked: Topic<"humans/hands/tracked", HandTrack>;
  /** Whether anyone wants a hand looked for: `true` while a paired computer's `look` at `hand` stands, `false` when it ends. */
  readonly humans_hands_wanted: Topic<"humans/hands/wanted", HandsWanted>;
  /** How the person at the desk has sat over the current window (#6543): `window_s`, the time the window stands for, in every value said, at most 3600 (pai-seen's: the oldest kept sample's age plus 30 s… */
  readonly humans_posture: Topic<"humans/posture", HumanPosture>;
  /** `Light::TOPICS` names the first two; `light/test` is the self-test's (`pai_selftest::ring::TEST_TOPIC`) and `light/drawn` the ring's drawn light (`pai_actions::light::DRAWN`). */
  readonly light_command: Topic<"light/command", Light>;
  /** What the ring shows now: its base setting (`light/state`) with what is drawn over it, a program's `pai.light()` included, which shows here only. */
  readonly light_drawn: Topic<"light/drawn", Light>;
  /** A computer seeing or hearing through the lamp (pai-control's camera or its microphone): a `claim` (its asker as `source`, the boot's clock, `until_us` at most 3 s ahead), `kind` (`camera` or `micro`… */
  readonly light_mark: Topic<"light/mark", RingMark>;
  /** The ring drew an asker's mark: its `source` (as the mark's claim named it), the boot's `clock_id` and `at_us`, said for each asker whose mark was in a frame the ring showed, at most every 250 ms each. */
  readonly light_mark_drawn: Topic<"light/mark_drawn", RingMarkDrawn>;
  /** A light asked for on `light/request` that the ring holds but doesn't show: its `source` (the hidden request's `claim.source`) and `by`, the `claim.source` shown over it or `person` for the person's… */
  readonly light_outranked: Topic<"light/outranked", LightOutranked>;
  /** A light asked for on `light/request` that the ring has shown on resting frames for 350 ms, said then and again after each renewal while it is shown: its `source` (the request's `claim.source`) and… */
  readonly light_reached: Topic<"light/reached", LightReached>;
  /** A light asked for that lapses (#940, skills.md): a `claim` (`source`, a part or `skill:<name>`; `priority`, one of `idle`, `skill`, `conversation`, `safety`, `person`, in the order they give way; t… */
  readonly light_request: Topic<"light/request", LightRequest>;
  /** The ring's base setting, the light as it was set (by voice, the app, `actions/call`); a program's `pai.light()` doesn't show here, only in `light/drawn`. */
  readonly light_state: Topic<"light/state", Light>;
  /** `Light::TOPICS` names the first two; `light/test` is the self-test's (`pai_selftest::ring::TEST_TOPIC`) and `light/drawn` the ring's drawn light (`pai_actions::light::DRAWN`). */
  readonly light_test: Topic<"light/test", unknown>;
  /** One bounded operational summary. */
  readonly logs: Topic<"logs", Log>;
  /** One completed request on the restricted forget socket. */
  readonly memory_forget_calls: Topic<"memory/forget_calls", ServiceCall>;
  /** Memory has forgotten everything it kept under a person, asked by the app or by voice: the person's id only, or none for every person (memory.md). */
  readonly memory_forgot: Topic<"memory/forgot", MemoryForgot>;
  /** What the people at the lamp asked it about speaking first, as typed facts for the policy (#813, memory.md): `person` (the memory's id `p-<hex>` of the known person, or `everyone`), `quiet` (asked n… */
  readonly memory_rules: Topic<"memory/rules", Rules>;
  /** A short text the lamp sends unasked, for the person's phone: `from` (`skill:<name>`) and `text`, one line of at most 280 bytes; guard mode's news (messages.md, "Unasked texts"). */
  readonly messages_out: Topic<"messages/out", MessageOut>;
  /** A block's header: sample rate, channels, sample format, the block's count. */
  readonly mic1_audio: Topic<"mic1/audio", { audio: Audio; pcm_b64: string }>;
  /** A block's header: sample rate, channels, sample format, the block's count. */
  readonly mic2_audio: Topic<"mic2/audio", { audio: Audio; pcm_b64: string }>;
  /** Legacy audio topic. */
  readonly mic2_sleep_audio: Topic<"mic2/sleep_audio", { audio: Audio; pcm_b64: string }>;
  /** A kept add-on's mood for `pai-mood` (#2530): a clock stamp, the add-on, energy within ±0.1, warmth from 0 to 0.1, and `until_us` at most 10 minutes after the stamp. */
  readonly mood_nudge: Topic<"mood/nudge", MoodNudge>;
  /** The lamp's mood, from pai-mood (mood.md), with the optional `familiar`, `breath` and `felt`; `felt`, what the lamp felt, which a face read can start (a smile, someone low), never reaches a client:… */
  readonly mood_state: Topic<"mood/state", MoodState>;
  /** The lamp's name was heard in what its microphone hears: how sure the listener was, from 0 to 1, and how many milliseconds before this was sent the name began. */
  readonly name_heard: Topic<"name/heard", NameHeard>;
  /** Diagnostic event from `pai-name --near` with the peak score and time since crossing its threshold. */
  readonly name_near: Topic<"name/near", NameHeard>;
  /** The same hearing's first sign, as soon as the score reaches the listener's bar and while the name is still being said: the score so far, and how long ago it reached the bar. */
  readonly name_rising: Topic<"name/rising", NameHeard>;
  /** The setup walk's open invitations (`invitations`), and `walk`, whether the walk is under way (#4367; absent from an older voice: false), and `done_at_unix_ms`, when the walk's first done line finis… */
  readonly onboarding_pending: Topic<"onboarding/pending", OnboardingPending>;
  /** Actions session, persisted revision and up to eight source-owned light/volume ceilings */
  readonly output_caps: Topic<"output/caps", OutputCaps>;
  /** Whether pai-peek runs in monitor mode (`on`), said by pai-peek every 5 s while it runs (on once its words socket listens; off at start in any other mode and when it stops), read by the voice and pa… */
  readonly peek_monitor: Topic<"peek/monitor", PeekMonitor>;
  /** What the policy decided (policy.md): what it was about, the choice, its probability, the decision model's answer to each question by the question's name, who decided, how long the asking took, whet… */
  readonly policy_decisions: Topic<"policy/decisions", Decision>;
  /** privacy/observation */
  readonly privacy_observation: Topic<"privacy/observation", unknown>;
  /** privacy/state */
  readonly privacy_state: Topic<"privacy/state", unknown>;
  /** privacy/switch */
  readonly privacy_switch: Topic<"privacy/switch", unknown>;
  /** A part asks for health and crash reports to stop: `share`, and `held` (left out when false) when the line's answer was held. */
  readonly reports_request: Topic<"reports/request", ReportsRequest>;
  /** Whether reports are being sent (`share`: the switch on and the person's choice, on unless they kept a no), how many wait (`queued`), and how the newest choice was made: `by` (`voice`, `app`, `setup`… */
  readonly reports_state: Topic<"reports/state", ReportsState>;
  /** Not a program's to publish: the bridge accepts it, but any message here can stop the unplug skill, re-fold or hold the body, and stop Expression's body motion until the lamp restarts. */
  readonly ring_unplug_state: Topic<"ring/unplug_state", unknown>;
  /** How the whole lamp is: the worst level, one sentence, every part that has reported with its level, message and age, worst first, and the parts that are expected and never reported */
  readonly robot_health: Topic<"robot/health", Health>;
  readonly lamp_health: Topic<"robot/health", Health>;
  /** `online` true, false or absent (nobody knows), `from` the part whose link said so, `down_for_s` while offline */
  readonly robot_online: Topic<"robot/online", Online>;
  readonly lamp_online: Topic<"robot/online", Online>;
  /** Whether the lamp is paused, as `pai-keeper pause` or `resume` last said; kept until the next, read with `latest` by each part that honours it (keeper.md, "Named states and the pause") */
  readonly robot_pause: Topic<"robot/pause", Pause>;
  readonly lamp_pause: Topic<"robot/pause", Pause>;
  /** The self-test's newest run, kept until the next (selftest.md) */
  readonly robot_selftest: Topic<"robot/selftest", SelfTest>;
  readonly lamp_selftest: Topic<"robot/selftest", SelfTest>;
  /** Turn the lamp off (#3697): `stamp` (the asker's boot clock), `source` (`button` from `controls`, the only one: the app asks through setup's change helper) and `reason`. */
  readonly robot_shutdown_request: Topic<"robot/shutdown_request", ShutdownRequest>;
  readonly lamp_shutdown_request: Topic<"robot/shutdown_request", ShutdownRequest>;
  /** What the face at the desk shows, against the person's own sitting (#1678, eyes.md): `state` (`away`, `at_desk`, `leaning_in`, `head_down`; `leaning_back` and `sitting_low` were dropped after lamp-7… */
  readonly room_activity: Topic<"room/activity", RoomActivity>;
  /** Whether anyone is at the lamp (#1677, presence.md): `someone`, a face seen or a voice heard within 20 s (`RoomPresence::SOMEONE_WITHIN_S`), held so a reader that acts on a leaving stays calm throug… */
  readonly room_presence: Topic<"room/presence", RoomPresence>;
  /** Unknown, quiet or busy; and `another_voice`, only where the second worker's one-face rule tracks it (`PAI_PERSON_SCOPE_ONE_FACE=on`): `false` when the conversation has shown no other person, `true`… */
  readonly room_state: Topic<"room/state", RoomState>;
  /** Someone at the desk stood up and left (#1678): `sitting_s`, the sitting they left, and `side` (`left` or `right`, the side of the picture they were last seen at; added 2026-10-20, optional, left ou… */
  readonly room_stood_up: Topic<"room/stood_up", StoodUp>;
  /** Counts and, only while enabled and ready, the oldest pending occurrence's identity and timing; no reminder text */
  readonly schedule_due: Topic<"schedule/due", ScheduleDue>;
  /** Whether the owner's opt-in to seen activity stands as `pai-seen` holds it (#6543, seen.md): `on`, yes or no, with no name, time or word; no fresh value is no. */
  readonly seen_opt_in: Topic<"seen/opt_in", SeenOptIn>;
  /** The voice's answer: what its microphone made of the lamp's own last speaking turn; nothing is played (speaker-check.md) */
  readonly selftest_speaker: Topic<"selftest/speaker", SpeakerCheck>;
  /** pai-selftest asks the voice for its speaker check: an `id` the answer repeats and the `occasion`, `factory` or `on_demand` (speaker-check.md) */
  readonly selftest_speaker_request: Topic<"selftest/speaker/request", SpeakerCheckRequest>;
  /** A skill asks the policy whether the lamp may do something it would start itself (#939, policy.md): the ask's number (the asker's monotonic clock in µs, positive), the skill's name, the act (`hello`… */
  readonly skills_ask: Topic<"skills/ask", SkillAsk>;
  /** One stage of a run of a physical skill (skills.md): the skill's name, the `SkillStage` (`triggered`, `asked`, `answered`, `done`), why in words, and, with `answered` only, whether the Policy `allow`… */
  readonly skills_events: Topic<"skills/events", SkillEvent>;
  /** `pai-skills`' long held triggers and the nudges' limits kept across a short restart (#10709): its own record `{"version", "boot", "written_us", "holds", "limits"}`, or `"unknown": true` with no hol… */
  readonly skills_holds: Topic<"skills/holds", unknown>;
  /** A skill's `do.task` run and its answer at its gate (#7873): the skill's name and a `SkillTaskStage`. */
  readonly skills_tasks: Topic<"skills/tasks", SkillTask>;
  /** Where `pai-skills` keeps the skills' tool catalog (#10709): `file`, the absolute path of its `tools.json`, never the file. */
  readonly skills_tools: Topic<"skills/tools", SkillTools>;
  /** A computer's sound for the lamp's speaker (`speaker.stream`, control.md "The speaker"): the same header and `json+pcm` payload as a microphone's block, 24 kHz mono S16LE, in blocks of 10 to 100 ms. */
  readonly speaker_audio: Topic<"speaker/audio", { audio: Audio; pcm_b64: string }>;
  /** The mixer's owning Actions process reports host `stamp`, publisher `session_id`, monotonic `mute_generation`, optional `volume_raw` (0–100) and logical/observed `muted`; unavailable volume grants n… */
  readonly speaker_state: Topic<"speaker/state", SpeakerState>;
  /** The speaker's volume as everyone sees it: `volume` 0–100 of the lamp's allowed range, `muted` exactly at 0. */
  readonly speaker_volume: Topic<"speaker/volume", SpeakerVolume>;
  /** The sound the VOICE plays, put on the bus instead of into a sound card (`pai-voice --speaker-device bus:speaker1`, for a developer's computer beside pai-sim): the voice publishes it and a simulator… */
  readonly speaker1_play: Topic<"speaker1/play", { audio: Audio; pcm_b64: string }>;
  /** Reserved. */
  readonly stop_heard: Topic<"stop/heard", StopHeard>;
  /** The lamp's own engines' health and readiness and the engine choice (#10724 step 1, tasks.md): `default`, the lamp's default agent as last read (absent until one is read), and for each engine with a… */
  readonly tasks_engines: Topic<"tasks/engines", TaskEngines>;
  /** How each piece of work handed over is going (tasks.md): the store, the run of the tasks part that counted the changes (counts begin again at each run), and for each task its engine, `AgentState`, s… */
  readonly tasks_status: Topic<"tasks/status", TaskStatus>;
  /** One step an agent took on a task handed over (#7267): the task's number (as `tasks/status` and `voice/decision` give it), its engine, the step's number from 1, or 0 for the task's prompt (#9211), w… */
  readonly tasks_step: Topic<"tasks/step", TaskStep>;
  /** Events of a job handed to the lamp's agent with `think/slow`, made by the bridge (`sdk/bridge/src/slow.rs`). */
  readonly think_slow_events: Topic<"think/slow/events", unknown>;
  /** The app's Check for update (#4153, cloud.md): `{}`, or `{"retry": SEQUENCE}` when the owner retries a refused build (#6266): `serve` drops that refusal (if it is one) before the round. */
  readonly update_check: Topic<"update/check", UpdateCheck>;
  /** The app's install of a missing agent (#6240, cloud.md, "The lamp's agents"): `{"engine": "hermes"}`. */
  readonly update_engine_install: Topic<"update/engine_install", EngineInstallAsk>;
  /** What lamp-update is doing and last did: the running build, `now` (`idle`, `checking`, `fetching`, `switching`, `watching`, `restoring`) and the last round's outcome by name, build and time, with no… */
  readonly update_status: Topic<"update/status", UpdateStatus>;
  /** Actual admitted human speech or pause, with session and turn */
  readonly voice_activity: Topic<"voice/activity", PersonActivity>;
  /** A hello is due and held for the policy: published by the voice until #2825 removed its own hello, published by nobody now; the policy puts a skill's hello ask as one (speaking-first.md): the arriva… */
  readonly voice_arrival: Topic<"voice/arrival", VoiceArrival>;
  /** Whether the camera may be open: the voice's `allowed`, yes every 0.5 s while the microphone is permitted and no once, at once, when it is not, with `close_receipt` (the close's token) when a no ask… */
  readonly voice_camera_permit: Topic<"voice/camera_permit", CameraPermit>;
  /** What the lamp decided on a turn (#7267): `answered` with the functions it called (`tools`, names only, in name order, at most 8, each at most 40 bytes of lowercase letters, digits and `_`), `handed`… */
  readonly voice_decision: Topic<"voice/decision", VoiceDecision>;
  /** A turn's exchange with the second voice's model (#9211), once the turn ends, for a turn the lamp answered or that failed on its way (never one held back or declined): `request`; `calls`, each tool… */
  readonly voice_exchange: Topic<"voice/exchange", VoiceExchange>;
  /** Text, whether it is finished, and the locale and the request's number if known. */
  readonly voice_heard: Topic<"voice/heard", Speech>;
  /** A line the lamp says, once, as it begins to play (a reply: once it has played out, `cut` when it was talked over or stopped, so its `text` is what the model wrote, not all of what was said; recordi… */
  readonly voice_line: Topic<"voice/line", SaidLine>;
  /** Ready, or unavailable with one of seven kinds of reason */
  readonly voice_link: Topic<"voice/link", VoiceLink>;
  /** Whether the voice's software mute is on (`muted`), and why: `reason: "sleep"` when a hold (the head's, the button's or the base's, #9036) or a spoken "go to sleep" put the lamp to sleep, absent for… */
  readonly voice_mute: Topic<"voice/mute", VoiceMute>;
  /** voice/permission */
  readonly voice_permission: Topic<"voice/permission", unknown>;
  /** Committed speaker interval and its level, with cancellation identity */
  readonly voice_playout: Topic<"voice/playout", VoicePlayout>;
  /** Voice controller identity, microphone generation, original physical acquisition, expiry, capture permission and known/unknown physical mute */
  readonly voice_privacy: Topic<"voice/privacy", MicrophonePrivacy>;
  /** Optional complete timing heartbeat with a positive audio generation and explicit resumable hold */
  readonly voice_progress: Topic<"voice/progress", VoiceProgress>;
  /** The request number of a held remark. */
  readonly voice_remarked: Topic<"voice/remarked", VoiceRemarked>;
  /** Text, whether it is finished, and the locale and the request's number if known. */
  readonly voice_said: Topic<"voice/said", Speech>;
  /** Optional committed playout interval belonging to one matching audio generation */
  readonly voice_sound: Topic<"voice/sound", VoiceSound>;
  /** Resting, listening, thinking or speaking */
  readonly voice_state: Topic<"voice/state", VoiceState>;
  /** Explicit voice session/turn/readiness and scheduled/terminal edges */
  readonly voice_timing: Topic<"voice/timing", VoiceTiming>;
  /** A line's request, its arousal (calm -1 to lively +1) and how sure, from its prosody against the person's baseline, and its words' valence (down -1 to glad +1) when a word says it. */
  readonly voice_tone: Topic<"voice/tone", VoiceTone>;
  /** A turn's request and its verdict, `answered` or `held_back` as not said to the lamp (#1155). */
  readonly voice_turn: Topic<"voice/turn", VoiceTurn>;
  /** The voice's account of its turn records since its epoch (#8830): turns admitted, finalized, finalized with no admission, open now (a gauge), evicted by the open-turn cap, finished after eviction; r… */
  readonly voice_turn_accounting: Topic<"voice/turn_accounting", TurnAccounting>;
  /** One finished turn, without its words (#8726): its number, its time in whole minutes, heard to first sound in ms, its outcome (answered, stuck, refused, held, asked again, error, no answer, lost ans… */
  readonly voice_turn_record: Topic<"voice/turn_record", TurnRecord>;
  /** One answer's wait, end of speech decided to its first audio, in whole milliseconds (`after_ms`), for the report counters' `voice_turn_ms` (cloud.md, "Report counters") */
  readonly voice_turn_time: Topic<"voice/turn_time", VoiceTurnTime>;
  /** One snapshot of the moment from pai-world (world.md, #9154): `people_in_view`, `known_in_view` (a count, never who, never more than `people_in_view`) and `facing_lamp`; `someone_talking`, `talking_`… */
  readonly world_state: Topic<"world/state", WorldState>;
};

export declare const services: {
  /** Call one of the executive's functions (the light, the volume, timers…): the same calls the voice's model makes. */
  readonly actions_call: Service<"actions/call", { name?: string; args?: Record<string, unknown> }, { ok?: boolean; result?: Record<string, unknown>; [key: string]: unknown }>;
  /** The executive's functions now, from its `tools.json`. */
  readonly actions_tools: Service<"actions/tools", Record<string, never>, { tools?: unknown[]; [key: string]: unknown }>;
  /** Put a program on the lamp and run it: its files replace an earlier version whole. */
  readonly apps_deploy: Service<"apps/deploy", { name?: string; entry?: string; files?: Record<string, unknown>; restart?: string }, { name?: string; state?: string; pid?: number; started?: number; restarts?: number; last_exit?: unknown; [key: string]: unknown }>;
  /** The programs on the lamp and how each is. */
  readonly apps_list: Service<"apps/list", Record<string, never>, unknown>;
  /** Up to a program's last 200 log records, including bridge notes; `apps/<name>/log` gives them as they come. */
  readonly apps_logs: Service<"apps/logs", { name?: string }, { lines?: unknown[]; [key: string]: unknown }>;
  /** Stop a program and remove it, files and all; its log channel goes too. */
  readonly apps_remove: Service<"apps/remove", { name?: string }, { name?: string; removed?: boolean; [key: string]: unknown }>;
  /** Start a deployed program that was stopped or finished; an already running one keeps running. */
  readonly apps_start: Service<"apps/start", { name?: string }, { name?: string; state?: string; pid?: number; started?: number; restarts?: number; last_exit?: unknown; [key: string]: unknown }>;
  /** Stop a program's process group: SIGTERM, then SIGKILL if it remains after 2 s. */
  readonly apps_stop: Service<"apps/stop", { name?: string }, { name?: string; state?: string; pid?: unknown; started?: number; restarts?: number; last_exit?: Record<string, unknown>; [key: string]: unknown }>;
  /** Tell the body where a face is, as the eyes do: the body looks there while it may. */
  readonly body_gaze: Service<"body/gaze", { face?: unknown }, { sent?: boolean; [key: string]: unknown }>;
  /** Ask the body for a gesture, a mood or a move, as one datagram. */
  readonly body_mood: Service<"body/mood", { gesture?: string; mood?: string; level?: unknown; move?: Record<string, unknown> }, { sent?: boolean; [key: string]: unknown }>;
  /** Ask the eyes about faces they know. */
  readonly eyes_who: Service<"eyes/who", { remember?: string; forget?: string; list?: boolean; who?: boolean }, { forgot?: boolean; name_id_free?: boolean; [key: string]: unknown }>;
  /** Not open to the kit yet: memory's socket is its own user's alone. */
  readonly memory_call: Service<"memory/call", Record<string, never>, unknown>;
  /** One line to one of the kit's own stream sockets, and every line it answers. */
  readonly robot_socket: Service<"robot/socket", { path?: string; line?: unknown; timeout_ms?: unknown; lines?: unknown }, { lines?: unknown[]; [key: string]: unknown }>;
  readonly lamp_socket: Service<"robot/socket", { path?: string; line?: unknown; timeout_ms?: unknown; lines?: unknown }, { lines?: unknown[]; [key: string]: unknown }>;
  /** Ask the schedule (timers and reminders), one line and its answer. */
  readonly schedule_call: Service<"schedule/call", { op?: string; [key: string]: unknown }, { ok?: boolean; store_id?: string; revision?: number; pending?: number; [key: string]: unknown }>;
  /** Call an installed skill's tool, as the voice does. */
  readonly skills_call: Service<"skills/call", { name?: string; args?: Record<string, unknown> }, { ok?: boolean; result?: Record<string, unknown>; [key: string]: unknown }>;
  /** Check a skill folder, installing nothing. */
  readonly skills_check: Service<"skills/check", { name?: string; files?: Record<string, unknown> }, { ok?: boolean; said?: string; [key: string]: unknown }>;
  /** The skills the developer kit pushed to this lamp, each as the running pai-skills loads it with every other skill: one whose function another took first is not on, and says why. */
  readonly skills_list: Service<"skills/list", Record<string, never>, { ok?: boolean; skills?: unknown[]; [key: string]: unknown }>;
  /** Put a skill folder on the lamp, as a skill pushed from the developer kit. */
  readonly skills_push: Service<"skills/push", { name?: string; files?: Record<string, unknown> }, { ok?: boolean; skill?: Record<string, unknown>; [key: string]: unknown }>;
  /** Take a skill the developer kit pushed off the lamp. */
  readonly skills_remove: Service<"skills/remove", { name?: string }, { ok?: boolean; said?: string; [key: string]: unknown }>;
  /** The installed skills' tools now, from their `tools.json`. */
  readonly skills_tools: Service<"skills/tools", Record<string, never>, { tools?: unknown[]; [key: string]: unknown }>;
  /** Ask the tasks part (work handed to an agent) on its public socket, one line and its answer: `status`, `targets`, `list`, `get_task`, `get_observation`, `get_progress`, `tasks_now`, `work`, `work_li`… */
  readonly tasks_call: Service<"tasks/call", { op?: string; [key: string]: unknown }, { ok?: boolean; targets?: unknown[]; [key: string]: unknown }>;
  /** Ask the voice's chat model one question, with the lamp's credential added on the lamp. */
  readonly think_fast: Service<"think/fast", { prompt?: string; system?: string | null; persona?: boolean }, { text?: string; [key: string]: unknown }>;
  /** Hand a job to the lamp's agent (OpenClaw or Hermes), through pai-tasks (`sdk/bridge/src/slow.rs`). */
  readonly think_slow: Service<"think/slow", { task?: string; say?: boolean }, { task_id?: string; store?: string; [key: string]: unknown }>;
  /** Say something. */
  readonly voice_say: Service<"voice/say", { text?: string; exact?: boolean; priority?: unknown; expires_in_ms?: number; quiet?: boolean; skill?: string; cue?: string }, { outcome?: string; [key: string]: unknown }>;
};

/** What `pai-cloud` knows of the lamp's login. */
export type AccountState = { signed_out: boolean; for_s?: number };

/** A known part or authenticated caller class. */
export type ActionCaller = "voice" | "skills" | "control" | "tasks" | "expression" | "eyes" | "cloud" | "actions" | "addons" | "policy" | "setup" | "body" | "root_helper" | "skill" | "computer" | "unknown";

export type ActionCapability = "volume" | "button_gestures" | "head_gestures" | "strip_gestures" | "privacy_slide" | "playback_stop" | "speech_context" | "microphone_mute";

/** A closed prefix, including the quiet tail. */
export type ActionCoverage = { version: number; server: ActionServer; producer_boot: string; capabilities: Array<ActionCapability>; start_us: number; end_us: number; terminal_sequence: number; published: number; queue_dropped: number; publish_failed: number; rejected: number; coverage_failed: number; source_known: boolean; unknown_intervals: number };

/** One completed direct call. */
export type ActionDone = { server: ActionServer; caller: ActionCaller; operation: string; outcome: ActionOutcome; reason?: ActionReason | null; elapsed_us: number; request_id: number };

/** Done means the server's existing success receipt, not physical completion. */
export type ActionOutcome = "done" | "refused" | "failed";

/** Fixed codes only: neither an error's Display nor a refusal's words go here. */
export type ActionReason = "bad_request" | "unknown_operation" | "not_allowed" | "unavailable" | "busy" | "expired" | "interrupted" | "conflict" | "limit" | "io" | "internal" | "uncertain";

/** The boundary which answered, not necessarily the final actuator. */
export type ActionServer = "actions" | "body_mood" | "body_gaze" | "tasks" | "say" | "control" | "controls" | "voice";

/** What the face at the desk shows, against this sitting's baseline. */
export type Activity = "away" | "at_desk" | "leaning_in" | "head_down";

/** An add-on's say, past the judge's rules, put to the policy (#2530 part 2, `addon/ask`): written only by the add-ons' judge (`pai-addons`), and answered by a `crate::Decision` with `about` `addon` n… */
export type AddonAsk = { proposal: number; addon: string; why: string; sure: number };

/** What the add-ons' judge said of one proposal (`addon/decision`, #2530): kept or dropped, by which rule, and why in words for the journal and a person reading the bus. */
export type AddonDecision = { proposal: number; addon: string; act: string; choice: string; by: string; why: string };

/** A light an add-on proposes: the same shape a skill's light takes. */
export type AddonLight = { colour: string; level: number; pattern?: LightPattern | null };

/** A small nudge of the lamp's inner state (`mood/state`), for a while. */
export type AddonMood = { energy?: number | null; warmth?: number | null; for_ms: number };

/** An add-on's proposal, as `pai-skills` writes it. */
export type AddonProposal = { proposal: number; addon: string; version: string; act: string; why: string; sure: number; holds_ms: number; light?: AddonLight | null; gesture?: string | null; mood?: AddonMood | null; note?: string | null };

/** One request the voice heard, and the signs that it was said to the lamp from close to it. */
export type Addressed = { session: number; request: number; began_us: number; ended_us?: number | null; rise_db?: number | null; near?: boolean | null; looks: number; facing_height?: number | null; facing_share?: number | null; facing_close?: boolean | null; name_score: number; addressed: boolean; like_asker?: number | null };

/** How an agent stands, as Harness last listed it (`harness ps`). */
export type AgentState = "working" | "idle" | "needs_input" | "starting" | "installing" | "stopped" | "offline" | "failed" | "unknown" | "missing";

/** How stuffy the air is, from its carbon dioxide. */
export type AirFeel = "fresh" | "fine" | "stuffy" | "very_stuffy" | "unknown";

/** What the air sensor read last (`air/state`). */
export type AirState = { pm1_0?: number | null; pm2_5?: number | null; pm4_0?: number | null; pm10?: number | null; humidity?: number | null; temperature?: number | null; co2_ppm?: number | null; feel: AirFeel };

/** A call the model made, as checked by the voice (`apps/call`): `call` is the voice's own id for it, unique and never reused (the app's idempotency key), `name` the tool's own name and `args` its che… */
export type AppCall = { call: string; app: string; name: string; args: unknown };

/** An app's answer to a call, or the lamp's word for why there is none (`apps/called`, from pai-control, once a call): exactly one of `result`, a JSON object, and `error`, one plain line. */
export type AppCalled = { call: string; app: string; result?: unknown | null; error?: string | null };

/** An installed app's live context line, checked and tidied at the door, for the voice to tell during the app's session (`apps/context`, pai-control to the voice; `apps.context`, #7415). */
export type AppContext = { app: string; name: string; line: string; for_ms: number };

/** The help of the apps installed now, the newest kept (`apps/help`). */
export type AppHelps = { apps: Array<AppsHelp> };

/** An installed app's fact, checked and tidied at the door, for the voice to keep for the lamp's known person (`apps/remember`, pai-control to the voice). */
export type AppRemember = { ask: number; app: string; name: string; text: string; at_unix_ms: number };

/** How an `AppRemember` went, the voice to pai-control (`apps/remembered`): `outcome` is `KEPT`, or why not in one word (memory's or `Refused::code`'s error code, or `UNAVAILABLE`). */
export type AppRemembered = { ask: number; app: string; outcome: string };

/** An installed app's exact `say` that played whole (`apps/said`, #8422): the voice's coordinator, where the line plays, to its second-route worker, which tells it to the model as a quoted note for 2… */
export type AppSaid = { app: string; name: string; words: string };

/** The app took the line: the voice ends that request and says nothing (`apps/took`, from pai-control; `turn` is the request it answers). */
export type AppTook = { turn: number; app: string };

/** One of an app's tools, as its checked tools file gives it. */
export type AppTool = { name: string; description: string; parameters?: unknown | null; outside?: boolean };

/** The tools of the apps running now, each with a session open, the newest kept (`apps/tools`, from pai-control). */
export type AppTools = { apps: Array<AppsTools> };

/** The voice holds a final line that says a trigger: `turn` is its request, `phrase` the words heard, `trigger` the manifest's own (`apps/trigger`). */
export type AppTrigger = { turn: number; app: string; trigger: string; phrase: string; at_ms: number };

/** The triggers of the apps running now, the newest kept (`apps/triggers`). */
export type AppTriggers = { apps: Array<AppsTriggers> };

export type AppsHelp = { app: string; help: Record<string, string> };

/** A running app's tools: its manifest name, its title as shown, when its session began (the one running longest keeps the voice's section), its tools, and the phrases its connections listen for (`phr`… */
export type AppsTools = { app: string; title: string; since_ms: number; tools: Array<AppTool>; phrases?: Array<string> };

export type AppsTriggers = { app: string; triggers: Array<string> };

/** Where an attachment from the app is and what it is. */
export type AttachRef = { path: string; id: string; kind: string; mime: string; bytes: number; sent_at: number };

/** A single, temporary focus. */
export type AttentionTarget = { kind: "face" } & { publisher_boot: string; id: string } | { kind: "sound" } | { kind: "touch" };

/** One block of sound from a microphone (`mic1/audio`, `mic2/audio`). */
export type Audio = { sample_rate: number; channels: number; sample_format: string; sequence: number };

/** The board's heat now. */
export type BoardHeat = { level: HeatLevel; zone: string; c: number; trip_c: number };

/** The computer the lamp runs on (`board/state`): the numbers, for programs and plots. */
export type BoardState = { temperature_c: Record<string, number>; cpu_load: number; memory_used: number; disk_free: number; uptime_s: number; wifi_dbm?: number | null; clock_synced?: boolean | null };

/** One run's bodies: at most one with MoveNet SinglePose, none when the run found no person. */
export type Bodies = { stamp: number; bodies: Array<Body>; model: string };

/** One person. */
export type Body = { score: number; keypoints: Array<Keypoint> };

/** A gesture of the body's began, ended or was dropped (`body/gesture`), said where pai-body's journal says `gesture NAME`, `gesture over` and `gesture NAME dropped: ...`. */
export type BodyGesture = { name: string; state: GestureState; source?: string | null; why?: string | null; by?: string | null; mark?: string | null };

/** What the body may do, joint by joint (`body/limits`): its bounds, the poses it keeps, and the caps on how it moves. */
export type BodyLimits = { joints: Array<JointLimits>; speed: number; acceleration: number; force?: number | null; heat_stop: number; stands: boolean; app_reach?: boolean };

/** Offsets in radians, not servo counts or absolute readback positions. */
export type BodyOffsets = { base_yaw: number; shoulder: number; elbow: number; head_roll: number; head_pitch: number };

/** A task handed to a brain changed (`brain/events`, #10724 step 2): its store revision moved (its hand-over, a new result kept, or anything else of it). */
export type BrainEvent = { store_id: string; task: number; engine: string; revision: number; hand_over: HandOver; result?: TaskResult | null };

export type ButtonControlState = { name: string; pressed: boolean; armed: boolean; held_us?: number | null; tier: HoldTier };

/** What a call was to. */
export type CallKind = "stt" | "llm" | "tts" | "tool" | "app" | "memory" | "task";

/** The eyes' receipt that the camera was closed for one close the voice asked about (`close_receipt` on `voice/camera_permit`, #1802): sent once the camera is shut, never while it is open. */
export type CameraClosed = { close: number; released: boolean };

/** Whether the camera may be open: the voice's grant to the eyes (`voice/camera_permit`, #10152; until then the datagrams on the eyes' `permit.sock`). */
export type CameraPermit = { allowed: boolean; close_receipt?: number | null };

/** How a call failed. */
export type CaseOutcome = "error" | "timeout" | "refused";

/** A text the person sent (`chat/in`). */
export type ChatIn = { run_id: string; session_id?: string | null; text: string; speak?: boolean };

/** A piece of what the lamp sends back (`chat/out`). */
export type ChatOut = { run_id?: string | null; session_id?: string | null; part: ChatPart; text: string };

/** What a piece of the lamp's reply is. */
export type ChatPart = "delta" | "final" | "error" | "task_news";

/** Who asks, how much it matters, and until when, on the asker's clock. */
export type Claim = { source: string; priority: Priority; clock_id: string; until_us: number };

/** Microseconds on this machine's CLOCK_MONOTONIC, never a publisher's private process clock or Unix time. */
export type ClockStamp = { clock_id: string; at_us: number; sequence: number };

/** One consent as `consent::allowed` reads its file, and what a reader needs beside it: who kept it, when, and whether there is a file at all. */
export type Consent = { allowed: boolean; no?: boolean; by?: string | null; at_unix_s?: number | null; gone?: boolean };

/** Every consent the lamp keeps, as its one writer reads the consent folder now (`consent/state`). */
export type ConsentState = { face_expressions: Consent; room_sounds: Consent; seen_activity: Consent };

export type ControlFault = "missing" | "stale" | "future" | "out_of_order" | "wrong_clock" | "reader_changed" | "overflow" | "invalid" | "clock_reset";

/** Source edge duration is separate from publication time. */
export type ControlGesture = { stamp: ClockStamp; session_id: string; source: ControlSource; name: string; gesture: Gesture; intent: ControlIntent; duration_us: number; released_us: number; enabled: boolean };

/** One-way requests only. */
export type ControlIntent = "stop" | "software_mute" | "pet";

export type ControlSource = "button" | "headpad" | "base";

export type ControlsState = { stamp: ClockStamp; session_id: string; enabled: boolean; ready: boolean; fault?: ControlFault | null; buttons: Array<ButtonControlState>; head_active: boolean; base_ready: boolean; base_held_us?: number | null; base_tier: HoldTier; latest_stop?: ControlGesture | null; latest_mute?: ControlGesture | null; event_sequence: number; rejected_inputs: number; privacy?: PrivacySwitch | null; no_privacy_slide?: boolean };

/** One thing the policy decided (`policy/decisions`): what the question was about, what was chosen, how likely the policy held it to be right, and what each judgement behind it was. */
export type Decision = { about: string; choice: string; probability: number; answers: Record<string, number>; by: string; took_ms: number; shadow: boolean; request?: number | null; task?: string | null; arrival?: number | null; ask?: number | null; proposal?: number | null };

/** What the lamp decided on a turn (`voice/decision`, #7267): answered it itself, handed work over, or held its answer back. */
export type DecisionKind = "answered" | "handed" | "held_back" | "error";

/** The desk work last seen, as a coarse kind: never the raw label ("reading newspaper"). */
export type DeskWork = "computer" | "phone" | "reading" | "writing" | "none";

/** What came back, or why nothing did. */
export type DeviceAnswer = { is: "list" } & { devices: Array<DeviceRow> } | { is: "state" } & { device_id: string; status: DeviceStatus; state: DeviceState } | { is: "command" } & { device_id: string; status: DeviceStatus; reason?: string | null } | { is: "none" } & { why: NoAnswer };

/** What the lamp asks about. */
export type DeviceAsk = { what: "list" } | { what: "state" } & { device_id: string } | { what: "command" } & { device_id: string; command: DeviceCommand };

/** What a desk is told: a height, or to stop. */
export type DeviceCommand = { command: "goto_height" } & { cm: number } | { command: "stop" };

/** One device the owner has, as the cloud lists it. */
export type DeviceRow = { device_id: string; device_type: DeviceType; name: string; commands: Array<string> };

/** A device's reading: only the fields its kind has, `None` for one the cloud has not got (a desk that has not reported a height says `null`). */
export type DeviceState = { online?: boolean | null; height_cm?: number | null; today_ml?: number | null; sips_today?: number | null; goal_ml?: number | null };

/** How the cloud answered a command or a read. */
export type DeviceStatus = "ok" | "refused" | "error";

export type DeviceType = "desk" | "hydrate";

export type DevicesAnswer = { req_id: string } & DeviceAnswer;

/** One question or command, by the id its answer comes back under. */
export type DevicesAsk = { req_id: string } & DeviceAsk;

/** A device's own news: `hydrate.sip` `{ml, today_ml, sips_today}`, `desk.height` `{height_cm}`. */
export type DevicesEvent = { device_id: string; device_type: DeviceType; event: string; at: string; data: unknown };

/** One part's health (`diagnostics`): its level, the part, what is the matter for a person, and a few facts that explain the level. */
export type Diagnostic = { level: Level; name: string; message: string; values: Array<KeyValue> };

/** What the person was last seen doing, as a coarse kind: never the raw label ("eating burger"). */
export type Doing = "drinking" | "eating" | "break" | "none";

/** One activity newly seen: an event, once each time, for Policy and logs. */
export type DoingSeen = { what: Doing; confidence: number };

/** The level kept now. */
export type Energy = { level: number; chosen: boolean };

/** One agent (engine) of the lamp's Harness, for the app (#6240): `state` one of `EngineInstall::STATES`, `version` with `installed` only, `reason` with `failed` only and always with it, one of `Engin`… */
export type EngineInstall = { state: string; version?: string | null; reason?: string | null; at_unix_ms?: number | null };

/** The app's install of a missing agent (`update/engine_install`, #6240): pai-cloud asks `lamp-update serve` to install `engine` at its next round, past the install's own quiet-stretch and clock windo… */
export type EngineInstallAsk = { engine: string };

/** Why an engine's kept session is not ready, from a fixed list (pai-tasks' `pai_agent_gateway::Error`, #10724). */
export type EngineNotReady = "not_ready" | "refused" | "lost" | "timed_out" | "busy" | "resetting" | "other";

/** One engine of the lamp's own, as pai-tasks last looked at it. */
export type EngineReadiness = { engine: string; ready: boolean; why?: EngineNotReady | null; since_unix_ms?: number | null };

/** Evidence the voice has or lacks: `unknown` when nothing it saw says either way, never read as `no` or as a success (#8830). */
export type Evidence = "yes" | "no" | "unknown";

/** One tool the model called in the turn, in the order called: its name always; its arguments and result only with words on. */
export type ExchangeCall = { name: string; args?: ExchangeWords | null; result?: ExchangeWords | null };

/** Words on `voice/exchange`: at most `EXCHANGE_MOST_BYTES`, cut on a whole character; `cut` says they were. */
export type ExchangeWords = { text: string; cut?: boolean };

export type ExpressionBody = { lease: ExpressionLease; offsets: BodyOffsets; hold: boolean; gaze?: ExpressionGaze | null };

export type ExpressionFace = "resting" | "listening" | "thinking" | "speaking" | "unavailable";

/** A normalized target, not a fabricated camera-to-joint calibration. */
export type ExpressionGaze = { face_id: string; x: number; y: number; observed_us: number; valid_until_us: number };

/** Receivers compare all times to their own CLOCK_MONOTONIC for this boot, reject older sequence/session/turns and expired leases at the hardware boundary, and stop expression when renewal ceases. */
export type ExpressionLease = { clock_id: string; session_id: string; voice_session_id: string; sequence: number; turn: number; request: number; issued_us: number; apply_us: number; valid_until_us: number };

export type ExpressionLight = { lease: ExpressionLease; setting: Light; face: ExpressionFace; brightness: number };

export type ExpressionRestOp = "rest" | "wake" | "cancel";

export type ExpressionRestPhase = "idle" | "resting" | "waking" | "completed" | "cancelled" | "refused";

/** A skill's bounded intent, never an actuator command or microphone permit. */
export type ExpressionRestRequest = { stamp: ClockStamp; skill: string; skill_session_id: string; expression_session_id: string; episode: number; op: ExpressionRestOp; valid_until_us: number };

/** Current planning receipt. */
export type ExpressionRestState = { stamp: ClockStamp; expression_session_id: string; enabled: boolean; request?: ExpressionRestRequest | null; phase: ExpressionRestPhase; reason?: string | null };

/** The skill that holds when the lamp sleeps at night (#940, `night-sleep`), said by `pai-skills` while that skill is installed, and again every `EXPRESSION_SLEEP_CLAIM_EVERY_US`. */
export type ExpressionSleepClaim = { skill: string; on: boolean };

/** What the planner intends, never a hardware completion report. */
export type ExpressionState = { stamp: ClockStamp; enabled: boolean; turn?: number | null; request?: number | null; behaviours: Array<string>; missing: Array<string>; warnings: Array<string>; body: boolean; light: boolean; asleep?: boolean | null };

/** The mean luma of the eyes' picture (BT.601, 0 black to 255 white). */
export type EyesLight = { luma: number };

/** The near face's height as a share of the picture's, 0 to 1. */
export type EyesNear = { size: number };

/** One face in the camera's view. */
export type Face = { id: string; xmin: number; ymin: number; xmax: number; ymax: number; confidence: number; yaw?: number | null; facing?: boolean | null; pitch?: number | null; looking?: boolean | null; speaking?: Speaking | null; follows?: string | null };

/** The faces in view now (`humans/faces/tracked`). */
export type Faces = { faces: Array<Face> };

/** One call of a turn that failed, as a case: what it was to, how it failed, the fixed code, how long it waited and which request it was. */
export type FailedCall = { kind: CallKind; outcome: CaseOutcome; http?: number | null; fault?: Fault | null; waited_ms: number; request: number };

/** How familiar: `new` until they come by often, `regular` about once a week kept up, `close` about three days a week. */
export type FamiliarLevel = "new" | "regular" | "close";

/** Recognition is deliberately unavailable. */
export type Familiarity = "unknown";

/** The fault category the voice already gives a failed service call (`net::Error::fault()`): a fixed list, never a service's own text. */
export type Fault = "local" | "transport" | "connect_timeout" | "response_timeout" | "authentication" | "quota_exceeded" | "rate_limited" | "server_unavailable" | "server_rejected" | "protocol";

/** A feeling and until when it holds, on the stamp's monotonic clock. */
export type Felt = { kind: FeltKind; until_us: number };

/** What the lamp felt (#3691): glad at a smile, a glad line or a kindly touch, lively at a surely lively voice, low beside someone low. */
export type FeltKind = "glad" | "lively" | "low";

export type Gesture = "tap" | "double_tap" | "multi_tap" | "long_press" | "pet";

/** What became of a gesture (`body/gesture`). */
export type GestureState = "began" | "over" | "dropped";

/** A change to the goals asked of the policy (`goals/set`). */
export type GoalSet = { op: string; kind: string; window?: GoalWindow | null; per_hour?: number | null; per_day?: number | null; by: string };

/** A stretch of the lamp's local day, from `from_min` up to `to_min`, both minutes after midnight. */
export type GoalWindow = { from_min: number; to_min: number };

/** The goals as they are now (`goals/state`). */
export type Goals = { quiet_hours?: GoalWindow | null; focus?: Array<GoalWindow>; nudges_per_hour: number; nudges_per_day: number; set_by: string; set_at_unix_ms: number };

/** Whether a hand is pushing the lamp now (`body/hand`), as the body feels it: a head or base joint that met resistance and is held where it gave way, for as long as it is held. */
export type Hand = { pushed: boolean; since_us: number };

/** Where a task's hand-over stands (pai-tasks' dispatch states). */
export type HandOver = "prepared" | "queued" | "attempting" | "accepted" | "pending" | "not_sent" | "uncertain" | "cancelled" | "invalidated";

/** Where a hand-over stands (`VoiceDecision::stage`). */
export type HandStage = "prepared" | "started" | "declined";

/** A hand in view (`humans/hands/tracked`, #4375's follow a hand): the palm's centre from the picture's left and top and its width, each a share of the picture's width or height, whether the hand is o… */
export type HandTrack = { x: number; y: number; size: number; open: boolean; confidence: number };

/** Whether anyone wants a hand looked for (`humans/hands/wanted`): pai-control says `true` while a computer's `look` at `hand` stands, `false` when it ends. */
export type HandsWanted = { wanted: boolean };

/** Where Harness's install on the lamp is (#5197), as lamp-update's records keep it, in the app's snapshot form: `install` one of `HarnessInstall::INSTALL`, `error` (with `failed` only) one of `Harnes`… */
export type HarnessInstall = { install: string; revision: number; at_unix_ms: number; version?: string | null; pinned?: boolean | null; error?: string | null; from_version?: string | null; message: string };

/** A hand petting the head, the pads taking turns alone (#3997, Part of #4133): its own type on its own topic, `controls/pet`, so no reader of `controls/touch` or `controls/touch_state` sees a new mea… */
export type HeadPet = { stamp: ClockStamp; session_id: string; reader_session_id: string; enabled: boolean; contact_id: number; began_us: number; petted_us: number; observed_us: number; swaps: number; swaps_per_second: number; resting: boolean; ended: boolean };

/** How the whole lamp is (`robot/health`): every part's newest report put together in one snapshot. */
export type Health = { level: Level; message: string; items: Array<HealthItem>; missing: Array<string>; quiet_ms?: number };

/** One part's place in the lamp's health. */
export type HealthItem = { name: string; level: Level; message: string; age_ms: number };

/** How hot the board is, as pai-health works it out with hysteresis. */
export type HeatLevel = "ok" | "warm" | "hot";

export type HoldTier = "none" | "mute" | "extended_mute";

/** The sitting's timers: how long the person has not been seen drinking, eating or taking a break, and the last thing seen. */
export type HumanDoing = { drank_s_ago: number; ate_s_ago: number; break_s_ago: number; last: Doing; confidence: number };

/** The sitting's other timers (#6543): how long the person has not been seen tired or at desk work, the desk work last seen, and how often tiredness, a drink, eating and celebrating were newly seen. */
export type HumanDoingMore = { tired_s_ago: number; tired_seen: number; drank_seen: number; ate_seen: number; desk_work_s_ago: number; desk_work: DeskWork; desk_s?: number; celebrate_seen?: number; yawn_seen?: number; yawn_s_ago?: number; stretch_seen?: number; stretch_s_ago?: number };

/** The remembered person the eyes recognise at the lamp now, as a level, or `None`: nobody near, someone not remembered, or not recognised. */
export type HumanFamiliar = { level?: FamiliarLevel | null };

/** A gesture seen (`humans/gestures`): a person near the lamp raised a hand. */
export type HumanGesture = { kind: HumanGestureKind; x: number; y: number; size: number; confidence: number; from: HumanGestureFrom };

/** What a gesture was seen by: a hand's landmarks, or the body's points. */
export type HumanGestureFrom = "hand" | "body";

/** A person's gesture's kind on `humans/gestures` (a hand on the lamp's touch strip is `Gesture`, not this). */
export type HumanGestureKind = "raised_hand" | "thumbs_up" | "index_up" | "wave";

/** How the person has sat over the current window: the time it stands for, the share of its samples read as bad, and the region that was most often bad. */
export type HumanPosture = { window_s: number; bad_share: number; region: PostureRegion };

/** Where the camera's newest picture is (`camera/image`). */
export type ImageRef = { path: string; width: number; height: number; encoding: string; stamp: number };

/** One installed app: its manifest name, its title as the manifest gives it, tidied, and its summary (`summary_of`) when it has English help. */
export type InstalledApp = { app: string; title: string; summary?: string | null };

/** Every installed app, started or not, the newest kept (`apps/installed`). */
export type InstalledApps = { apps: Array<InstalledApp> };

/** One joint's bounds and poses, as `BodyLimits` carries it, in the servo's own counts (4,096 a turn). */
export type JointLimits = { name: string; min: number; max: number; home?: number | null; folded?: number | null; stand?: number | null };

/** The measured state of every joint (`body/joint_states`) alongside the most recent position requested for each joint. */
export type JointState = { name: Array<string>; position: Array<number>; velocity: Array<number>; effort: Array<number>; commanded: Array<number> };

/** One fact beside a part's health: a `key` and its `value`, both text. */
export type KeyValue = { key: string; value: string };

/** One body point: `x` a share of the frame's width from its left edge, `y` of its height from its top, each 0 to 1, and how sure the model is of it. */
export type Keypoint = { x: number; y: number; score: number };

/** How well a part is: one of `ok`, `warn`, `error` or `stale`. */
export type Level = "ok" | "warn" | "error" | "stale";

/** The lamp's own light: what is asked for (`light/command`) and what is shown (`light/state`). */
export type Light = { on: boolean; colour: string; level: number };

/** A light asked for on `light/request` that the ring holds but does not show, because another request or the person's own light is over it (`light/outranked`): said when the ring takes it so, when a… */
export type LightOutranked = { source: string; by: string };

/** A light's movement: its kind, its time (a breath's, a candle's wander, the pulse's way around), and for a breath the level it goes down to, under the light's own, which is the top. */
export type LightPattern = { kind: PatternKind; period_ms: number; low: number };

/** A light asked for on `light/request` that the ring has shown at rest long enough to have eased in (`light/reached`): said then, and again after each renewal while it is shown, so its asker can wait… */
export type LightReached = { source: string; light: Light };

/** A light asked for that lapses (`light/request`): a skill's glow, or anything else that must not leave the person's own light changed. */
export type LightRequest = { claim: Claim; light: Light; pattern?: LightPattern | null; fade_ms?: number | null; pixels?: Array<Array<number>> | null };

/** Who had the lamp say a line (`voice/line`). */
export type LineBy = "lamp" | "computer" | "skill";

/** Whose a line is (`SaidLine::scope`). */
export type LineScope = "owner";

/** Where a line's words came from (`voice/line`). */
export type LineSource = "reply" | "exact" | "cached" | "recording";

/** Whether the voice's provider can be reached. */
export type Link = "ready" | "unavailable";

/** Why the provider cannot be reached, as a kind of trouble and never as the provider's own words. */
export type LinkFault = "timeout" | "authentication" | "limited" | "server" | "transport" | "protocol" | "local";

/** One bounded operational summary. */
export type Log = { part: string; level: LogLevel; code: string; message: string; attempt: number; created_unix_ms: number };

/** Operational severity, deliberately distinct from diagnostic health levels. */
export type LogLevel = "debug" | "info" | "warn" | "error" | "fatal";

/** What a computer is taking through the lamp, for `RingMark`. */
export type MarkKind = "camera" | "microphone" | "speaker";

/** Memory has forgotten everything it kept under a person, asked by the app or by voice (`memory/forgot`), so every other part lets its own go too. */
export type MemoryForgot = { person?: string | null };

/** A short text the lamp sends unasked, for the person's phone (`messages/out`): a skill's news while they are away, as guard mode's "Someone was at your desk at 14:31, for about 2 minutes." (`docs/gu`… */
export type MessageOut = { from: string; text: string; unnamed?: string | null; named?: Array<string> };

/** Permission for an independent capture owner, renewed only by Voice while both its controller and the original physical observation remain valid (on a lamp with no slide, the Controls publication sa… */
export type MicrophonePrivacy = { stamp: ClockStamp; session_id: string; controller_boot: string; microphone_generation: number; observed_us: number; expires_at_us: number; permitted: boolean; physical_muted?: boolean | null; no_slide?: boolean };

/** The lamp's one breath as Mood keeps it (#1670): where it is at the state's stamp, from 0 (out) through 0.5 (in) to 1, and its pace there. */
export type MoodBreath = { phase: number; pace: number };

/** A kept add-on's nudge of Mood (`mood/nudge`, #2530): written only by the add-ons' judge (`pai-addons`), read only by Mood. */
export type MoodNudge = { stamp: ClockStamp; addon: string; energy: number; warmth: number; until_us: number };

export type MoodState = { stamp: ClockStamp; session_id: string; awake: number; energy: number; warmth: number; asleep: boolean; attention?: AttentionTarget | null; familiarity: Familiarity; familiar?: FamiliarLevel | null; breath?: MoodBreath | null; felt?: Felt | null };

/** Why the voice switched its microphones off (#711). */
export type MuteReason = "sleep";

/** Who or what muted the voice, for the app to tell them apart (`mic.get`'s `muted_by`, #4332): a mute the restart guard put on after a fault is not one the person chose. */
export type MutedBy = "sleep" | "button" | "restart_guard" | "unreadable";

/** The lamp's name was heard in what its microphone hears (`name/heard`): "Hey Lamp" or "Lamp ơi", as a sound, by a part that listens for nothing else. */
export type NameHeard = { score: number; ago_ms: number };

/** Why the lamp has no answer from the cloud. */
export type NoAnswer = "timeout" | "away" | "unlisted" | "busy" | "cancelled";

/** When the self-test ran. */
export type Occasion = "factory" | "first_boot" | "on_demand";

/** The runner owns these identities. */
export type OnboardingInvitation = { invitation: number; generation: number; attempt: number; step: OnboardingStep; ready: boolean };

export type OnboardingPending = { invitations: Array<OnboardingInvitation>; walk?: boolean; done_at_unix_ms?: number | null; walk_id?: number | null; steps_ended?: Array<OnboardingStepEnded>; walk_steps?: Array<string>; asking?: OnboardingStepAsked | null };

export type OnboardingStep = "privacy" | "how_you_sound" | "giving_way" | "unknown";

/** The walk step asked (#8871): its name and when, in Unix ms; for "how you sound", when its last accepted call was and the calls counted, so the app shows how many are left. */
export type OnboardingStepAsked = { step: string; at: number; tries?: OnboardingTries | null };

/** One walk step's end (#5979): its name, its outcome as the walk keeps it (`done`, `skipped`, `failed` or `not_available`) and when, in Unix ms. */
export type OnboardingStepEnded = { step: string; outcome: string; at: number; tries?: OnboardingTries | null };

/** A step's tries counted (#8871 phase 2): `ok` of `need` accepted. */
export type OnboardingTries = { ok: number; need: number };

export type Online = { online?: boolean | null; from: string; down_for_s?: number | null };

/** What a turn's input was admitted as. */
export type Origin = "person" | "task" | "app" | "system" | "other" | "unknown";

/** How a turn ended. */
export type Outcome = "answered" | "stuck" | "refused" | "held" | "asked_again" | "error" | "no_answer" | "lost_answer" | "cancelled";

/** One temporary ceiling. */
export type OutputCap = { source: string; token: string; issued_unix_ms: number; valid_until_unix_ms: number; light_channel_max?: number | null; volume_raw_max?: number | null };

/** The one complete Actions snapshot, including an empty list after release. */
export type OutputCaps = { stamp: ClockStamp; session_id: string; revision: number; entries: Array<OutputCap> };

/** Missing voice state is not evidence that the lamp was quiet. */
export type OwnVoiceEvidence = "clear" | "present" | "unknown";

/** One part's result. */
export type PartResult = { part: string; verdict: Verdict; reason: string; values?: Array<KeyValue>; took: number };

/** The ways a skill's light may move (#940 item 3), V1's effects judged by CLAUDE.md's rule 8: a lamp breathes, flickers like a candle, or sends one soft pulse around for "something came". */
export type PatternKind = "breathe" | "candle" | "pulse";

/** Whether the lamp is paused (`robot/pause`), as the keeper was last told (`docs/keeper.md`, "Named states and the pause"). */
export type Pause = { paused: boolean };

/** pai-peek's mode. */
export type PeekMonitor = { on: boolean };

/** Actual human speech activity from the voice owner's detector, after its own echo/attention policy. */
export type PersonActivity = { stamp: ClockStamp; session_id: string; turn: number; request: number; speaking: boolean };

/** The body region that most often scored badly in the window. */
export type PostureRegion = "neck" | "trunk" | "upper_arm" | "lower_arm" | "general";

/** The order requests give way in, lowest first. */
export type Priority = "idle" | "skill" | "conversation" | "safety" | "person";

/** An electrical observation, never microphone permission or software mute. */
export type PrivacySwitch = { stamp: ClockStamp; reader_session_id: string; muted?: boolean | null; fault?: ControlFault | null };

/** Who made the person's newest choice about reports, as `pai-cloud` keeps it: the voice (only ever a stop), the app (`reports.set`), or the answer at setup. */
export type ReportsBy = "voice" | "app" | "setup";

/** A part on the lamp asks for reports to stop (`reports/request`): the voice, when the person says "stop sending reports". */
export type ReportsRequest = { share: boolean; held?: boolean };

/** Whether reports are being sent now (`reports/state`), as `pai-cloud` holds it: the switch on, the person's yes, and how many wait to go; and how and when the newest choice was made, so a stop from… */
export type ReportsState = { share: boolean; queued: number; by?: ReportsBy | null; held?: boolean; at_s?: number | null };

/** The ring's mark while a computer sees or hears through the lamp (`light/mark`, pai-control's camera and microphone, docs/control.md "The camera"): one small steady dot over whatever the ring shows,… */
export type RingMark = { claim: Claim; kind: MarkKind; blink?: boolean };

/** The ring drew a computer's mark (`light/mark_drawn`): said by the ring for each asker whose mark (`RingMark`) was in a frame it showed, at most every `RingMarkDrawn::EVERY_US` each. */
export type RingMarkDrawn = { source: string; clock_id: string; at_us: number };

/** What the room sounds like. */
export type Room = "unknown" | "quiet" | "busy";

/** What the person at the lamp is doing, said by the eyes. */
export type RoomActivity = { state: Activity; for_s: number; sitting_s: number; baseline: boolean; yawns?: number };

/** Someone at the lamp, or nobody for how long, as the eyes judge it. */
export type RoomPresence = { someone: boolean; someone_now?: boolean | null; nobody_s: number; by?: SeenBy | null };

/** How loud the room is at the lamp now (`ears/level`): the last 100 ms of the room microphone against the room's own quiet, in dBFS. */
export type RoomSound = { level_db: number; floor_db?: number | null; own_voice: boolean };

/** What the room is like now (`room/state`). */
export type RoomState = { state: Room; another_voice?: boolean | null };

/** Which of the voice's two routes took a turn. */
export type Route = "first" | "second" | "unknown";

/** What the people at the lamp asked it about speaking up, as typed facts for the policy (`memory/rules`, `docs/memory-days.md`, "Rules"). */
export type Rules = { person: string; quiet: boolean; quiet_mornings: boolean; rules: number; hello?: Unprompted; news?: Unprompted; keep_light_on?: boolean };

/** A line the lamp says (`voice/line`, #4209): once, when it begins to play (a reply: when it has played to its end or been cut). */
export type SaidLine = { text: string; by: LineBy; source: LineSource; app?: string | null; request?: number | null; cut?: boolean; scope?: LineScope | null };

/** The oldest actionable notice from the Schedule owner's persistent queue. */
export type ScheduleDue = { stamp: ClockStamp; store_id: string; revision: number; enabled: boolean; ready: boolean; pending: number; waiting_for_clock: number; oldest?: ScheduleNotice | null };

/** One pending occurrence, without the person's reminder text. */
export type ScheduleNotice = { id: number; delivery: number; due_unix_ms: number; late_by_ms?: number | null; late: boolean };

/** What showed someone at the lamp. */
export type SeenBy = "face" | "voice";

/** Whether the owner's opt-in to seen activity stands, as `pai-seen` holds it: the kept yes (or, with `PAI_NOTICING_BY_DEFAULT`, no answer yet), not taken back, and not undone by a forget since. */
export type SeenOptIn = { on: boolean };

/** One whole run (`robot/selftest`). */
export type SelfTest = { occasion: Occasion; started: number; took: number; verdict: Verdict; parts: Array<PartResult>; build?: string | null; lamp?: string | null };

export type ServiceCall = { started_us: number; duration_us: number; result: ServiceResult };

export type ServiceResult = 0 | 1 | 2 | 3;

/** "Turn the lamp off", on `ShutdownRequest::TOPIC`. */
export type ShutdownRequest = { stamp: ClockStamp; source: ShutdownSource; reason: string };

/** Who asks to turn the lamp off. */
export type ShutdownSource = "button";

/** A side of the camera's picture, as it is filled: left is its left edge. */
export type Side = "left" | "right";

/** A cheap sign, read without any model from the agent's progress line, that its work took a step forward. */
export type Sign = "tests_pass" | "build_works" | "fixed" | "found" | "done" | "pull_request";

/** A skill asks "may the lamp do this now?". */
export type SkillAsk = { ask: number; skill: string; act: string; person?: string | null; away_min?: number | null; there_s?: number | null };

export type SkillEvent = { skill: string; stage: SkillStage; why: string; allowed?: boolean | null };

/** A stage of one run of a skill, in the order they come. */
export type SkillStage = "triggered" | "asked" | "answered" | "done";

/** What became of a skill's `do.task` run and of its answer (#7873): pai-tasks says when it began a run, on which engine, and how it ended; pai-skills says when a skill's answer (its agent's, or a rea… */
export type SkillTask = { skill: string; stage: SkillTaskStage; run?: string | null; engine?: string | null; gate?: string | null };

/** A stage of a skill's `do.task` run, or of a skill's answer at its gate (`skills/tasks`, #7873). */
export type SkillTaskStage = "started" | "ran" | "failed" | "held" | "told" | "dropped";

/** Where `pai-skills` keeps its tool catalog for the voice (`skills/tools`, #10709): the path of its `tools.json`, never the file, which may be larger than the bus's 60,000-byte cap (the voice reads u… */
export type SkillTools = { file: string };

/** The microphone privacy slide, as the voice last read it. */
export type SlideState = "open" | "closed" | "unknown";

/** Why an accounting snapshot was sent. */
export type SnapshotReason = "periodic" | "stop";

export type SoundClasses = { status: "unavailable" } & { reason: SoundUnavailable } | { status: "scored" } & { model_id: string; window: SoundWindow; scores: SoundScores; own_voice: OwnVoiceEvidence };

/** Independent model scores; their sum need not be one. */
export type SoundScores = { speech: number; music: number; laughter: number; door?: number; footsteps?: number };

export type SoundUnavailable = "warming_up" | "privacy" | "device_gap" | "overloaded" | "invalid_model" | "inference_failed" | "own_voice" | "own_voice_unknown";

/** The original source window and completion time, all on the capture clock. */
export type SoundWindow = { start_us: number; end_us: number; completed_us: number; capture_epoch: number };

/** What the voice made of one request. */
export type SpeakerCheck = { id: string; verdict: string; reason: string; rise_db?: number | null; delay_ms?: number | null; cancelled_db?: number | null; cancelled_median_db?: number | null; cancelled_lower_bound?: boolean | null; turn_age_s?: number | null };

/** A request for the speaker check. */
export type SpeakerCheckRequest = { id: string; occasion: string };

/** A passive observation, never a request to change the mixer. */
export type SpeakerState = { stamp: ClockStamp; session_id: string; mute_generation: number; volume_raw?: number | null; muted: boolean };

/** The speaker's volume as the person and every caller see it (`speaker/volume`): `volume` is 0 to 100 of what the lamp allows (its ceiling), as the app's slider and pai-control's `volume` op set it,… */
export type SpeakerVolume = { volume: number; muted: boolean };

/** A face's mouth, judged from its landmarks over the last second or so. */
export type Speaking = { state: SpeakingState; score: number; from?: SpeakingFrom | null };

/** What a face's `speaking` was judged from. */
export type SpeakingFrom = "corners" | "mesh" | "heard";

export type SpeakingState = "yes" | "no" | "unknown";

/** What was heard, or what was said, as text (`voice/heard`, `voice/said`). */
export type Speech = { text: string; finished: boolean; locale?: string | null; request?: number | null };

/** What the lamp's newest words were. */
export type SpokeKind = "answer" | "reminder" | "greeting" | "other";

/** The stand a person asked for by voice (`body/stand_asked`, #4135): a share of the lamp's own factory stand in percent, 1 to 100 (the stand as made), as pai-body's `--stand-share`. */
export type StandAsked = { share: number };

/** What a `TaskStep` is. */
export type StepKind = "call" | "reply" | "error" | "prompt";

/** The person at the desk stood up and left: the face rose and grew smaller, then was lost. */
export type StoodUp = { sitting_s: number; side?: Side | null };

/** "Stop", "wait" or "hold on" was heard in what the microphone hears (`stop/heard`, #828): by `pai-name`'s fourth model, `stop.onnx`, on the numbers it already makes for the name. */
export type StopHeard = { score: number; ago_ms: number };

/** A sound that rose suddenly out of the room's quiet (`ears/sudden`): a knock, a clap, something dropped, a door, or a voice beginning close by. */
export type SuddenSound = { peak_db: number; floor_db: number; loud_ms: number; short: boolean; ago_ms: number };

/** To whom the talking near the lamp is, as the voice's verdicts on its lines show it. */
export type TalkingTo = "lamp" | "each_other" | "unknown";

/** The lamp's own engines' health and readiness and the engine choice (`tasks/engines`, #10724 step 1): the lamp's default agent now and, for each engine with a session in pai-tasks, whether it is rea… */
export type TaskEngines = { default?: string | null; engines: Array<EngineReadiness> };

/** One task handed over, as its agent was last read. */
export type TaskProgress = { task: number; engine: string; state: AgentState; working_s?: number | null; last_active_unix_ms?: number | null; read_unix_ms: number; changes: number; changed: boolean; new_share: number; signs: Array<Sign>; signs_seen: Array<Sign> };

/** A task's newest result kept (an observation), without its words. */
export type TaskResult = { observation: number; state: AgentState; answer_bytes: number };

/** One task whose agent settled (`TaskStatus::settled`). */
export type TaskSettled = { task: number; engine: string; state: AgentState; settled: boolean; at_unix_ms: number };

/** Every task the tasks part is watching, as last read (`pai-tasks serve --progress`). */
export type TaskStatus = { store_id: string; run: number; tasks: Array<TaskProgress>; unread?: Array<number>; settled?: Array<TaskSettled> };

/** One step an agent took on a task handed over (`tasks/step`, #7267), from the engine's own session transcript: the tool it called and the start of its result; step 0 is the task's prompt as handed o… */
export type TaskStep = { task: number; engine: string; n: number; at_unix_ms: number; kind: StepKind; tool: string; args: string; result: string; ok?: boolean | null; store_id?: string | null };

/** How a turn's end reads as software, apart from the v1 `outcome`: no value here says the answer was right or that anyone heard it. */
export type Terminal = "completed" | "completed_with_gaps" | "completed_local" | "provider_failed" | "no_audio" | "cancelled_person" | "cancelled_privacy" | "cancelled_deadline" | "cancelled_fault" | "cancelled_other" | "unknown";

export type TouchEvent = { stamp: ClockStamp; session_id: string; reader_session_id: string; enabled: boolean; source: TouchSource; name: string; contact_id: number; gesture: TouchGesture; when_speaking: TouchIntent; when_quiet: TouchIntent; when_asleep?: TouchIntent | null; began_us: number; observed_us: number; released_us?: number | null; active_mask: number; active_names: Array<string>; position?: number | null; toward_pad?: number | null; distance: number; speed: number };

export type TouchGesture = "touch" | "tap" | "stroke" | "hold" | "slide";

/** A request for the final owner, never a microphone/camera permit or proof of applied output. */
export type TouchIntent = "stop" | "notice" | "attend" | "stroke" | "sleep" | "wake" | "slide" | "factory_reset" | "software_mute" | "shutdown" | "open_setup";

export type TouchSource = "primary" | "reset" | "head" | "strip";

export type TouchSourceState = { source: TouchSource; name: string; reader_session_id?: string | null; ready: boolean; fault?: ControlFault | null; observed_us?: number | null; armed: boolean; active?: boolean | null; contact_id?: number | null; began_us?: number | null; held_us?: number | null; active_mask?: number | null; active_names: Array<string>; position?: number | null; toward_pad?: number | null; distance: number; speed: number };

export type TouchState = { stamp: ClockStamp; session_id: string; enabled: boolean; sources: Array<TouchSourceState>; latest: Array<TouchEvent>; event_sequence: number; rejected_inputs: number };

/** The voice's own account of its turn records since its epoch (#8830), on its own topic so no app is ever told it as a turn: what was admitted, finalized, left open, dropped, told and lost. */
export type TurnAccounting = { epoch: number; seq: number; prev_seq: number; at_min: number; clock_set: Evidence; clock_jump: boolean; build: number; build_id?: string | null; reason: SnapshotReason; clean_stop: boolean; admitted: number; finalized: number; finalized_unadmitted: number; unfinished: number; evicted: number; late_finish: number; last_seq: number; published: number; refused: number; bus_failed: number; lost_queue: number; pending: number; cases_truncated: number; proofs_truncated: number; saturated: boolean };

/** One finished turn, for an app holding `turns`: its times, its outcome and its counts, never its words. */
export type TurnRecord = { turn: number; at_min: number; heard_to_first_sound_ms?: number | null; cut_ins?: number | null; tool_calls: number; tool_timeouts: number; tool_errors: number; outcome: Outcome; words_heard?: number | null; words_said?: number | null; heard_wrongly: boolean; name_missed: boolean; held_then_repeated: boolean; failed: Array<FailedCall>; proofs: Array<doctor_Proof>; route: Route; build: number; epoch?: number; seq?: number; admission?: doctor_Admission; origin?: Origin; terminal?: Terminal; provider_wrote?: Evidence; local_wrote?: Evidence; provider_audio?: Evidence; settled?: Evidence; provider_complete?: Evidence; playback_gaps?: number | null; build_id?: string | null; clock_set?: Evidence; cases_truncated?: number; proofs_truncated?: number; signals_measured?: boolean };

/** What the voice made of a turn: answered, or its answer held back as not said to the lamp. */
export type TurnVerdict = "answered" | "held_back";

/** When the lamp was asked not to say one kind of thing unprompted, every such rule merged, the strictest winning. */
export type Unprompted = { never: boolean; not_before_minute?: number | null; not_from_minute?: number | null; not_while_talking: boolean };

/** A build, by its sequence on the channel and its commit. */
export type UpdateBuild = { sequence: number; commit: string };

/** Only these fixed decision codes may cross the update boundary. */
export type UpdateCause = "skill_incompatible" | "part_unwell" | "cut_short" | "self_unconfirmed" | "other";

/** The app's Check for update (`update/check`, #4153): pai-cloud asks `lamp-update serve` for its next round now instead of after its wait. */
export type UpdateCheck = { retry?: number | null; now?: boolean | null };

/** A refused build, for the app (#6266): `reason` one of `UpdateRefused::REASONS`, a fixed name and never the refusal's own text, which names paths and parts. */
export type UpdateRefused = { sequence: number; reason: string; at_unix_ms: number };

/** One round's end. */
export type UpdateResult = { cause?: UpdateCause | null; outcome: string; sequence?: number | null; at_unix_ms: number; reason?: string | null; started_at_unix_ms?: number | null };

/** Installation attempts for a target put back after a failed start. */
export type UpdateRetry = { sequence: number; cause: string; attempts: number };

/** A round under way (#5473): when it began (its `checking`), when the step `now` names began, and the build it is going to, once the round has read it from the channel and found it newer (absent befo… */
export type UpdateRound = { started_at_unix_ms: number; step_started_at_unix_ms: number; target?: UpdateBuild | null; waiting?: string | null; asked?: string | null };

/** What lamp-update is doing and last did (`update/status`, #2194), for the app's Lamp 2 page through pai-cloud. */
export type UpdateStatus = { running?: UpdateBuild | null; now: string; last?: UpdateResult | null; harness?: HarnessInstall | null; round?: UpdateRound | null; engines?: Record<string, EngineInstall> | null; refused?: UpdateRefused | null; retry?: UpdateRetry | null };

/** What the check found for one part. */
export type Verdict = "pass" | "not_fitted" | "not_checked" | "fail";

/** A hello is due, and the asker holds it a moment for the policy to say whether now is the time. */
export type VoiceArrival = { arrival: number; away_min: number; there_s: number; quiet_s: number; since_hello_min?: number | null };

/** What the lamp decided on a turn (`voice/decision`, #7267): answered it with these tools, handed work over to an engine (prepared, started or declined, with the task's number as `tasks/status` gives… */
export type VoiceDecision = { request: number; kind: DecisionKind; tools?: Array<string>; task?: number | null; engine?: string | null; stage?: HandStage | null; first_reply_ms?: number | null; host_request?: number | null; error?: string | null };

/** A state heartbeat, an actual playback schedule, or a terminal edge. */
export type VoiceEvent = "state" | "scheduled" | "interrupted" | "cancelled" | "finished";

/** A request's exchange with the second voice's model (`voice/exchange`, #9211), once its turn ends: the tools it called and the stages' times (the session's `answer_stages`). */
export type VoiceExchange = { request: number; calls?: Array<ExchangeCall>; words_ms?: number | null; cue_ms?: number | null; chat_first_ms?: number | null; first_answer_audio_ms?: number | null; sent?: ExchangeWords | null; reply?: ExchangeWords | null };

/** Whether the voice's provider can be reached now (`voice/link`). */
export type VoiceLink = { state: Link; reason?: LinkFault | null };

/** The voice's software mute (`voice/mute`, #711): whether its microphones are switched off, and why. */
export type VoiceMute = { muted: boolean; reason?: MuteReason | null; muted_by?: MutedBy | null; control?: boolean; hears_name?: boolean };

/** Level of an interval committed to the physical playout clock. */
export type VoicePlayout = { stamp: ClockStamp; session_id: string; turn: number; request: number; start_us: number; end_us: number; level: number };

/** Opt-in replacement for `voice/timing` for a planner that understands a temporarily held turn. */
export type VoiceProgress = { audio_generation: number; held: boolean } & VoiceTiming;

/** A line the voice held as a remark about the lamp in a busy room (`voice/remarked`, #4175, `PAI_REMARK_ABOUT_IT`): "That lamp is cute." said between two people. */
export type VoiceRemarked = { request: number };

/** An actual committed playout interval belonging to exactly one generation of a resumable Voice turn. */
export type VoiceSound = { audio_generation: number } & VoicePlayout;

/** What the voice is doing now (`voice/state`). */
export type VoiceState = { state: _Voice };

export type VoiceTiming = { stamp: ClockStamp; session_id: string; turn: number; request: number; state: _Voice; accepting_input: boolean; event: VoiceEvent; first_audio_us?: number | null };

/** Legacy `voice/tone` event. */
export type VoiceTone = { request: number; arousal: number; sure: number; valence?: number | null };

/** The voice's verdict on a turn (`voice/turn`, #1155), once a turn, as it is reached: whether the lamp answers it or holds its answer back. */
export type VoiceTurn = { request: number; verdict: TurnVerdict };

/** One answer's wait (`voice/turn_time`, #6256 F8): from when the voice decided the person had finished to its answer's first audio, in whole milliseconds. */
export type VoiceTurnTime = { after_ms: number };

/** The moment, as one snapshot (`world/state`). */
export type WorldState = { people_in_view: number; known_in_view: number; facing_lamp: number; someone_talking: boolean; talking_to: TalkingTo; voices_recent: number; lamp_last_spoke_ms_ago?: number | null; lamp_last_spoke_kind?: SpokeKind | null; conversation_open: boolean; window_left_ms: number; tasks_running: number; privacy: SlideState; muted: boolean; quiet_hours: boolean; room: Room; at_ms: number; seq: number };

/** What the voice is doing. */
export type _Voice = "resting" | "listening" | "thinking" | "speaking";

/** Whether a record's turn was admitted as an input before it finished. */
export type doctor_Admission = "admitted" | "unadmitted" | "unknown";

/** A call of a turn that did what it was for or did not: the skill ran, the memory was saved. */
export type doctor_Proof = { kind: CallKind; proved: boolean };
