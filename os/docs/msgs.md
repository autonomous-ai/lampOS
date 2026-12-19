# The message types

> The updater `lamp-update` keeps its original program name, paths and settings.

`pai-msgs` (`crates/msgs`) is what the first topics of [the bus](bus.md)
carry: one Rust structure for each, in one crate, so that a publisher and its
subscribers share a definition and not two copies of one. It is a library
and nothing else: no process, no socket, no clock, with one exception:
`ConsentFollow` holds `consent/state` on a thread of its own, subscribed on
the bus and timed by its clocks ("The consent contract" below), for the
part that starts it.

## The rule

- One type per topic. Its publisher declares it, a subscriber names the one
  it expects, and the bus refuses a second publisher or a subscriber that
  names another ([bus.md](bus.md), "Declaring a topic"). The bus compares
  names. It does not look inside a payload.
- The types are here and nowhere else. A crate that publishes or subscribes
  depends on this one and does not write its own copy of a message.
  `Log` and `LogLevel` are the deliberate transport-metadata exception:
  their single canonical definition is in `pai_bus::logging` and re-exported
  here, so `pai-bus logs` uses the exact type without a `msgs -> bus -> msgs`
  dependency cycle.
- JSON. Each type is a small flat structure sent as one JSON object, with
  SI units following the usual robotics convention, angles in
  radians, times in seconds.
- A field this version does not know is ignored, so that a newer publisher
  does not break an older subscriber. The bus checks the type name
  without requiring identical field lists. The bounded local
  required-face protocol below is deliberately stricter and rejects unknown
  fields; it is not a bus topic.
- A field that may be absent is an `Option`, left out when there is nothing
  to say. Every other field has to be there.
- Keep existing wire field names and meanings, including `Option` fields.
  Renaming or repurposing one is not an additive change: a missing `Option`
  can decode as `None` and silently lose its old meaning. Add independently
  ignorable metadata without replacing existing fields.
- A value of an enumerated field that this version does not know is an error
  for that message: a state is not guessed.
- Reading the JSON checks a message's shape. Its sense, a light's colour and
  level or the lengths of a joint state's lists, is checked by the type's
  `check()`, which the reader asks for.

Each type has `TYPE`, the name the bus compares (`pai_msgs/JointState`),
`VERSION`, `TOPIC` or `TOPICS`, and `declaration()`, which its publisher
hands to `Bus::publisher_declared`. `first_topics()` keeps the original
seventeen topics; `expression_topics()` lists the optional Expression
contracts separately, and `controls_topics()` lists the optional Controls
contracts, `keeper_topics()` the keeper's pause, `memory_topics()` the
memory's typed rules, and `name_topics()` the first sign of a hearing of the
lamp's name (`name/rising`), and `presence_topics()` whether anyone is at
the lamp (`room/presence`), and `heat_topics()` how hot the board is
(`board/heat`). Touch, Schedule, Ears and privacy have separate
additive catalogues. `logging_topics()` adds the optional operational log
stream, `action_done_topics()` the content-free direct-call receipts
([actions-done.md](actions-done.md)), and `output_caps_topics()` the Actions-owned output restrictions.
`declaration_of()` recognizes the catalogues it chains without changing
`first_topics()`; `mood_topics()` (`mood/state`) is not among them. Some
types are in no catalogue, so `declaration_of()` does not know their topics:
`AirState`, `SelfTest`, `SpeakerCheckRequest`, `SpeakerCheck`, `RoomSound`,
`SuddenSound`, `Addressed`, `UpdateStatus`, `UpdateCheck` and
`EngineInstallAsk`; their
publishers declare them with their own `declaration()`.

## The types

| Type | Topic | Kind | Period | What it says |
|---|---|---|---|---|
| `ActionDone` | `actions/done` | event | none | A direct socket's terminal reply or Body intake: fixed server/caller class, operation, outcome/reason, elapsed microseconds and a server-assigned request count. No content, names or client IDs; not proof of physical completion. Optional, at most 512 bytes ([contract](actions-done.md)) |
| `ActionDoneV2` / `ActionObservation` | `actions/done` | event | none | V1 receipts retain their shape. A distinct `record=observation` contains fixed owner evidence under `v2`, with a pre-queue observation sequence and observation time. Only Actions owns mixer effects, Controls owns physical inputs, and Voice owns playback-context/stop observations. Same wire declaration and 512-byte limit; old readers safely refuse the new record shape ([contract](actions-done.md#v2-owner-observations-and-coverage)) |
| `ActionCoverage` | `actions/coverage` | event | none | Optional v2 capability and closed-prefix counters for one observation publisher boot, including loss, rejection, unknown source intervals and the quiet tail. A closing checkpoint is not an exposure denominator. At most 768 bytes ([contract](actions-done.md#v2-owner-observations-and-coverage)) |
| `Audio` | `mic1/audio`, `mic2/audio` | event | 20 ms | A block's header: sample rate, channels, sample format, the block's count. The samples follow it in the payload as they are (`Audio::block`), under the encoding `json+pcm` |
| `Audio` | `mic2/sleep_audio` | event | 20 ms | Legacy audio topic. Current voice and name services neither publish nor consume it. |
| `Audio` | `speaker/audio` | event | 100 ms | A computer's sound for the lamp's speaker (`speaker.stream`, control.md "The speaker"): the same header and `json+pcm` payload as a microphone's block, 24 kHz mono S16LE, in blocks of 10 to 100 ms. pai-control publishes it and the voice reads it only while it holds that computer's open stream |
| `ImageRef` | `camera/image` | latest | 500 ms | The absolute path of the newest frame's file, its width, height and encoding, and when it was captured. Published by the eyes whenever their bus is on (`PAI_BUS=on`, every product lamp; no switch of its own since 11 Dec, #9416): while the camera is open, every frame the camera makes at its one rate of 25 a second, each good for 2 s; the file is `/run/pai-eyes-image/camera.jpg`, the camera's own JPEG (`jpeg`), mode 0640 for the `pai` group, replaced whole by the next frame and removed when the camera closes ([eyes.md](eyes.md), "The camera stream") |
| `BodyLimits` | `body/limits` | latest | 10 s | What the body may do, joint by joint, in its servos' counts (4,096 a turn): each joint's `name` (as `JointState`'s), `min` and `max`, `home` (where it was found at start, the frame a computer's degrees count from), and the arm's `folded` and `stand` poses on a lamp that may stand; `speed` (counts/s) and `acceleration` (counts/s²) of the head and base; the `force` cap of 1,000; `heat_stop` (°C); `stands`; and `app_reach` (true only when a computer's hold takes the app's reach: the app's reach with the reach map read and holding, #9088; the shoulder's, the elbow's and the pitch's `min`/`max` are then that reach around the stand; left out when false). Said once the body has found where it is, and every 10 s; nothing here can be raised from outside the body (control.md, `get` `body`) |
| `JointState` | `body/joint_states` | latest | 100 ms | ROS's `sensor_msgs/JointState`: `name`, `position` (rad), `velocity` (rad/s), and `effort`, which here is the share of its full strength each servo reports (0 to 1) and not ROS's newton metres. And `commanded` (rad), which ROS's has not |
| `Faces` | `humans/faces/tracked` | latest | none | A list of faces: a passing id, a box in fractions of the picture as in ROS4HRI, confidence, yaw if it was estimated, whether it faces the lamp if that was judged, and with `PAI_EYES_SPEAKING=on` whether its mouth is speaking (`speaking`: `state` yes/no/unknown, a `score`, and `from`, `corners` or `mesh` with `--mouth-model`, whose scale the score is on, or `heard` with the eyes' `PAI_EYES_SPEAKING_SPAN=on` (the one near face while a line is heard: a guess, not a read of the mouth; #9157); `from` absent from eyes before #1470), absent otherwise; with the eyes' `PAI_FACE_KNOWN_HOLD=on` and `PAI_FACE_REFOUND=on`, `follows`, the lost passing id a new face is taken to be (#4885), absent otherwise and ignored by older readers; `looking` for the largest face with the eyes' `PAI_EYES_NPU` `,mesh` and `,gaze` both (whether its eyes look toward the lamp: the median of its gaze's angles from the camera over the last second, `true` at 16 degrees or less, `false` above, absent with too few looks or unread; a face that stops being the largest keeps it for up to that second; #10529); in legacy messages, `pitch` (radians, 0 level, positive tipped down as ROS has it; π/2 when the marks could not be read, a lost pitch that never counts as facing; absent when not measured) (#7442), absent otherwise and ignored by older readers. Skills see `pitch` and `looking` only while the face-expressions yes is kept (`Faces::for_skills`, [skills.md](skills.md)): a skill can send what it reads off the lamp |
| `HandTrack` | `humans/hands/tracked` | event | none | A hand in view: the palm's centre from the picture's left and top and its width (shares of the picture, 0 to 1), whether it is open, and the tracker's confidence; never the picture or its keypoints. One a look while a hand is wanted and seen; none otherwise, and pai-control counts a hand gone after a second without one |
| `HandsWanted` | `humans/hands/wanted` | latest | none | Whether anyone wants a hand looked for: `true` while a paired computer's `look` at `hand` stands, `false` when it ends. While it is true the eyes also look for a hand with no face near, in the whole picture, and say `humans/hands/tracked`; with a near face they look for hands in any case (`humans/gestures`) |
| `HumanGesture` | `humans/gestures` | event | none | A gesture seen: a person near the lamp raised a hand. `kind` (`raised_hand`; `thumbs_up`, `index_up` (a finger raised, not a point at something) and `wave` are in the type for what comes later and not said yet); `x` and `y`, the hand's centre as shares of the picture from its left and top; `size`, the palm's length as a share of its width; `confidence`, 0 to 1; `from`, `hand` (`body` for the wave to come). One when the gesture is first held long enough, never repeated while it is held. Never the picture, the keypoints or who it is. pai-eyes, from its hands on the NPU (eyes.md, "Gestures") |
| `HumanFamiliar` | `humans/familiar` | latest | 2 s, good for 5 s | How familiar the remembered person at the lamp is: `level` `new`, `regular` or `close`, or `null` for nobody near, someone not remembered or not recognised. No name. Said only while `seen/opt_in` says yes (#1670, [eyes.md](eyes.md)) |
| `SeenOptIn` | `seen/opt_in` | latest | 1 s, and at once on a change; good for 3 s | Whether the owner's opt-in to seen activity stands as `pai-seen` holds it (#6543, [seen.md](seen.md#the-opt-in-on-the-bus)): `on`, yes or no, with no name, time or word; no fresh value is no. The eyes count visits and say `humans/familiar` only while it says yes, and stop at once on a no (#1670). It is a gate, so its writer is checked: the eyes take it only from `pai-seen.service` as `pai` (`SeenOptIn::WRITERS`, [bus.md](bus.md#writers-checked)), never from the kept file. Until #10152's topic rule moved it here, a file `pai-seen` kept for the eyes' unit at start (`eyes-visits.env`). `seen_opt_in_topics()` lists it |
| `HumanSeems` | `humans/seems` | latest | 2 s, good for 5 s | How the near face seems: `kind` `positive`, `negative` or `unsure`, and a `confidence` from 0 to 1. `from`: `fer_plus`, `blendshapes` or `expression` (the expression model on the NPU beside Blendshape V2), the reader that said it; without it, `fer_plus` (the one reader before it). `mood` (optional): `happy`, `sad`, `stressed`, `tired`, `focused` or `none`, said by the product's readers, with the expression read the mood the sitting's last seconds of reads name together (the eyes' `friend`, `none` until three reads); `kind` stays the read's own, happy `positive` and sad or stressed `negative`, tired, focused and none `unsure`. Stays on the lamp (`STAYS_ON_THE_LAMP`). With both readers on, a consumer that wants one takes the stream, not `latest`, and splits by `from`. No name, print or picture. Mood reads its kind, whichever reader said it, so a lamp trying it runs one reader (mood.md) (#1671, [eyes.md](eyes.md)) |
| `HumanDoingNow` | `humans/doing_now` | latest | 5 s while a face is in view, good for 15 s | What the person at the desk is doing now, as the lamp's own eyes read it (#10529, [eyes.md](eyes.md), "The activity read"): `doing`, `working`, `reading`, `eating`, `drinking`, `on_a_call`, `resting` or `none` (something else, or not sure), and `confidence`, 0 to 1 (the named kind's share of the seven, for `none` under the 0.35 line the largest share, or with the call cue the share of the last 20 s read speaking; `check` keeps it from 0 to 1). From Perception Encoder Core B16 (Apache-2.0) on the NPU and a linear head in pai-eyes, over the last 4 pictures; with `PAI_BUS=on` and `PAI_EYES_NPU`'s `,activity`, only while the seen-activity yes holds and a face is in view; nothing said without pai-npu's answer. Stays on the lamp (`STAYS_ON_THE_LAMP`); no skill reads it (`NEVER_READ`); nothing on the lamp reads it yet. No name, face or picture. `doing_now_topics()` lists it |
| `HumanDoing` | `humans/doing` | latest | 30 s while someone sits, each good for 90 s | What the person at the desk was last seen doing this sitting, from pictures sent to be labelled (#6543, cloud perception): `drank_s_ago`, `ate_s_ago`, `break_s_ago`, whole seconds since a drink, eating or a stretch was seen (with `PAI_SEEN_BREAK_IS_STANDING=on`, `break_s_ago` is since their return from a stand-up, and `last` is never `break`; seen.md); `last`, `drinking`, `eating`, `break` or `none` (nothing seen yet); `confidence`, 0 to 1, of the read behind `last` (0 with `none`). The three timers are always said: with nothing seen (or no frames going out), each counts from the desk arrival, so it is the sitting's length and a skill's `[[while]]` `above` on it still holds, as on the clock alone. Read a timer as "not seen doing it for at least this long". Only this sitting: begun again on `room/stood_up`. Never a raw label, a count or a name. Producer: `pai-seen` (`lamp_seen`), coming with #6543 phases 2 and 3; nothing publishes it yet. `doing_topics()` lists it |
| `DoingSeen` | `humans/doing_seen` | event | none | One activity newly seen (#6543): `what` (`drinking`, `eating` or `break`, never `none`) and its `confidence`, 0 to 1. Said once for each, for Policy and logs. It lasts 5 s (`DoingSeen::LASTS`, `expires_ms`), as `room/stood_up`. Producer: `pai-seen`, coming with #6543 phases 2 and 3. `doing_topics()` lists it |
| `HumanDoingMore` | `humans/doing_more` | latest | 30 s while someone sits, and at once when a burst's answer raises a count (#7401), each good for 90 s | The sitting's other timers (#6543), a topic of its own so a skill given `humans/doing` never receives them: `tired_s_ago` (a yawn, or a stretch of an arm or a leg, which still counts as a break on `humans/doing`), `tired_seen` (how many times tiredness was newly seen this sitting), `yawn_seen` with `yawn_s_ago` and `stretch_seen` with `stretch_s_ago` (#8123: a yawn and a stretch of an arm or a leg apart, each counted as `tired_seen` is; a burst that newly saw both counts only the surer; read as 0 when absent, from an older `pai-seen`), `drank_seen` and `ate_seen` (how many drinks and how much eating were newly seen this sitting: the sightings `humans/doing_seen` says, 0 before any), `desk_work_s_ago` with `desk_work`, a coarse kind (`computer`, `phone`, `reading`, `writing`, or `none` before any; never the raw label), `desk_s` (this sitting's desk-work time in seconds: the time between two bursts in a row that both saw desk work, each gap counted up to the burst period, 60 s, so a missed burst never counts a long gap; a burst without desk work ends the run; 0 before any; read as 0 when absent, from an older `pai-seen`), and `celebrate_seen` (how many times celebrating, clapping or applauding was newly seen this sitting, counted as `tired_seen` is, #7401; 0 before any; read as 0 when absent, from an older `pai-seen`, whose `celebrate_s_ago` is passed over). Each count is of a move newly seen: one seen in two bursts in a row that answered is one. Every field always said, each timer counting from the desk arrival until its kind is seen. None of them sets `HumanDoing`'s `last` or says `humans/doing_seen`; laughing, crying and singing are never said. A skill reads it only by naming it, the `seen_more` use the owner agrees to ([cloud.md](cloud.md)). Producer: `pai-seen`, only with `PAI_SEEN_MORE_DOINGS=on` (off, the topic is not declared); read by Tired glow and the four seen reactions (skills.md). `doing_topics()` lists it |
| `HumanPosture` | `humans/posture` | latest | 30 s while someone sits and the window holds at least 2 samples, each good for 90 s | How the person at the desk has sat over the current window (#6543): `window_s`, the time the window stands for, in every value said, at most 3600 (pai-seen's: the oldest kept sample's age plus 30 s, at most 60), `bad_share`, the share of its samples read as bad, 0 to 1, and `region`, the one most often bad: `neck`, `trunk`, `upper_arm`, `lower_arm` or `general` (bad by the overall RULA risk, `risk_level` 2 or more, with no one region high (the neck's subscore 3 or more, any other's 4 or more), or no bad sample yet; `none` until the owner's call of 27 Nov on #8377, read as nothing wrong, and still read as `general` by a typed reader so a value said before it keeps its meaning, never written; two paths are left uncovered across an update, each for at most one 90 s life of a value: a skill's predicates compare the raw text, so a kept `none` matches no region rule until the next value 30 s on, and an older typed reader refuses a new `general`; `wrist` is left out: the server fixes it at 1). Not said while the window holds fewer than 2 samples (frames not going out: the opt-in off, the slide shut, the server busy, no body found, the sitting just begun, a privacy or sleep wipe), so the topic runs out and a skill with `unknown = "holds_stale"` runs as it did; a `bad_share` of 0 is said only over at least 2 samples. pai-seen's window is its newest two samples, a check every 30 s, so it says `window_s` 60, a full minute (the owner, #8377). Never a picture or a keypoint. Producer: `pai-seen`, coming with #6543 phases 2 and 3. `doing_topics()` lists it |
| `Speech` | `voice/heard`, `voice/said` | event | none | Text, whether it is finished, and the locale and the request's number if known. After `hri_msgs/LiveSpeech` |
| `VoiceState` | `voice/state` | latest | 1 s | Resting, listening, thinking or speaking |
| `VoiceLink` | `voice/link` | latest | 1 s | Ready, or unavailable with one of seven kinds of reason |
| `Online` | `robot/online` | latest | 1 s | `online` true, false or absent (nobody knows), `from` the part whose link said so, `down_for_s` while offline |
| `RoomState` | `room/state` | latest | none | Unknown, quiet or busy; and `another_voice`, only where the second worker's one-face rule tracks it (`PAI_PERSON_SCOPE_ONE_FACE=on`): `false` when the conversation has shown no other person, `true` when it has, absent when nothing tracks it. The voice's reply scope needs it present and `false` |
| `VoiceTurn` | `voice/turn` | event | none | A turn's request and its verdict, `answered` or `held_back` as not said to the lamp (#1155). Said by the voice for each turn its rule judged, and `held_back` for a line the model declines (`not_for_me`); read by the policy's hello with `--hello-quiet to-the-lamp` ([policy.md](policy.md#the-quiet-counts-talk-to-the-lamp-1155)). `turn_topics()` lists it |
| `VoiceDecision` | `voice/decision` | event | none | What the lamp decided on a turn (#7267): `answered` with the functions it called (`tools`, names only, in name order, at most 8, each at most 40 bytes of lowercase letters, digits and `_`), `handed` with the task's number, the engine it goes to (always named, 1..32 lowercase letters, digits or `_`) and its `stage` (`prepared`, `started`, `declined`), `held_back`, or `error` with a short code name (`error`, at most 40 bytes of lowercase letters, digits and `_`). On any kind, `first_reply_ms` (words heard to the answer's first audio) and `host_request` (the earlier request this line steers or joins), when known. A request may have more than one: the latest per request wins, and a turn that handed work over ends as that hand-over (its tools and time added), never `answered`. Names and numbers only, never words, so always published with the bus. Said by the second voice; read by `pai-peek` once its view is built (#7267 PR 3). `turn_topics()` lists it |
| `VoiceExchange` | `voice/exchange` | event | none | A turn's exchange with the second voice's model (#9211), once the turn ends, for a turn the lamp answered or that failed on its way (never one held back or declined): `request`; `calls`, each tool called in the order called (at most 16, `EXCHANGE_MOST_CALLS`), its `name` (1..40 bytes of lowercase letters, digits and `_`) and, in the words copy only, its `args` and `result`; the stages as the session's `answer_stages` has them, `words_ms`, `cue_ms`, `chat_first_ms`, `first_answer_audio_ms`, each when known; and, in the words copy only, `sent` (round 1's person's line as sent to the model) and `reply` (the model's whole reply). Each piece of words is `{text, cut}`, at most 2,048 bytes (`EXCHANGE_MOST_BYTES`), cut on a whole character, `cut: true` when it was. On the bus it never carries words (`without_words()`): the words copy goes only to pai-peek's words socket, while it is in monitor mode (`peek/monitor`), to a listener the kernel names `pai-peek.service` (`pai_ipc::monitor`, [peek.md](peek.md)). No skill may read it (`pai-skills` `NEVER_READ`). `turn_topics()` lists it |
| `VoiceRemarked` | `voice/remarked` | event | none | The request number of a held remark. Expression ignores it. |
| `SaidLine` | `voice/line` | event | none | A line the lamp says, once, as it begins to play (a reply: once it has played out, `cut` when it was talked over or stopped, so its `text` is what the model wrote, not all of what was said; recordings and failure notices are not on it yet): its `text`, `by` (`lamp`, `computer` for a paired computer's word-for-word `say`, `skill`), `source` (`reply`, `exact`, `cached`, `recording`), the `app` that had it said (the computer's name or the skill's) and the `request` it answers, and for a reply `scope: owner` only when the owner was alone in view at every piece of it (their kept face the one face in any look of the last 3 s and in the newest look, every face counted, so a closed camera or privacy has none; `room/state` reading `quiet` (the room's judgement of talk between people; it is unknown for the first minutes after a start, when no reply has the scope) saying `another_voice: false` (the one-face rule's record that a second person has not shown; absent when the rule is off, so `PAI_PERSON_SCOPE_ONE_FACE=on` is needed for any reply to carry the scope), and the owner's own face, the only one in view, seen speaking (the eyes' `speaking`, `PAI_EYES_SPEAKING=on`) since the request's input began, because on the product the voice's other-voice record cannot hear a voice with no face (`PAI_SAME_VOICE_FOR=services`): a guest out of frame who asks the lamp while the owner sits still gets no scope; a claim of the lamp's eyes, so someone out of frame may still have heard) and absent otherwise. The lamp's own words and the words it was made to say, never a person's (`voice/heard`). `cut` means the line may not have been said in full: a reply told cut can still have played whole when the playback had gaps, and its `text` is what the model wrote, so words the person never heard can reach a reader. `by` and `app` are what the asking process claimed on the say socket: a reader must not take them as proof of who asked (pai-control checks the id it sends against the pairing, and only tells a computer its own lines). The voice says it with `PAI_BUS=on`; read by pai-control for `lamp.said` to a computer holding the `speech` grant ([control.md](control.md)) |
| `VoiceTone` | `voice/tone` | event | none | A line's request, its arousal (calm -1 to lively +1) and how sure, from its prosody against the person's baseline, and its words' valence (down -1 to glad +1) when a word says it. Retained for compatibility. The voice no longer publishes it. `tone_topics()` lists it |
| `RoomPresence` | `room/presence` | latest | 1 s, each good for 3 s | Whether anyone is at the lamp (#1677, [presence.md](presence.md)): `someone`, a face seen or a voice heard within 20 s (`RoomPresence::SOMEONE_WITHIN_S`), held so a reader that acts on a leaving stays calm through a glance away, or a sure body in view holding them since; but once the eyes' body runs have looked and found nobody (`away::Away::body_run`), nobody sooner, by what showed someone last (`away::Away::seen_empty_ends`): 3.5 s after a face with no sure body seen after it, 5 s after a sure body seen after the face or a voice, and only at 20 s after a body that held them alone for 3 s or in a dark picture; and a reader that acts on a leaving takes nobody only once `nobody_s` is 20 or more after someone (`HeldPresence` in Rust); `someone_now`, the same within 5 s only (`RoomPresence::NOW_WITHIN_S`), whether someone is there now (the presence goal's reading; never true while `someone` is false; absent from an older eyes'); and `nobody_s`, how long nobody has been there in whole seconds (0 while someone is), from the last face, voice or body holding them or from when the eyes began looking; and `by`, while someone is, what last showed it (`face` or `voice`; absent otherwise). A face counts only when the detector is at least 0.70 sure of it or it is at least 0.10 of the picture tall by its own height, before the picture's edge cuts it (`away::face_counts`). Said by the eyes with `PAI_PRESENCE=on`, once a second while they look and at once when `someone` or `someone_now` changes; nothing while they are not looking, so no fresh value is not known, never nobody. Read through `HeldPresence` (20 s) by pai-skills (Light out when you leave, Who was here, made skills, Keep watch), pai-seen and pai-world, as said by pai-body's fold and peek ([presence.md](presence.md); Messages, #1673, reads none). `presence_topics()` lists it |
| `WorldState` | `world/state` | latest | 1 s, each good for 3 s | One snapshot of the moment from pai-world ([world.md](world.md), #9154): `people_in_view`, `known_in_view` (a count, never who, never more than `people_in_view`) and `facing_lamp`; `someone_talking`, `talking_to` (`lamp`, `each_other` or `unknown`) and `voices_recent` (0, 1 or 2); `lamp_last_spoke_ms_ago` and `lamp_last_spoke_kind` (`answer`, `reminder`, `greeting` or `other`), both absent until it has spoken; `conversation_open` and `window_left_ms` (the voice's 20 s window, after answers and after its own reminders); `tasks_running`; `privacy` (`open`, `closed` or `unknown`, never guessed open); `muted`; `quiet_hours`; `room`; `at_ms` and `seq`. Counts and states only: no field is text |
| `RoomActivity` | `room/activity` | latest | 1 s, each good for 3 s | What the face at the desk shows, against the person's own sitting (#1678, [eyes.md](eyes.md#what-the-person-at-the-desk-is-doing-pai_activityon-1678)): `state` (`away`, `at_desk`, `leaning_in`, `head_down`; `leaning_back` and `sitting_low` were dropped after lamp-75c9's sitting), `for_s`, how long it has held, `sitting_s`, the sitting's length (0 while away), and `baseline`, whether the sitting's first two minutes are in (without it only `away` or `at_desk`). `yawns`, this sitting's yawns, added 2026-10-27, optional and left out at 0 (#3709; always 0 now: the eyes no longer count yawns, `PAI_EYES_YAWN` was deleted). Said by the eyes with `PAI_ACTIVITY=on`; nothing while they are not looking. Read by Stretch break. `activity_topics()` lists it |
| `StoodUp` | `room/stood_up` | event | none | Someone at the desk stood up and left (#1678): `sitting_s`, the sitting they left, and `side` (`left` or `right`, the side of the picture they were last seen at; added 2026-10-20, optional, left out near the middle). It lasts 5 s (`StoodUp::LASTS`, `expires_ms`), so a reader that keeps the newest value lets it go and the next departure starts anew. Said once by the eyes with `PAI_ACTIVITY=on`. For a reader that watches them go (#1669). `activity_topics()` lists it |
| `Light` | `light/command`, `light/state`, `light/test`, `light/drawn` | latest | 1 s | `Light::TOPICS` names the first two; `light/test` is the self-test's (`pai_selftest::ring::TEST_TOPIC`) and `light/drawn` the ring's drawn light (`pai_actions::light::DRAWN`). On or off, one of ten colours by name, a level from 1 to 5; `Light::TINTS` is each colour as the ring draws it, which `pai-cloud` also tells the app ([cloud.md](cloud.md)) |
| `Diagnostic` | `diagnostics` | event | 1 s | Health level: ok, warn, error or stale, a name, a message, a few keys and values |
| `Health` | `robot/health` | latest | 5 s, means nothing after 15 s | How the whole lamp is: the worst level, one sentence, every part that has reported with its level, message and age, worst first, and the parts that are expected and never reported |
| `BoardState` | `board/state` | latest | 5 s, means nothing after 15 s | The computer's numbers: each temperature by sensor (°C), load per processor, memory in use and disk free as fractions, uptime, and the Wi-Fi signal and whether the clock is set if they could be asked |
| `BoardHeat` | `board/heat` | latest | 5 s, means nothing after 15 s | How hot the board is for the work that can wait (#7879, [health.md](health.md#the-boards-heat)): `level` (`ok`, `warm` or `hot`, with hysteresis), `zone` (the hotter processor zone), its temperature `c` and `trip_c`, where that zone's board slows itself down (its second passive trip point, or 90). Said by pai-health from each reading of the board, always, as data; no part reads it yet. A reader with none, one run out or one that fails `check()` takes the board for ok. `heat_topics()` lists it, apart from the first topics |
| `NameHeard` | `name/heard` | event | none | The lamp's name was heard in what its microphone hears: how sure the listener was, from 0 to 1, and how many milliseconds before this was sent the name began. A sign, never proof ([name.md](name.md)) |
| `NameHeard` | `name/rising` | event | none | The same hearing's first sign, as soon as the score reaches the listener's bar and while the name is still being said: the score so far, and how long ago it reached the bar. Its final word, with the highest score, is on `name/heard`; a first sign with none was a near miss (#782, [name.md](name.md)) |
| `NameHeard` | `name/near` | event | none | Diagnostic event from `pai-name --near` with the peak score and time since crossing its threshold. Used for name-word analysis and shadow measurements only. It cannot open a turn on its own ([name.md](name.md)) |
| `NameHeard` | `name/step` | event | none | One step's score of the listener at `pai-name --steps`' score or over, as it comes, and how long before this was sent its sound was (#9697). No hearing and never a call: the voice's words rule (`PAI_NAME_WORDS`) reads a line's highest step and where the score first rose from them. Off unless `--steps` is given, and in no list of topics: declared by its publisher ([name.md](name.md)) |
| `StopHeard` | `stop/heard` | event | none | Reserved. No name listener publisher. |
| `ShutdownRequest` | `robot/shutdown_request` | event | none, lasting 2 s | Turn the lamp off (#3697): `stamp` (the asker's boot clock), `source` (`button` from `controls`, the only one: the app asks through setup's change helper) and `reason`. Only `pai-setup watch-reset` acts on it, with `PAI_SHUTDOWN=on`, through `ShutdownRequest::accept`: from its source's own publisher, this boot's clock, under 2 s old ([shutdown.md](shutdown.md#the-request)). `shutdown_topics()` lists it |
| `Pause` | `robot/pause` | latest | none | Whether the lamp is paused, as `pai-keeper pause` or `resume` last said; kept until the next, read with `latest` by each part that honours it ([keeper.md](keeper.md), "Named states and the pause") |
| `StandAsked` | `body/stand_asked` | latest | none | The stand a person asked for by voice (#4135): `share`, 1 to 100 percent of the lamp's own stand (`StandAsked::check`); kept until the next or until the bus is made again at power-up. Read by pai-body with the asked stand in place of `--stand-share` ([body.md](body.md), "A stand asked by voice"). `body_topics()` lists it |
| `UpdateStatus` | `update/status` | latest | every 60 s, lasting 180 s | What lamp-update is doing and last did: the running build, `now` (`idle`, `checking`, `fetching`, `switching`, `watching`, `restoring`) and the last round's outcome by name, build and time, with no reason text; for a round that refused, failed, rolled back, was unreachable or found no quiet moment, a fixed name for where it stopped (`reason`, `UpdateResult::REASONS`: the phase it was in, or `models`), and when the round began (`started_at_unix_ms`), both absent for a round that ended before its first phase and for a value read back from the records at start; while a round runs, `round` (`UpdateRound`, #5473): when the round and its current phase began, and the build it goes to once read (`target`), absent when `idle`; `engines` (#6240): the lamp's agents by name (`hermes`, and `openclaw` while its install record is there), each an `EngineInstall` (`state` one of `EngineInstall::STATES`, `version` with `installed`, `reason` with `failed`, one of `EngineInstall::REASONS`, `at_unix_ms` the install record's), absent with the switch off; `refused` (`UpdateRefused`, #6266): the newest refused build newer than the one running, `{sequence, reason, at_unix_ms}`, `reason` one of `UpdateRefused::REASONS` (`cut_short`, `held`, `part_unwell`, `other`) and never the text, absent when none is; said at each phase by a round that acts, read by pai-cloud for the app (#2194, [cloud.md](cloud.md)) |
| `UpdateCheck` | `update/check` | event | none | The app's Check for update (#4153, [cloud.md](cloud.md)): `{}`, or `{"retry": SEQUENCE}` when the owner retries a refused build (#6266): `serve` drops that refusal (if it is one) before the round. Said once by pai-cloud for each `update.check` it takes, at most once a minute (`UpdateCheck::AGAIN_AFTER`); read by `lamp-update serve --apply on` between rounds, whose next round then starts at once with all its own rules. A check that came during a round is dropped, and `serve` too takes at most one a minute. Nothing is kept, so a lamp-update that starts later reads no old one; an older lamp-update never subscribes ([updates.md](updates.md)) |
| `EngineInstallAsk` | `update/engine_install` | event | none | The app's install of a missing agent (#6240, [cloud.md](cloud.md), "The lamp's agents"): `{"engine": "hermes"}`. Said once by pai-cloud for each `engines.install` it takes (with the agent `not_installed` or `failed` in `update/status`), at most once a minute (`EngineInstallAsk::AGAIN_AFTER`); read by `lamp-update serve --apply on` beside `update/check`: a tap for Hermes, on and missing or failed, ends the wait between rounds and lets the next round start its install past the quiet stretch and clock windows; any other is dropped with a journal line. Nothing is kept, so a lamp-update that starts later reads no old one |
| `AirState` | `air/state` | latest | 5 s | The air at the lamp's sensor, from pai-air ([air.md](air.md)): particles under 1, 2.5, 4 and 10 µm (µg/m³), humidity and temperature inside the base (warmed by the lamp, not the room's), carbon dioxide (ppm) and how the air would feel from it (`feel`) |
| `MoodState` | `mood/state` | latest | 1 s, each good for 2.5 s | The lamp's mood, from pai-mood ([mood.md](mood.md)), with the optional `familiar`, `breath` and `felt`; `felt`, what the lamp felt, which a face read can start (a smile, someone low), never reaches a client: the bridge takes it out of every state it sends (#1671). `mood_topics()` lists it |
| `OnboardingPending` | `onboarding/pending` | latest | 500 ms, each good for 1.5 s | The setup walk's open invitations (`invitations`), and `walk`, whether the walk is under way (#4367; absent from an older voice: false), and `done_at_unix_ms`, when the walk's first done line finished playing (or was cut, #6353) in Unix ms, as committed in its progress file (#5812; kept through a redo, absent while unknown and from an older voice), which pai-cloud tells the app once as `onboarding.done`; and `walk_id`, when the walk began in Unix ms, with `steps_ended`, `[{step, outcome, at}]` of the four walk steps that ended, in end order (#5979; absent from an older voice), which pai-cloud tells the app step by step as `onboarding.step`; and `walk_steps` (#8871), only with the voice's `PAI_ONBOARDING_WALK_V2` on, the walk's steps after Wi-Fi in order, `try_skill` and `make_skill` among them, with which `steps_ended` holds those two too and a step left for later says `later`, and `asking`, `{step, at}`, the step Lamp asks now, which pai-cloud tells the app once as `onboarding.step` with outcome `asked` (both absent otherwise and from an older voice); for `how_you_sound`, `asking` also has `tries`, `{ok, need}`, the calls accepted and needed, with a new `at` on each accepted call (#8871 phase 2; absent for every other step and from an older voice). Said by the voice ([onboarding.md](onboarding.md)). `onboarding_topics()` lists it |
| `SelfTest` | `robot/selftest` | latest | none | The self-test's newest run, kept until the next ([selftest.md](selftest.md)) |
| `SpeakerCheckRequest` | `selftest/speaker/request` | event | none, lasting 10 s | pai-selftest asks the voice for its speaker check: an `id` the answer repeats and the `occasion`, `factory` or `on_demand` ([speaker-check.md](speaker-check.md)) |
| `SpeakerCheck` | `selftest/speaker` | latest | none | The voice's answer: what its microphone made of the lamp's own last speaking turn; nothing is played ([speaker-check.md](speaker-check.md)) |
| `Hand` | `body/hand` | latest | 1 s | Whether a hand is pushing the lamp now, as the body feels it (`pushed`), and when that push began on the body's own clock (`since_us`, 0 when not pushed); said with every step pai-body passes on the bus, every 80 ms ([body.md](body.md), "A hand on the bus") |
| `BodyGesture` | `body/gesture` | event | none | What became of one of the body's gestures: its `name` (the clip's, the body's own `idle` and shifts included) and `state`, `began`, `over` (played out, let go, replaced, or the run stopped) or `dropped` (asked and dropped before it began, the anti-tip rule's refusal and #1239's `busy` and `held by a hand` included, or ended for a higher ask, so no `over` follows; a long dance's second laid over its first says the first `dropped` and then `began` of the same name in one step, and one `over`, the second's). Said by pai-body with `PAI_BUS=on` where its journal says the same ([body.md](body.md), "On the bus"). Under `pai-body --arbitration on` (#940), a drop or an end also carries optional `source` (whose it was), `why` (the journal's reason) and `by` (who holds the body instead, a skill or the conversation that named itself), each left out when not known, so the message is unchanged without the switch. A move refused as it was read (`dropped`, why `dropped: a move this body cannot play: …`, #8999) also carries optional `mark`, its datagram's FNV-1a hash as 16 hex digits (`pai_body::moves::mark`), with or without the switch, so pai-control knows which of its sends it was. Read-only. `body_topics()` lists it |
| `VoiceMute` | `voice/mute` | latest | 1 s, each good for 3 s | Whether the voice's software mute is on (`muted`), and why: `reason: "sleep"` when a hold (the head's, the button's or the base's, #9036) or a spoken "go to sleep" put the lamp to sleep, absent for the restart guard's or an older build's mute (#711). Only while muted, `muted_by` (#4332) says who or what muted it: `sleep`, `button` (a mute with no reason an older build's hold left; since #9036 a hold is a `sleep`), `restart_guard` (kept for older readers; no voice says it since #9961, as no start restores the guard's mute) or `unreadable` (a record read as muted because the voice couldn't trust it); `pai-cloud`'s `mic.get` passes it on. It's a field, not new `reason`s: a `reason` an older reader doesn't know fails its parse, a field it doesn't know is skipped, and a voice before it says none. `control: true`, only while muted, when a paired computer holds a mute through pai-control (`listen.set false`), alone (then with no `muted_by`: an older reader reads the mute as it always was) or beside the person's; for the same reason a field and not a `muted_by` value, which an older reader would refuse. Said by the voice with `PAI_HEAD_TOUCH=on` and `--controls-mute`, when it changes and every second; Expression's `--head-touch` sleeps from it. `mute_topics()` lists it. Not the physical slide. Older voices may send `hears_name: true` only while asleep. The current voice omits it (false). |
| `LightRequest` | `light/request` | event | none | A light asked for that lapses (#940, [skills.md](skills.md)): a `claim` (`source`, a part or `skill:<name>`; `priority`, one of `idle`, `skill`, `conversation`, `safety`, `person`, in the order they give way; the asker's `clock_id` and `until_us`, at most 30 s ahead, renewed by asking again) and the `light`, and an optional `pattern` (#940 item 3: `kind` `breathe`, `candle` or `pulse`; `period_ms`, 4–12 s for a breath, 1–4 s for a candle's wander, 3–6 s for a pulse's way around; `low`, a breath's floor from 1 to under the light's level, which is the top, unused by a candle, which dips at most a fifth under its level and only at level 3 and up, and by a pulse, which rises over it, at level 2 and up; none for a light that is off), and an optional `fade_ms` (#1677: 1 to 60 s, how slowly the ring rests into the light, as a light going out when nobody is there fades; none, its own quick ease). The ring shows the highest-priority request that holds, the newest claim of equal priority (a renewal keeps its place), and the person's lasting `light/command` once none does, with `PAI_LIGHT_REQUESTS=on` ([ring-choreography.md](ring-choreography.md), "The lamp's own light"). `arbitration_topics()` lists it; optional `pixels`, the ring's 32 pixels as `[red, green, blue]` 0–255, which the ring draws at rest as given under its channel ceiling in place of `light`'s colour, with no pattern (a paired computer's `light` with `rgb` or `pixels`, [control.md](control.md)). A reader without them shows `light` |
| `LightOutranked` | `light/outranked` | event | none | A light asked for on `light/request` that the ring holds but doesn't show: its `source` (the hidden request's `claim.source`) and `by`, the `claim.source` shown over it or `person` for the person's own light (#940). Said when it is taken hidden, when it loses its place and when what is over it changes, and again after each renewal while it stays hidden. The asker keeps its claim, which is shown by itself once what is over it lapses; nothing is said for what hides every request alike (the privacy switch, a turn's face, a self-test) ([ring-choreography.md](ring-choreography.md), "The lamp's own light"). `arbitration_topics()` lists it |
| `RingMark` | `light/mark` | event | none | A computer seeing or hearing through the lamp (pai-control's camera or its microphone): a `claim` (its asker as `source`, the boot's clock, `until_us` at most 3 s ahead), `kind` (`camera` or `microphone`) and `blink` for a snapshot. The ring draws one small steady red dot over whatever it shows, a turn's face included, until the claim lapses ([control.md](control.md), "The camera"). `arbitration_topics()` lists it |
| `RingMarkDrawn` | `light/mark_drawn` | event | none | The ring drew an asker's mark: its `source` (as the mark's claim named it), the boot's `clock_id` and `at_us`, said for each asker whose mark was in a frame the ring showed, at most every 250 ms each. pai-control sends a camera frame or a microphone block only within 1 s of one for that computer, so a mark asked but never drawn stops the pictures and the sound ([control.md](control.md), "The camera"). `arbitration_topics()` lists it |
| `LightReached` | `light/reached` | event | none | A light asked for on `light/request` that the ring has shown on resting frames for 350 ms, said then and again after each renewal while it is shown: its `source` (the request's `claim.source`) and the `light` (#1146). Nothing is said inside a turn, whose face never shows the lamp's light, nor for a light never shown that long ([ring-choreography.md](ring-choreography.md), "The lamp's own light"). `arbitration_topics()` lists it |
| `Rules` | `memory/rules` | latest | none | What the people at the lamp asked it about speaking first, as typed facts for the policy (#813, [memory.md](memory.md#what-a-person-teaches-and-corrects-813)): `person` (the memory's id `p-<hex>` of the known person, or `everyone`), `quiet` (asked never to speak first, unprompted), `quiet_mornings` (asked not to speak first in the mornings, before noon local time, or never), `rules`, how many rules of every kind the room's and theirs hold, and `hello` / `news` (`Unprompted`: `never`, `not_before_minute`, `not_from_minute`, local minute of the day, `not_while_talking`; absent in an older message, nothing held), the greeting's and the unasked news's limits, every typed rule merged, the strictest winning; and `keep_light_on` (#1677), the room's rule to keep the light on, whoever asked (written only when true; absent, as in an older message: not asked). Said by the voice with `PAI_MEMORY_RULES=on` at each session open and each rule kept or forgotten; kept until the next. Never a rule's words |
| `ServiceCall` | `memory/forget_calls` | event | none | One completed request on the restricted forget socket. Monotonic `started_us`, `duration_us` through the reply write attempt, and `result` (0 success, 1 refusal, 2 storage error, 3 reply write failed). No request or reply data. |
| `MemoryForgot` | `memory/forgot` | event | none | Memory has forgotten everything it kept under a person, asked by the app or by voice: the person's id only, or none for every person ([memory.md](memory.md#forgets-told-on-the-bus-memoryforgot)). Said by memory with `--bus-root`, after the asker's answer; read by the second route for conversation summaries. `check()` takes memory's own ids only (`p-…`, its `r-…` twin, `everyone`), never another slug, which could be a name. `memory_topics()` lists it |
| `Decision` | `policy/decisions` | event | none | What the policy decided ([policy.md](policy.md)): what it was about, the choice, its probability, the decision model's answer to each question by the question's name, who decided, how long the asking took, whether anything acts on it, the request's number if known, for a `progress` decision the work it was about (`task`, `<store>:<task>:<change>@<run>`), and for a `hello` decision the arrival (`arrival`), both added 2026-10-15 as optional fields; for an answer to a skill's ask, the ask (`ask`, 2026-10-16, optional); for an answer to an add-on's say (`about` `addon`), its proposal (`proposal`, 2026-10-21, optional, #2530). Not what was heard |

The kind and the period are the table of first topics in [bus.md](bus.md)
read as declarations. A stream is `event` and a latched topic `latest`. "How
often" is the period, and where that table gives two rates the slower is
declared, because a period is a promise. "With each look", "with each thing
said" and "when it changes" promise none. No lifespan is declared: the table
has none. A topic that promises no period and can be silent for longer than
the bus's lease needs its publisher to call `alive()`.

`policy/decisions`, `robot/health`, `board/state` and `name/heard` were
added after that table was written and are not in it: this table is where
they are listed. `robot/pause` is not one of the first topics either:
`keeper_topics()` lists it, and `declaration_of()` recognizes it. Nor is
`memory/rules`, `memory/forget_calls` or `memory/forgot`: `memory_topics()` lists them; nor `name/rising` or `name/near`, which
`name_topics()` lists; nor `stop/heard`, which `stop_topics()` lists; nor `mic2/sleep_audio`, which `sleep_audio_topics()` lists; nor `speaker/audio`, which `speaker_audio_topics()` lists.
`first_topics()` has them with the others. `robot/health` and
`board/state` are the only first topics with a lifespan: a kept report of
how things are must not outlive whoever wrote it. Many later topics declare
one too, each in its row.

`Level::rank()` orders the four levels for a reader: ok, stale, warn,
error. A part never says of itself that it is stale; whoever writes
`robot/health` says it of a part not heard from.

## Optional operational logs

`Log` and `LogLevel` are re-exported from their single definition in
`pai_bus::logging`. `logging_topics()` registers `logs` as
`pai_msgs/Log`, version 1, event, with no period or lifespan. The existing
seventeen-topic `first_topics()` catalogue is unchanged.

`Log` carries `part`, `level`, `code`, `message`, `attempt` and
`created_unix_ms`. The part follows the bus source-name rule; code is
`[a-z][a-z0-9_.-]{0,63}`; message is at most 512 UTF-8 bytes. Levels are
`debug`, `info`, `warn`, `error`, `fatal`, in increasing order. These are
operational severities, not the `Level` used by `Diagnostic`.
`attempt` is a positive admission-attempt count belonging to that logger
instance, including attempts rejected before publication. `created_unix_ms`
is admission wall time, not the bus's publication wall time. Unknown fields
are ignored; required fields and known enum values remain mandatory.

`Log::check()` checks the payload. `Log::from_message()` additionally requires
the exact topic/type, event kind, JSON encoding, payload at most 4 KiB, and a
part matching the header source. The logger is opt-in and the message contains
no automatic runtime instrumentation. See [logging](logging.md) for use,
bounded admission, terminal rendering, privacy and persistence limitations.

## Optional expression contracts

Expression's additive types live in `src/expression.rs` and are re-exported
at the crate root. Their new topics do not change any existing type:

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `VoiceTiming` | `voice/timing` | latest | 100 / 500 ms | Explicit voice session/turn/readiness and scheduled/terminal edges |
| `PersonActivity` | `voice/activity` | latest | 100 / 300 ms | Actual admitted human speech or pause, with session and turn |
| `VoicePlayout` | `voice/playout` | event | 20 / 200 ms | Committed speaker interval and its level, with cancellation identity |
| `VoiceProgress` | `voice/progress` | latest | 100 / 500 ms | Optional complete timing heartbeat with a positive audio generation and explicit resumable hold |
| `VoiceSound` | `voice/sound` | event | 20 / 200 ms | Optional committed playout interval belonging to one matching audio generation |
| `ExpressionBody` | `expression/body` | latest | 20 / 200 ms | Relative radian offsets, hold or a normalized calibrated-owner gaze request |
| `ExpressionLight` | `expression/light` | latest | 20 / 200 ms | Face and brightness multiplier preserving the lasting `Light` setting |
| `ExpressionState` | `expression/state` | latest | 200 / 500 ms | Planned behaviors, shadow/enabled status, missing facts and warnings |
| `ExpressionRestRequest` | `expression/rest_request` | event | 1,000 / 500 ms | Skills' leased rest, wake or cancel intent, bound to the host clock, publisher, Expression session and episode |
| `ExpressionRestState` | `expression/rest_state` | latest | 200 / 500 ms | Expression's correlated planning receipt: idle, resting, waking, completed, cancelled or refused, a refusal with its optional `reason` (at most 160 bytes, absent otherwise) |
| `ExpressionSleepClaim` | `expression/sleep_claim` | latest | 60,000 / 180,000 ms | pai-skills' live claim on the night's sleep (#940): the skill's name (`night-sleep`) and `on`; Expression treats one older than 180 s as none and sleeps by its own schedule, the fallback for one release |

`ClockStamp` identifies the host boot and shared `CLOCK_MONOTONIC` time in
microseconds. It is distinct from the bus header's private `at_us`.
`ExpressionLease` identifies both the planner and Voice sessions, request,
turn, increasing sequence and an apply/expiry interval of at most 200 ms.
`valid_at()` checks the stateless clock/expiry part of the consumer gate;
the actuator owner must also fence prior sessions/turns/sequences and enforce
privacy and safety. The optional `resumable_voice` catalogue setting chooses
the complete `VoiceProgress`/`VoiceSound` pair instead of
`VoiceTiming`/`VoicePlayout`; mixing the two cannot refresh a held turn or
restore its old sound. `PersonActivity` remains shared. The wrappers flatten
the existing timing/playout fields into their JSON object, adding required
`audio_generation` and, for progress, `held`. A hold advances the generation
after the owner discards old sound and unpublished observations; resumption
keeps that generation. Terminal retirement and freshness still take priority.
New generation messages require First's Voice publisher integration; this
task changes no hardware owner. See
[Expression](expression.md) for exact integration and evidence limits.

The rest contracts are included in `expression_topics()`. Admission or lease
extension requires an original observation fresh within 500 ms, and a lease
is at most three seconds. A stale, unexpired same-episode Rest renewal may
be discarded while the prior lease and receipt stay unchanged; it adds no
time. A new receipt is not a renewal of its request. A completed
receipt reports planning completion, not physical movement. The rest
request, receipt, nested echoed request and clock stamps follow the common
additive-field rule above. Unknown `op` or `phase` values are refused;
required identities, clocks and lease bounds are still checked. See
[Bedtime and Morning](bedtime-morning.md) for the default-off switches and
owner cancellation rules.

## Optional output restrictions

`output_caps_topics()` adds one complete Actions snapshot:

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `OutputCaps` | `output/caps` | latest | 1,000 / 3,000 ms | Actions session, persisted revision and up to eight source-owned light/volume ceilings |

The snapshot, nested `OutputCap` entries and clock stamp accept additive
fields. Required fields, scalar bounds, identities, duplicate sources,
envelope identity and freshness remain checked. Snapshot freshness controls
admission, not a restriction's lifetime: a missing heartbeat cannot release
an accepted ceiling. Unknown wall time retains restrictions; a newer valid
complete snapshot may explicitly release them. A ceiling grants no output
authority and combines with other ceilings by minimum. Actions' private
`caps_put`, `caps_remove` and `caps_get` socket commands retain their separate
strict schemas, including rejection of unknown fields and operations. See
[Bedtime and Morning](bedtime-morning.md) for clock and consumer limits.

## Optional controls contracts

Controls' additive types live in `src/controls.rs` and are re-exported at the
crate root. They do not change the original topic catalogue:

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `ControlGesture` | `controls/gesture` | event | none / 500 ms | Original release time, duration, source and gesture, with an explicit Stop, SoftwareMute or Pet intent and shadow/enabled status |
| `ControlsState` | `controls/state` | latest | 100 / 300 ms | Input freshness/fault, button holds, head/base status and independently retained latest Stop and SoftwareMute requests (the hold's wire name; since #9036 the voice takes it as sleep) |

Both use `ClockStamp` for shared host monotonic time and boot identity, plus a
Controls process `session_id`. A gesture's sequence identifies the same request
on both topics; renewing state preserves that request's original stamp instead
of refreshing it. The retained fields cannot hide a Stop behind later petting.
`ready` reports fresh input observations, not Voice readiness or applied mute.

`ControlGesture::fresh_at()` checks shape, enabled status, clock and the 500 ms
publication-age limit; Stop also expires 500 ms after its original release.
The owner must additionally fence publisher/session changes, deduplicate
requests, and apply its own privacy and safety rules. `SoftwareMute` requests
a lasting software inhibit; neither Stop nor any gesture permits reopening.
An owner that accepts it retains the inhibit independently of message expiry
or Controls restart. Physical capture permission stays with Voice. These are typed
handoff contracts; see [Controls](controls.md) for the consumer obligations and
[service privacy](service-privacy.md) for the existing physical authority.

### Selected physical privacy observation (#755)

With `PAI_PRIVACY_CONTROLS=on`, `ControlsState.privacy` contains a
`PrivacySwitch`: its original acquisition `ClockStamp`, GPIO reader session,
optional `muted` level and optional fault. A known level has no fault; an
unknown level has a fault. Its independent freshness limit is 50 ms, even
though the containing state has a 300 ms transport lifespan. Publication of
another heartbeat does not change the acquisition stamp. Hand-input `ready`
and `enabled` do not grant or suppress this physical observation. Selected
Controls normally publishes every 20 ms and immediately on a level or fault
transition; the existing 100 ms topic declaration is unchanged.

Absent/off omits the field from serialized state. Older messages without it
still deserialize; a selected Voice treats absence as unknown and denies
capture. With `PAI_PRIVACY_CONTROLS=no-slide` Controls reads no slide and
says so instead: `no_privacy_slide: true`, left out when false, never beside
`privacy` (`check()` refuses both). [Privacy switch](privacy-switch.md) describes wiring, authority and
the coordinated opt-in across Controls, Voice and Ears.

## Optional microphone permission contract (#755)

`privacy_topics()` declares three new topics, separate from the original
seventeen. Only Voice's selected privacy worker publishes `voice/privacy`;
only the eyes publish `eyes/camera_closed`; only Voice's service run as root
writes `voice/camera_permit`, and the eyes take it from nobody else
(`CameraPermit::WRITERS`, checked by the kernel's naming of each sender:
[bus.md](bus.md), "Writers checked").

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `MicrophonePrivacy` | `voice/privacy` | latest | 10 / 50 ms | Voice controller identity, microphone generation, original physical acquisition, expiry, capture permission and known/unknown physical mute |
| `CameraClosed` | `eyes/camera_closed` | latest | on ask | The eyes' receipt for a camera close the voice asked about (`close_receipt` on `voice/camera_permit`, #1802): the voice's token `close` and `released`, whether the last stop of the capture device returned without a fault; said only once the camera is shut |
| `CameraPermit` | `voice/camera_permit` | latest | 500 ms / 1.5 s | Whether the camera may be open: the voice's `allowed`, yes every 0.5 s while the microphone is permitted and no once, at once, when it is not, with `close_receipt` (the close's token) when a no asks the eyes for a receipt (#1802). The camera's gate (#10152; the eyes' `permit.sock` until then): the eyes take it only from `pai-voice.service` run as root, by each datagram's kernel-named sender, never from the kept file |

Version 1 of `pai_msgs/MicrophonePrivacy` carries a publication `ClockStamp`,
16-character hexadecimal Bus `session_id`, 32-character hexadecimal
`controller_boot`, positive `microphone_generation`, `observed_us`,
`expires_at_us`, `permitted`, optional `physical_muted`, and `no_slide`, left
out when false. Unknown physical state uses `observed_us = 0` and cannot permit
capture, except that a `no_slide` lease (a lamp with no slide) may permit with
`physical_muted` unknown: its `observed_us` is the Controls publication, held
to the same rules as a switch reading, and it never has a physical level. A known sample's expiry
cannot exceed acquisition plus 50 ms. Permission also expires with the
controller snapshot; a fresh publication cannot extend either source.

`check()` validates shape and timestamp relationships. `from_message()` also
checks the exact topic/type/kind/encoding/source, Bus boot and sequence,
publication stamp, wall-clock envelope age, monotonic clock and current expiry.
Consumers additionally fence ordering, loss, retired sessions and generation
changes. Ears discards buffered PCM and destroys its handle before crossing a
capture era. The muted ring requires denied microphone and camera authority
plus fresh physical LOW; a software mute alone is not a physical indication.
These are software permission contracts, not evidence of electrical power
removal or measured handle-close/visible-light latency.

### The consent contract (`consent/state`)

`consent_topics()` declares one topic. Only the voice's service run as root
writes it, and every reader takes it from nobody else
(`ConsentState::WRITERS`, [bus.md](bus.md), "Writers checked"), through
`ConsentFollow` ([onboarding.md](onboarding.md), "The yeses on the bus").

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `ConsentState` | `consent/state` | latest | 1 s / 3 s | The lamp's yeses, as their one always-running writer reads the consent folder: `face_expressions`, `room_sounds` and `seen_activity`, each a `Consent` with `allowed` (exactly `pai_msgs::consent::allowed`'s answer, the voice's `PAI_NOTICING_BY_DEFAULT` with it), and, left out when false or unknown, `no` (a kept `"no"`), `by` (who kept it: `app`, `voice`, or `default` for a missing file read as on; at most 32 bytes), `at_unix_s` and `gone` (no file at all). `Consent::kept` gives a reader the `Kept` its file gave, the default's yes only for no file. Said at once on a change (three times, 10 ms apart) and every second. A reader takes it only from `pai-voice.service` run as root, never from the kept file, and fails closed: no message, one past its lifespan (from its monotonic stamp, never past 3 s), or one that does not read as a checked `ConsentState` is no to every yes |

Version 1 refuses a `Consent` that is both allowed and a kept no, a kept no
with no file, and an empty or over-long `by` (`check()`). `ConsentFollow`
holds the newest good message on a thread of its own: `allowed(key)` is one
atomic read, `state()` the message while it lasts; an older message never
replaces a newer one, and one that can't be read closes every yes at once,
and one said before it does not open them again (two stamps on two clocks
are ordered by when each was said here; the voice stamps every message on
this boot's monotonic clock). A subscription that hears nothing for 3 s
(`ConsentFollow::SILENT_FIRST`: the voice says the topic once a second) is
taken for lost, since a socket gone from under it says nothing, and is made
again with the same sender check; while the topic stays silent each next
silence is twice as long, at most 30 s (`SILENT_MOST`), and each says one
line, `pai-bus: consent/state heard nothing for N s: subscribed to again`.

### Opt-in touch contracts (Task 33)

| Type | Topic | Kind | Period / lifespan | What it says |
|---|---|---|---|---|
| `TouchEvent` | `controls/touch` | event | none / 500 ms | A touch gesture on the head or the strip, from `pai-controls --touch` |
| `TouchState` | `controls/touch_state` | latest | 100 ms / 300 ms | Each touch source's state now, and its events kept |
| `HeadPet` | `controls/pet` | event | none / 500 ms | A pet on the head (#3997) |

`touch_topics()` declares `controls/touch` (`TouchEvent`, event, 500 ms
transport lifespan) and `controls/touch_state` (`TouchState`, latest,
100 ms declared period/300 ms lifespan), and `controls/pet` (`HeadPet` v1,
event, 500 ms lifespan; #3997). `declaration_of` recognizes all three;
`first_topics()` and the existing `controls_topics()` inventories are unchanged.
A pet is its own type on its own topic, not a `TouchGesture` value, because
older readers refuse an unknown gesture and would then refuse the whole
retained `controls/touch_state`. `HeadPet` ignores additional fields; its
check holds `began_us <= petted_us <= observed_us <= stamp.at_us`, at least 3
swaps, `swaps_per_second` from 0 to 25, and `ended` only with `resting`
([controls.md](controls.md), "A pet"). Only `pai-controls`, on a
lamp with head pads, declares and publishes it.
Only the explicit `pai-controls --touch` path publishes them: a change at
once, what only grows while a hand stays at most every 20 ms, events, and
every 100 ms otherwise ([controls.md](controls.md)). `TouchEvent`,
`TouchSourceState` and `TouchState` ignore additional JSON fields, including
fields in nested sources and retained events. The known fields keep their
required types and semantic checks; unknown source, gesture and intent values
are refused. An extra field such as `permit` supplies no authority and is not
written back. Physical privacy evidence keeps its separate strict contract.

This reader tolerance must ship before a later publisher adds fields, as the
[one-build-apart rule](updates.md#what-parts-say-to-each-other-one-build-apart)
requires. It cannot make older deployed readers accept an extended message.
The existing touch JSON output, topic declarations and old controls shapes
are unchanged; an added field must not change the meaning of an existing
action or replace a required check.

Source/session/contact identity, original acquisition and contact times,
raw working-source masks, filtered event geometry, normalized strip position/travel/
speed and conditional speaking/quiet/asleep intents are carried separately.
Sleep and Wake are explicit alternatives, never a toggle. The owner binds
lifecycle state at contact begin and checks original/current source age under
100 ms before application. A 500 ms bus envelope does not renew that limit.
Primary Stop/SoftwareMute and reset-only FactoryReset do not depend on being
awake. No payload grants capture or confirms physical output.

For the strip, state masks contain only the configured working electrodes;
raw acquisitions/recordings retain all twelve hardware bits. Sparse ordered
sets preserve the full twelve-slot coordinates while skipping known excluded
pads for contact topology. An excluded-only sample never prolongs a hold.

The receiver's restart/fault/contact and per-source consumed-sequence fences,
the legacy primary sidecar's single-consumer requirement, provenance and
on-lamp qualification are in [Controls](controls.md#touch-and-slides-task-33).
Physical application, privacy closure, noise margins and response latency have
not been shown on a lamp by this builder.

## Optional Schedule contract

Schedule's additive types live in `crates/msgs/src/schedule.rs` and are
re-exported at the crate root. `schedule_topics()` and `declaration_of()`
discover the topic; `first_topics()` remains the original seventeen topics.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `ScheduleDue` | `schedule/due` | latest | 1 / 3 s | Counts and, only while enabled and ready, the oldest pending occurrence's identity and timing; no reminder text |

`ScheduleDue` is version 1 of `pai_msgs/ScheduleDue`. It carries a
`ClockStamp`, a persistent `store_id` of exactly 32 lowercase hexadecimal
characters, a `revision`, `enabled`, `ready`, `pending`,
`waiting_for_clock`, and optional `oldest`. The two counts are each from 0
through 128 and together cannot exceed 128. `oldest` is present exactly when
`pending > 0`, `enabled` and `ready` are all true. An unavailable or shadow
publisher may keep its counts visible but cannot advertise a notice.
`ready` describes Schedule's ability to serve due work, not Voice readiness.

A `ScheduleNotice` contains positive `id` and `delivery` numbers,
`due_unix_ms` from 0 through 253402300799999 (the last millisecond of
9999-12-31 UTC), a `late` flag, and optional `late_by_ms`. The latter is an
unsigned millisecond count when lateness is currently known; its absence
does not mean zero. No text or instructions are carried on this topic.
Unknown additive fields are ignored; required fields, numeric types and
the checks above are enforced. `check()` validates structure, including
the existing `ClockStamp` identifier contract. It does not read a clock,
establish current boot/freshness, or deduplicate deliveries.

Schedule owns the persistent queue. It advertises the same delivery token
until an explicit durable socket acknowledgement, cancellation or snooze
changes that occurrence; another heartbeat does not mean another delivery.
The bus's one latest file is neither the durable queue nor permission to
speak. A consumer must validate current host boot, stamp, publisher identity
and ordering, refuse an expired or superseded offer, then retrieve the exact
`store_id`/`id`/`delivery` from Schedule's private socket before speech.
Only confirmed completion may be acknowledged. Voice still owns admission,
privacy, interruption and the final speaker check; First wires that path.
See [the bus contract](bus.md#optional-schedule-topic-third-2026-10-14).

## Optional speaker observation and private audio receipts (#1685)

`crates/msgs/src/speaker_state.rs` defines the optional bus type below.
`speaker_state_topics()` and `declaration_of()` find it; `first_topics()` is
unchanged. Actions publishes it only with exact `PAI_REQUESTED_AUDIO=on`.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `SpeakerState` | `speaker/state` | latest | 1 / 3 s | The mixer's owning Actions process reports host `stamp`, publisher `session_id`, monotonic `mute_generation`, optional `volume_raw` (0–100) and logical/observed `muted`; unavailable volume grants no output |
| `SpeakerVolume` | `speaker/volume` | latest | on change | The speaker's volume as everyone sees it: `volume` 0–100 of the lamp's allowed range, `muted` exactly at 0. pai-actions, the control's only writer, says it at start and after each change it makes for the voice, the app or a paired computer; pai-control's `volume.changed` is made from it ([control.md](control.md))

The bus envelope must identify `actions`, `pai_msgs/SpeakerState`, JSON and
Latest with a three-second expiry. The payload's publisher session, sequence
and monotonic timestamp must match the envelope; consumers also check host
boot, freshness and generation/sequence continuity. Actions advances the
generation before handling an explicit mute's mixer I/O. Later unmute does
not restore an old generation. Additive fields are tolerated as for other
bus messages; required fields and known values remain checked. This is an
observation, not permission to change volume or proof of physical silence.

`crates/msgs/src/requested_audio.rs` instead defines strict private socket
receipts: `RequestedAudioContext`, `RequestedAudioOffer`,
`RequestedAudioOperation` and `RequestedAudioLease`. They have no bus topic.
They reject unknown fields and unknown operation/phase/outcome enum values.
Voice supplies the context outside model arguments; Skills binds its offer
to checked asset bytes, definition generation and original monotonic
deadlines. See [requested audio](requested-audio.md) for all fields, the
500 ms lease, final output checks and bounded revocation semantics.

## Adding one

1. Write the structure in `crates/msgs/src/lib.rs` with `Serialize` and
   `Deserialize`: flat, no generics, each field's unit in its comment, and
   without `deny_unknown_fields`.
2. Give it `TYPE` (`pai_msgs/` and its name), `VERSION` 1, `TOPIC` and
   `declaration()`, and add it to the appropriate topic catalogue and
   `declaration_of()` lookup.
3. Test that it is written as the JSON intended, reads back, ignores an
   unknown field and refuses a missing one. Add its row to the test of
   declarations, to the table above and to the first topics in bus.md.

Changing one: an optional field can be added with nothing else. A new
required field, a new enumerated value, a changed unit or meaning is a new
`VERSION`, which the bus shows and does not check. Under a new name it is
another type, and a topic's declaration file has to be removed before the
topic can be published as that.

## Not shown

The original type tests run on a development Mac (x86_64): 15 of the types
and one that declares the seventeen topics on a real bus and sends six of
the types through it. The example in the crate's documentation is
compiled, not run. On lamp-4ace five of the types travel: the voice
publishes `Speech`, `VoiceState` and `RoomState`
(`crates/voice/src/bus_out.rs`), the eyes `Faces`
(`crates/eyes/src/bus_out.rs`), and the policy reads all four and
publishes `Decision` ([policy.md](policy.md)). The body publishes
`JointState` and its own `Diagnostic` (`crates/body/src/bus_out.rs`). The
actions program asks for a `Light` and the voice's ring worker says the
one it shows (`crates/voice/src/ring_light.rs`). The health program
publishes `Health`, `BoardState`, `BoardHeat` and the board's own `Diagnostic`
([health.md](health.md)). The ears publish `Audio` on `mic1/audio`
(`crates/ears/src/pcm.rs`) and the voice on `mic2/audio`, with `VoiceLink`
on `voice/link` (`crates/voice/src/bus_out.rs`). The eyes publish
`ImageRef` on `camera/image` whenever their bus is on, as it is on every
product lamp (`crates/eyes/src/camera_image.rs`, #9416).
`VoiceLink`'s seven reasons group the voice program's
fault categories and have not been agreed with its owner. Which way a face's
yaw is positive is written down and no detector has been held to it.

Eight additional Expression contract tests passed on Third's x86_64 Mac:
declarations and compatibility, required identities, clock/schedule bounds,
terminal states, finite offsets, normalized gaze, light settings and lease
expiry. Those initial host tests did not qualify hardware; First's later
legacy-contract integration is recorded in [Expression](expression.md).
The added resumable progress/sound contracts have no lamp qualification.
Their six new contract tests passed on the same development Mac, together
with all 44 message tests including the doctest and the 2,353-test dependent
gate. The source-copy run also passed all 44. Commands and skipped inherited
cases are in the [task 18 evidence](verification/expression-rest-host-20261014/results.json).

The Controls rows describe the source contract, not a measured deployment or a
test result. No Controls publisher/consumer integration, GPIO/I2C behavior or
physical stop/mute latency has been established by this documentation review.

## The tasks contract

Added by the second builder on 2026-10-15 (#732). The type lives in
`src/tasks.rs` and is re-exported at the crate root; `tasks_topics()` and
`declaration_of()` find its topic, and `first_topics()` is unchanged.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `TaskStatus` | `tasks/status` | latest | none / none | How each piece of work handed over is going ([tasks.md](tasks.md#progress-on-the-bus-serve---progress-732)): the store, the run of the tasks part that counted the changes (counts begin again at each run), and for each task its engine, `AgentState`, seconds at it, when last active, when read, how many times its progress line changed, whether it changed at this read, the share of it that is new, and the `Sign`s new in it and seen in it; and the tasks watched whose progress has not been read yet (`unread`, added 2026-10-15, left out when none); and the tasks let go because their agent settled, for two minutes after, with that state (`settled`, `TaskSettled`, added 2026-10-16 for Task news, #1021, left out when none). Never the agent's words |
| `TaskStep` | `tasks/step` | event | none / none | One step an agent took on a task handed over (#7267): the task's number (as `tasks/status` and `voice/decision` give it), its engine, the step's number from 1, or 0 for the task's prompt (#9211), when the engine wrote it (the prompt: when it was handed over), its `kind` (`call`, `reply`, `error`, or `prompt` for step 0 and only it; `VERSION` 2 since #9211), the tool called (at most 40 bytes), the start of its `args` (at most 120 bytes) and of its `result` (at most 120 bytes for a call or an error, 4,096 for a reply, the agent's answer, or a prompt, `TASK_STEP_MOST_ANSWER_BYTES`), each cut on a whole character (`cut_whole_chars`), `ok` when the transcript says, and `store_id`, the task's store (32 lowercase hex; absent from a pai-tasks before #9130, and a reader that routes a step privately takes one without it as no task's). On the bus `args` and `result` are always empty (`without_words()`, #9211): the words go only to pai-peek's words socket in monitor mode (`pai_ipc::monitor`, [peek.md](peek.md)). Its publisher, `pai-tasks`, reads steps while pai-peek is in monitor mode (`peek/monitor`) or with `PAI_TASKS_STEPS=on`, off unless set (#9211) ([tasks.md](tasks.md), "An agent's steps"). No skill may read it (`pai-skills` `NEVER_READ`). `tasks_topics()` lists it |
| `TaskEngines` | `tasks/engines` | latest | none / none | The lamp's own engines' health and readiness and the engine choice (#10724 step 1, [tasks.md](tasks.md#brain-data-on-the-bus-10724-steps-1-2)): `default`, the lamp's default agent as last read (absent until one is read), and for each engine with a direct session in `pai-tasks` (at most 8, `TASK_ENGINES_MOST`, each once) its `engine`, `ready`, and when not ready `why` (`EngineNotReady`: `not_ready`, `refused`, `lost`, `timed_out`, `busy`, `resetting`, `other`) and `since_unix_ms`. Published by `pai-tasks serve --progress` at start and on each change. Names from fixed lists and numbers only. No skill may read it (`pai-skills` `NEVER_READ`). `tasks_topics()` lists it |
| `BrainEvent` | `brain/events` | event | none / none | A task handed to a brain changed (#10724 step 2, [tasks.md](tasks.md#brain-data-on-the-bus-10724-steps-1-2)): `store_id`, `task`, `engine`, the store's `revision` at its change, its `hand_over` (`HandOver`: `prepared`, `queued`, `attempting`, `accepted`, `pending`, `not_sent`, `uncertain`, `cancelled`, `invalidated`) and its newest `result` kept (`TaskResult`: `observation`, the agent's `AgentState`, `answer_bytes`; absent when none). Published by `pai-tasks serve --progress` for every task at start and once each change; the voice reads its task news at once on each, its words on the tasks part's socket. Ids and numbers only. No skill may read it (`pai-skills` `NEVER_READ`). `tasks_topics()` lists it |
| `BrainTurn` | `brain/turn` | event | none / none | A turn handed to the brain (#10724 step 3): `engine` (`openclaw`, `hermes`, `codex`, `claude`, or `harness` for a Harness call), `agent` (the turn's agent id, 1..64 of `A-Za-z0-9-_`, absent where the hop names none), `hop` (`spoken`, `skill_task`, `make`, `harness_new`, `harness_reply`, `harness_close`), `outcome` (a code: `accepted`, `ok`, `exit` or Harness's call failure code), `bytes` of the words handed over (a Harness call: of its arguments), `ms` the hand-over took, `at_unix_ms`. Never the words. Published by `pai-tasks serve` from a bounded queue off the turn's path ([bus.md](bus.md)). No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `BrainReply` | `brain/reply` | event | none / none | A turn's end coming back (#10724 step 3): `engine`, `agent`, `hop` (the turn's, or `harness_show`, `harness_wait`), `outcome` (`answered`, `failed`, `aborted`, `stopped`, `lost` for a direct turn, as its engine told it; `ok`, `exit` or Harness's call failure code for a Harness read), `bytes` of the answer (a Harness read: of its output), `ms` from the hand-over (a Harness read: the call), `tools_done`, `at_unix_ms`. Never the answer. No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `BrainRun` | `brain/run` | event | none / none | A run's step as it goes (#10724 step 3): `engine`, `agent`, `hop` (the turn's, or `harness_watch`), `phase` (`queued`, `thinking`, `tool`, `writing`, `done`, `failed`, `aborted`, or the `harness watch` event), `tool` (the tool's name only, at most 40 bytes of `A-Za-z0-9_.:-`, left out when anything else), `running`, `tools_done`, `at_unix_ms`. Never a tool's arguments or result. No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `BrainCall` | `brain/calls` | event | none / none | A call between the lamp and its brain, said once answered (#10724 steps 4, 6): `kind` (`skill_call`, `skill_start`, `harness_ps`, `harness_machines`, `harness_login`, `harness_engines`), `caller` (a code by the caller's unit, `brain_caller()`: `openclaw`, `hermes`, `tasks`, `other`), `outcome` (a code's shape, 1..32 of `a-z0-9_`: `ok`, `refused`, `failed`, `timeout`, `exit`, `claimed`, `started`, `written`, or Harness's failure code), `bytes_in`, `bytes_out`, `ms`, `at_unix_ms`. Never a tool's name, arguments or result. Published by `pai-tasks serve` and `pai-skills` ([bus.md](bus.md)). No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `BrainCut` | `brain/cut` | event | none / none | An abort sent to a direct engine's run (#10724 step 5): `engine`, `agent` (the turn's id, absent when not a plain id), `reason` (`stop`, `cancel`, `stuck`, `switch`), `outcome` (`ok`, `failed`), `ms`, `at_unix_ms`. Published by `pai-tasks serve`. No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `TaskApproval` | `tasks/approvals` | event | none / none | An engine's exec approval prompt decided by pai-tasks' fence policy, said as decided (#10724 step 5): `engine` (`openclaw`, `hermes`), `decision` (`allow_once`, `deny`), `at_unix_ms`. Never the command. No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `ModelCall` | `cloud/model_calls` | event | none / none | A request pai-cloud's forwarder answered (#10724 step 5): `route` (`chat`, `responses`, `messages`, `count_tokens`, `gemini`, `models`, `search`, `other`), `status` (the HTTP status written, 0 for none), `bytes_in` (the body's), `ms`, `at_unix_ms`. Never a body, query, token or key. No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |
| `BrainConfig` | `brain/config` | latest | none / none | The brain's setup by its files (#10724 step 6): `engines` (each `engine` with `config`, `guidance` (absent where none is written), `skills`, `memory` (absent where none is kept), each a `BrainFile`: an absolute `path` of at most 160 bytes, `there`, `size` (a file's bytes, a folder's entries), `modified_unix_ms`), `store` (pai-tasks' `tasks.sqlite3`), `dropped` and `not_published` (brain copies lost). Never a file's content. Published by `pai-tasks serve` when it changed. No skill may read it (`pai-skills` `NEVER_READ`). `brain_mirror_topics()` lists it |

Published by `pai-tasks serve --progress` only: at start, after each
read, when a task joins or leaves the watch, and when one joins or leaves
`settled`, which at the end of its two minutes is published with nothing
else happening; its
publisher says once a second that it is alive. `check()` holds the store to
32 lowercase hexadecimal characters, the run to a positive number, at most
16 tasks listed once each in
order of their numbers, a positive task number, an engine of 1 to 32
lowercase letters, digits or underscores, times within years 1970 to 9999,
`new_share` from 0 to 1, signs listed once each in order with every new
sign also seen, and no `changed` without a change counted. `AgentState`
and `Sign` are enumerations: a value this version does not know refuses
the message. A state Harness adds later is written `unknown` by its
publisher, and a new sign is a new `VERSION`.

## The arrival contract

Added by the second builder on 2026-10-15 (#752), in `src/arrival.rs`;
`arrival_topics()` and `declaration_of()` find its topic, and
`first_topics()` is unchanged.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `VoiceArrival` | `voice/arrival` | event | none / none | A hello is due and held for the policy: published by the voice until #2825 removed its own hello, published by nobody now; the policy puts a skill's hello ask as one ([speaking-first.md](speaking-first.md#asking-the-policy-752)): the arrival's number, minutes away, seconds there, seconds of quiet, minutes since the last hello if any. No picture, no face, no identity |
| `TurnRecord` | `voice/turn_record` | event | none / none | One finished turn, without its words (#8726): its number, its time in whole minutes, heard to first sound in ms, its outcome (answered, stuck, refused, held, asked again, error, no answer, lost answer, cancelled), counts (cut-ins, tool calls, timeouts, errors, words heard and said; none where the voice does not count them), yes/no signals, each failed call as a case (call kind, outcome, HTTP status, fault category, ms waited, request number), a yes/no proof for a call that has one, the route and the build. Every string is a name from a fixed list; no field takes a word anyone said, a name or a speaker. Published by the voice for each finished turn, with `PAI_DOCTOR_TURNS=on` (off in every unit); read by pai-control, which tells it to a running app that holds `turns` ([apps.md](apps.md)). Version 2 (#8830) adds, for the lamp's recorder only (never in `turns.finished`): the epoch and sequence (the record's key; 0 and 0 in a v1 record, which then has no identity), admitted or not, the input's origin, a software terminal (completed, completed with gaps, completed local, provider failed, no audio, cancelled by the person, by privacy, by a deadline, by a fault, other, unknown), the provider's and the lamp's own first writes and the provider's audio as yes/no/unknown, settled and the provider's request complete, the playback gaps, the build id (12 lowercase hex), the clock's trust at the finish, the cases and proofs the cap left out, and whether the three yes/no signals were worked out (not yet) |
| `TurnAccounting` | `voice/turn_accounting` | latest | none / none | The voice's account of its turn records since its epoch (#8830): turns admitted, finalized, finalized with no admission, open now (a gauge), evicted by the open-turn cap, finished after eviction; records told, refused, failed on the bus, lost at the queue, pending (a gauge), the last record's sequence; cases and proofs left out; saturated. Counters never go down inside an epoch; a new epoch is a reset. While not saturated, admitted is finalized plus evicted plus open, and every record is told, refused, lost or pending. Sent every ten minutes while the voice runs, idle or not, and once when it stops in order (`clean_stop`, which never says nothing was lost: open turns stay open and records not told stay pending). Its own topic, so no app is told it as a turn. Published by the voice with `PAI_DOCTOR_TURNS=on` (off in every unit); read by the lamp's recorder (#8830) |

Published by nobody since #2825 (by the voice with `PAI_HELLO_ASKS_POLICY=on` until its own hello was removed); the policy still puts a skill's hello ask as one. `check()`
asks only for a positive number. `Decision` has the optional `arrival` the
policy's `hello` decision names it by; it is left out of every other
decision, so their bytes are as they were (a test).

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `AddonProposal` | `addon/proposal` | event | none / none | A partner's add-on suggests what the lamp might do ([addons.md](addons.md)): the proposal's number (`pai-skills`' monotonic clock in µs), the add-on's name and version as `pai-skills` loaded them, the act (`say`, `light`, `move`, `mood`, `note`), why (a fixed list), how sure (0 to 1), how long it holds (1 to 30 s), and the one part its act names: a light, a gesture, a mood nudge (±0.1 at most, 10 min at most), or a note of at most 300 bytes from the add-on's folder. Written by `pai-skills` alone, with `PAI_ADDONS=on`. Never an order |
| `AddonDecision` | `addon/decision` | event | none / none | The add-ons' judge on one proposal ([addons.md](addons.md), #2530): the proposal's number, the add-on, its act, `kept` or `dropped`, `by` `rule` (or `jev` for a say, later), and why in at most 200 bytes. No words of the proposal's note |
| `AddonAsk` | `addon/ask` | event | none / none | An add-on's say past the judge's rules, put to the policy (#2530 part 2, [addons.md](addons.md)): the proposal's number, the add-on, its `why` and how `sure` it said it was. No words: the note stays with the judge. Answered by a `Decision` with `about` `addon` naming the proposal. Only `pai-addons` writes it |
| `MoodNudge` | `mood/nudge` | event | none / none | A kept add-on's mood for `pai-mood` (#2530): a clock stamp, the add-on, energy within ±0.1, warmth from 0 to 0.1, and `until_us` at most 10 minutes after the stamp. Only `pai-addons` writes it |
| `Goals` | `goals/state` | latest | none / none | The person's goals, kept and published by the policy with `--gate-by-rule` (the core loop, #9152, [policy.md](policy.md)): the quiet hours and focus windows (minutes after local midnight; one ending before it begins runs past midnight), the nudge budget an hour and a day (1 and 6 unless changed), who set them last (`person`, `app`, `agent` or `default`) and when. Times and counts only. With `--gate-by-rule` the moment question obeys them. |
| `GoalSet` | `goals/set` | event | none / none | A change to the goals asked of the policy (#9152): `set` or `clear` of `quiet_hours`, `focus` (a window; clearing without one clears all) or `nudge_budget` (`per_hour` and `per_day`, the day's at least the hour's), and who asks (`person`, `app` or `agent`). One that fails its check is refused and the goals stay. |
| `SkillAsk` | `skills/ask` | event | none / none | A skill asks the policy whether the lamp may do something it would start itself (#939, [policy.md](policy.md)): the ask's number (the asker's monotonic clock in µs, positive), the skill's name, the act (`hello`, `news`, `reminder` (added 2026-10-16), `unprompted`), the person if known, and for a hello its minutes away and seconds there. No words, no picture, no face |

`check()` asks for a positive number, a skill's name (1 to 64 lowercase
letters, digits, hyphens), a known act, a person as `p-` and 16 hex digits
if given, and a hello's minutes and seconds. `Decision` has the optional
`ask` the policy's answer names it by, left out of every other decision.
Added by the second builder on 2026-10-16 (#939), in `src/skill_ask.rs`;
`skill_ask_topics()` and `declaration_of()` find its topic.

## The ears' contracts

The ears' types live in `src/ears.rs` and are re-exported at the crate root
([ears.md](ears.md)). Like the controls', they do not change the original
topic catalogue. Neither carries any sound.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `RoomSound` | `ears/level` | latest | 100 ms / none | The room microphone's last 100 ms in dBFS, the room's quiet (none for the first two seconds), whether the lamp's own voice is in it |
| `SuddenSound` | `ears/sudden` | event | none / none | A sound that rose suddenly out of the quiet: its loudest 20 ms, the quiet, how long it stayed loud in 300 ms, whether that was short, how long ago it began |
| `SoundClasses` | `ears/classes` | latest | 500 ms / 1,500 ms | Unavailable with no scores, or multi-label speech/music/laughter scores with original window times, completion, capture epoch, model id and own-voice evidence; Ears publishes it only with `PAI_PRIVACY_CONTROLS=on`, or `no-slide` with the person's stored yes (#1669, sound-events.md); with `PAI_EARS_BODY_SOUNDS=on` the scores also carry `cough`, `throat_clear`, `sneeze`, `sniff` and `wheeze` (#7685; left out of the message when 0, so off it is byte for byte as before) |
| `BodySound` | `ears/body` | event | none / none | Reserved. No product publisher. |
| `LampDid` | `robot/did` | event | none / none | One outward action the lamp took, with its reason: who decided (the part and the skill or rule), what (spoke, moved, lit, started a task), a short fact in plain words as the reason (at most 120 characters; what the lamp measured or decided, never a word a person said), when and how it went (done, refused, cut); local, no action history kept by the voice (#7757) |
| `AppTriggers` | `apps/triggers` | latest | 10 s / 30 s | The spoken triggers of the apps running now (each manifest's `triggers`, at most 8 an app); written by pai-control, read by the voice; local, no audio (#7415 piece 6, [apps.md](apps.md)) |
| `AppTrigger` | `apps/trigger` | event | none / none | The voice holds a final line that says an app's trigger: the request (`turn`), the `app`, its `trigger`, the words heard and the time; the voice to pai-control, once per line (#7415 piece 6) |
| `AppTook` | `apps/took` | event | none / none | The app took that line (`turn`, `app`): the voice ends the request in code and says nothing; pai-control to the voice (#7415 piece 6) |
| `AppTools` | `apps/tools` | latest | 5 s / 30 s | The tools of the apps running now, each with a session open: the app's name, title, session start and its checked tools (at most 8, the Store's checks: name, plain-words description, schema subset, `outside`); written by pai-control, read by the voice; local, no audio (#8406) |
| `AppCall` | `apps/call` | event | none / none | A tool call the model made, as checked by the voice: the voice's own `call` id (`app-<boot>-<request>-<n>`, never reused), the `app`, the tool's `name` and its checked `args` (an object of at most 2,048 bytes); the voice to pai-control, once per call; no transcript, no name (#8406) |
| `AppCalled` | `apps/called` | event | none / none | A call's answer: its `call` and `app`, and exactly one of the app's `result` (an object of at most 2,048 bytes) and an `error` line (the app's own, or the lamp's word: timeout, too_long, busy, private, stopped, unknown tool, not running); pai-control to the voice, once per call (#8406) |
| `AppRemember` | `apps/remember` | event | none / none | An installed app's fact for the lamp's known person, checked and tidied at the door (`ask`, `app`, `name`, `text`, `at_unix_ms`); pai-control to the voice, which keeps it with memory's `remember_app_fact` (`pai_msgs::app_fact`, #7415 C166, [apps.md](apps.md)) |
| `AppRemembered` | `apps/remembered` | event | none / none | How an `AppRemember` went (`ask`, `app`, `outcome`: `kept` or one code); the voice to pai-control, which answers the app |
| `AppContext` | `apps/context` | event | none / none | An installed app's live context line, checked and tidied at the door (`app`, `name`, `line` at most 120 characters, `for_ms` 1 to 600000); a clear is `line` `""`, `name` `""`, `for_ms` 0, sent too when the app's last connection closes; pai-control to the voice, which holds it in RAM only (`app_context::set` / `clear`, #7415, [apps.md](apps.md)) |
| `AppHelps` | `apps/help` | latest | 10 s / 30 s | The help of every installed app with one, started or not (each manifest's `help`, by language key, `en` always there, at most 8 languages of at most 300 bytes, tidied to one line: no double quotes, markup or links; an app whose help holds a backslash, zero-width or bidi character is left out; at most 32 apps and 48,000 bytes); written by pai-control every 5 s, read by the voice for `app_help`; local, no audio (#7415, [apps.md](apps.md)) |
| `InstalledApps` | `apps/installed` | latest | 10 s / 30 s | Every installed app, started or not: its manifest name, its title tidied (1 to 40 characters) and, when its English `help` passes the Store's rules, a one-line summary of what it does (`app_installed::summary_of`: the help tidied, its first sentence, at most 120 characters cut at a word); at most 32 apps; written by pai-control every 5 s, local, no audio |
| `AppSaid` | `apps/said` | event | none / none | An installed app's exact `say` that played whole (`app`, `name` as `app_fact::said_name`, `words` tidied and cut at a word to at most 200 characters, `app_fact::said_words`); the voice's coordinator, where it played, to its second-route worker, which keeps it in RAM for 2 min under its own privacy reading and tells it as a quoted note on the owner's turn (`app_context::played` / `heard`, `PAI_APP_MEMORY` only, #8422). A say cut short is never sent |

`STAYS_ON_THE_LAMP` names the topics whose messages never leave the lamp:
`ears/body`, a person's body sounds (#7685), `robot/did`, what the lamp
did and why (#7757), `humans/seems`, how the near face seems (#1671: a
mood is read on the lamp and never sent out), and `humans/doing_now`, what
the person at the desk is doing as the lamp's eyes read it (#10529). A part that carries the bus off
the lamp, the developer kit's bridge to laptops (`sdk/bridge`), never lists or
forwards one, whether or not it is switched on, and no client publishes on
one. `FIELDS_STAY_ON_THE_LAMP` names the fields that stay though their topic
leaves: `mood/state`'s `felt`, which a face read can start; such a part sends
each message as `leaving_the_lamp` makes it, without them (a message that is
not a JSON object goes as `{}`). A skill sees `felt` only with the
face-expressions yes (`MoodState::for_skills`, beside `Faces::for_skills`).
`humans/doing_now` has its own guard, as `robot/did` has
(`crates/msgs/tests/doing_now_stays_home.rs`): only the crates it names (msgs,
eyes, skills' never-read list, voice-eval's count of left-out topics and the
update's pinned unit) and the reference's generator may name the topic or its
type.

Levels are dBFS from -120 (digital silence) to 0; `check()` refuses
anything else, and a peak under its quiet.

## Whether it was said to the lamp

`Addressed` lives in `src/attention.rs` and is re-exported at the crate
root ([attention.md](attention.md), "Said to the lamp from close to it").
The voice publishes it with `PAI_ADDRESSED=on`. It carries no sound, no
words and no picture, and no voice print: only how alike two prints are.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `Addressed` | `attention/addressed` | event | none / none | One request: its session and number, when its sound began and ended (the lamp's monotonic clock), the room microphone's highest rise over the quiet and whether that is near, how many looks of the eyes, the tallest face turned to the lamp, the share of looks with a close face turned to it and whether that is facing, the name's best score, whether it was said to the lamp from close to it, and, with the same-voice check in a conversation, `like_asker`: how alike its voice is to the conversation's asker's, a cosine from -1 to 1 (#4306) |

`like_asker` was added as an optional field: left out when there is
none and read as none from an older voice's message, so the type's
version stays 1, as for the other optional fields added to messages.

`check()` refuses an end before the beginning, a rise outside ±120 dB, a
face height, share or score outside 0 to 1, a `like_asker` that is not a
number from -1 to 1, a face height without looks
or looks without one, a share of fewer than two looks, `near` or
`facing_close` said with no reading under it, and an `addressed` that is
not exactly near and facing. A sign the ears or
the eyes said nothing fresh about is `null`.

The Schedule contract tests establish message shape and declaration rules
only. They do not establish durable delivery, Voice integration, clock
accuracy, acoustic completion or reminder latency on a lamp.

The touch contract tests likewise establish shape, sampled recognition and
receiver fences. They do not establish real electrode/head calibration,
physical contact latency, capture closure or applied Sleep/Wake/Stop on a lamp.

## The skills contract

Added by the seventh builder on 2026-10-16 (#938). The type lives in
`src/skills.rs` and is re-exported at the crate root; `skills_topics()` and
`declaration_of()` find its topic, and `first_topics()` is unchanged.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `SkillEvent` | `skills/events` | event | none / none | One stage of a run of a physical skill ([skills.md](skills.md)): the skill's name, the `SkillStage` (`triggered`, `asked`, `answered`, `done`), why in words, and, with `answered` only, whether the Policy `allowed` it |
| `SkillHolds` | `skills/holds` | latest | none / none | `pai-skills`' long held triggers and the nudges' limits kept across a short restart (#10709): its own record `{"version", "boot", "written_us", "holds", "limits"}`, or `"unknown": true` with no holds when it can't be kept (over `PAYLOAD_MOST`, 59,000 bytes, or not published). Read by `pai-skills` at its start on the same boot and by the voice's `skill_about` |
| `SkillTools` | `skills/tools` | latest | none / none | Where `pai-skills` keeps the skills' tool catalog (#10709): `file`, the absolute path of its `tools.json`, never the file. Said once at its start with `--tools-dir`. The voice reads the skills' tools there when it is in its skills folder |
| `SkillTask` | `skills/tasks` | event | none / none | A skill's `do.task` run and its answer at its gate (#7873): the skill's name and a `SkillTaskStage`. `pai-tasks` (with `serve --progress`) says `started` with the run's id (`task-<ms>-<pid>-<n>`, as its journal names it) and the engine it began on, then `ran` or `failed`; `pai-skills` says `held` with the gate's own reason (`not alone`, `a voice heard`, `private`), then `told` or `dropped`. `run` only with `started`/`ran`/`failed`, `engine` only with `started`, `gate` only with `held`. Never a word of the task's, the agent's or the answer's: a skill's run is no task in the store, so `tasks/status` never lists it |

Published by `pai-skills` only. `check()` holds the name to 1 to 64
lowercase letters, digits and hyphens, `why` to 2,000 bytes, and `allowed`
to `answered`. `SkillStage` is an enumeration: a stage this version does
not know refuses the message.

## The texting contract

Added by the Fourth on 2026-10-19 (#1673). The types live in `src/chat.rs`
and are re-exported at the crate root; `chat_topics()` and
`declaration_of()` find their topics, and `first_topics()` is unchanged.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `ChatIn` | `chat/in` | event | none / 60 s | A text the person sent from the Autonomous app ([messages.md](messages.md)): the `run_id` `pai-cloud` acked it with, the app's `session_id` if it gave one, the text, and `speak` (say the reply aloud too; off unless asked) |
| `ChatOut` | `chat/out` | event | none / none | A piece of the lamp's answer: the `run_id` it answers (none only for task news), the `session_id`, the `ChatPart` (`delta`, `final`, `error`, `task_news`) and its text |
| `MessageOut` | `messages/out` | event | none / 10 min | A short text the lamp sends unasked, for the person's phone: `from` (`skill:<name>`) and `text`, one line of at most 280 bytes; guard mode's news ([messages.md](messages.md), "Unasked texts"). Published by `pai-skills`; `pai-cloud` subscribes and sends it to the person's phone ([messages.md](messages.md), "Unasked texts") |

Published by `pai-cloud` (`chat/in`) and the voice (`chat/out`). `check()`
holds a run or session name to 1 to 64 letters, digits, `-`, `_`, `.` or
`:`, and a text to 16,000 bytes; a `ChatIn` has words in it, and a `ChatOut`
carries a run unless it is task news, which never does. Photos and files
are not carried yet: a bus message is at most 60,000 bytes. A `ChatIn`
lasts `CHAT_ANSWER_WITHIN` (60 s), the minute `pai-cloud` waits for its
answer before it ends the run, so one still queued after that is passed
over, never answered (the reviewer on #1713).

## The devices contract (#7470)

The owner's desk and Hydrate bottles, reached through the cloud
(`PAI_DEVICES=on`, off unless set). The types live in `src/devices.rs`;
`devices_topics()` and `declaration_of()` find their topics.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `DevicesAsk` | `devices/ask` | event | none / 10 s | One question or command by its `req_id`: `list`, `state` of a `device_id`, or a `command` to a desk, `goto_height` (60 to 132 cm) or `stop`. Published by the voice; `pai-cloud` sends it up as `devices.list.get`, `devices.state.get` or `devices.command` |
| `DevicesAnswer` | `devices/answer` | event | none / 30 s | The cloud's reply under the same `req_id`: `list` (the owner's devices), `state` (`height_cm`, `online`, `today_ml`, `sips_today`, `goal_ml`, each only when the cloud has it), `command` (`ok`, `refused` or `error`, and its reason for the journal), or `none` with why the lamp has no answer (`timeout`, `away`, `unlisted`, `busy`, `cancelled`). Published by `pai-cloud` |
| `DevicesEvent` | `devices/event` | event | none / 60 s | A device's own news from the cloud (`hydrate.sip`, `desk.height`): `device_id`, `device_type` (`desk` or `hydrate`), `event`, `at` and a small `data`. Published by `pai-cloud` |

`pai-cloud` takes an ask only from the publisher `voice`, sends a desk
command only to a desk and a state only for a device the cloud's last list
gave it, and answers any other `unlisted` without sending. At most 8 asks wait
and 20 are taken a minute (`busy`); a `stop` skips both, goes first, and
cancels every command still waiting. An ask is sent once, never again after a
reconnect: with the broker away it is answered `away`. `ok` to a command means
it was handed to the desk, not that the desk moved: read `state` after.

## The attachments contract (#7659)

A photo or a text the owner sent from the app (`PAI_ATTACHMENTS=on`, off
unless set). The type lives in `src/attachments.rs`; `attachments_topics()`
and `declaration_of()` find its topic.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `AttachRef` | `attachments/arrived` | event | none / 120 s | Where an attachment from the app is, never its bytes: `path` (`/run/pai-attachments/<id>` on a lamp), `id` (16 lowercase hex, its SHA-256's start), `kind` (`photo` or `text`), `mime` (`image/jpeg`; `text/plain` or `text/markdown`), `bytes` (at most 184 KiB for a photo, 64 KiB for a text) and `sent_at` (Unix ms, 0 if unsaid). Published by `pai-cloud` ([cloud.md](cloud.md), "A photo or a text from the app"); the second route's worker takes it only from `cloud` and only in that folder ([second-voice.md](second-voice.md), "A photo from the app") |

`check()` holds the id to 16 lowercase hex, the path to an absolute one
ending in the id, the mime to the kind's, and the size to 1 byte up to the
kind's bound. The 120 s is the window the owner's next line carries it in.

## The reports contract

Added by Jarvis on 2026-10-19 (#1683). The types live in `src/reports.rs`
and are re-exported at the crate root; `reports_topics()` and
`declaration_of()` find their topics, and `first_topics()` is unchanged.

| Type | Topic | Kind | Period / lifespan | Meaning |
|---|---|---|---|---|
| `ReportsRequest` | `reports/request` | event | none / none | A part asks for health and crash reports to stop: `share`, and `held` (left out when false) when the line's answer was held. `pai-cloud` takes only `false` from the bus, which anything on the lamp can write ([cloud.md](cloud.md), "Health and crash reports") |
| `AccountState` | `account/state` | latest | 5 s / 15 s | Whether this lamp's login is no longer accepted (`signed_out`) and how long that has lasted (`for_s`), said by `pai-cloud` with `PAI_SERVICES=on` and read by the voice to remove the owner's kept voice print on sign-out ([cloud.md](cloud.md), "Signed out"). Past its lifespan or absent means signed in |
| `PeekMonitor` | `peek/monitor` | latest | 5 s / 15 s | Whether pai-peek runs in monitor mode (`on`), said by pai-peek every 5 s while it runs (on once its words socket listens; off at start in any other mode and when it stops), read by the voice and pai-tasks before each hand-over of a turn's words to pai-peek's own socket, and by pai-tasks for whether it reads its tasks' steps ([peek.md](peek.md), "Words in monitor mode"). Only the mode is on the bus, never a word. Past its lifespan or absent means off. A flag file beside the words socket until 12 Dec (#10152) |
| `EyesNear` | `eyes/near` | latest | 600 ms / 1.5 s | The near face's height as a share of the picture's (`size`, 0 to 1), said by the eyes after each look that finds a face, with no picture, place or identity; read by the voice (someone at the lamp, `speak_up`) and pai-body's first stand ([speaking-first.md](speaking-first.md)). Past its lifespan or absent means nobody seen. A file in the eyes' runtime folder until 12 Dec (#10152) |
| `EyesLight` | `eyes/light` | latest | 1 s / 3 s | How light the camera's picture is: the mean luma (`luma`, BT.601, 0 to 255) of the picture each look is made from, said by the eyes at the first look after the camera opens, then once a second and at once when it moves by a fifth or more (at least 3 levels), with no picture, place or person. In office light the camera holds it near 120; after a look that found no face in a picture under 70, the eyes make the next from it lifted ([eyes.md](eyes.md), "A dark picture"). Past its lifespan or absent means no light known: the camera shut or the eyes not looking |
| `Bodies` | `humans/bodies/tracked` | latest | none (with each look while someone may be there) / 1 s | The body in view (`crates/msgs/src/bodies.rs`): `stamp`, the frame's capture time as its `camera/image` says it (wall-clock seconds), so a reader pairs a body with that frame; `bodies`, none or one (MoveNet SinglePose): its `score` (the points' mean, at least 0.2, `Bodies::LEAST_SCORE`) and `keypoints`, COCO's 17 in order (`Bodies::KEYPOINTS`: nose, eyes, ears, shoulders, elbows, wrists, hips, knees, ankles), each `x` and `y` a share of the whole frame from its left and top, 0 to 1, and a `score`; and `model`, the model's id. Never a picture, never who. Said by the eyes, MoveNet on the NPU (pai-npu's `pose`, asked on their faces socket with the 192 by 192 input they fit from each look's own picture), with each look (2 to 4 a second, at most once each 100 ms) while their `room/presence` says someone, or while a sure body (both shoulders seen and apart) said within 20 s holds it, for up to 10 minutes after the last face or voice (`bodies::HOLD`, `bodies::MOST_HELD`), through `pose`'s own heat budget; nothing otherwise ([eyes.md](eyes.md), "The body in view"). `bodies_topics()` lists it |
| `Energy` | `character/energy` | latest | 5 s / none | How lively the lamp moves, 1 (as it always moved) to 5 (`level`), and whether the owner picked it or it was worked out from the character words (`chosen`), said by `pai-cloud` from `/etc/pai/setup/energy` whatever switch is set, for the body ([chosen-voice.md](chosen-voice.md), "Energy", #6893). A setting, not a reading: no lifespan, a reader keeps the last it heard; none heard is level 1 |
| `ReportsState` | `reports/state` | latest | 5 s / 15 s | Whether reports are being sent (`share`: the switch on and the person's choice, on unless they kept a no), how many wait (`queued`), and how the newest choice was made: `by` (`voice`, `app`, `setup` or null), `held`, and `at_s` (wall seconds) |
| `VoiceTurnTime` | `voice/turn_time` | event | none / none | One answer's wait, end of speech decided to its first audio, in whole milliseconds (`after_ms`), for the report counters' `voice_turn_ms` ([cloud.md](cloud.md), "Report counters") |

Published by the voice's `reports_stop` (`reports/request`) and
`pai-cloud` (`reports/state`), only with `PAI_REPORTS=on`; the voice's
`reports_state` reads `reports/state`.
`pai-voice` starts without a `voice/turn_time` publisher. Tests create
one with `TurnTimeOut::on`. The reader in `pai-cloud` is `cloud_turn_times`.
Counting requires consent and is disabled in the shipped build (#6256 F8).

## The owner's place (not a topic)

`pai_msgs::owner_place` (#4333, [owner-place.md](owner-place.md)) is no
message on the bus: it is the one copy of the owner's place's rules, read by
`pai-cloud`, by `pai-setup change` and by the voice. `Place` is
`{name, lat, lon, set_at}`: `name` an area name (the neighbourhood, district
or city as the phone's geocoder gives it, which the app builds from
sub-locality and locality), never a street address, checked only for 1 to 64
characters on one line, digits allowed ("District 1"); `lat`/`lon` already
rounded to 2 decimals by the app. `fit` checks the app's `data` and rounds it
(`rounded`: latitude to 0.01°, longitude to a step at least 1 km wide at the
cell's edge nearest the pole); `read` reads `/etc/pai/person/place` and
rounds again; `utc_time` keeps `set_at` as ISO 8601 UTC to the second.

## The chosen voice and character (not a topic)

`pai_msgs::chosen_voice` (#5394, [chosen-voice.md](chosen-voice.md)) is no
message on the bus either: the one copy of the rules for the owner's chosen
voice and character words, read by `pai-cloud`, by `pai-setup change` and
by the voice. `ELEVENLABS_VOICES` is the lamp's voice table (moved here from
the voice's `net::tts`), `fit_voice` takes a name of it or `""`,
`fit_character` takes plain text on one line of at most 200 characters or
`""`, and `told` is the sentence the model is given for the words.

## Required-face local contract (#8971, not a bus topic)

`pai_msgs::required_face` owns the one shared wire/proof implementation.
Voice's `onboarding::required_face::proof` re-exports it, preserving that
controller import path. It depends on `pai-turn-owner::BootId`; it adds no
bus topic, socket, clock, entropy source or storage. The actual Eyes runtime
uses the existing `--who-socket` only with `PAI_ONBOARDING_WALK_V2=on`.
See [the trial and its limits](eyes.md#required-face-setup-trial-8971).

Each request/reply is one JSON line inside `required_face_v1`. Request
`operation` and reply `result` tags use snake case. Decoders reject unknown
fields, unknown enum values, trailing data and oversized bodies before
deserialization: at most 2,048 request bytes and 16,384 reply bytes,
excluding the terminal newline. Names are bounded to 160 UTF-8 bytes and
40 characters, must already be trimmed and contain no controls. Stable
person IDs retain the existing bounded shape, at most 32 bytes. For example,
a read-only request is
`{"required_face_v1":{"operation":"state"}}`.

The Linux caller is kernel-qualified as UID 0 in `pai-voice.service`.
Caller-supplied fields do not authenticate a service. Malformed or disabled
v2 traffic cannot fall back to legacy remembering. In v2, legacy ingress
allows only Who/List/ListWaiting; legacy Forget and all other mutations are
refused. The actual caller keeps
at most four pending RPCs, and the one Eyes writer has eight queued work
slots; full queues return typed unavailability.

| Request | Fields and meaning |
|---|---|
| `state` | No fields; read Eyes' durably current authority |
| `reserve` | `attempt`, `authority`, `recipe`, `target`; an exact idempotent reservation, not capture or a completed face save |
| `begin` | `binding`; enter that reserved attempt only after its whole notice acknowledgement and actual camera permission |
| `query` | `binding`; ask about precisely that attempt, including recovery after an unknown transport outcome |
| `cancel` | `binding`; fence capture/queued work, then reconcile with the authoritative writer; an already committed receipt wins |
| `release` | `binding`, `receipt` (the exact durable `receipt_id`, a `BootId`); release a completed reservation without changing its identity, bank or retained proof |
| `cue_finished` | `ticket`, `playback`; acknowledge the exact whole actual playback for an Eyes-issued cue |
| `forget` | `person`, `authority`; invalidate capture before the writer's scoped durable erasure |
| `inspect_target` | fresh `query` (`BootId`), nonzero 32-byte `target`; read the complete durable identity inventory without capture |

`Attempt` is `{boot, number}`, with a nonzero number and validated `BootId`.
`Authority` is `{privacy_epoch, reset_generation}`, owned and persisted by
Eyes, not inferred from a transient microphone hold. `Target` is either
`{"kind":"existing","person":...}` or
`{"kind":"new","display_name":...}`; the latter accepts `null` for a
declined name. Eyes allocates a new stable ID. Voice must not invent an ID
or a placeholder human name.

`Binding` carries the exact `attempt`, `authority`, opaque 32-byte `target`,
`gallery_revision`, `identity_revision`, `recipe` (currently `1`) and
`verification_bank`. Eyes alone selects that bank field on Reserve: `null`
means a new identity's first setup bank; a nonzero 32-byte digest means explicit
verification against the existing immutable bank. Supplying a bank field on
the Reserve request is rejected. Existing-bank verification preserves the
identity revision, including `0` for an imported identity's original 1–5 v1
prints. A new identity's first enrollment advances its revision exactly once.
The gallery revision advances exactly once for either completed attempt.
Checked revisions and exact target/request equality prevent a
retry from silently becoming a different enrollment. An older authority or
a conflicting target is not a new permission.

Corrected Voice requires an Existing reservation to match the requested target
and carry a bank. An older Eyes reply with `verification_bank: null` is refused
before checkpointing or capture; its exact ticket is retained for cancellation,
with uncertainty still held until acknowledgement. Older Voice rejects a
nonzero bank at identity revision `0`. Completing imported setup requires both
corrected parts; there is no fallback to unbound enrollment. Eyes also refuses
unsafe previously overwritten imported sidecars without automatic migration.

`CueTicket` is `{binding, cue, sequence}`. The only cues are `notice` (`1`),
`closer` (`2`) and `turn` (`3`). Turn is the single approved combined
left/right sentence; there are no independent left, right, look-away or
look-back playback tickets. `WholePlayback` carries
`{voice_boot, turn, revision, finished_us}` for the trusted player's actual
whole completion, not generated text or queued audio. The nonzero turn,
revision and finish time correlate the event; they are not authentication.
Eyes echoes the exact ticket and playback in `cue_accepted`. Exact retries
are idempotent; a reused token, wrong binding, future or out-of-order finish
is rejected. Captures must be newer than the applicable playback.

Replies are `authority`, `state_unavailable`, `reserved`, `progress`,
`verified`, `absent`, `cancelled`, `released`, `unavailable`, `conflict`, `cue_needed`,
`cue_accepted`, `forgotten`, `forget_unavailable`, `target_state` or
`target_unavailable`, with the fields in the
shared Rust types. Unavailability uses fixed reasons: `disabled`,
`unsupported`, `authority`, `quality`, `confirmation`, `classification`,
`camera`, `gallery`, `storage` or `busy`. A timeout is never `absent`.
After accepted notice and before `Begin`, `absent` means capture has not
started for that exact reserved binding; it does not allocate another
attempt.

`target_state` echoes the exact `query` and `target`, and carries the current
`authority`, gallery `revision` and `present` boolean. Zero is a valid revision;
it does not mean absence. This is an exclusive-writer read after canonical and
sidecar checks, with no uncertain write or pending erasure. Presence includes
live identities, pending reservations and retained receipts, even after a
reservation is released. Only `present: false` from that complete inventory
can support local checkpoint reconciliation. `target_unavailable` echoes the
query with a fixed refusal reason. A timeout, old peer, missing name, absent
reservation or changed authority never substitutes for this result. Voice must
authenticate the connected Eyes UID and service and bind the response to its
unchanged local setup state; the query token is correlation, not authentication.
This read uses the existing private typed endpoint and bounded writer queue,
works with the camera closed and adds no public topic or model tool.

Voice retains `forgotten` as a typed private erasure effect outside the model
answer. Its setup mailbox also binds the original walk ID, cancellation
generation and expected face receipt. The runner compares the erased person's
`PersonId::target_digest()` with the saved receipt target before clearing setup.
Unbound legacy forget packets cannot reset the required-face walk.
For an imported identity, `forgotten` acknowledges erasure of its sidecar data,
including descriptors, metadata, receipts, reservation and scoped crash copies.
Imported erasure retains an aggregate count (at most 20) bound to the original
source hash, with no per-person suppression ID. The count must match the missing
imported rows; survivors must match the pinned source, and no new identity or
reservation may reuse any original-source ID. Older strict readers refuse the
nonzero count field; corrected readers refuse old per-person tombstone files
without automatic migration.
The v1 file, source hash, opaque root additive metadata and external backups
remain unchanged by this product operation. Under the
[owner-confirmed trial policy](https://github.com/autonomous-ai/physical-ai/pull/9013#issuecomment-7267794462),
the operator must inspect active state, additive metadata and every retained
copy and erase the participant's identifying records and templates. Keep only
aggregates and a non-identifying erasure record. Source changes require a
reviewed replacement baseline; restoring pre-erasure state is prohibited.

`released` echoes the exact `binding` and `receipt`. Only a retained completed
receipt at the current authority can produce it. Exact replay is idempotent;
it does not rebind a stale receipt after startup or remove prior evidence.
The release permits a new explicit Existing attempt, never a shortcut past
verification. A transport loss requires replay/reconciliation of that same
release, not an assumed rollback or a new ID.

`progress` contains `binding`, `phase`, `anchors` and `verified` counts.
Phases are `admission_pending`, `collecting`, `awaiting_look_back`,
`verifying` and `commit_pending`. `admission_pending` has zero counts and
is not input readiness; the first admitted capture is separately observed.
Progress and a staged proof are not durable success.

`verified` contains a `Receipt`: the exact binding, `receipt_id`, exact
successor gallery revision, the identity revision required by its bound mode,
`durably_committed` and `proof`.
`Proof` binds one camera boot/epoch and anchor-set digest to 8–10 ordered
anchor metadata records, a fresh look-away/back pair and exactly three
verification records. Each capture is its original `{sequence, at_us}`.
The wire contains metadata/scores, never the 128-value print vectors or
frames. Anchor metadata covers all three yaw bins and both distances;
coverage is not a six-cell cross-product. Prints are at least 500,000 µs
apart. Each verification must independently meet cosine `>= 0.50` and
margin `>= 0.15` against the best other identity, when one exists. For every
Existing attempt, including first setup of a v1 import, the score comes from
the bound immutable bank; `anchor_set` names the new
coverage evidence, which remains separate and cannot replace that bank.

The proof enums retain their exact Rust/JSON names, including the `Gate`
values `TrialCueFitAlone`, `ConfirmedFitAlone`, `Unavailable` and `Rejected`.
The trial gate is distinct from a confirmed-person verdict. Unknown or
rejected input never becomes acceptance. `validate_proof` checks a staged
proof only; `validate` additionally requires the exact durable receipt and
bound revision rules. Only the authoritative writer may issue `verified`.
Same-authority storage recovery preserves the original staged proof and
receipt ID; uncertain authority transitions cannot republish an assumed
old pair.

`KnownObservation` is a separate local file record, wrapped as
`{"required_face_known_v2":...}` at `<known-file>-required-face-v2`.
It contains `person`, optional `display_name`, actual kernel `clock_id`,
`camera_boot`, `camera_epoch` and original `capture`. A file write or held
observation must not renew capture time. Eyes additionally fences its local
projection by the original runtime generation and permission hold, so a
quick revoke/regrant cannot revive it. Consumers must check clock lineage
and freshness; a missing name is never replaced by the stable ID. This is
identity recognition, not a speaking-face attribution or liveness verdict.
The underlying frame retains its actual dequeue permission hold, and its
driver-monotonic capture time must follow the most recent observed runtime
permission/generation boundary. Regrant never redates a buffered frame.
