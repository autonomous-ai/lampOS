# The lamp's core loop: terms and architecture

Status: the target was approved by the product owner on 30 Nov 2026 ("i like this
architecture a lot. it seems to be more general purpose" and "let's build"). The
core loop is the first builder's (the lead, 30 Oct). The parent issue is #9152.
This page is the team's shared reference: update it when a step lands or a term
changes, in the same PR as the change.

Numbers on this page were measured on lamp-dbda on 30 Nov 2026 (stable 16936,
then 16977) unless a line says otherwise.

## Terms

| Term | What it is | Where | Speed | Examples |
|---|---|---|---|---|
| **Senses** | Programs that turn raw signals into topics | lamp-name, lamp-ears, lamp-eyes, lamp-controls, lamp-tasks | constant | a "Hey Lamp" score, a face and whether it's known, a tap, the slide's position, a task's progress |
| **Reflexes** | Instant automatic reactions, no thinking | on the lamp, inside each program | milliseconds | "Hey Lamp" detected → listening; the body perks up; the light shows listening; slide closed → microphone off; a tap → stop talking |
| **World state** | One shared picture of the moment, kept on the lamp (rule 3) | `lamp-world` → `world/state` (#9154) | 1–2 a second | "1 person, known, facing the lamp, not talking; the lamp answered 8 s ago; 1 task running" |
| **Policy** | Decides *whether and when* the lamp acts, never *what* it says | on the lamp: rules today, Jev only where it wins | milliseconds | a line 10 s after an answer → yes (the window); a reminder due while someone is talking → wait for a pause; a 7th nudge today → drop; slide closed → hold everything |
| **Fast thinking** | Speech-to-text → **DeepSeek** → a reply and simple actions → speech | lamp-voice (Deepgram, DeepSeek, ElevenLabs) | 1.5–2.5 s | "What time is it?" · "Make the light warmer" · "Timer for 10 minutes" · and deciding "this is big, hand it to the agent" |
| **Deep thinking** | An **agent** working in a loop with tools | lamp-tasks → **Hermes** or **OpenClaw** | seconds to minutes | "Find a good Italian place nearby and book it" · "Summarise my unread email" · "Plan my week" |
| **Actions** | Direct commands that do things | lamp-actions, lamp-body, the say socket, lamp-control | milliseconds | set the light, start a timer, nod, speak a line |
| **Feedback** | The person's judgement of what the lamp did | the app's thumbs, "no, I meant…" (#9147, not wired yet) | when given | 👎 on an interruption; "no, I meant the other lamp" |
| **Goals** | What the person wants over time; the Policy follows them | set by the person, or written by the agent when asked (not built yet) | rarely changes | "Help me focus 9–12" · "Remind me to drink water" · "Quiet after 22:00" |
| **Topic** | A named stream: one program publishes, any number subscribe, each with its own bounded queue | the lamp's bus | per topic | `voice/state`, `name/heard`, `humans/faces/tracked` |
| **Direct call (command)** | "Do this and tell me if it worked": a request with an answer | Unix sockets under `/run/lampos-*` | milliseconds | voice → lamp-actions "set the light"; voice → lamp-tasks "start a task" |

**Jev** is a decision model (TypeSafe `jev-1.13`), not a language model. It
takes a structured situation and a small multiple-choice question and returns a
choice with a probability. Today lamp-policy asks it about attention about 80
times a day on lamp-dbda, and **nothing acts on its answers**: it was taken off
the action path on 30 Oct (#4305), because the rules did better on the played
tests. It runs in shadow so the two can be compared.

**DeepSeek** is not a program on the lamp. lamp-voice (every answered turn) and
lamp-tasks' Hermes agent (long tasks) call it through the company relay, which
holds the provider account. The lamp holds only its own relay key.

## How they work together

"Hey Lamp, find me a good Italian restaurant nearby":

```
0.0 s   REFLEX         wake word → listening; body perks up; light shows listening
~0.6 s  POLICY         it's a call → yes (ms)
~2 s    FAST THINKING  DeepSeek: "needs searching" → hands to the agent, says "Let me look"
~30 s   DEEP THINKING  Hermes searches and compares → tasks/status → "I found three…"
+5 s    "book the second one for 7"  → POLICY: inside the 20 s window → yes
                       → FAST THINKING → hands to DEEP THINKING again → "Booked"
```

A water reminder comes due while the person is on a call:

```
SKILLS proposes "remind now" → POLICY reads the world state: someone is talking → wait
a pause → POLICY: yes → the lamp says the reminder → the 20 s window opens
"thanks, snooze 30 minutes" → FAST THINKING → timer set (no "Hey Lamp" needed)
```

## Communication: topics and direct calls

The lamp uses both, as ROS does: **topics for what is happening, direct calls
for "do this"**. The product owner agreed this split on 30 Nov.

- About 20 programs. On lamp-dbda: 110 topics, 19 publishing programs, about 40
  subscribers, 385 bounded subscriber queues, and 0 dropped messages.
- 32 direct-call sockets: actions, body (mood, gaze, lease), control, eyes
  (camera, frames, permit, who), memory, say, schedule, services, setup, skills,
  tasks and others.
- The device programs own capture and its privacy gates: lamp-voice for mic2,
  lamp-ears for mic1, lamp-eyes for the camera. Sound, words and pictures move
  only on explicit paths. For the programs in this loop (the voice, the eyes,
  the Policy and lamp-control), in the product, those paths are:
  - **On the lamp:**
    - mic2's post-echo-cancelled audio is the `mic2/audio` topic (16 kHz mono,
      20 ms blocks, `LAMP_BUS_AUDIO`, on in the product), read by the wake word;
    - camera frames go through lamp-eyes' gated local readers, not a bus topic.
  - **To the cloud, by the product's voice route** (`LAMP_VOICE_ROUTE=second`):
    - **sound to speech-to-text** (Deepgram, or the configured transcription
      socket), as PCM, for each line the voice transcribes. Today that's every
      line its detector opens; #9151 limits it to called lines and the 20 s
      window;
    - **words to the reply model** (DeepSeek): the line the lamp answers, with
      its context. The lamp's own answer goes to the speech service (ElevenLabs)
      to be spoken;
    - **a camera picture to the reply model** when the person asks the lamp to
      look: the eyes' full look (`LAMP_LOOK_FULL=on`), only while the camera is
      open, so never while the lamp is private.
  - **To the decision model's service, in shadow:** each utterance, as text, to
    the Policy's `--endpoint` ([policy.md](policy.md), "What is heard is sent to
    the decision model's service"). Nothing acts on it.
  - **Developer access,** which the owner turns on, to a paired computer on the
    local network that the owner granted. It can take the camera's pictures
    (`camera.snapshot`, `camera.stream`). Only with `LAMP_CONTROL_MICROPHONE=on`,
    off by default, can it also take the microphone's sound
    (`microphone.stream`, from `mic1/audio`). Both are refused while the lamp is
    private; camera privacy and the ring mark still apply
    ([control.md](control.md)).

  Each program's own doc is the full reference for its paths: a task's words go
  to the agent and its model ([tasks.md](tasks.md)), and each path not shown
  here, with its switch, is in its program's doc. Everything else other programs
  see is a summary.
- The gap: direct calls and their results are invisible to other programs. #9145
  publishes each one as an `actions/done` event (no content).

## The voice, in detail

Subscribers and rates as measured live on lamp-dbda at 21:03 on 30 Nov. Some
programs subscribe only while they run a step: setup also reads `voice/heard` and
`voice/said` during setup.

| Publisher | Topic | Subscribers | How often |
|---|---|---|---|
| lamp-voice | `mic2/audio` | lamp-name | 50/s |
| lamp-name | `name/rising` | lamp-voice | per possible call |
| lamp-name | `name/heard` | lamp-voice, lamp-body, lamp-expression, lamp-policy, lamp-control, setup | per call |
| lamp-voice | `voice/line` | lamp-control | per line |
| lamp-voice | `voice/heard` | lamp-control, lamp-expression, lamp-policy, lamp-skills, lamp-update | per line |
| lamp-voice | `voice/state` | lamp-control, lamp-expression, lamp-policy, lamp-skills, lamp-update, setup | on change, plus a 1 s heartbeat in the source (0.4/s measured) |
| lamp-voice | `voice/said` | lamp-expression, lamp-policy, lamp-update | per answer |
| lamp-voice | `voice/sound`, `voice/progress`, `voice/activity` | lamp-expression | per answer, 12.5/s, on change |
| lamp-voice | `voice/mute` | lamp-control, lamp-expression, lamp-update | 1/s |
| lamp-voice | `voice/privacy` | lamp-control, lamp-ears, lamp-seen | 92/s |
| lamp-voice | `room/state` | lamp-expression, lamp-policy | 1/s |
| lamp-controls | `controls/state`, `controls/touch`, `controls/gesture` | lamp-voice, lamp-control, lamp-expression, setup | 49/s, per touch |
| lamp-ears | `ears/level`, `ears/classes`, `ears/sudden` | setup, lamp-control, lamp-skills, lamp-expression | 10/s, 2/s, per sound |
| lamp-tasks | `tasks/status` | lamp-voice, lamp-skills | on change |
| lamp-policy | `policy/decisions` | lamp-skills | per decision |

**Starting a conversation.** Under `LAMP_SIMPLE_CALL` a conversation starts only on
the "Hey Lamp" detector (Hey, Hi or Hello Lamp; "OK Lamp" is not a call), a tap or a
computer's turn. The transcribed words decide nothing. For 20 s after the lamp's
own words, after an answer *and after its own reminders*, the person just talks
(the product owner's ruling, #9133).

**Body language.** lamp-expression listens to 16 topics, plus optional ones (18 on lamp-dbda): the voice's state, sound
and activity, faces, touch, sudden sounds, the room. It sends the pose on
`expression/body` to lamp-body, which moves the servos and reports
`body/joint_states` at 12.5/s. A move the reply chose (a nod, a look) is a direct
call to lamp-body. The light ring is drawn by lamp-voice's ring worker from the
same voice states.

**Speech-to-text today** starts streaming a line when the voice detector opens
it, before the wake decision. On lamp-dbda over 8 hours that was 125 lines sent
for 8 answers. #9151 sends a line only after a call or inside the 20 s window,
with no slower answers.

## Who decides what today

```
 SENSES                    DECIDERS (each with its own rules)              ACTORS
 lamp-name (wake) ─┐        lamp-voice: answer? ──────► DeepSeek ──► reply / actions ─┐
 lamp-ears ────────┤        lamp-skills: remind / nudge? ─────────────► speaks ───────┤
 lamp-eyes ────────┼─topics─► lamp-expression: body language ─────────► body / light ─┼──► the person
 lamp-controls ────┤        lamp-body: perk up (reflex) ──────────────► servos ───────┤
 lamp-tasks ───────┘        lamp-policy (Jev): attention ──► logged only              │
                    ◄──────── no shared picture · no feedback · no goals ◄────────────┘
```

Each program decides for itself, so they can clash: on 30 Nov a reminder opened
the 20 s window during a played-clip test and the lamp answered 61 clips in 6
minutes. That was fixed in the test kit, not the product.

## The target

```
 SENSES ──topics──► WORLD STATE  (one shared picture: who's here, who's talking to whom,
                                  when the lamp last spoke, tasks running, privacy, time)
                         │
 REFLEXES stay local & instant: wake word · privacy cut · perk-up · light follows voice
                         │
 programs PROPOSE ──► POLICY (one chooser: rules first, Jev where it wins) ◄── GOALS
  voice: "answer this"        │ grant / hold
  skills: "remind now"        ▼
  seen: "remark"         ACTORS: voice (DeepSeek: what to say) · agent (Hermes/OpenClaw: long tasks)
  greeting: "hello"              · body · light · actions
                              │
                         actions/done ──► FEEDBACK (thumbs, "I meant…") ──► Policy retrained weekly, offline
```

**The agent sets goals, slowly; the Policy follows them, fast.**

```
 AGENT (deep thinking, slow) ── writes / updates ──► GOALS & rules  ("help me focus 9–12": no nudges then)
                                                         │ read
 REFLEXES (instant) ─────────────────────────────────────┼───────────────► act
 POLICY (fast chooser, every moment) ◄── world state ────┘ ──► grant / hold
 DeepSeek (fast thinking) ──► what to say · simple actions · "hand this to the agent"
```

- The agent decides what matters, occasionally or when asked.
- The Policy decides when to act, constantly.
- DeepSeek decides what to say.
- Reflexes just react.

The agent is not the Policy: it is slow (seconds to minutes), costs a call each
time, stops when offline, and could be talked into things by whatever is said in
the room.

## Rules: what unlocks the best experience

The product owner, 30 Nov: "relax. focus on delivering the best experience …
these rules, do they enable the best experience? if not, revise these rules."
So every rule here is judged by one question: does it make the lamp better to
live with?

1. **Design for the one person at a desk.** It's the main use. A change must make
   their experience better, measured on a real lamp, or be invisible to them
   while it helps elsewhere. Two-person and test-rig results never cost them
   anything (#9133).
2. **Feel alive and timely.** Reflexes react instantly and never wait on the
   Policy. Speed is part of quality, not the whole of it: aim for the first
   answer audio within about 1.5 s. A few hundred ms more is fine when the answer
   gets clearly better (more context, fewer mistakes). "Start thinking before you
   finish" should more than pay for it.
3. **Smart, and private where it matters.** Sensing and recognition run on the
   lamp, and the face store never leaves it. Sound, words and pictures leave the
   lamp only for a job that needs them, on the paths named under Communication.
   Each has its switch, and the slide stops sound and pictures at the source.
   The paths:
   - speech-to-text;
   - the reply model: words, plus a picture when asked to look;
   - the decision model's shadow;
   - a task's agent;
   - developer access, to a paired computer the owner granted.

   #9151 narrows what goes to speech-to-text to called lines and the 20 s window.
   *On the lamp*, the world state may carry whatever makes the lamp smarter: who
   is here (a known person's name), what was just being talked about. Each cloud
   path gets only what its job needs.
4. **Ship fast, safely.** Every change has an off switch and is measured on and
   off on a real lamp. A clear win ships on its evidence (two reads and the gate).
   Only real trade-offs (a gain here for a loss there) go to the product owner.
5. **The Policy runs on the lamp.** Its rules answer in milliseconds, and Jev is
   used where it wins. If the Policy is down, programs fall back to their own
   rules, so the lamp never goes deaf or stuck.
6. **General purpose.** The world state, proposals, the Policy, `actions/done`,
   feedback and goals live in the OS layer (typed messages in `crates/msgs`), so
   another robot reuses them and changes only its senses and actors.

## Steps

| # | Step | Issue, PR | Owner | Status (1 Dec) |
|---|---|---|---|---|
| 1 | Every direct call publishes `actions/done` (no content) | #9145 | Builder #3 | in progress |
| 2 | `lamp-world` publishes `world/state` (`LAMP_WORLD`, off); lamp-voice adds a short "what I know now" to DeepSeek's turn (`LAMP_VOICE_WORLD_CONTEXT`, off) | #9154; PRs #9161 and #9164 | first builder | in review |
| 3 | Propose and grant for the lamp's own initiative: reminders, nudges, greetings, remarks, task news. One budget (1 an hour, 6 a day), never while someone talks, never with the slide closed. Skills ask on `skills/ask`, and `lamp-policy --gate --gate-by-rule` decides by rule at once | #9152; PR #9160 | first builder | in review |
| 4 | The voice proposes "answer this" with today's exact rules moved into the Policy (under 10 ms added), then Jev if it wins. First as a shadow: each verdict goes beside the Policy's and is never waited on (`LAMP_VOICE_ASK_POLICY`, off) | #9146; PR #9164 (shadow) | first builder | shadow in review |
| 5 | Feedback as a topic: the app's thumbs and spoken corrections, tied to the action they judge. Implicit signals come first, counted from the journals (off, not yet a reward) | #9147; #9158 (PR #9163) | Mobile, voice; Tests | implicit rows in review |
| 6 | Goals set by the person, or by the agent when asked: the Policy keeps them (`goals/set`, `goals/state`), and the voice sets them, kept only once `goals/state` confirms (`LAMP_VOICE_GOALS`, off) | PRs #9160 and #9164 | first builder | in review |

**Measures, kept on the scorecard:**
- interruptions an hour;
- the nudge budget kept across every source;
- one-person rows never below stable;
- two-person side talk left alone;
- speech end to first answer audio, unchanged.

**Timing lines (#9199).** The A/B's lamp-side gate reads two journal lines, each
the journal's whole message, times on CLOCK_MONOTONIC in decimal nanoseconds,
counts and names only:

```
turn-clock v=1 boot=<boot_id> pid=<pid> turn=<request id> attempt=<n> loop=<on|off> ask=<ask id|na|none> final_ns=<u64|none> ask_ns=<u64|na|none> grant_ns=<u64|na|none> request_ns=<u64|none> first_write_ns=<u64|none> outcome=<answered|held|ended|failed|cancelled>
grant-clock v=1 boot=<boot_id> pid=<pid> ask=<ask id> turn=<request id|none> recv_ns=<u64> sent_ns=<u64> verdict=<grant|hold> by=<rule|jev|fallback>
```

lamp-voice writes one `turn-clock` line for each chat attempt of each request,
when the request ends (`crates/voice/src/turn_clock.rs`); lamp-policy writes one
`grant-clock` line for each ask from the voice as its verdict is published, only
while the voice's loop reads its answers (a `voice_turn_clock` subscriber on
`policy/decisions`). The ask is the request's whole line on `voice/heard`, by that
message's number there.
`na` is for `loop=off` (`LAMP_VOICE_ASK_POLICY` not `on`); `none` for what did not
happen. The gated segments are `request_ns − final_ns` (both arms) and
`grant_ns − ask_ns` (loop on). Logging only: nothing waits on them.

**Related:**
- #9133: the window after the lamp's reminders stays.
- #9151: speech-to-text only after a call or inside the window.
- #9144: the microphone level. Quiet speech loses more calls than clipping does, so measure quiet and far calls first.
