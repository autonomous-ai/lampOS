# Guard mode

While you're out, the lamp tells you by text when someone is at your desk:
"Someone was at your desk at 14:31, for about 2 minutes." (Every line it says is its own, in its `skill.toml`'s `[watch.words]`, #940.) An installable
skill (`skills/guard-mode/`), off until you turn it on. Built to the first
builder's design on [#1685](https://github.com/autonomous-ai/physical-ai/issues/1685)
(19 Oct, 12:08), from the owner's decision that guard mode is an installable
skill (19 Oct, 07:1x). Items 2 to 6 of [#2562](https://github.com/autonomous-ai/physical-ai/issues/2562)'s
design add arrivals by sound, one turn of the
head to an arrival, "I'm off guard", and the privacy switch ending it.
Guard alerts never include a visitor’s name.

**Status:** built, with tests; played on lamp-9adf (6 and 7 Nov, #1685) from a
drop-in. An installable skill: its owner puts it on from the Skills Store,
never the product's install (`install::NOT_PRODUCT_SKILLS`). **Its texts reach
the phone only with `PAI_SKILL_MESSAGES=on`** (or `PAI_MESSAGES=on`) in
`pai-cloud` (7 Nov, #1685: the first opens nothing else of texts): they go on
`messages/out` on the lamp's bus, and `pai-cloud` carries each up as the
backend's unasked news, which it keeps for the owner and pushes to their
phones ([messages.md](messages.md), "Unasked texts"). Off unless set; the
product's `pai-cloud.service` sets it since 9 Nov (#5752).

## What it does

- **On only when asked, out loud.** "Lamp, keep an eye on things while I'm
  out." The model calls `keep_watch` with `turn = "on"`. The watch turns on
  only if the newest thing the lamp heard, within 30 s of the call
  (`[watch] asked_within`), asks for it in words: one of `[watch] if_heard`
  ("keep an eye", "keep watch", "watch my desk", "guard", "while I'm out",
  and a few more) among its whole words, any case. So a typed message from
  the app can't turn it on, nor can the model's own call after talk of
  something else (the peer read's P3 on #1807). It also needs its mark to be
  showable. Any voice at the lamp can ask, not only yours: the texts still
  go only to you, and the mark shows. Tying the call to the very turn that
  asked waits for the voice to give a skill's call its request number. Refused, the model is told why in words the lamp
  can say ("I keep an eye on things only when someone asks me out loud, at
  the lamp."). It never turns itself on: a watch has no trigger, and a load,
  a reload or a restart of `pai-skills` leaves it off.
- **Off when you're back, in any words** (#2827). The model reads `keep_watch`
  in `pai-skills`' `tools.json` (`/run/pai-skills/tools.json`), which
  the voice declares as it is: the skill's `SKILL.md` description and its
  `[choice]` `about`. Those put on first and name "keep an eye" for it, and
  on lamp-06c1 (22 Oct 09:14) "I'm back. You can stop keeping an eye on
  things." was called `{"turn":"on"}`. With the switch, the tool's
  description and its choice put off first: off when you say you're back or
  here now, thank it for watching, or say it can stop or there's no need,
  even in "keep an eye" or "watch" words ("I'm back, you can stop keeping
  an eye on things", "thanks, I'm here now", "no need to keep watch"); on
  only when you ask it to start (`watch::WORDS_V2_DESCRIPTION`,
  `watch::WORDS_V2_TURN`). Without it, both are as the skill says, byte for
  byte. Only the words change: `[watch] if_heard` still gates on. Not yet
  measured on the real model.
- **It says so, and shows it.** The model says in one short line that it's
  on. While it's on, the ring keeps a faint mark, blue at level 1, asked of
  the ring at skill priority on `light/request` and renewed every 10 s, so
  nobody is watched without a sign. Without the ring's light requests
  (`PAI_LIGHT_REQUESTS=on`) it refuses to turn on. **While the mark isn't
  shown, nothing is counted** (the peer read's P2 on #1807): until the ring
  says it is shown (`light/reached`), no visit begins, ends or is texted,
  and the journal and `skills/events` say so. That holds from the moment
  it's turned on, before the ring's first word, so a ring that never
  answers (no ring worker, the voice down) never has anyone watched
  without a sign (reviewer-two on #1937). It holds later too: the ring
  says the mark shows again after each renewal, about every 10 s, and
  when it has said nothing for 30 s (the ring worker stopped, or it forgot
  the claim, with no word that the mark is outranked), the mark is taken
  as hidden. The journal and `skills/events` say "its mark has not been
  confirmed for 30 s: no visit counted", and it counts again at the
  ring's next word (Third's privacy read on #1963). The ring says nothing
  inside a turn, whose face has colours of its own, so a turn longer than
  30 s pauses the counting the same way until the next renewal after it.
  When the ring says the mark
  is outranked (`light/outranked`), the first builder's four rules (#1937):
  1. **Your own light over it pauses it.** Say "turn the light off" on the
     way out, and the lamp makes no claim over your light and counts
     nothing. It texts you once: "I've paused watching while your light is
     off."
  2. **Another program's light over it** (Light out's, as the desk empties)
     **is asked over again:** the mark is given back and asked for with a
     new claim, at most once every 30 s. A light that outranks even that
     stays on top, and nothing is counted.
  3. **Paused, it goes on only when you ask again in words** ("keep an eye
     on things"): asking is your yes to the mark over your light. The mark
     is asked for anew, and it counts once the ring shows it.
  4. **Your light going on alone doesn't resume it:** it stays paused until
     you ask, or until its 12 hours end it.

  So the mark never replaces a light you just chose unasked, and the lamp
  never watches unseen.
- **It counts from when you leave.** A visit counts only once the desk has
  been empty since you asked (`room/presence` says nobody). A visit is
  someone at the lamp: from when `room/presence` says someone (or a face at
  least 0.10 of the picture's height is seen) until it says nobody again,
  read through `pai_msgs::HeldPresence`: 20 s after the last face, voice or
  sure body in view, which holds someone a face or a voice showed for at
  most 10 minutes past it ([presence.md](presence.md)). A turn away of a
  few seconds, the room seen empty, ends no visit.
- **Arrivals by sound** (#2562). The ears'
  room sound classes (`ears/classes`, `pai_msgs::SoundClasses`, from
  `pai-ears`) now score a door and footsteps too
  (YAMNet's `Walk, footsteps`, and for a door the highest of `Door`,
  `Sliding door`, `Slam` and `Knock`: a knock on a door is AudioSet's
  `Knock`, not `Door`; `Tap`, which desk taps and typing raise, is left
  out). With nobody at the desk, a door
  or footsteps scored at least 0.5 in a window the lamp didn't speak into
  is someone come in only when a face (anywhere in view, or a known one) or speech
  (`voice/heard`, or the classes' speech at least 0.5) follows within 30 s:
  the visit then begins at the sound, and its text says so: "Someone I
  don't know came in at 14:31 and was here for about 2 minutes." **A sound
  alone texts nothing**: after 30 s it is let go, and the journal says
  nobody came in. The thresholds are not measured on a lamp. Without the
  switch the watch takes nothing from `ears/classes`, and `pai-skills`
  listens to it only for another skill that reads it.
  A window the lamp didn't speak into: its classes' `own_voice` is `clear`,
  or `unknown` and the watch's own reading of `voice/state` says the lamp
  wasn't speaking over it. `pai-ears` says `present` (the lamp spoke into
  it, never taken) or `unknown`, never `clear`, since its speaking flag
  maps a stale voice state to false (#2714). So `pai-skills` keeps since
  when every `voice/state` reading, each within 3 s of the one before
  (the voice says it once a second), said anything but `speaking`, on the
  same monotonic µs clock as the window: a window that starts before that
  is taken, and one with the voice speaking in it, no fresh reading, or no
  reading at all is not. `clear`, from an older or later producer, is
  taken as before.
- **The head turns once** (#2562, rule 8). As a visit's first face is
  seen, one gaze to the largest face in view, as a skill's look at a face
  goes (on `body/gaze_command` on a lamp, the body's gaze socket in the
  simulator, #10709), then the body rests. No patrol, no
  scan, and no turn again within 2 minutes of the last, whoever comes. The
  ears give no direction, so an arrival heard but with no face turns
  nothing. A person coming back to the desk is turned to as well, before
  their face is known.
- **One text a while.** When a visit ends, one line on `messages/out`, at
  most one every 10 minutes (`[watch] every`): a visit that ends within 10
  minutes of the last text is not texted, and the journal says so. The time
  is the lamp's local time when the visit began (`--zone`), left out when
  the lamp doesn't know it; the length is rounded to the minute ("for under
  a minute", "for about a minute", "for about 2 minutes").
- **Known or not, never who.** "Someone you've introduced me to" when the
  eyes knew a face at the desk that isn't yours, "Someone I don't know" when
  a face was seen and not known, and "Someone" when there was a voice or a
  presence but no face near. Never a name: in a shared home, a name would
  tell you whom another person visited.
- **It ends** when you say stop (`turn = "off"`, which needs no voice), or
  when the eyes know your own face at the lamp
  again after you'd left: the mark is given back, no text is sent for you
  coming back, and the lamp says aloud, as written, "I'm off guard." (the
  voice's say service, priority 5, spent if not begun within 30 s; #2562).
  **Or by itself,** 12 hours after you asked (`[watch] most`, 1 to 24 h),
  with one text, "I'm off guard: it's been 12 hours." So a watch nobody
  stopped doesn't text you about yourself the next morning (the peer read's
  P3 on #1807). If the eyes didn't know your face when you asked, the lamp
  asks you to tell it to stop when you're back.
- **The privacy switch ends it** (#2562). With the switch closed
  (`voice/privacy`'s `physical_muted`), the lamp can't see: the watch is
  off at once, its mark given back, with one text, "Guard is off: the
  privacy switch is closed.", and nothing more while the switch stays
  closed or is flicked again: it is off until asked for again. It doesn't
  go on while the switch is closed ("The privacy
  switch is closed, so I can't see: I won't keep an eye on things."). Once
  it has ended nothing about the desk is taken, whoever says it, so the
  promise is the watch's own, not only the eyes closing with the switch
  (reviewer-two's P3 on #1807). The switch is looked at about once a second
  and before each turn on.
- **Rule 8.** It doesn't patrol, scan the room or flash; its one sound is
  "I'm off guard", and its one move a single turn of the head to someone
  coming in. The lamp does what it always does, and answers anyone who
  speaks to it as usual; asked, it says it's keeping an eye on things.

## What it reads, and what it never does

Its `[permissions]` (#1698), and the program holds it to them where each
thing leaves `pai-skills`:

| Permission | For |
|---|---|
| `topics`: `room/presence` | whether anyone is at the lamp: counts and times, no picture |
| `topics`: `humans/faces/tracked` | the faces' sizes, for a face near, and the largest face's place, for the one turn of the head |
| `topics`: `voice/heard` | that someone spoke just before the call: asked out loud |
| `topics`: `voice/privacy` | the privacy switch, looked at as it goes (the voice says it a hundred times a second, so it is read, never listened to) |
| `topics`: `ears/classes` | a door, footsteps and speech, as scores (#2562); no sound is read or kept |
| `topics`: `voice/state` | that the lamp wasn't speaking over a window the ears scored with its own voice unknown (#2562) |
| `known_faces` | whether the face at the lamp is one the eyes know, and whether it's yours, asked of the eyes on their who socket (`{"known":true}`, `PAI_EYES_WHO_SOCKET`; #10152); the name heard there stays in the program, never in a text, an event or the journal. Alerts omit names. |
| `messages` | one short line on `messages/out` |
| `light` | only its faint mark |
| `body` | only one turn of the head to an arrival, at most one in 2 minutes |
| `speak` | only "I'm off guard", as written |

No picture and no recording: it reads none, keeps none and sends none, of
video or of audio. A stranger is never more than "someone I don't know".

**What's kept, and where.** Only the texts: each, with when someone came,
for how long and a name only where one was allowed, is kept by the
backend for the owner alone, off the lamp, for 90 days, pushed to the
owner's phones and shown in the lamp's chat ([messages.md](messages.md),
"Unasked texts"). Until sent, while the backend can't be reached, up to 4
wait in `pai-cloud`'s memory (`unasked::KEPT_OFFLINE`), and a restart of
`pai-cloud` loses them. `SKILL.md` says so in its own section, "What's
kept", and in its answer when asked about it (the first builder's 08:49 on
#1685, 7 Nov: the person turning it on should know). Asked by anyone but
the owner, the answer is of the person who turned it on, not "while
you're out", in `SKILL.md`'s description and `watch::WORDS_V2_DESCRIPTION`
alike
(the played row on #1685, 7 Nov, 15:36: a visitor was told "while you're
out").

**A picture in the text** (the owner's open question on #1685) is not built.
It would leave the lamp, which loosens privacy. If wanted, it would be a
separate setting the person turns on themselves, with the risk said plainly
where they turn it on; it is not part of this skill.

## How it's built

A watch is the runtime's kind for a skill that is on only while a person has
asked for it ([skills.md](skills.md), "A watch"): `[watch]` in `skill.toml`
instead of triggers and steps, its tool's `[choice]` exactly `on` and
`off`. The logic is `crates/skills/src/watch.rs`, the program's wiring
`crates/skills/src/main.rs` (`watch_call`, `watched`, `watch_look`), and
the text's type `pai_msgs::MessageOut` (`crates/msgs/src/chat.rs`).

```toml
[watch]
every = "10m"
asked_within = "30s"
mark = { colour = "blue", level = 1 }
```

On a lamp it needs the eyes' `room/presence` (`PAI_PRESENCE=on`), the ring's
light requests (`PAI_LIGHT_REQUESTS=on` in the voice and `pai-skills`), and
for the known-face words and your face ending it, the eyes' who socket:
`Environment=PAI_EYES_WHO_SOCKET=/run/pai-eyes/who.sock` in
`pai-skills.service` (an absolute path only). The eyes keep who is known in
their own memory and push it there to `pai-skills.service`'s
subscription (`{"known_subscribe":true}`) with the name, its memory id and
its age alone (#10152: there is no known file any more, and names travel
only on the who socket, whose caller check lets only the voice and
`pai-skills` ask who is known). `pai-skills` keeps the subscription on a
thread of its own for its life, the eyes send each change at once and at
least every second, and its loop reads the last answer, so a watch and its
tool call never wait on the eyes; an answer older than 5 s, as the eyes gave
its age and since, is nobody; eyes that refuse, can't be reached, close the
subscription or say nothing for 3 s are nobody at once, and it subscribes
again. An older unit's `--known-file PATH` is taken once and ignored, with
one journal line, so `pai-skills` still starts under it. Without the who
socket, the watch knows no face, says "someone I don't know" or "someone",
and ends only when you say stop. Arrivals by sound need the room sound classes
in `pai-ears`. The
turn of the head needs a body with a measured gaze, which takes the look on
`body/gaze_command` on a lamp and on its gaze socket (`--gaze-socket`)
elsewhere (#10709), and "I'm
off guard" the voice's say service (`PAI_SAY=on`).

## Tests

- `crates/skills/src/watch.rs`: never on by itself (nothing it sees turns it
  on; refused with nothing heard, heard too long ago, or no mark); one text
  for a visit with its time and length; a second visit within 10 minutes
  not texted; the face of the person who asked ending it, only after they
  left, and nobody else's; known or not, never a name; off when
  asked; nothing counted once the ring hasn't confirmed the mark for 30 s,
  and counting again at its next word
  (`a_mark_the_ring_has_not_confirmed_for_thirty_seconds_counts_nothing`).
  #2562's: `a_door_with_no_face_within_thirty_seconds_texts_nothing`,
  `a_door_then_a_face_gives_one_arrival` (and speech after footsteps),
  `a_second_arrival_within_two_minutes_does_not_turn_the_head`,
  `sounds_are_taken_only_with_the_switch_and_the_lamps_voice_clear`
  (unknown with the voice resting over the window, then a face, is one
  arrival; unknown while it spoke, with a stale state or none, and
  present, are none; clear still is),
  `the_privacy_switch_closed_ends_it_with_one_text`,
  `once_the_switch_has_ended_it_nothing_about_the_desk_is_taken`, and
  "I'm off guard" in `the_face_of_the_person_who_asked_ends_it`.
  The following tests cover compatibility with older message producers in
  `crates/cloud/src/unasked.rs`,
  `a_named_text_goes_named_only_at_once_and_is_held_unnamed`,
  `a_named_texts_yes_is_asked_of_the_eyes_and_anything_but_a_yes_is_no`;
  `crates/cloud/tests/it/texts.rs`,
  `a_named_text_goes_named_only_while_its_yes_stands_as_it_goes` (on a real
  bus: named with the yes; the yes taken back before pai-cloud first
  reads the waiting text, then sent connected, unnamed; held while away,
  unnamed; no who socket, unnamed; a stand-in for the eyes' who socket);
  `crates/cloud/src/online.rs`,
  `a_named_text_behind_an_unacknowledged_publish_goes_unnamed` (the real
  client and event loop, a loopback broker with a receive maximum of 1 and
  `info`'s PUBACK held: unnamed; nothing ahead: named);
  `pai_msgs::chat::tests::a_named_text_carries_its_unnamed_words_and_older_readers_are_unaffected`,
  `pai_msgs::known::tests::tellable_is_every_one_named_now_and_nothing_unverifiable`.
- `crates/skills/tests/it/skills.rs`,
  `guard_modes_new_words_come_only_with_their_switch` (#2827): `keep_watch`'s
  description and `turn` choice in the tools file are the new words, off
  first, inside the provider's 1024 and 256 bytes.
- `skills/guard-mode/tests/`: fourteen cases replayed through the
  watch, arrivals by sound taken ([tests/README.md](../../skills/guard-mode/tests/README.md)). A
  replay looks at no time between messages, so one `light/reached` holds
  there: the 30 s rule and the 12 hours are the program's, tested in
  `watch.rs` and `skills.rs`.
- `crates/skills/tests/it/skills.rs`: the loader's refusals for a watch (a
  trigger, a choice other than on and off, a missing permission or topic, a
  mark that isn't faint and steady, a `[[do]]`, an unknown key such as
  `picture`), and the program on a bus of its own: a call with nothing
  heard refused, the mark on `light/request`, a visit's text on
  `messages/out`, and the asker's face known again by a stand-in for the
  eyes' who socket ending it and giving the mark back (and an older unit's
  `--known-file` taken and ignored), with "I'm off guard" asked of a stand-in say
  service; and the ring going quiet while the mark is renewed:
  after 30 s a visit isn't counted or texted, and the ring's next word
  counts again
  (`guard_mode_counts_nothing_once_the_ring_has_not_confirmed_its_mark_for_30_s`).
  The program tests' stand-in ring says the mark still shows after each
  skip of the clock past 30 s, as a ring does after each renewal.
- `crates/skills/src/watch.rs`, `nobody_is_ever_named` checks the outgoing message and retained watch state.
- `pai_msgs::sound_classes::tests::scores_without_a_door_or_footsteps_read_as_none`.
- `pai_ears::classes::tests::a_knock_a_slam_or_a_sliding_door_is_the_door_and_a_tap_is_not`.
- `pai_msgs::chat::tests::a_text_sent_unasked_is_one_short_line_from_its_sender`.

## Not shown, and open

- The cases are written, not recorded. On lamp-9adf (7 Nov) a visit's text
  left the lamp; the privacy switch closed mid-visit was not played.
- Delivery to a phone: built (`PAI_SKILL_MESSAGES=on` or `PAI_MESSAGES=on`,
  [messages.md](messages.md)), not yet seen on a phone: the app has no
  screen where the text shows (#1685, 8 Nov).
- How the mark and Light out when you leave share the ring when both are
  installed: both ask at skill priority, and which the ring shows is the
  ring's arbitration. Not tried.
- A visit is texted when it ends, so someone who stays an hour is told
  after the hour.
- The eyes recognise a face at most every 2 s and only near: a known person
  seen briefly may be said as someone the lamp doesn't know.
- A typed call that comes within 30 s of someone speaking at the lamp would
  turn it on; the mark still shows it.
- #2562: the door and footsteps scores and their 0.5 are not measured in a
  room (a real knock and real steps by lamp-06c1's mic owe the bar's
  check: ESC-50 clips through a laptop speaker read under 0.01); the app's `guard.on` and the turn of the head are not yet seen on a
  lamp. On a host other than Linux no peer is `pai-cloud`, so the `guard`
  op is refused there unless a test sets `PAI_SKILLS_ANY_ASKER=on`.
- Names (#2562 item 1): not seen on a lamp. A text says "was here" also
  for two people.
