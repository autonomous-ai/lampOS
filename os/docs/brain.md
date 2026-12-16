# The lamp's brain and the human brain

The product owner, 15 December 2026: "you and i designed v2 similar to human brain. let's create a mapping of
terminologies of human brain and our design ... and review that doc to see what else we can learn from the human
brain and apply to our robot brain."

This page is that map, what it teaches, and the designs that follow from it. The product owner owns the design of
the brain. Each design below is a goal in the Brain section of the goals (`team/goals/Goals.md`), and gets its own
section here when it is written.

## How to read it

- The brain facts are textbook level. System 1 and System 2 are Kahneman's terms from psychology, and the predictive
  brain is a theory; neither is a brain part.
- The analogy is a guide, not a specification. A design earns its place by what a person at the lamp feels, and
  nothing here ships without a real-person session at a lamp.
- One conductor stays the rule: System 1 (the voice with a fast model) decides what the lamp says and does, and
  System 2 (the task agents) does the work it hands over. The designs below feed System 1 state, or act below it
  as reflexes. None is a second judge, a list of rules or an on/off switch.
- How the lamp is built today is in [architecture.md](architecture.md); the creature it is meant to be is in
  [creature.md](creature.md).

## The map

23 parts: 9 are a strong fit today, 10 partly, 4 are missing.

| Brain | Its job | Ours today | Fit |
|---|---|---|---|
| Senses, sensory cortex | Turn light, sound and touch into meaning | `lamp-eyes`, `lamp-ears`, `lamp-controls` (touch), `lamp-air`, `lamp-seen` (activity) | strong |
| The "cocktail party" effect | Hear your own name through noise | `lamp-name`: "Hey Lamp" | strong |
| Thalamus | The relay station; filters what gets through | the bus and `world/state`: relays everything, filters nothing, no single focus | partly |
| Spinal cord, brainstem | Reflexes: act before thinking | look up at its name, startle, stop talking on a tap, the privacy slide's cut | strong |
| Hypothalamus | Body clock, balance, drives (hunger, tiredness) | `lamp-health` and the self-test, night limits, night sleep; no drives | partly |
| Amygdala | Fast feelings, before thought | the startle only; reading a person's mood is in progress | missing |
| Dopamine, noradrenaline, serotonin | Global dials: energy, mood, alertness | `lamp-mood` (energy, warmth, attention, [mood.md](mood.md)); only the breath and the idle moves read it | partly |
| Hippocampus | Records the day, replays it in sleep | `lamp-memory`'s nightly pass and weekly chapters, partly on ([memory.md](memory.md)) | partly |
| Cortex memory | Facts, faces, voices | kept facts about a person, known faces, voice prints | strong |
| Procedural memory | Skills and habits | skills and moves; no habits | partly |
| Prospective memory | Remembering to do things later | `lamp-schedule`: reminders and timers | strong |
| Working memory | Holding the current thought | the chat's context; the 20 s follow-up window | strong |
| System 1 | Fast, intuitive talk and action | the conductor: the voice with a fast model | strong |
| System 2 (prefrontal cortex) | Slow, deliberate planning | task agents such as Claude Code, Codex, OpenClaw and Hermes, through `lamp-tasks` | strong |
| Prefrontal inhibition | Stopping yourself | mute, quiet hours and cooldowns, in several places | partly |
| Basal ganglia | Go or no-go on each action; learns from reward | `lamp-policy` and its small decision model, used only for the hello | partly |
| Anterior cingulate | Notices "that went wrong" | only our tests notice, afterwards (the awkward-moments measure) | missing |
| Cerebellum | Timing, smooth movement, prediction | motion playback and the lean check; turn-end timing | partly |
| Motor cortex | Movement programs | `lamp-body` (21 moves), `lamp-expression` (glances, nods, [expression.md](expression.md)), the breath ([alive.md](alive.md)) | strong |
| Social brain | Reading others' attention and feelings | who faces the lamp and whose mouth moves; mood reading in progress | partly |
| Default mode network | The mind at rest: daydreams, plans | nothing: idle is only the breath | missing |
| The predictive brain | Always predicting; surprise grabs attention | a snapshot of now, with no expectations | missing |
| Body schema | The brain's map of its own body | a hardware description that nothing reads at start | partly |

## What the brain teaches

**The main lesson: the brain's deciders run on state, not rules.** Needs, expectations and feelings. Give System 1
that state and ad hoc rules have nothing left to do. `world/state` says what is out there now; it should also say
how the lamp is (needs, mood, body), how the person is (mood, focus), and what the lamp expected.

1. **Drives (hypothalamus).** A few slow needs, such as company, rest and curiosity, that build and are met. The
   lamp speaks because it wants company and the person looks free, not because a trigger fired. A met need goes
   quiet, so "at most one unasked line an hour" needs no rule. The character sets how needy it is.
2. **Surprise (the predictive brain).** Learn a person's rhythm and speak on what is different: here late, no
   break in three hours.
3. **Fast feelings and mood everywhere (amygdala, the dials).** Light and posture react to how a person sounds and
   looks in about 0.3 s, before any words. The voice reads the lamp's mood too: its length and its tone.
4. **The body answers first (cerebellum).** People reply in about 0.2 s, because they predict the end of a
   sentence. The lamp's first sound took 1.25 s at the median in the release gate of 15 December. A nod or a pulse
   of light at 0.2 s, then the words.
5. **An idle mind and a fuller sleep (default mode, hippocampus).** Alone: connect memories, prepare tomorrow,
   keep one thought to share. At night: keep what mattered and let the rest fade.
6. **Noticing its own mistakes (anterior cingulate).** Catch "that went badly" as it happens (the person repeats
   themselves, says no, cuts it off), repair it on the spot, and learn from it on that lamp.
7. **Habits (basal ganglia).** Asked three times: offered as a routine. Solved once by System 2: a skill that
   System 1 runs fast and cheap.
8. **One focus of attention (thalamus).** One published "what I am attending to" that the gaze, the ears and the
   voice all follow, and a filter on what reaches System 1.
9. **Body schema.** The cortex is general; reflexes and movement programs belong to the body. The same split makes
   the OS general: a portable core brain, each robot bringing its drivers, reflexes and moves, and a description
   that tells the brain what body it has.

Also worth keeping: a go or no-go that is learned from each person's reactions (System 1 decides what, a thin guard
decides whether now); imprinting (the first days are for learning a new person fast); and forgetting on purpose
(memories fade unless used or felt).

## The designs

Each is a goal in the Brain section of the goals. A design is done when it is written here and agreed by the
product owner and the two leads: what it does for a person, the one program that owns it, its topics in and out,
what it replaces, and how it is measured with a real person at a lamp.

| Design | From | State |
|---|---|---|
| The brain map | this page | done, 15 December 2026 |
| Drives | hypothalamus | not started |
| Surprise | the predictive brain | not started |
| Fast feelings | amygdala, the dials | not started |
| The body answers first | cerebellum | not started |
| The idle mind and sleep | default mode network, hippocampus | not started |
| Noticing its own mistakes | anterior cingulate | not started |
| Habits | basal ganglia | not started |
| One focus of attention | thalamus | not started |
| The body schema | body schema | not started |
