# Sounds that are not speech, and answers that are not answers

Two things the runtime now stops by itself, because telling the model to
stop them did not work. Status on 2026-10-13: on lamp-4ace the first has
been seen to act on a played sound, without a fault; the second was built
after it was seen happening and has not happened since. Both end a turn
without a successor, a path the service already had for an answer the
provider interrupts.

## A sound

The lamp's ears are a speech detector (`crates/voice/src/activity.rs`): six
blocks of 10 ms in a row scored as speech start an utterance. A cough, a
click or a bump can do that. The utterance goes to the model like any
other, and the model hears words in it. On lamp-4ace on 2026-10-13, in the
service's own record:

- Nine times in seven minutes the lamp said "Sorry, I missed that. Can you
  say it again?" to such a sound, most of them transcribed as "¿Qué?". Its
  owner, sitting beside it and saying nothing, reported it.
- With the character file changed to forbid that answer, it answered them
  otherwise: "¿Cómo te llamas?" (17 blocks of speech) got "I'm Lamp. What's
  your name?"; "¿Qué?" (11 blocks) got "Ah, hi! I see your desk."

Fourteen such sounds that the lamp answered that day had 11 to 33 blocks
scored as speech in the whole utterance, twelve of them under 25. The four
shortest things really said to it in the same records ("How you doing?",
"Okay.", "lungs", "Ouais.") had 34 to 41.

So: when an utterance ends having had fewer than 30 blocks scored as speech
(`SCRAP_BLOCKS` in `crates/voice/src/not_speech.rs`; 25 at first), the turn ends there
with outcome `not_speech`. Its end is not sent as a finished question, what
the provider may still answer is dropped, and the `local_endpoint` record
carries `not_speech` with the count. Two kinds of short utterance are never
treated so:

- one that began within four seconds of the lamp's own last sound: "Yes."
  and "No." answer what the lamp just asked. (This was ten seconds at
  first. On the lamp each sound it answered then excused the next one,
  eight seconds later.) But not in the 4 s after a hand or the lamp's head
  stopped it (`AFTER_STOP_US`, `hand_stop` or `head_stop`), while it has
  not spoken again: its words then were cut, not answered. Then a short
  utterance is a sound, and is not sent as a request, even with
  `LAMP_SHORT_SOUNDS` and even said close to the lamp (a hand on the head
  is close by nature; `not_speech::dropped`). Once the lamp has answered
  again ("Want another?"), a short "Yes." is taken as always. On lamp-4ace on 16 October from
  16:32:16 to 16:32:34 the owner tapped the head to stop a story six
  times. Each time, within 1 to 3 s, the tap's own sound was heard
  ("¿Quién?", "un", "¿Qué?"), excused, sent to the model, and the story
  began again (the first builder, #829, 16:33). The record's `not_speech`
  then says `after_stop`, and the journal "a short sound just after the
  lamp was stopped is not taken as a request". Real words, 30 blocks or
  more, are taken as always. A real short word in those 4 s goes too, in
  every mode, `quiet-room-checked` among them: someone who stops the lamp
  by mistake and says "Go on." gets nothing, and says it again after the
  4 s or at more length. `not_speech.after_stop` in the record counts what
  that costs. A Stop pressed while the lamp was not speaking opens no 4 s
  (Second on #1107). With `LAMP_STOP_TOLD=on` (on in the product unit,
  #1332), the first request after such a Stop, on the session of the
  answer it cut and within two minutes (`TELL_STOP_WITHIN_US`), says so in
  its Start (`after_stop`, and in its `input_admitted` record). The model
  is told beside it, in the lamp's "(For you to know, not to answer: …)"
  form, that the person stopped it, that what it was saying is over, and
  to say nothing about the stop (`STOPPED_NOTE`; the journal: "the model
  is told the person stopped it"), so that it doesn't begin the story
  again. A request that took it and is then thrown out as a sound, the
  tap's own thump, gives it back, and the next request tells it
  (`not_speech::StopToTell`; the first builder on #1148). The second route
  gives the same note as a system message before the person's words.
- one that took the turn from the lamp's own answer (a quick "stop" over
  it), or from something that had itself been said (the short second half
  of a sentence after a pause). At first any turn that took over from
  another was let through, and so was a sound that followed a sound: two
  of 25 and 26 blocks, a second apart, got "I'm here if you need
  anything." Taking over from a sound now excuses nothing.

What it does not catch: sounds of 30 blocks and more (two of the fourteen
had 31 and 33; the real "How you doing?" had 34, so there is little room
left between them), a sound in the
four seconds after the lamp speaks, and anything long enough to be speech
that is not (a quiet voice across the room at a median of -33 dBFS was 60
blocks). The character file carries the rest: what seems to be in a
language other than English or Vietnamese is a noise, and is not answered
([character.md](character.md)). The lamp's light still shows that it heard
something for the length of the sound.

### A short phrase thrown out as a sound, and the floor that did it

"Good night, Lamp." was thrown out as a sound in 5 of 8 played runs on
2026-10-13. Blocks under the faint floor ([character.md](character.md),
`--faint-floor-db`, -28 dBFS on lamp-4ace) are not counted as speech
whatever the detector makes of them, and that was applied to each 10 ms
block alone. A `not_speech` record now carries how the last two seconds
of blocks were judged (`last_blocks`: twentieths of the detector's score,
the level, and how many blocks the detector scored as speech and the
floor turned away). The first one recorded: the detector scored 50 blocks
of the phrase as speech; it began at about -20 dBFS and trailed to about
-30; 28 of the 50 were turned away for being 1 to 4 dB under the floor,
and the 22 left were under the 30 an utterance needs.

So a block under the floor is now still counted for a while after a run of
blocks over it (`crates/voice/src/room_floor.rs`, `Near`): six blocks in a
row, as many as begin an utterance, and then 400 ms (`LAMP_FAINT_HOLD_MS`
in the voice unit; unset or 0, each block is judged alone as before). A
voice across the room has a block at the floor now and then and no such
run.

On lamp-4ace with the hold at 400 ms, none of 7 short phrases was thrown
out (six "Good night, Lamp." and a "Thank you, Lamp."), utterances with a
middle level of -28 to -31 dBFS and a loudest tenth of -23 to -25 among
them, and four lines played at a tenth of the volume were not admitted at
all.

**A heard name holds the floor open (`LAMP_NAME_OPENS_FLOOR_MS=N`, #8728,
500 to 5000, off unless set).** On lamp-6baf on 2 Dec (17292), 7 of 14
"Hey Lamp" calls were heard by lamp-name at 0.91-1.00 but opened no line:
their speech was at -29 to -48 dBFS, under the floor, where the calls that
were answered were at -23 to -14. With the switch, a hearing of the name
scored 0.9 or more holds the same `Near` hold open for N ms from when the
voice is told of it, so the question after a soft call is heard whole. A
name begun while the lamp's own answer sounds, or within 1.5 s after it
(`ECHO_TAIL_US`), opens nothing (#9343): the lamp saying its own name is
not a call. A line with no name, a call at a normal level, and the floor's
level are as before. The journal says once a hold: `a heard name held the
faint floor open`. With `LAMP_SIMPLE_CALL` (on in the product) it needs
`LAMP_HEARD_CALL_TAKES_NEXT_LINE=on`: the line the hold opens begins after
the name, so the one rule alone holds it as not called. On lamp-b028 on 2
Dec, with the hold alone, 7 of 14 soft named calls were answered against
11 of 22 without it. The start line says which it is. Tests: `a_heard_name_holds_the_floor_open_and_nothing_else_does`,
`a_name_heard_in_the_lamps_own_voice_or_its_tail_holds_nothing_open`.

A stricter run was then tried, each of the six blocks 3 dB clear of the
floor, to make it harder for a colleague's voice at the floor to earn the
hold. Replaying the one recorded phrase, it made no difference (49 blocks
counted either way), and on the lamp the next four short phrases passed.
The fifth did not: its loud start was four blocks 3 dB over, one just
over, two more and one just over, eight in a row over the floor and never
six in a row at the stricter level, and it was thrown out with 9 and 12
blocks counted. The stricter run was taken out again. One recording had
been too little to choose it by.

Not shown: the thing the floor is for, colleagues' voices from across a
working office, which nothing played here stands in for. With the hold, a
voice whose loud moments sit just over the floor is let in where before
only its loud blocks were counted; how often that happens in the real
office is to be read from the `not_speech` records and the count of turns
admitted on a working day.

### A word thrown out as a sound: "Hello?"

The gate was built for sounds, and it costs a word. On 2026-10-14, with
nobody in the office, the check of eight lines said to the lamp without
its name ([character.md](character.md)) gave seven answers: the first
line, a played "Hello?", ended as `not_speech`. Played six more times,
nine seconds apart, it was thrown out six times in six. The detector
scored 16 blocks of it as speech in the check and 23, 18, 20, 19, 20 and
22 in the six; 30 are needed. Three blocks of the first were under the
faint floor and none of the others.

That is a synthetic voice at a quick rate (`say` at 185 words a minute),
and the word lasts about a fifth of a second by the detector. The same
clip was sent on as speech in each of the ten earlier runs of that check
in which it was played into quiet, all of them before the gate existed,
and the lamp answered it in nine. The service wrote it as "Hello." in
five of the ten and as "albero", "al loro", "Claro.", "alarm" and "Hola."
in the other five: for a word this short the text is no better a judge
than the count.

So the count of blocks cannot tell this word from the sounds the gate is
for: fourteen sounds had 11 to 33 blocks, and this word has 16 to 23.
Lowering the number lets the sounds back in. What might tell them apart
is how the blocks were judged, not how many there were, and until now
only an utterance that was thrown out recorded that. An utterance taken
as said with fewer than 80 blocks of speech (`SHORT_BLOCKS`) now carries
the same `last_blocks` in its `local_endpoint` record, so a working day
leaves both kinds side by side: the short things people said, which were
answered, and the sounds, which were not. They are numbers about the
sound, two seconds of scores and levels, and nothing of the sound itself.

Not shown: a person's "Hello?". The four shortest things really said to
the lamp on 2026-10-13 had 34 to 41 blocks, so a word said at a person's
pace may well pass where this clip does not. Nothing here has measured
it. The new field is not covered by a test.

**Measured on lamp-4ace on the evening of 2026-10-14** (nobody in the office;
played from the Mac's loudspeaker a metre away; `noises.sh` and
`shortwords.sh` with the played-test tools):

- *Noises at an idle lamp:* the fourteen macOS system sounds, a knock and a
  bang, three times each, 8 to 14 s apart. The lamp said nothing after any
  of the 48. The detector took six tonal ones (Glass, Hero, Submarine, Blow,
  Bottle, Funk) for a voice 16 times and the lamp began to listen; the gate
  threw out 15 of those records here as sounds, with 12 to 26 blocks of
  speech and an unbroken run of 2 to 18 blocks scored 0.9 or more.
- *Short words into quiet, not after the lamp's own:* "Hello?", "Hi.", "Hey.",
  "Yes.", "No.", "Thanks.", "Okay.", "Lamp?", "Sorry?", "What?", "Hey Lamp.",
  "Good morning." in three voices, 14 s apart: 6 of 36 answered, 4 more
  heard and not answered, 26 not heard at all. Of the 26, 13 reached the
  gate and were thrown out as sounds (12 to 29 blocks of speech, runs of 3 to
  19), and 13 never started an utterance: the detector did not take them
  for speech.

So neither the count nor the longest sure run tells these words from those
sounds: every threshold that keeps "Hi." keeps "Glass" too. The next thing to
try is to let a short utterance in a quiet room go to the model with a note
that it may not be words said to the lamp, and that if it is not it says
nothing (`not_for_me`), since the model hears the sound itself. The same two
played sets measure it: words answered against noises answered.

**Built that evening** (`LAMP_SHORT_SOUNDS=quiet-room`, off unless set;
`not_speech::sent_anyway`): an utterance the gate would throw out goes to the
model after all while the room is not busy. Its first try on lamp-4ace
(22:27, voice `c2ac775f5`) showed a side effect: the short words the model
left alone counted as unanswered talk, the room was taken for busy after
three, and from then on even "Good morning." was held back by the busy-room
rule ([attention.md](attention.md)). So a turn let through only to be judged
no longer counts toward a busy room, answered or not (`body_link::Attention::
not_counted`); an answer still clears the count. Measured again after that.

**What the played noises did with it** (lamp-4ace, 2026-10-14, the noise set
of 23:23:56 to 23:34:20, voice `9cdd727f5`, empty office at night): the
tonal alert sounds the detector takes for a voice were now sent on. Twelve
requests by 23:31:09, none answered, each 13 to 38 blocks of speech, ten of
them under the gate's 30, all closed after the four seconds the provider
waits. The model said nothing to any of them, as it should. Three other parts
of the lamp still took each one for talk:

- The provider's own room judgement ([room_told](../crates/voice/src/room_told.rs))
  counted each as something said and left alone. Three of them inside 37 s
  (38, 17 and 13 blocks) made the room busy at 23:24:39, and the session was
  told "the office around you is busy, with people talking to each other". It
  stayed busy until 23:55:14, through the next two played tests.
- The run of unanswered requests that renews the session after eight
  counted them too: the session was renewed at 23:52:48.
- The body went to its thinking pose for each one, rising to full height for
  four seconds.

So the coordinator now marks such a request when it ends (`ProviderInput::End`
`sound`, recorded as `let_through_as_sound` on its `local_endpoint`). Left
unanswered, the provider counts it as it counts a sound it never saw: not in
the room's run, not in the five quiet minutes, not in the renewal run, and its
journal line reads "a sound (request N) got no answer", which the played-test
quiet gate does not count. The body keeps the pose it had while the sound was
heard instead of thinking, and an answer brings it back as usual. The ring
still shows its waiting light for those four seconds.

The played sets of that night ran before the change was installed:

- *Noises* (23:23:56 to 23:34:20, the run above): 0 of 48 answered; 15 taken
  for a voice and listened to, the same six tonal sounds as before (Glass,
  Hero, Submarine, Blow, Bottle, Funk).
- *Short words* (23:38 to 23:47): **0 of 36 answered**, 14 heard. The journal
  says why: "its answer is held back: a busy room, and nothing shows it was
  called", and for "Hey Lamp." "the lamp's name was heard in a busy room and
  nobody is turned to the lamp; the model is not told". At 23:52:48 the
  session was renewed after eight unanswered requests.

So that run measured the side effect, not the switch. It is to be run again with
the change installed.

Again with the change installed (voice `dcc2e6b1e` from 00:23:54 on
2026-10-15, the same empty office at night, nobody in the camera's view):

- *Noises* (00:25:48 to 00:36:20): 0 of 48 answered; 13 taken for a voice.
- *Short words* (00:37 to 00:47): **2 of 36 answered** ("Hello?" got "Oh,
  hello! There you are. What's on your mind?"; "Lamp?", heard as "Plan.",
  got "Oh, hi! What's up?"); 21 heard, 13 not. This time no sound made the
  room busy: the model itself left the first short words alone, three of
  them inside a minute counted as talk not for the lamp, the room was busy
  from 00:37:49, and the session, told so, left the rest alone too, "Good
  morning." three times among them.

A short word from across a dark, empty office, with nobody in view, is
arguably one the lamp should leave alone; and the first played set, without
the switch, which got 6 of 36 answered, ran in the evening.
The switch stays on (it answers no noise), and short words are parked
until the V2 MVP works end to end (the owner, 2026-10-15: "wide first.
deep later"). Next time: with a person at the lamp, in view.

## Said close: loud blocks count

An utterance said close to the lamp is judged by the gate with its loud
blocks counted as speech (`not_speech::scrap`). Close means the room
microphone rose 18 dB or more over its quiet during it (`room/sound`,
sampled every 100 ms by the coordinator, `room_floor::Rise`; the same sign
as `LAMP_ATTENTION=busy-near`). Loud means a block at about -31 dBFS or
louder (`LOUD_LEVEL`, 128 on the face's scale) that the detector did not
call speech, while the lamp was not speaking. Such an utterance is a sound
only with fewer than 16 speech and loud blocks together
(`CLOSE_SCRAP_BLOCKS`), not the usual 30. Everything after the gate still
judges it: attention, the name, the Policy. Without the bus it is never
close, and the gate is as before. In the 4 s after a hand or the head
stopped the lamp, it is not counted close: the tap's own thump is said
close by nature, and with its loud blocks counted it was kept (the
reviewer on #1107). The utterance's record says so: `said_close`
in `not_speech` and in `speech_level` is its loud blocks when it was close,
`null` when it was not.

Why: on lamp-4ace on 2026-10-16 from 17:13 the owner at the desk was dropped
as a sound six times (`not_speech`, turns 5, 7 and 9 to 12). They had 16, 19,
19, 17, 26 and 14 blocks counted, and 0, 0, 4, 5, 27 and 26 loud blocks not
called speech. In two of them the detector scored 15 and 20 loud blocks under
0.5, one clipping; only 0 to 12 blocks were under the floor. Loud blocks
alone, with 30 needed, would have kept only two of the six. A count of 16
alone would have lost the 14-block one. The two together keep all six, the
lowest at exactly 16.

Not skipped outright (Ten on #1137): a knock, a cough or a mug set down by
the lamp rises as much as a voice, and is a few blocks, the kind of sound
`SCRAP_BLOCKS` was made for on 2026-10-13. One with up to about 12 speech
blocks and a few loud ones stays a sound. A longer bang close to the lamp
can pass, and is then judged by what comes after the gate.

**For whoever tunes the detector next:** it under-scores a loud voice at the
desk. The counts above are from the word-free trace the first builder kept
for 17:13 to 17:16.

## A room sound let through and answered (#800)

On lamp-52e6 on 2026-10-15 at 13:03 (#775's verification, turn 6) a room
sound of about 0.7 s was admitted (`directed_session_duplex`, which with
`--turn-taking duplex` is the basis of every admission, not a judgement),
ended by the silence fallback (`silence_fallback`, `short`: fewer than 80
blocks of speech never reach Smart Turn), transcribed as a one-word question
in Spanish, and answered 1.9 s later. Nobody had spoken to the lamp. The
seventh builder saw the same sound answered all day there.

Why it went through: with `LAMP_SHORT_SOUNDS=quiet-room` a sound (fewer
than 30 speech blocks, not over the lamp, not within 4 s of its own words) is
sent on, marked `sound`, whenever the room is not busy, and "busy" is only
the last three turns gone unanswered within 30 s (`body_link::Attention`).
Nothing after that looks at what was heard: the busy-room rule
(`attention.rs`, `first_output_busy`) plays in any room not known to be
busy, and the check on the answer's own words passes any text with a
letter in it.

**Counting it on a lamp's records:**

    lamp-voice short-turns SESSIONS

reads the session records under SESSIONS (`<session>/metadata/events-*.jsonl`)
and prints one line for every short turn (`crates/voice/src/short_turns.rs`):
one let through as a sound (`let_through_as_sound`), one thrown out as a
sound (`not_speech`), and any other with fewer than 80 speech blocks. Each
line has its speech in ms, its median and upper-tenth level, how its end was
decided, whether an answer reached the speaker and how the turn ended, and
what was heard as kinds only: how many words, whether it was whole one of
the short things people say to the lamp (`short_turns::SHORT_WORDS`: "yes",
"stop", "what", "go ahead", …), and whether it had marks English does not
(`¿`, `¡`, an accented letter). Never the words. A heard text (the
session's input transcript) is joined to the turn admitted last before it.
Then counts: let through, let through and answered, and of those how many
were heard as a short word, with other marks, or as nothing; thrown out;
short and taken as said, and answered.

**Checked (`LAMP_SHORT_SOUNDS=quiet-room-checked`, off unless set).** It
lets a sound through in a quiet room as `quiet-room` does, and passes the
provider worker `--sounds-checked`. There the rule for whom the lamp answers
(`crate::attention`, which needs `LAMP_ATTENTION` on) takes a request whose
end came marked `sound` as one to check, and plays its answer only when:
- what was heard is, whole, one of the short things said to the lamp
  (`not_speech::SHORT_WORDS`: "yes", "stop", "what", "go ahead", …);
- or the room microphone rose 18 dB or more over its quiet during it, said
  close to the lamp (this needs the ears, read with `LAMP_ATTENTION=busy-near`);
- or someone is turned to the lamp (the eyes are read for it whatever the
  room);
- or the lamp began the turn itself;
- or what was heard begins with the lamp's name set off ("Lamp, put it
  back.", "Hey Lamp, stop.", `attention::begins_with_the_name`). Such a
  line is not judged as a sound at all: the rule judges it as any line
  (#7834: on lamp-9adf on 19 Nov "Lamp, put it back." played from a
  speaker was held 2 times in 5 as a short sound). The name later in a
  line ("…the lamp is on sale") or not set off ("Lamp is broken") is no
  such sign;
- or what was heard has a word in it, the lamp's own last line was a
  question, and a conversation is going on: the person's answer to it
  (lamp-4ace, 17 October 16:11, "Yes. Please start it." heard as "bien";
  [attention.md](attention.md#a-short-sound-let-through-in-a-quiet-room-800)).

Otherwise the answer is held, as a held answer always is (its sound and
words are not let out, a call in it is answered and not run), with the
reason "a short sound, and nothing shows it was said to the lamp", and the
first-output record says so. A sound let through is never counted against
the room. What the 4 s after the lamp's own words and speech over the lamp
excuse from being a sound is not changed, so a "yes" to a read-back (#736)
is not a sound at all. Tests: `a_short_sound_is_answered_only_when_something_shows_it_was_said_to_the_lamp`
(`attention.rs`), `a_sound_heard_as_another_language_is_held_and_a_short_word_is_answered`
(the worker's own loop against the scripted service: "¿Qué?" held, "Yes."
answered, and both answered without the switch),
`the_checked_value_lets_sounds_through_and_has_the_worker_check_them` and
`a_short_word_is_one_said_to_the_lamp_whole` (`not_speech.rs`),
`a_short_sound_begun_with_the_lamps_name_is_never_held_as_one`
(`attention.rs`: "Lamp, put it back.", "Lamp, stop.", "Lamp, lights off."
let out, "Put it back." held).

**On the second voice** (when Gemini is down, [second-voice.md](second-voice.md)),
the worker takes the same flag and checks a marked sound too (the reviewer
on #818, 20:11). That route has no ears and no eyes, so only the heard words
can show the sound was said to the lamp: one not heard, whole, as a short
word ends quietly after its words, and its chat is never asked. A sound said
close or facing the lamp but not heard as a short word is held there, where
the Live route would answer it. A line begun with the lamp's name set off
(`second_provider::name_at_start`) is never held as a short sound there
either, with or without `LAMP_ENDPOINT_PAUSE_JOIN` (#7834: lamp-9adf runs
the product's unit, where that switch is off, and held "Lamp, put it back."
so 2 times in 5; test
`a_short_sound_begun_with_the_lamps_name_is_answered_when_sounds_are_checked`
in `second_provider/tests.rs`). Nor is one in which lamp-name heard the
name at its own bar, 0.9, or more, whatever its words came back as, if
it began clear of the lamp's voice and its 1.5 s echo tail
(`own_echo::TAIL_US`; lamp-name runs without `--not-while-speaking` in the
product, and on lamp-4ace heard the lamp's own reply at 0.990, #7994): the
rule judges it as any line, and a line of one or two words, not a
question, with nothing written for the name, is still not answered on the
hearing alone (#7891: on lamp-52e6 on 19 Nov "Lamp?", heard at 0.917, its
word back not the name, was held; #7918; tests in
`second_provider/tests/short_sound_name.rs`). One with a word in it, right after the
lamp's own question in a conversation going on, is judged as a line there
too: the worker reads the same thread (`worker::lamp_just_asked`). So is
one with a word in it said while the lamp waits for a yes or no of its own
asking (the engine's `a_yes_held`: a keep, a forget, a setup save, a
rename, a skill's or a task's yes, a write's send), whatever its words
(#7698: on lamp-06c1 on 18 Nov the reply to the lamp's read-back was held
as a short sound; test
`a_short_sound_while_the_lamp_waits_for_a_yes_is_judged_as_a_line` in
`second_provider/tests/pause_join.rs`). Tests:
`a_short_sound_not_heard_as_a_short_word_is_held_when_sounds_are_checked`
(`second_provider/tests.rs`: "¿Qué?" held with the chat never asked, "Yes."
answered, and "¿Qué?" answered unchecked or unmarked),
`a_checked_sound_with_a_word_right_after_the_lamps_question_is_answered`
(the same file: "bien" answered when the lamp has just asked) and
`both_workers_take_the_flag_that_checks_sounds`.

**Not shown.** No recorded sound was played: the repository holds none of
the office's. Whether the input transcript always comes before the first
of the answer (in 24 of 24 answers measured it did, `attention.md`) decides
whether a real short word is held for want of its text. How often a real
short word is said to the lamp out of the blue, not after its own words, is
not counted either; `short-turns` on a lamp's records says.

## Misheard in a conversation, asked again (#926)

On lamp-4ace on 2026-10-16 at 05:39 a person who had asked for a story cut
in with "No no no, tell me a joke instead." The service heard it as "हिंदू
के स्थान" and the lamp answered in Hindi, about places in Liechtenstein; an
earlier cut-in heard as "23" got "Four." A cut-in is never a sound, so the
rule above did not hold either.

With `LAMP_TRANSCRIPTION_LANGUAGE=en-US` (any language tag; the provider
worker's `--transcription-language`), the service's transcript of what it
hears is given that language as a hint (`inputAudioTranscription.languageCodes`),
so English said with an accent is less often written in another script (#926:
"tell me the fact about eagle" came back as Devanagari on lamp-4ace). Only the
transcript: the reply's language is not set by it, though how the model
replies under the hint is not measured yet (`transcript_probe` prints the
reply). Unset, or not a tag `lamp_gemini` takes (said once, and no hint; a
hint the session still refuses is said and dropped), the setup is as before
and the voice starts. Open before it is turned on: whether the hint keeps
accented English in Latin, and whether it lets a real mishear through. With
the hint, a cut-in misheard as another language (05:39 on 16 Oct) may come
back in Latin letters and pass `OTHER_SCRIPT` while the model, which answers
from the audio, still answers in that language; those cut-ins are replayed
too before it goes on (the reviewer on #1367).

With `LAMP_OTHER_LANGUAGE=sorry` in the voice's unit (the provider worker's
`--ask-unclear`, and only with `LAMP_SPOKEN_TO=on`'s attention rule), while a
conversation is going on (`Thread::going_on`: the lamp said something in the
last 45 s), what was heard for a turn is judged when its answer begins
(`attention::first_output_busy`, `not_speech::unclear_in_conversation`):

- mostly letters of another script than Latin: misheard (`OTHER_SCRIPT`);
- one number alone, when the lamp's last line was not a question: a
  fragment (`ONLY_DIGITS`); "23" answering "how old are you?" is an answer,
  and several ("1 2 3") are someone counting, held only as a cut-in's
  fragment;
- for a cut-in over the lamp's own answer (the coordinator marks its end
  `ProviderInput::End { cut_in: true }` when the turn took over, also when it
  had already ended at admission), no common English word at all
  (`not_speech::ENGLISH_WORDS`, a small list, not a language detector):
  misheard, its start lost (`CUT_IN_FRAGMENT`). On lamp-4ace English cut-ins
  over a story came back as "vestido", "miel miel", "mueve mueve mueve",
  "Venga, nos vemos luego." (answered "See you later!"); "Stop.", "Wait.",
  "Okay.", "No." and "Wait, wait, wait." pass.

The worker says `Unclear` once, when the verdict is given. The trace says
why an asking was dropped (`ask_again_dropped`: another turn began, or 5 s
went by) and what held a due one back (`ask_again_waiting`, `held_by`, once
each time that changes). The service goes on generating into a held turn (lamp-4ace, 08:00:
`provider_idle` false for 10 s), so once the person has finished the
coordinator cancels it, as a stop does, and the asking follows. While the
person goes on, the trace says once what keeps it open
(`ask_again_turn_open`), and the asking is let go after 10 s. A hand's Stop,
the mute or a capture gap drops a pending asking with its turn, and an
`Unclear` for a turn no longer in hand is never taken.

Such a turn's answer is held and dropped, as a sound's is, the worker says
`ProviderOutput::Unclear` before its `TurnComplete`, and once the turn is
over the coordinator asks again with a written turn of the lamp's own
(`speak_up::ASK_AGAIN_NOTE`): the model says only "Sorry?" in the
conversation's language. Someone speaking first takes the turn and the
asking is dropped; so is one not begun within 5 s. Otherwise languages written in
the Latin script are not told apart; outside a conversation nothing changes; on
the second route nothing is asked again yet.

## A spoken cut-in, told (#828)

On lamp-4ace on 19 October at 02:59 (queue 22f, take 6), "Okay, okay, that
is enough." was heard right and committed over the lamp's story. The answer
was the story again, from about where its playback was cut, in new words: a
new generation, not old audio. A touch or the stop button tells the model
what it was saying is over (`LAMP_STOP_TOLD`, above). A spoken cut-in told
it nothing, and with the story cut mid-sentence in its context, "Okay, okay"
read as "go on". In the first builder's count of the 49 take-6 files since
16 October (03:15 on #828,
`~/lamp-voice-data/scenarios/2026101[6-9]T*cutin*-6.txt`), 24 were heard
right (20 acknowledged, 3 silent, this one the story again), and 25 were
misheard (19 silent, 6 the story went on or something else): the misheard
ones are `ASK_AGAIN_NOTE`'s case (above).

With `LAMP_CUT_IN_TOLD=on` (the provider worker's `--cut-in-told`, right
after `--going-on-asks`), the request that commits a spoken cut-in over the
lamp's own audible answer (its Start's `over_the_lamps_voice`) is told
beside what is heard, in the form of the lamp's other notes
(`crate::cut_in_told::NOTE`). Since #3997's cut-in proposal (30 Oct; the
playout stop and the non-speech case are Sixth's) it makes the cut-in plain,
as a person would:

- **A stop or a wait alone** ("stop", "pause", "wait", "hold on", nothing
  else asked): only a short "Okay, I'll stop." in the conversation's
  language, and nothing more. On the second route a stop or "enough" over
  its answer is already answered with `spoken_stop::LINE`
  (`LAMP_SPOKEN_STOP_ENDS`) and never reaches the model, so there this part
  is told only for "wait", "pause" and "hold on". The second route leaves
  this part out for a line with a stop word and more asked ("Hold on, hey
  Lamp, make the light a little warmer"; `cut_in_told::ASKED_MORE`,
  `stop_words::a_stop_and_more`, a stop that `wait_words::only_a_stop`
  does not read as bare, so "Hold on a second, Lamp." still gets it):
  told it, that line was answered "Okay, I'll stop." with no call 8 times
  in 29 core gates (#7285). "Hold on, I'm thinking." says more than the
  stop, so it is answered as said ("Sure, take your time."). `ASKED_MORE`
  keeps only the facts (they cut in, it stopped, it goes back only if
  asked), without the first words ("Oh, sure —") and their example below,
  so the ask reads as a plain ask: told them, that same line got no call
  in about 35 of 146 core gate tries, the same ask with no cut-in about 3
  in 131 (#7285, w2).
- **Any other cut-in:** the reply's first words are a few that show it was
  heard ("Oh, sure —"), then the answer, with one example ("Oh, sure — it's
  four."), and the note says the character's rule against repetitive
  acknowledgments does not hold for this reply. Never a long apology. On
  lamp-06c1 (30 Oct) the acknowledgement came in one demo of two while it
  was the note's third sentence; it now opens the note, and the second
  route tells the note last, right before the person's words.
- **Going back:** only when asked, and then first a few words of where it
  was ("Where was I… the keeper had just…"), and on from where it stopped,
  not from the start.

The note was "(For you to know, not to answer: … Answer what they said; go
back to what you were saying only if they ask you to.)" before it. The line
that later asks to go on is no cut-in and is told no note, so it needs to
know where the answer stopped:

- **The Live route:** Gemini's server keeps the note in its own history,
  with the whole answer it made; nothing marks the part that was played.
- **The second route:** its history keeps the note of no earlier request.
  With `LAMP_SAID_AS_HEARD=on` the thread keeps only the played words of a
  cut answer (with "—" after a piece cut while it played), and the
  exchange is marked cut (`thread::Recent::cut`, read back from the file by
  its dash); with this switch too, such an answer is followed in the
  history by `cut_in_told::CUT_HERE`: "(Your answer just above was cut off
  where it ends: they never heard the rest. If they ask you to go on
  with it, first say in a few words where you were, …, then go on from
  there, not from the start.)" The product unit sets `LAMP_SAID_AS_HEARD=on` (#4547);
  with it off the thread keeps the whole answer and nothing marks where it
  stopped.
- **Measured** with `lamp-voice probe-cut-in` (`docs/second-voice.md`).

- **Not after a stop:** the first request after a hand or head stop is told
  the stop instead.
- **Not over a silent reply:** a line begun while a reply was in hand but
  made no sound is no cut-in.
- **One note per request:** a request sends only its newest note, so this one
  goes with the others due on it, the name heard among them (`add_note`).
- **The Live route only.** It needs no other switch. Off unless set.
- **Its cost:** a few words more beside such a request, and nothing waits on
  it. That the model then answers the cut-in rather than go on is what the
  ten cut-ins, A/B, three rounds each, will show.
- **Tests:** `provider_worker::tests::with_the_switch_a_cut_in_over_the_lamps_answer_is_told_so`
  (told with the switch, not without it, not over a silent reply, the stop's
  note instead after a stop),
  `provider_worker::tests::review_2026_10_14::review_sound_a_cut_in_that_names_the_lamp_is_told_both_notes_together`
  (the name heard too: both notes go out as one), `cut_in_told::tests` (the
  note's short stop, few words first and clear resume; the mark only for a
  cut answer and only with the switch),
  `second_provider::worker::tests::a_cut_answer_is_told_where_it_stopped_and_a_whole_one_is_not`,
  `thread::tests::an_answer_cut_is_kept_as_what_was_heard_of_it` (marked cut,
  and read back so) and
  `provider_worker::tests::going_on_asks::cut_in_told_is_read_after_going_on_asks`.

## A stop always gets one line, and a wordless cut-in a question (#4710)

On the second route, two fixed lines answer a cut-in the model is never
asked about, each said in the route's voice (in the owner's language when
one is chosen) and kept in the thread as the lamp's:

- **A stop** (`LAMP_SPOKEN_STOP_ENDS=on`, `crate::spoken_stop`): a short line
  that asks the lamp to stop ("Stop.", "Stop Lamp.", "Lamp, stop.", "That's
  enough."; never "Don't stop." or a longer line with "stop" in it) said
  over the lamp's answer, or begun within `spoken_stop::JUST_AFTER` (3 s) of
  its last sound, is answered "Okay, I'll stop there." When a caller hold would
  suppress a stop over playback, a bare stop word or pair (`wait_words::only_a_stop`, including "Quiet."
  and "Hold on.") also ends the reply. The coordinator cuts playback
  before the caller check. `StopAnswered` lets it retire a reminder
  ring cut by this request and cancel a voice-started run. The window is
  lamp-29e7's case (Sixth's item 6 on #4710): a stop said as the story's
  last words played out went to the model, or was held as a word of the
  room's (`Heeding::began_just_after`). A stop that names the agent's work
  goes to the model instead, but only while the model can stop it:
  with the tasks part set up, `stop_agent_task` is always offered (tasks.md, "Stop that
  task"), and work this voice handed over may still be going
  (`agent_tasks::work_handed`, kept in memory, so the check reads nothing).
  Such a stop names the work (`spoken_stop::names_agent_work`): "the",
  "that", "this", "my" or "your", then up to three words naming it, then
  "task", "tasks", "job", "research", "agent" or "work", or "the agent's
  work", ending the line, with only "now", "please" or "for me" after it.
  "Stop that task.", "Stop the task now.", "Stop the research." and "Stop
  the solar battery task." name it (the Reviewer's P2 4 on #8996). "One"
  names it only with words between, so "Stop the solar battery one." does.
  "Stop that one." does not, since "that one" may be the lamp's story too.
  "Stop, I need to work", "Stop talking about work", "Stop the job talk"
  and "Stop the task talk now" don't: they stop the lamp's talk. With
  no tasks part the check is never made, so the fixed line is
  unchanged. On a lamp on 29 Nov, "Hey, Lamp. Stop that task." said within
  3 s of the lamp's answer got "Okay, I'll stop there." and the task kept
  working. With the switch off, or no work going, it is a stop like any
  other, so the line is said, the conversation closed and an ask with the
  agent forgotten: "Stop the agent." said while the lamp asks its agent
  still ends that ask (the Reviewer-lead's P2 on #8996). Such a line is
  still a stop line for the said-to-me hold, so it is never held as the
  room's. The quiet-run stop
  below (#8475) is unchanged: it really ends the skill run it answers.
- **A stop said to the lamp while it is quiet, with a run under way**
  (#8475 part 2, no switch: its journal tag is `#8475`, not
  `LAMP_SPOKEN_STOP_ENDS`): when the second route's worker asked a skill
  run within `made_run::UNDER_WAY_FOR` (15 min, `made_run::ran_here`), a
  nonempty line heard while quiet, with echoes excluded, can stop the run
  even in the first three seconds after speech. In those three seconds
  this exception applies only to a caller hold and requires both
  `wait_words::only_a_stop` and the quiet-run stop rule below. A quiet
  “Wait.” or “Hold on.” does not end the run. Unheld interruptions keep
  the usual spoken-stop rule, so “Wait.” over playback goes to the model.
  A longer request still follows the spoken-stop and task rules above.
  A quiet stop must be said to the lamp
  (`made_run::quiet_stop_said_to_lamp`). No question mark ever counts. A
  short stop line on its own counts: the whole line, the lamp's name and
  soft words ("okay", "ok", "please", "hey", "oh", "alright", "right",
  "just", "so", "now") aside, is "stop" (once or more), or "stop" then "it",
  "that", "this" or "there" ("Stop.", "Okay, stop.", "Please stop.", "Stop
  it.", "Lamp, stop.", "Stop, Lamp!"). A longer ask counts only named (its
  name heard, or "Lamp" in its words) or said facing it (the said-to-me
  rule let it out): at most six words, "stop" first past the name and soft
  words, and a stop request as above ("Lamp, stop the photo booth.").
  Never a "stop" inside a longer sentence ("Don't stop now.", "I can't stop
  laughing.", "Tom, stop it.", "Why did it stop?"). Such a stop takes the
  run as stopped, once, is answered "Okay, I'll stop there." and ends the
  conversation as the stop above does (rendered ahead only with
  `LAMP_SPOKEN_STOP_ENDS` on), and its `StopAnswered` has the coordinator
  ask lamp-skills to end the run (skills.md, "Run now by voice"). The
  journal says "a stop said to the lamp while it is quiet, the run of
  SKILL under way: it ends the run (#8475)", then "a stop said to the lamp
  while a run is under way: answered …, the model not asked (#8475)". With
  no run under way, nothing changes. **Under `LAMP_SIMPLE_CALL` too, held or not:**
  this is the one exception to "a held line gets no reply" (#9697, the
  PM's ruling c7651887640). Stopping something the lamp is doing must never
  need a call, and the stop line confirms an action, it answers no talk
  (`with_simple_call_a_held_stop_still_ends_a_run_under_way_and_says_the_stop_line`).
- **A wordless cut-in** (`LAMP_CUT_IN_WORDLESS_ASKS=on`,
  `crate::cut_in_wordless`): a cough, a beep or a knock over the lamp's
  answer that made it yield and then commit, ending the answer
  (`user_interrupted`), comes back with no words; without the switch the
  lamp then goes quiet mid-answer. With it, the line is answered "Um,
  excuse me, did anyone say something?", the polite opener telling the
  person a noise cut the lamp off (the memory owner, 4 Nov). Only for a line whose Start came over the lamp's
  audible answer (the yield committed): a yield that resumed sends no
  Start, so it stays silent; a wordless line begun in the clear (no answer
  cut), or one in a busy room (where a wordless yield is the
  room's, `LAMP_CUT_IN_OVER_BED`) gets nothing, nor one while a skill
  asked for by voice is still being made or its line is still to be said,
  for at most 2 minutes after the make's call (lamp-9adf, 11 Nov: the lamp's own echo cut "I'll make it", and the
  question came in place of the made line; skills.md, "A cut while it is
  made"), nor, with `LAMP_SAID_TO_ME` (#7442), one no face was seen
  speaking through: then the lamp stays quiet and the cut is not counted
  (lamp-74ff, 17 Nov: a lip smack over the answer was asked). Asked at most
  once a minute
  (`cut_in_wordless::AGAIN_AFTER`): a second knock that cuts the question
  itself leaves the lamp quiet, never asking again and again. On in the
  product by the memory owner's call (4 Nov), with a known gap accepted
  (#4938): the lamp's own echo commits as a cut-in with 0 words (on
  lamp-06c1 on 3 Nov, 7 of 15 stories had one over the lamp's answer), so
  the question can answer the lamp's own voice; a later echo fix from
  duplex makes those asks fewer.
  With `LAMP_CUT_IN_WORDLESS_RESUMES=on` too (on in the product, #7413), a busy room's first such cut says "Anyway," and
  goes on from the sentence it cut, another within a minute says "Oops,
  cut off again. Anyway," and goes on, and a third says "It's a bit noisy
  here, so I'll pause. Just say 'Lamp' when you want me to go on."
  (second-voice.md, "A wordless cut-in picked up again").
- **Words on the way** (#4938, lamp-06c1, 3 Nov 02:34): a "Stop Lamp." over
  a story committed on 760 ms of speech, and speech to text's final came
  back with no words, so it was asked the wordless question (then "Did
  someone say something?"). For a
  line begun over the lamp's answer, with `LAMP_CUT_IN_WORDLESS_ASKS` or
  `LAMP_SPOKEN_STOP_ENDS` on, the provider now keeps the last words speech
  to text had on the way (`listener.said()`, fillers stripped,
  `second_provider::words_on_the_way`). When the final is empty: a stop among
  them is taken as said and gets the stop line (the journal: "its final
  words came back empty, but its N words on the way were a stop: taken as
  said"); any other words get neither line ("… had words on the way: not
  asked if someone spoke"), and the model is not asked words that never came
  final; with nothing on the way (a cough, a knock) the question is asked.
- **A yes on the way, in the clear** (#6840, lamp-9adf, 13 Nov): the
  owner's "Yes." to a calendar move's read-back came back from speech to
  text with no words, opened nothing, and the waiting write was dropped at
  the next line. For a line begun in the clear whose final is empty, while a
  read-back awaits its answer (a services write's,
  `services::answer_awaited`, or a skill's yes,
  `skill_write_yes::answer_awaited`), the line's words on the way are taken
  as said when, all together, they are a plain yes or no
  (`services::plain_yes`, `services::plain_no`;
  `second_provider::answer_on_the_way`; the journal: "its final words came
  back empty; its N words on the way answer a waiting read-back: taken as
  said (#6840)"). Speech to text sends each result's own words, one segment
  at a time, so the line's words are every result's in order, an interim
  that only grows the one before standing in its place
  (`second_provider::add_line_words`), never the last segment alone: "Wait,
  not that one." then "Okay." is no answer (Heron's P2 on #6992).
- **A call whose final came back empty** (#9697, lamp-dbda, 11 Dec: in an
  office of people talking, 9 lines lamp-name heard called had their final
  words come back empty and were held silent, against 2 answered). A line
  lamp-name heard called at its start keeps its words on the way, whatever
  they are, and is judged on them as on any words: the person said "Hey
  Lamp", and words a little off are better than no answer. "At its start"
  is a hearing from 1.5 s before the line began (`attention::NAME_BEFORE_US`)
  to 2.5 s after (`attention::HEY_AT_THE_START_US`, the reach of "Hey Lamp"),
  at `called::LEAST_SCORE` or more, of a line begun clear of the lamp's
  voice and its echo tail (`second_provider::called_at_its_start`; the
  journal: "its final words came back empty; its N words on the way go to
  it: lamp-name heard it called at its start at S (#9697)"). A name heard
  later in the line is no call for this. Any other words on the way, or
  with no answer awaited and no such call, are thrown away as before, and
  the journal counts all the line's words: "its final words came back
  empty; its N words on the way are thrown away (#6840)". For a line in the
  clear, the words on the way are read only with
  `LAMP_SECOND_UNFINISHED_WAIT` on; without it, nothing changes. The
  cut-in's stop path over the lamp's voice is unchanged.
- **Known gaps** (#4938): the lamp's own echo can still cut its answer with
  no words. A playback gap admitted the story's tail in the clear, or a loud
  word of its own made a yield commit (06c1, 3 Nov 02:13 and 02:24); with
  nothing on the way that is asked "Um, excuse me, did anyone say
  something?", where the
  lamp used to go quiet. Telling that sound from a person's needs evidence
  from the coordinator that the provider doesn't have. A bare "Stop." is also
  not answered when it is a yield over the lamp that resumes (no Start is
  sent), or when it comes about a second after the answer and no line is
  opened.
- **Always played** (lamp-06c1, 30 Oct 15:53:43): the stop line used to be
  rendered whole only after the cut, then played as a wait sound. With the
  voice slow it was still unplayed 5 s later when a wordless line replaced
  its turn, and the person heard nothing. Now both lines are rendered as
  the worker starts and at each line's start until kept
  (`second_provider::FixedClips`), played at once from that clip as the
  lamp's words (the journal: "first answer audio … its fixed line"); one not
  kept yet is streamed from the voice as it comes, as the turn's piece, and
  asked once more if it came with no sound.
- **The lamp check** (`tools/played/stop-lines.sh`): its "Stop." after a
  short answer is timed from the answer's `turn_finished`, by the lamp's
  clock. On lamp-06c1 on 2 Nov it was timed from the turn's first
  `speech_final_sample_retired`, which ends one playback interval only (the
  wait sound's, or a sentence's before the next came,
  `docs/playback-occurrences.md`): "Stop." then fell over the poem itself,
  a bare word over the lamp yielded and resumed, and no request came, 6 of 6
  in both arms. A bare "Stop." a second after the answer's sound is let in
  as a line of its own (`coordinator::tests::duplex::a_bare_stop_a_second_after_the_answer_is_let_in`).
- **Latency:** nothing is added before any other answer's first audio; a
  fixed line plays as soon as its turn is judged.
- **Tests:** `second_provider::tests::the_stop_line_rendered_ahead_plays_at_once_though_the_voice_is_stuck`,
  `a_fixed_line_with_no_sound_is_asked_once_more`,
  `a_stop_over_or_just_after_the_answer_gets_the_one_line`,
  `a_stop_that_names_the_agents_work_just_after_the_answer_reaches_the_model`,
  `a_wordless_cut_in_that_ended_the_answer_asks_one_short_question`,
  `a_wordless_cut_in_asks_at_most_once_a_minute`,
  `spoken_stop::tests`, `cut_in_wordless::tests`, and the worker's
  "Stop Lamp." just after the answer.

## A misheard cut-in's "hm?" (#828)

Asked to say "Sorry?" after a misheard cut-in (`ASK_AGAIN_NOTE`, above), the
model mostly didn't. Of the 59 cut-in scene files since 16 October whose
cut-in turn finished `unclear` (the Fourth's reader,
`askagain_replies_fourth.py`, #828, 19 October 05:04; its split is rough at
the edges, and it calls one story line an answer):
- 13 got "Sorry?";
- about 40 got the story going on, mostly mid-sentence;
- 2 or 3 got an answer to what was really said (two jokes, "is green.");
- 2 got silence.

Tonight's queue 22f no-rt takes 2 and 3 are two of them: the cut-in held as
misheard, the asking played 0.14 s and 0.18 s later, and its words the story
again. The answer held for the misheard line is usually the story going on,
and it stays in the model's context as said. A turn the model answers can't
be trusted to say only "Sorry?" while that story is there (the first builder,
05:07 on #828).

With `LAMP_MISHEARD_HUM=on` (the provider worker's `--misheard-hum`, right
after `--cut-in-told`, and only with `LAMP_OTHER_LANGUAGE=sorry`), no model
turn is made for a misheard cut-in.
- **Which lines:** the worker says such a turn `Unclear` with `cut_in`, when
  its end was a cut-in over the lamp's answer (`ProviderInput::End { cut_in:
  true }`).
- **The hum:** once the turn is over (cut as for the asking), the
  coordinator owes the lamp's "hm?", the head tap's sound that
  `LAMP_UNCLEAR_HUM` uses, with the listening face. It plays under that hum's
  rule: never over someone, never more than 2 s late, and not if the lamp
  spoke since. It is what a person or a pet does when they didn't catch you.
- **The model is told, not asked.** The first request begun within 10 s
  of the hold (`misheard_hum::answers_the_hum`), once, is told beside what
  is heard, with the lamp's other notes (`add_note`): "(For you to know, not
  to answer: they spoke while you were speaking, and you stopped there, but
  you did not catch what they said. This is what they say now. Answer it; go
  back to what you were saying only if they ask you to.)"
  (`crate::misheard_hum::NOTE`). It says nothing of the "hm?": a person who
  goes on talking takes the turn first, and then no hum plays.
- **Everything else as before:** a line held as unclear that was no cut-in
  is asked again with `ASK_AGAIN_NOTE`, and so is everything with the
  switch off. The Live route only.
- **The journal:** `request N: a misheard cut-in: the lamp's "hm?" N ms
  after it was held, and no model turn`; `… its "hm?" was not played (why)`
  when it was owed and dropped, `(cancelled)` by a Stop, the mute or a gap; `… no "hm?" (another turn began)`, or
  another why, when someone took the turn before it was owed; and the
  worker's `request N: the model is told it didn't catch the cut-in before
  it`. `Unclear` carries `cut_in` only when the lamp hums, so without the
  switch the wire is as before. The trace has `unclear_hum_owed` with
  `"after":"misheard_cut_in"`, and `unclear_hum` with `misheard_turn`.
- **Rule 7:** no model round trip. In the loop test the hum's turn begins
  2 ms after the hold. The time in the journal runs from the hold to the
  hum's turn begun; its sound reaches the speaker after the playout start
  (`speaker_first_write` in the trace), not yet measured on a lamp.
- **Its cost:** the 2 or 3 in 59 the model answered right from the audio,
  despite the transcript, now get "hm?", and the person says it again.
- **Tests:**
  `coordinator::tests::second_route::with_the_switch_a_misheard_cut_in_hums_and_sends_no_model_turn`
  (the hum with the listening face and no written turn; a line held as
  unclear that was no cut-in, and the switch off, asked again as before),
  `provider_worker::tests::sounds::with_the_switch_a_misheard_cut_in_is_said_as_one_and_the_next_request_is_told`
  (said as a cut-in, the next request told once and the one after it
  nothing; a line held as unclear that was no cut-in, a cut-in heard right,
  and the switch off, told nothing), `misheard_hum::tests` and
  `provider_worker::tests::going_on_asks::misheard_hum_is_read_after_cut_in_told`.

## Music the detector takes for speech (#2602)

The detector takes tonal music for speech at any level. On lamp-c0a4, a 6 s
tune of two-tone notes over a 65 Hz hum, played from a Mac, opened a turn
admitted 914 ms in (Thirteen on #2602). `tests/it/music_turns.rs` feeds six
tunes synthesised in the test (nothing recorded from people) block by block
through the voice's own detector, at three levels each:

| | turns opened | ≥30 speech blocks (past the length gate above) |
|---|---|---|
| Piper's "Stop. Please stop talking." | 1 | 1 (89 blocks) |
| 6 tunes × 3 levels (peak 0.5, 0.15, 0.05) | 17 of 18 | 17 of 18 (205 to 824 blocks: the whole tune) |

The only one that opened nothing was the beat with a bass, at the lowest
level. With `LAMP_MUSIC_TURNS_WAVS=DIR` the test writes the tunes there as
16 kHz WAVs, to play in a room or score off the lamp.

**`LAMP_SPOKEN_TO=on` already holds such a turn's answer** (the product unit
and lamp-4ace set it): music shows no sign it was said to the lamp, so its
answer is held as not spoken to. A gate on `ears/classes` at the answer
(#2726, closed) would have changed nothing there. Holding the turn itself
before it is admitted can't use the classes either: a candidate is decided
within 200 ms (`admission::DECISION_BUDGET_US`), and YAMNet's first window
of the turn's own sound comes about 1.2 s in. What a music turn still moves
is whatever reacts to admission itself, such as a gesture ended "by
conversation" (#2668).

Off the lamp, the pinned YAMNet (`lamp-ears`'s `score_wav`) scored music
over 0.6 in every window of four of the tunes, in 6 of 16 of the plucked
arpeggio's, and in none of a bright line with vibrato. In 40.8 s of Piper's
speech, none of 80 windows went over 0.02. Over the held chords, at the
music's level and 6 and 12 dB over it, 26 of 27 Piper lines reached a speech
score of 0.06 or more, against at most 0.02 in the tunes alone.

## An answer with no word in it

Told to stay quiet, the model sometimes says so aloud: an answer whose
transcript is "..." and whose sound is a second or two of nothing. To the
runtime that is an answer. The lamp shows its speaking face, counts the
turn as answered, and whoever speaks next is taken to be interrupting it.
A wording of the thread note produced sixteen of these in two scenes
([conversation-thread.md](conversation-thread.md)); with that gone they
came back on a later character file, three in one scene, to lines between
two other people.

The provider's transcript of an answer arrives before the answer is played
(the first sound is held 350 ms; on the lamp the "..." came about 180 ms
after it). When the first words of an answer to arrive have no letter or
digit in them and none of it has been played, the turn ends there with
outcome `nothing_said`. It is not played, and for the purpose of knowing
whether the room's talk has been for the lamp
([group-talk.md](group-talk.md)) a turn counts as answered only if the
lamp was heard in it. An answer that begins "..." and goes on to words is
lost with it. None was seen.

## A function's name said aloud

With seven functions declared (2026-10-13, the memory's three added), the
model sometimes writes a call as words and does not make it: in one test
three answers were "not_for_me", played through the speaker to two people
talking to each other. The same guard now ends an answer that opens with
a function's name (a word of lower-case letters with an underscore in
it, or the service's own way of writing a call, such as
`print(default_api.not_for_me())`) before any of it is played, with
outcome `nothing_said` and a `function_named` record. Its words are not
kept as something the lamp said (`Thread::lamp`), so they are neither
told to the next session nor taken for a conversation going on. On
lamp-4ace, in the next run in which it happened, "not_for_me()" came
twice as an answer's text and neither was played.

A call written as words is kept nowhere, on either route
(`not_speech::bare_call`; lamp-4ace, 2026-10-16 17:12, the lamp's words were
`not_for_me{}`):

- `voice/said` (`bus_out::BusOut::said`, the one place both its senders go
  through): an answer that opens with a function's name publishes none of
  its words, and a call later in the answer is left out wherever it comes,
  even split across pieces (" not_for" then "_me{}"): a piece that is, or
  with the ones held before it makes, a call so far is held back and never
  published (`not_speech::CallsLeftOut`). A call split inside its first
  word (" not" then "_for_me{}") still leaves its tail in.
- The thread: the same, a call later in an answer left out and the rest
  kept.
- The backup voice: a reply that is `not_for_me…` written as words ends the
  turn in silence, as the call does, with no announcement; any other call
  written as words is left out unsaid, and not run.
- The second route, a call narrated as words
  (`not_speech::opens_with_a_call_aloud`; lamp-06c1, 30 Oct: 13 replies
  opened "Calling not_for_me." or "Calling recall about the vet
  appointment.", 8 with no call in their round, each kept in the thread as
  the lamp's line and copied by the next replies): a reply's opening is held
  only until it can't be "calling " and a function's name (one with an
  underscore, or remember, recall or forget), so another reply's first piece
  waits a token at most. One that is has that sentence dropped: never said,
  never kept in the thread or the next round's messages. With nothing else
  in its round, a narrated `not_for_me` is the decline (unless the line
  called the lamp by name to a face, #2191), and any other is asked once
  more, told to call the function (`CALL_ALOUD_NOTE`). Beside a call or
  other words, those go on. "Calling your sister is a good idea." is said.
- The second route, a call written as its text with no "Calling"
  (`not_speech::opens_with_a_call_aloud`, `opens_as_a_written_call`;
  lamp-06c1, 5 Nov, run 1027 request 20: "remember The person's favorite
  tea is peppermint, no longer oolong. 4" was said aloud, `remember`, its
  text and `replaces` 4): a reply that opens with remember, recall, forget
  or weather in lower case, then a space and a capital letter (not "I"), a
  quote, `{`, `(` or `:`, the name alone, or a lower-case text that closes
  with an id after a sentence's end (". 4"), is the whole reply as a call.
  Such an opening is held to the reply's end, so none of it is said or
  kept, and the model is asked once more to call it, as above. A reply in
  words begins with a capital ("Remember to water the plants.", "Remember
  when …") and goes on at its first word; "remember I said …" and a
  lower-case reply with no closing id are said too.
- The second route, a step's own word alone (`not_speech::step_word_alone`,
  `STEP_WORDS`: "Brighter.", "Dimmer.", "Warmer.", "Cooler.", "Louder.",
  "Quieter.", lamp-actions' own words after a step; lamp-52e6, 3 Nov, the
  Core-verifier's run at 9582: 4 of 14 light and volume asks got only
  "Louder.", "Brighter." or "Cooler." with no call, the word copied from
  the thread's earlier turns, and nothing changed): a whole reply that is
  only such a word, case and a closing '.' or '!' aside, is taken as the
  narration above, held until the reply ends. Another reply whose first
  piece could still begin a step word ("B", "Co", "Lou") holds its sound
  until a piece leaves the word: usually the next token, two for a reply
  that runs on from a step word's start ("Bright" then " idea", "Loud"
  then " music"), as the "calling " opening is held (the Reviewer-lead's P3
  on #5006). With no call earlier in the
  turn it is dropped: with nothing else in its round it is asked once more,
  told that nothing changed and to call the function (`step_alone_note`),
  and beside its call the call's own line says it once. After a real step
  earlier in the turn it is the answer, and said. "Done." is no step's own
  and is said; so are "Louder music helps me focus." and "Brighter.
  Better?". A second word alone after the note is not said either, and the
  turn ends in silence; with the action-claim check (always on,
  second-voice.md) the word alone shares the turn's one ask again
  with the other action claims, and a second is said as "Sorry, I didn't do
  that. Could you ask me again?" (#5215).

## Tests

Neither rule has a test of its own: both are a few lines in the service's
main loop, on a cancellation path that existing coordinator tests cover for
the provider's own interruptions. The whole `lamp-voice` host suite passes
with them (`cargo test -p lamp-voice -- --test-threads=2`; one test of a
motor worker's two-second start timed out in one such run and passed alone
three times in three).

On lamp-4ace, `sounds2.sh`: a question, then eight short sounds eleven
seconds apart, each more than four seconds after the lamp's last word (a
played "Ha.", "Mm." and "Uh.", a synthetic throat-clearing, four of the
Mac's alert sounds), then a second question. The two questions were
answered and none of the eight sounds was. One ("Ha.") was taken for the
start of speech and ended as `not_speech` 0.64 s later; two ("Mm.", heard
as "M&M", and an alert sound) were long enough to be sent on and the model
left them unanswered; five were never taken for speech at all. No restart,
and the turns after the dropped one went as usual. These are played and
synthetic sounds. A person's cough beside the lamp, which is what was
reported, has not been tried on purpose.
