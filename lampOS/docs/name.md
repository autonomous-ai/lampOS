# Hearing its name

`lamp-name` (crate `lamp-name`, `crates/name`) listens to what the lamp's
microphone hears for the lamp's name, "Hey Lamp" or "Lamp ơi", and says on
the bus when it heard it. It listens for nothing else and decides nothing.

## What it is for

The lamp answers when it is spoken to. The plainest sign of that is its
name, and the lamp could not hear it: the speech service writes down what
was said, and on lamp-4ace it wrote "Lamp" not once in 310 lines of one
day. It wrote "Milan", "Hey man", "Hey Mom", "Amen", or left the name out
([attention.md](attention.md)). So the text can show that the lamp was
called and can never show that it was not.

This part hears the name as a sound, on the lamp, before any text exists.
What it says is one sign among several for the part that decides whom the
lamp answers ([policy.md](policy.md)). It is not a gate: on the first
measurement it missed two or three calls in twenty and was set off by half
of the lines addressed to a similar name.

## The process

    lamp-name --models ABSOLUTE_DIR [--microphone mic1|mic2] [--least SCORE] [--step-ms 80|40|20|10 [--wake SCORE]] [--stop-least SCORE] [--near SCORE] [--steps SCORE] [--moving-least SCORE] [--bus-root ABSOLUTE_DIR]
    lamp-name check MODELS_DIR [--step-ms 80|40|20|10 [--wake SCORE]] [--stop-least SCORE] FILE...

| Option | What it is | If left out |
|---|---|---|
| `--models` | A directory holding `melspectrogram.onnx`, `embedding_model.onnx` and `name.onnx` | required |
| `--microphone` | Whose sound to listen to: the topic `mic1/audio` or `mic2/audio` | `mic2` |
| `--least` | The score from which the name counts as heard, from 0.5 to 1 | 0.9 |
| `--step-ms` | 80, 40, 20 or 10: a step's score is the highest of 80 / `--step-ms` grids of steps, each this much later than the one before, so a name that falls between two steps of 80 ms is scored where it lies ("Where the steps fall", #694). The models' work grows about as many times | 80: one grid, as always |
| `--wake` | With `--step-ms` under 80, a score from 0.01 to 0.5: the later grids run their models only while the first grid's name score is over it, and briefly after, scoring the steps just before as they wake, so a name they hear best comes up to 0.4 s late ("Woken grids", #694). Refused at 80 | off: every grid always runs |
| `--rescue-model` | A second name model of `name.onnx`'s shape, outside the models directory: where `name.onnx` reached `--rescue-gate` at a step or in the 1 s before it, that step's score is the higher of the two ("A second model to rescue a call", #1546). Refused unless its SHA-256 is `--rescue-sha256` | off: no second model |
| `--rescue-sha256` | The rescue model's SHA-256, 64 lower-case hex digits; required with `--rescue-model` | — |
| `--rescue-gate` | A score from 0.05 to 0.95 | 0.5 |
| `--stop-least` | A score from 0.5 to 1: also run `stop.onnx` (beside the others, its SHA-256 checked) on the same embeddings, and publish `stop/heard` at the step its score first reaches this, then nothing new for 1 s ([stop-word.md](stop-word.md), #1555). In `check`, a `FILE stop SECONDS SCORE` line per hearing | off: `stop.onnx` is not loaded |
| `--near` | A score from 0.05 to under `--least`: also say each hearing that reaches this lower bar on `name/near`, when it is over, with its highest score; `name/heard` and `name/rising` are as without it. `LAMP_NAME_NEAR=on` in its environment, with no `--near`, is `--near 0.5` (the voice's second route reads it beside a line's first word, [second-voice.md](second-voice.md)) | off |
| `--steps` | A score from 0.05 to under 1: also say every step's score at this or over on `name/step`, as it comes (one about every 80 ms while the score is up), with the time of its sound. No hearing is made of them here: the voice's words rule reads a line's highest step and where the score first rose from them (`LAMP_NAME_WORDS`, #9697, [switches.md](switches.md)). During a gesture only steps at or above `--moving-least` are published when that option is set. `name/heard`, `name/rising` and `name/near` are as without it | off |
| `--moving-least` | A score over `--least`, to 1: a hearing that began while the body played a gesture (`body/gesture` said `began`, and not yet `over` or `dropped`), or within 0.8 s before or after, is said on `name/heard`, `name/rising` and `name/near` only at this bar; the journal says "passed over a hearing that began while the body moved", and the minute line counts them (`passed_over_moving_in_all`). The body's own shifts at rest (`idle`, `tilt_left`, `tilt_right`, `look_up`, `dip`, `settle`) and its `scanning` leave the bar as it is. A `began` whose end is never heard stops counting 17 s after it (longer than any clip plays at any energy level, `dance_hype` at level 5 about 16 s). **What it costs:** a person who calls the lamp while it plays a gesture is still heard at this bar, but a usual call, scoring 0.95 to 0.98, is not heard as calling it for as long as the gesture plays (up to about 16 s, `dance_hype` at level 5), and 0.99 is not measured yet against a real "Lamp" said during a dance. `LAMP_NAME_MOVING_LEAST=on` in its environment, with no `--moving-least`, is `--moving-least 0.99` (#4208: on lamp-a0ae, with nobody in the room, its name was heard at 0.945 to 0.978 in its own gestures' motor noise) | off: a hearing goes out at `--least` whatever the body does |
| `--bus-root` | The bus's directory | `LAMP_BUS_ROOT`, or `/run/lampos-bus` |

It is its own process: with it gone the lamp talks on as before, and
nothing waits for it. A wrong option prints the usage and exits with 2.
Models that cannot be loaded, or that do not give a score for silence,
end it with 1 before it listens to anything.

| Topic | Type | |
|---|---|---|
| `mic2/audio` (or `mic1/audio`) | `lamp_msgs/Audio` | Reads: what the microphone hears, as the voice publishes it |
| `name/rising` | `lamp_msgs/NameHeard` | Publishes: each hearing's first sign, as soon as the score reaches its bar, with the score so far (#782) |
| `name/heard` | `lamp_msgs/NameHeard` | Publishes: a score and how long ago the name began, once for each hearing, when it is over |
| `name/near` | `lamp_msgs/NameHeard` | Publishes, with `--near`: each hearing that reached the lower bar, when it is over, its highest score and how long before it reached that bar; its window is from then to the message's time. Never a call alone |
| `name/step` | `lamp_msgs/NameHeard` | Publishes, with `--steps`: each step's score at that bar or over, and how long before the message its sound was. Never a call, and no hearing: many a second while the name is said |
| `diagnostics` | `lamp_msgs/Diagnostic` | Publishes: how it is, about once a second, as `name` |

**Said twice (#782).** A hearing is said on `name/heard` when the score
falls again, with the highest score it reached: 0.40 to 0.56 s after the
score reached the bar for "Hey Lamp," on lamp-4ace on 15 October. That was
0.08 to 0.19 s after a 600 ms end-of-speech window had already ended the
call. So each hearing is also first signed on `name/rising`, as soon as
the score reaches the bar, with the score so far. What only needs to know
the name is being said (a call's wait, `--call-wait-ms` in the voice) reads
`name/rising`; what weighs how sure the hearing was (the voice's rule for
whom it answers, its 0.999 and 0.95) keeps reading `name/heard`. A first
sign with no final word was a near miss. `Hearings::rising` in `said.rs`;
its test is `a_hearing_is_first_signed_as_it_begins_and_said_when_it_falls`.

**Under its bars (#3923).** A line that starts with "Lamp" is sometimes
heard as "Ma'am, …" or "Blake, …", and its run of scores reaches neither
bar. Whatever the switches are, a run of scores from 0.2
(`UNDER_BARS_LEAST`; a quiet room scores runs of 0.06 to 0.18) whose best stayed under `--near` (under `--least`
without it) is one journal line when it is over, never published:
`under its bars: best=0.310 began_ms_ago=160`, beside `near its name:
score=… began_ms_ago=…` for a run that reached the near bar. So a missed
call shows whether it scored about 0.3 or about 0. Runs are held off for
1 s after each, as hearings are, which in a room that talks all day is
still a line about every 1.1 s: so at most 10 are written a minute
(`UNDER_BARS_A_MINUTE`), and the next line written after some were not
ends `not_written_before=N`. A `--near` at or under 0.2 leaves nothing
between the floor and the bar, so no such line can be written; the journal
then says so once, after `started`: `under its bars is off: bar=0.1 is at
or under its floor 0.2`. `UnderBars` in `main.rs`; its tests are
`a_run_under_both_bars_is_one_line_and_one_at_the_near_bar_is_none`,
`under_its_bars_is_ten_lines_a_minute_at_most` and
`under_its_bars_says_at_start_when_it_is_off`.

**It keeps no sound.** Samples are held for about a fifth of a second,
until they have been turned into the numbers its models work on, and of
those it holds the last two seconds' worth. With `--quiet-below` it also
holds the newest 2.11 s of samples in its memory, to start the models on
when a sound comes. Nothing is written down and there is no option to.
Its log holds counts, times, scores and levels.

## Where the sound comes from

The voice owns the microphone. With `LAMP_BUS_AUDIO=on` in its unit, as
well as `LAMP_BUS=on`, it publishes what it hears on `mic2/audio`
(`crates/voice/src/bus_out.rs`, `MicOut`): the sound after its echo
canceller, 16 kHz, one channel, 20 ms to a message, each with a count
that shows when a message was lost. With the microphone closed (the
privacy switch, or a voice that is not permitted to listen) there is no
sound to publish and none is.

That switch is the voice's own and is off unless someone sets it. It is
the one topic that carries sound: with it on, any program that runs in
the lamp's group can hear the room. The always-on voice writes no sound
down (it refuses its recording option), and this does not change that: a
topic is not a file, and nothing on the lamp records it. But it is a door
that was not there, and it is why it has a switch of its own.

## Legacy sleep source

`--sleep-source mic2/sleep_audio` accepts audio from the legacy topic using
the same models and thresholds as `mic2/audio`. The voice no longer
publishes on that topic. A hand's sleep closes the microphones.

## How it hears

Three small models, run every 80 ms (`src/hear.rs`). The design is
openWakeWord's; the last model is ours.

| Model | Takes | Gives |
|---|---|---|
| `melspectrogram.onnx` | The newest 0.11 s of sound | Eight frames of 32 numbers, one for every 10 ms |
| `embedding_model.onnx`, Google's speech embedding | 76 frames, 0.76 s | 96 numbers that say what kind of speech sound that was |
| `name.onnx`, trained by us | The newest sixteen of those, 1.28 s | One score: how likely it is that the name was just said |

The first two are fixed and know nothing of lamps. The third is a small
classifier trained on generated speech of people saying "Hey Lamp" and
"Lamp ơi", and of people saying other things. The files are not in the
repository; they are installed beside the program, and
`lamp-name check` runs them over a file of sound where they are.

### Where the steps fall (`--step-ms`, #694)

The second model takes 76 frames at a time, a new one every 8 frames
(80 ms), so where those steps fall on a word moves its score, and by a lot
for a call near the bar. On lamp-75c9's own microphone (21 Oct, a laptop
playing "Hey Lamp, my name is Alex." in Piper voices, the lamp's
`mic2/audio` recorded), each line moved by 0, 10, … 70 ms scored, at 80 ms:
one 0.82 0.04 0.10 0.09 **0.96** 0.28 0.14 0.09; another 0.85 0.63 **0.97**
0.92 0.96 0.56 0.70 0.24. A strong call is above 0.97 wherever it falls.
That is what lost lamp-4ace's 03:11 call, not the 10–90 ms of the first
word the microphone path clips (#694).

With `--step-ms`, `80 / STEP_MS` grids run on the same sound, each
`--step-ms` later than the one before (`hear::Grids`). A step's score is the
highest of the first grid's for it and each later grid's newest, which is
of the step before and whole before the first grid's. So there is still
one score every 80 ms, and the hearing, the rescue's gate and the minute
line count steps as before; the first step after a start has the first
grid's alone. Frames are 10 ms, so only `--step-ms 10` tries every place a
word can fall; 20 tries every other one.

The 15 lines, each at the 8 places (hits at 0.9, of 40 a condition):

| `--step-ms` | after a quiet minute | 1 s after another line | after the lamp's reply | `check` on a laptop, ms a step |
|---|---|---|---|---|
| 80 | 27 | 15 | 38 | 4.6 |
| 40 | 30 | 20 | 40 | 6.6 |
| 20 | 32 | 24 | 40 | 13.4 |
| 10 | 32 | 32 | 40 | 22.9 |

At 10 the score no longer depends on where the word falls; the 8 misses
left in each of the first two are one voice the model scores 0.65–0.80
wherever it lies, whose clean file scores 0.84: its reach, not the step.
Off (80) unless given; the product's unit gives `--step-ms 10`, woken
(below).

**Woken grids (`--wake`, #694).** On lamp-75c9, beside a voice turn, `--step-ms
10` took 76% of a core against 9% at 80. Almost all of a step is the second
model: on a laptop, 2.14 ms of it, against 63 µs for the first and 11 µs for
the name's. So a shared first model saves nothing. With `--wake SCORE` the
later grids make only their frames until the first grid's name score goes
over SCORE. Then they make the embeddings they passed over, from the frames
kept for them (the newest 20, `hear::KEPT`), score their last five
positions (`hear::BACK`), and stay awake for 8 steps after the score was
last over the bar (`hear::AWAKE_STEPS`). A score given late goes into the
next step (`Grids::first`), so a name a later grid hears best is heard up
to 0.4 s after it was said, plus the time the catch-up takes, within the two
bounds below; past them it is let go.

**Dated by the sound, not by when its score came (#6114).** A step's score
says how many steps back the sound its name score is of (`Score::late`: 0
for the first grid's own and a later grid's on time). lamp-name dates a
hearing from that sound (`Hearings::score_of`): the newest step is the one
that just came, each step before it is 80 ms older, and a late score is
`late` steps older again. So `name/heard`'s and `name/rising`'s `ago_ms`
reach back to where the name was said, and the voice, which dates a hearing
as its arrival less `ago_ms`, finds a "Lamp" at a line's start inside its
start window, even when only a woken grid's score a second later reached
the bar (lamp-52e6, #6078: the first grid gave 0.27–0.79 at the start, and
the 0.89–0.94 that came 2.0–2.7 s in were of that same "Lamp"). A late score
of sound inside the hold-off after a hearing is passed over, so one call is
still one hearing. The hold-off counts from the sound that ended the
hearing, not from when its scores came (#6114): in a woken grid's batch, a
stray hearing early in the batch no longer passes over a call 1.5 s later
in the same batch. `check` dates its lines the same way.

The later grids run on a thread of their own (`hear::Woken`), so the first
grid's steps, and its own hearing, never wait for them: a wake's catch-up
took 0.95 to 1.16 s of one core on lamp-75c9. Done on lamp-name's own loop,
as #2759 first did, it held back the first grid. Three of four played calls
that 80 ms alone heard were lost (22 Oct, 07:36–08:31: 11.9% of a core at
80, 79.9% at 10, 15.3% woken; 11 wakes in 18 minutes with nobody saying the
name). `check` and the tests wait for the thread at each block
(`Hearer::waiting`), so a file scores the same every time.

Two bounds keep the thread honest (reviewer-two on #2759):
- **At most a second and a half waits for it** (`hear::MOST_QUEUED`, 75
  blocks): a wake's catch-up takes about a second on lamp-75c9, and at half
  a second 55 overruns came of 35 wakes in 18 minutes (22 Oct 10:3x).
  If it falls further behind, what waits is let go, and the later grids
  start afresh at the first grid's next whole step, so each keeps its place.
  A forget goes ahead of anything waiting. The minute line counts these as
  `overruns=`.
- **A late score never hears a call twice.** A later grid's score that comes
  late, for a step where the first grid heard a call (`--least` or more
  within six steps of it), leaves the name and the rescue out; a stop word
  the first grid heard (`--stop-least`) leaves the stop out. One for a call
  the first grid missed is heard, once, if it comes while the first grid's
  steps around it are still kept: 48 steps (`hear::RECENT`), so up to about
  3.4 s late. Older, or of work let go by an overrun, it is let go whole,
  even a call only it heard. Without this, one played call's fine score, a
  second late and past the hold-off, opened a second hearing.

`check` and the real-model test wait for the thread, so they show what
the grids hear, not how far behind the thread falls on a lamp. That is the
lamp run's to measure (`overruns=`, `longest_block_ms`).

Even at its worst place, each of the 15 lines above took the first grid's
score over 0.04. In 30 s of Piper talk with no name, it never went over
0.01, and in a held synthesised chord never over 0.02. So `--wake 0.03`
wakes on every line wherever it falls, and not on that talk. On the 120
(lines × places), woken at 0.03 scored each as highly as always awake (104
of 120 at 0.9, against 80 at 80 ms). The real models' test is
`step_models::woken_grids_hear_what_the_grids_always_awake_hear`. With
three positions back, warm1 moved 10 ms lost its 0.96, which was four back.

Its cost, `check`'s whole run on a laptop:

| sound | 80 ms | 10 ms woken at 0.03 | 10 ms always awake |
|---|---|---|---|
| 90 s of talk, no name | 2.44 s | 2.90 s | 19.05 s |
| 60 s near silence | 1.65 s | 1.95 s | 12.58 s |
| the 120 recorded calls | 25.1 s | 82.1 s | 139.4 s |

So about 1.2 times 80's work while no name is near, and 10's while one is.
A real room wakes it more often than clean files do: 4ace's office heard
the name at 0.9 or more 227 times in a day. Off unless given; the product's
unit gives `--wake 0.03`.
With `--wake`, the minute line also says `wakes=` (times the later grids
woke that minute) and `woken_steps=` (the steps they were awake for), so a
room's cost is read from the journal.

A name that is said raises the score for several steps in a row. That is
one hearing (`src/said.rs`): it is said once, when the score falls again
or after 0.8 s, with the highest score it reached and how long ago it
began. For a second after it, scores are passed over, so the same call
is not heard twice. The score said is never over 1, whatever the models
gave (one over 1 fails the message's own check and would not be sent).

After sound was lost, or the microphone was closed for more than half a
second, the models start afresh. Both are read from the blocks themselves:
a skipped count, or half a second or more between two by the voice's own
monotonic clock (the bus message's `at_us`), or a new publisher (the voice
restarted). Not by when lamp-name got to them, since a woken grid's
catch-up can keep blocks waiting, and not by a wall clock, which a lamp
with no battery clock has set 30 to 70 s after boot (#2759). Then the models start afresh.

**The silence before a start (#6114).** A score is of 2.03 s of sound, so
from nothing the models gave no score for the first two seconds after a
start or a fresh start, and a "Lamp" said in the first second and a half
had no score of its own: on 52e6, the first "Lamp, …" after a restart was
missed with `heard=0` and no near hearing. On a clip, said 0 to 1 s after a
start it scored 0.0000 to 0.04, and 0.95 at 2 s. Now a start and every
fresh start take 1.95 s of silence as heard before them (`quiet::LEAD`, a
window less a step): the first 80 ms of sound already gives a score, and
the same clips score 0.88 to 0.9999 at `--step-ms 10` (four lines without
the name, at most 0.21). It is digital zeros, never a guess at the room.
With no `--quiet-below` the models' state after it is worked out once, at
load (`Hearer::with_lead`), and each start and fresh start copies it back:
no model runs for it on the loop (#6462; heard at every fresh start, it
cost 0.3 to 0.7 s of lamp-4ace, and a lost block is a fresh start, so
blocks waiting behind it could be lost in turn). So `longest_block_ms`
never holds it. With `--quiet-below` it is kept, and heard only when sound
comes, as part of the start after a rest. `check` dates each score from
the file's start: the first is of its first 80 ms.

A hearing that was open at that moment is
said then, dated from its first high score (it was dated 0.8 s earlier
than that until 2026-10-14, which left a call 0.7 s, not 1.5 s, to count
for the request after it).

## Timing a call during a gesture

When a near hearing begins up to 0.5 s before the name hearing, the moving
threshold uses the earlier start for that call (`not_self::call_began`,
`CALL_LEAD`, #6114). The listener can hear the lamp's own voice.
The voice route applies its own echo checks.

## How it says it is

| Level | Message | When |
|---|---|---|
| `ok` | | It is listening, or the microphone is closed and there is nothing to listen to |
| `warn` | `no sound reaches it: the voice is not putting the microphone's sound on the bus` | Nobody publishes the topic it listens to |
| `error` | `its models stopped working: ...` | A model failed on sound it was given. It listens no more until it is started again |

With it: whether sound is coming, how many times it has heard the name,
how long a step takes it, and how much sound was lost on the way. With
`--quiet-below`, a minute of rest reports `ms_a_step` 0.0 (no step was
worked out), and the start after a rest counts in the next steps'
`ms_a_step`: read it beside the minute line's `rested`.

## The model the lamps run

**Since 2 Dec 2026: heylamp-7** (#8907; gated on the 500-call test), placed by `deploy/product/models.json` from the release `models-2026-12-01` (`name.onnx`, SHA-256 `d09ea533…`, 124,135 bytes). Its source and its attribution and credit lines are beside it in that release (`name.SOURCE.md`, `name.NOTICE.txt`).
- **What it hears:** "Hey Lamp", "Hi Lamp" and "Hello Lamp", alone or with an ask. "OK Lamp", a bare "Lamp" and the look-alikes aren't calls (the product owner, 30 Nov).
- **The bar is unchanged:** `--least 0.9`, with near hearings from 0.5 (`--near 0.5`).
- It replaces the October model (`models-2026-10-16`, `1d238ca7…`). On the evidence below it wakes far less on what isn't a call, and hears far more voices it never heard in training.

| | October model | heylamp-7 |
|---|---:|---:|
| 300 held-out calls, voices no model trained on (lamp-52e6's recording, 30 Nov, bar 0.9) | 193 | 269 |
| "Hi Lamp" / "Hello Lamp", mixed set (Backend's held-out set) | 34 % / 24 % | about 97 % / 95 % |
| Woken by "OK Lamp", of 303 (52e6's recording, 0.9) | 215 | 21 |
| Woken by other speech, of 1,297 (52e6's recording, 0.9) | 365 | 105 |
| Greetings like the name and room talk, of 12 (52e6, 1 Dec) | 4 | 0 |
| One person's own voice, near, of 10 (52e6, 1 Dec) | — | 10 |
| One person at a desk, the lamp beside them, clear calls (1 Dec, 0.9) | 5 of 10 | 8 of 15 |
| The same person's calls while the lamp was answering | 2 of 3 | 0 of 8 |
| **Played on lamp-52e6, 500 calls and 200 non-calls in 34 voices, both models on the same plays (2 Dec)** | **357 / 29** | **403 / 33** |
| Acceptance set: calls / non-calls woken, of 400 each (0.9) | 240 / 135 | 339 / 25 |
| A 30-minute meeting recording: wakes (an hour) | 15 (30.2) | 6 (12.1) |
| Quiet calls from a loudspeaker at about 0.5 m, one synthetic voice (52e6, 1 Dec) | 34 of 40 | 19 of 40 |

**Why it ships, and at 0.9 (2 Dec):** on the full played wake test (500 calls and 200 non-calls in 34 voices on lamp-52e6, a lamp no model trained on), heylamp-7 heard 403 calls against the October model's 357 (paired, p = 0.001), with no more false wakes (33 against 29 of 200). Besides that, the lamp sits on a desk beside the person, on their left or right, while they work; calling it from across the room is out of scope (the product owner, 1 Dec, #8907). At the desk, heylamp-7 heard one person's real calls at least as well as the October model, and the lead's own 10 of 10; it wakes on what isn't a call two to five times less. A bar sweep from 0.5 to 0.95 found no bar under 0.9 that keeps the false wakes at half of the October model's at 0.9, so the bar stays 0.9.

**What the words say beside a hearing (`LAMP_NAME_WORDS_SHADOW=on`, #9697, off unless set).** On lamp-52e6's own recording of 30 Nov (800 plays in voices no model trained on, replayed offline at the product's settings), heylamp-7 heard 340 of 400 calls and woke on 19 of 400 lines that weren't calls. 36 of the 60 missed calls scored 0.5 to 0.9, and 15 of the 19 false wakes began with other words ("OK Lamp", "Hey Lynn"). The voice's switch counts, for each line with a hearing at its start, the hearing's band and score and what the words began with ([switches.md](switches.md)): a shadow that changes no verdict and writes no words. The replay is `crates/name/examples/name_replay.rs`.

**Still open:** calls said while the lamp is answering (0 of 8 above), with a fix behind a switch that's off (#8907); and quiet real voices, which every model misses more often than loud ones, so the next model learns from real voices.

## Measured

Below is the first model, on what lamp-4ace's own microphone recorded on 2026-10-14
([attention.md](attention.md), "Hearing its name in its own sound"): six
recordings of 86 s, 44 lines played from a loudspeaker in eleven
synthetic voices with nobody in the office. This program was run over
each whole recording from start to end, 20 ms at a time, as it would
hear it live, on a development Mac. A call counts as heard if a hearing
began between 0.3 s before the line was started and 1 s after it ended.

| Score from which it counts | "Hey Lamp" (20) | A similar name (10) | Office talk (10) | "Lamp ơi" (2) | Heard with nothing being played |
|---|---|---|---|---|---|
| 0.9, before the echo canceller | 18 | 5 | 0 | 2 | never, in 520 s |
| 0.9, after it, which is what it is given on the lamp | 17 | 6 | 0 | 2 | never |
| 0.999, before | 11 | 3 | 0 | 0 | never |
| 0.999, after | 9 | 2 | 0 | 0 | never |

The 520 s include the lamp's own answers to the lines and the quiet
between them. What sets it off is a line that begins with a name like
its own: "Hey Lan", "Hey Liam", "Hey Lance", "Hey Mom", "Hey man". A
step took 2.3 ms on the Mac.

## On the lamp

On lamp-4ace since 04:12 on 2026-10-14, as `lamp-name.service` under the
lamp's ordinary user, kept to the board's two fast processors and a
little below ordinary priority, with `LAMP_BUS_AUDIO=on` in the voice's
unit. The three model files are in `/opt/lampOS/name/models`.

- **It starts in under half a second**: the models were loaded and run
  once on silence in 366 ms.
- **The sound arrives whole.** `mic2/audio` came 49.96 times a second,
  20.0 ms apart on average and 22.7 at most, 0.2 ms old on arrival, none
  missed (over 4 s, with `lamp-bus hz`). Over five minutes the part
  itself counted 750 steps a minute and no sound lost.
- **A step costs it 9.2 to 9.8 ms** for each 80 ms of sound: about an
  eighth of one fast processor, all the time the microphone is open.
- **Live, it hears what it heard in the recordings.** The same 44 lines
  played to the running lamp, which answered them as it does:

| Score from which it counts | "Hey Lamp" (20) | A similar name (10) | Office talk (10) | "Lamp ơi" (2) | Heard with nothing being played |
|---|---|---|---|---|---|
| 0.9 | 17 | 5 | 0 | 1 | once, in about 5 minutes (0.988) |
| 0.999 | 8 | 2 | 0 | 0 | never |

  A hearing was said on the bus 78 to 639 ms after the name began.

With it the lamp's health has six parts reporting.

## Not shown

- **A bare "Lamp".** It was trained on "Hey Lamp" and "Lamp ơi". Of eight
  played lines that began "Lamp," and nothing before it, on 2026-10-14,
  it reported a hearing in none
  ([conversation-latency.md](conversation-latency.md)). One syllable is
  little to go on, and the study found the same of every spotter it tried.
  A model of the same shape that also hears a bare "Lamp" was trained and
  measured off the lamp, to be tried in place of `name.onnx`:
  [bare-name.md](bare-name.md).
- **Resting on the lamp.** The bar is not yet set: the room's level and
  the quietest call at mic2 are to be read on lamp-4ace with the switch
  off, and the saving and a call's `name/rising` time measured with it
  on, with `sound_lost` staying 0 across starts and lamp-4ace's
  `net.unix.max_dgram_qlen` written down.
- **A person.** Every voice was synthetic and played through a
  loudspeaker near the lamp. Real voices, accents, distance and a full
  office are untried, and are what the classifier has to be trained for.
- **Enough lines to tell 17 from 18.** Forty-four lines, four of them
  Vietnamese.
- **What its one stray hearing was.** No sound is kept, so what the
  lamp's microphone held at that moment cannot be gone back to. It was
  between two played lines, while or just after the lamp answered.
- **Its own tests are small**: the rule for a hearing and the stop word
  (six, `said.rs`), the options and the report (fifteen, `main.rs`),
  resting (six), not its own voice (five), a moving body (eight), the rescue
  (two), the grids (six, `hear.rs`), and two from the review of 14 October;
  `examples/stop_words_replay.rs` has six more, which `cargo test` runs too
  (`test = true` in Cargo.toml).
  The models are not in the repository, so no test here runs them unless
  they are given (`tests/it/quiet_models.rs` and `tests/it/step_models.rs`,
  ignored);
  `lamp-name check` and the measurement above are what exercises them.
- **The classifier's training** is outside the repository and was one
  afternoon's work on generated speech. A version trained with similar
  names in its speech did worse on the lamp's microphone, not better.
