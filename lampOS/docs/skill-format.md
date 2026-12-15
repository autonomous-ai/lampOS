# The skill package format, versions 1 and 2

A skill is a folder the lamp runs without writing code: rules that say
**when** (triggers and conditions) and **what** (steps). This page is that
folder's public format, for people who write skills outside
lampOS and for the Store, the SDKs' `lamp skill check` and the app's
install screen. It describes today's format as `lamp-skills` reads it. Its
shape is [`skill-format.schema.json`](skill-format.schema.json), and a test
keeps every skill in the repo valid against it
(`crates/skills/tests/it/format.rs`).

It speaks the words of the [programming protocol](control.md): its
**events**, **actions** and **grants**. A rule in a skill and a call from a
paired computer name the same things and need the same grants.

[skills.md](skills.md) is the design and every rule's reason. This page is
the reference. Where they differ, the code wins and both are fixed.

## The folder

```
my-skill/
  SKILL.md          # name and description (front matter), and any notes
  skill.toml        # the rules: format 1, or 2 with format = 2
  moves/NAME.json   # the skill's own recorded moves (optional)
  sounds/NAME.wav   # short sounds, 3 s at most (optional)
  lights/NAME.toml  # named lights (optional)
  shows/NAME.toml   # a light show of 2 to 30 frames (optional)
```

A packaged skill adds `lamp-skill.json`, with `format: 1`, the skill's
`version` and the SHA-256 of every file, and a signature,
`lamp-skill.sig` ([skills.md](skills.md), "Core and installable skills",
`crates/skills/src/package.rs`): the Store's, or for a package its author
shares, the author's own, carrying their public key (`lamp-skills pack
--key-file KEY --author`; skills.md, "A shared package"). A folder with a `run.py`, or any script,
is refused: script skills are a later format, except the `scripts/` of a skill whose `[[do]]` has a
`task = { task, run }` (with an optional `tell = "once_while_holding"`: what the agent found is
told once while it holds and again only after a run finds it not holding, the agent answering a
lone dash; with `LAMP_WATCH_HOLDS` on, the product's, it holds only when the agent's answer starts
with `holds:` (not followed by a denial such as "no" or "not yet") or the lamp's model judges its words say so, and unsure words are never told
unasked, #10046; written by a voice make for a watch on the lamp's clock, its draft's shape or, with
`LAMP_MAKE_WEB_JUDGED`, the request's meaning telling it a watch (#10046), and any skill may write it,
#8079; skills.md, "Told once until it stops holding") or a `run = "scripts/main.py"` step
(in either format, with its top-level `grants`; skills.md, "A skill's task" and "A skill's `run` step"):
`lamp skill check` holds that as the lamp does, and a push may carry it. `lamp-skills pack` refuses a
task whose words are empty, longer than 120 characters or not plain (#7874).

**`SKILL.md`** starts with front matter between two `---` lines. Two keys
are read and both are required:
- `name`: the folder's own name, 1 to 64 characters of `a-z`, `0-9` and `-`;
- `description`: one line, what the skill does.

One more is read when there: `when`, one line of at most 200 bytes saying
only when the model calls the skill's tool and when not, and any rule on
what the lamp says as it calls. The voice
lists it in place of the description (#6218, skills.md, "Tools for the
model"); a longer one is left out with a journal line, and the skill loads as without it.

**A made skill's `SKILL.md`** (#8157; made by the lamp's agent with
code of its own, never a built-in, Store or pushed skill's) has three more
sections, each a `## ` heading with lines under it, which the voice checks
before it keeps it ([skills.md](skills.md), "A made skill is made once and
whole"):
- `## Uses`: each script or lamp-services tool it uses, and its arguments;
- `## Result`: where each script's result is (what it prints, a file);
- `## Answer`: what is said aloud, in one to three plain sentences: the
  agent's final answer is only the spoken summary, or, only in a skill the
  person's words start, a script says it with `lamp.say` and the agent
  answers a lone `-`.

Its code is in one of two step kinds: `run = "scripts/main.py"`, a script
that does the whole job and says its own lines, run with no agent (the key
is #8158's), or `task = { task, run }` when each start needs the agent to
sum up (`tell = "once_while_holding"` beside them for a watch told once
while it holds, as above).

**A made skill a time, an event or a repeat starts (any `[trigger]` but a
hand's) speaks only through the lamp's told answer** (#8610): its `[[do]]` is a
`task` step, its scripts print what they found and never call `lamp.say`,
`lamp.sound`, the speaker or `control.sock`, and its `grants` never name
`speak` or `speaker`. Its agent's last answer is what the lamp tells the
owner, once, only when the owner is alone in view, no voice has been heard
for a minute, and it isn't quiet hours ([skills.md](skills.md), "A skill's
task"). The voice refuses such a made skill by what it may do, a `run`
step or a code step granted `speak` or `speaker`, before its check and its
try (`made_skill::told_only`), so a repair reshapes it. A script that calls
`lamp.say` with neither grant is not refused at the make; lamp-control
refuses its say at each run. The volume is not speaking: a trigger skill
whose code only sets the volume is granted `volume`, which lamp-control's
`volume` op needs (`speak` holds it too), and is kept. `lamp-skills pack`
refuses by the same rule, so the agent's own check learns the shape before
the keep. A `run` step,
and code that says its own line, are only for a skill the person's own
words start, or one only a hand on the lamp starts: every trigger on
`controls/touch`, `controls/pet` or `controls/gesture` (a touch, a pat, a
button press), the person at the lamp asking, whom the told answer would
answer a minute late (#8651). A pet or a bump starts such a skill too.
In a told-only skill, a fixed `say` whose words hold a number or a date (a
digit, an English number word, a weekday or a month) is refused too: this
answer changes, so compute it when the skill runs, a task step whose
script prints it (#8651; a constant line like "Time to stretch!" stays a
`say`, as do `remind` steps; [skills.md](skills.md) has the word list). Fixed `say` and `remind` steps are as before.

Other front-matter lines and the body are for people.

**`moves/NAME.json`** is a recorded move, held to the body's own check
(`lamp_body::moves`). The joints, the bounds and the timing are in
[body.md](body.md), "Moves from files". It is at most 256 KiB, and its
inner `name` is `NAME`.

**`sounds/NAME.wav`** is 16-bit mono PCM at 24 kHz, 3 s at most, within the
voice's loudness bounds (`lamp_voice::say::read_sound`).

## Versions

- **The format:** a top-level `format` key in `skill.toml` says which
  rules it is written to, 1 or 2 (`lamp_skills::FORMATS`).
  - Left out, it is format 1. Every repo skill is format 1, and needs no
    change.
  - A format the lamp doesn't read is refused by name, never guessed at:
    "format 3 is not one this lamp reads (1 or 2)". A lamp built before
    format 2 refuses the key itself, as it refuses every key it doesn't
    know.
  - The two differ only in `look` ("The camera", below). Every other key
    means the same in both.
  - A package's `lamp-skill.json` says `format: 1` for the package's own
    shape (its files and their sums), whichever format its `skill.toml` is.
- **The skill:** `version`, as `MAJOR.MINOR.PATCH` (no leading zeros, at
  most 9 digits a part). Required in a package and for an add-on.

## `skill.toml`

TOML. Every table refuses a key it doesn't know: a misspelt key is an
error at load, never ignored. Durations are a whole number and a unit
(`500ms`, `20s`, `5m`, `1h`); times of day are `"HH:MM"` in the lamp's own
zone, and a window `{ from, to }` may cross midnight.

The schema is the published form, a little stricter than the parser in
three places, which a package shouldn't rely on: the parser also takes a
leading `+` on a duration's number and an empty `[[trigger]]` list, and it
counts every length in bytes where the schema counts characters, so words
outside ASCII can pass the schema and still be too long on the lamp.

### Top level

| key | type | |
|---|---|---|
| `kind` | `"installable"` (default), `"addon"` or `"core"` | `core` comes with the lamp and only it may use the core grants. An `addon` only proposes (see "Add-ons") |
| `version` | string | `MAJOR.MINOR.PATCH` |
| `enabled` | bool, default `true` | |
| `needs` | list of strings | what the skill needs of the lamp (for the Store's listing) |
| `tool` | `[a-z][a-z0-9_]{0,47}` | a function the model may call to run the steps. Its description is `SKILL.md`'s, at most 1024 bytes |
| `still` | 1 to 256 bytes | with `tool`: what the model is told while a run that holds no pose is under way |
| `asks` | list of at most 8 strings | with a `tool` that has no `[choice]` and no `[flag]`: the phrases that ask for the skill, each 2 to 8 words of letters, digits and apostrophes with one space between, none listed twice whatever its case, and none whose shape is ordinary speech: a negation or a question, a stop, the lamp's own words or its first-round rules' phrases, or only words said around an ask (`lamp_voice::skill_named::ask_refused`); one that holds another skill's name is left out of the tools file. A made skill never gives it, unless `LAMP_MADE_SKILL_ASKS=on`: then a skill made here (`made: here`, never one from the Store, pushed or added from a file) may give at most 3, with no tool and with or without a trigger, the words the person named to start it (each with two words of its own past a greeting or a "please", never another skill's ask or holding another skill's name, `made_skill::made_asks`, `made_skill::asks_taken`); lamp-skills lists them in its tools file as `made_asks`, by the skill's name, and a heard line that is one runs the skill now through the voice's run now (`lamp_voice::made_run`). An uploaded `SKILL.md`'s trigger phrases are its tool's asks with the same switch. A heard line that is one of them, said plainly ("take a photo", "Lamp, can you take a photo?"), calls the tool in code with `LAMP_SKILL_NAMED=on`, as its name said does ([skills.md](skills.md), #6772) |
| `most_a_day` | 1 to 24 | the most runs it starts itself in a local day |
| `[permissions]` | table | what it may read and do: see "Permissions" |
| `[trigger]`, `[[trigger]]` | table, or a list of them | when it starts itself |
| `[[while]]` | list | conditions that must hold for a trigger to start it |
| `[ask]` | `{ policy }` | the ask policy a trigger's run is held to. Required with a trigger, unless an add-on or a core `sleep` skill |
| `[choice]`, `[flag]` | | the tool's one argument: a named value, or yes or no |
| `[again]` | `{ within, if_heard, told }` | when the tool is called again soon after it ran |
| `[quiet]`, `[active]` | windows | local hours when it never starts itself, or the only ones it may |
| `[budget]` | `{ group, per_hour 1–6, gap, give_back_unsaid }` | runs an hour shared by every skill of the group; `gap` (1 m to 1 h), the least time between two of them; `give_back_unsaid`, a run that said nothing gives its place back (#5207) |
| `[rest]` | `{ after_ignored 1–5, within }` | rests until the next morning after runs nobody noticed |
| `[present]` | `enabled`, `trigger`, `while`, `most_a_day`, `active`, `quiet`, `budget`, `rest`, `ask`, `do` | each key stands in for the file's own, whole, as the lamp loads it (#5207) |
| `[stop]` | `{ tool, about, when?, group?, apart?, per_day?, kind? }` | a function the model calls to snooze it or turn it off; `when`, at most 200 bytes, as `SKILL.md`'s (#6218); `group`, in a skill with no `[budget]`, shares the function with the skills under the skills folder naming the same group, and with a `[budget]` group of the same name, with no limit (#7401; the wellbeing nudges, the owner, 27 Nov); `apart`, only with `group`, 1 s to 1 h: a member never starts within the largest `apart` any member names of any member's start, its own included (#9053), save the 30 s retry of its own line never heard (a line let pass behind the slide or a mute counts as heard), held back with its chance kept and taken once it has passed, if its trigger still holds, with no count an hour; a line never heard keeps its mark; the mark is kept across a restart; nor within a minute after the person talked with the lamp (#9053: the ten wellbeing nudges, `60m`); `per_day`, only with `apart`, 1 to 48: the most lines a local day the members of the `apart` group start between them, by the least any member names, the next due line dropped once reached; a line never heard gives its place back; the day's count is kept across a restart, and it and the `apart` mark begin again at a reboot or when the local day moves (#9053: the ten wellbeing nudges, `6`); `kind`, a lowercase letter then lowercase letters, digits and single hyphens between them, at most 32 bytes: the word a shared stop function's `kind` names this skill by, beside its name (#6543) |
| `[apart]` | `{ group, for, per_day? }` | in a skill with no `[budget]` and no `[stop] apart` (#9053): joins the `[stop] apart` of `group` from outside its `[stop] group`, `for` 1 s to 1 h: held by and holding its members as one of them, a minute after a talk too; `per_day`, 1 to 48, as `[stop] per_day` (the four seen reactions: `wellbeing`, `60m`, `6`) |
| `[search]` | `{ looks 1–8, give_up, found, note, walk, looked }` | a search a person asked for, its looks and what the model is told past the last (look-for-things) |
| `[history]` | `{ topic = "room/presence", within, words }` | the room's presence over the last hours, for the model (who-was-here) |
| `[watch]` | `{ every, asked_within, if_heard, most, mark, words }` | a watch the skill's tool turns on and off, with a faint `mark` light while on (guard-mode). Needs `light`, `messages` and `known_faces`; no trigger and no steps |
| `[[do]]` | list | the steps |

A skill needs a trigger or a tool, and at least one step. It says, sounds
or cues at most once a run. Its `[[do]]` steps all start together, never one
after another: a light's `for` holds that light and does not wait. Colours in
turn are a light show (`show`), or a `task` step's code.

**The lamp's own tables.** `[unplug]`, `[onboarding]`, `[hold_to_sleep]`, `[startle]` and
`[body_reflex]` need a core grant (`prepare_unplug`, `onboarding`, `hold_to_sleep`, `startle`,
`body_reflex`), so only a `kind = "core"` skill may have them. `[limits]` (needs `output_limits`),
`[news]` and `[reminder]` (each with its `say = { from = … }`) are used
only by the lamp's own skills today. Each is checked by the part that reads
it, and the schema doesn't look inside them. They aren't part of the public
format.

The body embeds each `[body_reflex]` definition at build time. The installed
skill must match the embedded definition for its folder name. Its only
other entries are `needs = ["body"]`, `kind = "core"`,
`version = "1.0.0"` and `core = ["body_reflex"]` under `[permissions]`.
The body runs the reflex. The skill cannot attach a trigger, tool, steps
or extra permissions.

On the second voice route, the lamp sends the loaded skills’ declared ask phrases as speech-to-text
key terms on each new connection. Its existing terms have priority within the provider budget.
A short line can start a skill by a near match to a whole declared ask. A leading address such as
“Hey Lamp” or “A lamp” can drop away. Only the opening word can differ in spelling. Every following ask word must match exactly and
in order, with at most one extra internal filler and an exact identifying word. For example, “play in my evening” can
match “plan my evening”. If two skills fit, neither starts by this rule. Names keep their existing
matching rules.

### Triggers: the events

A trigger names a bus topic and a test of it. The topics a public skill
uses are the protocol's events, read where they come from:

| protocol event | the trigger | grant |
|---|---|---|
| `person.arrived` | `topic = "humans/faces/tracked"`, `when = "appears"` | `look` (today: the topic) |
| `person.left` | the same, `absent_for = "…"` | `look` (today: the topic) |
| `person.stood_up` | `topic = "room/stood_up"` | `look` (today: the topic) |
| `person.facing` | (no trigger yet) | `look` |
| `phrase.heard` | (no trigger yet: a tool's `[again].if_heard` reads `voice/heard`) | `hear` (gap) |
| `name.heard` | `topic = "name/heard"` | `hear` (today: the topic) |
| `sound.heard` | `topic = "ears/classes"`, a `field` test on the class | `sound` (today: the topic) |
| `time` | `topic = "clock/local"` with `field` and `during` | none |
| `lamp.changed` | `topic = "voice/state"`, `lamp/pause`, … | none |
| `touch` | `topic = "controls/touch"` (night-sleep's wake, and a `[[while]]`'s `broken_by`) | none |
| `button` | `topic = "controls/gesture"` | none |

Keys of a trigger:
- `topic` (required) and a test:
  - `field` (a dot path into the message) with one of `equals`, `above` or
    `below`;
  - or, on `humans/faces/tracked` alone, `present` or `near` (0 to 1, the
    face's share of the picture's height).
- `when`: `appears` (the test turns true), `present` (it is true;
  default), or `changes` (with `changes`, 1 to 8 field paths).
- `name` (`[a-z0-9_]{1,64}`), for a step's `on` and for `yields_to`.
- `each` and `key`, together: one start per value of `key`.
- Timing: `for` (the test holds this long), `absent_for`, `gap`,
  `cooldown`, `wait` (at most 1 h), `rise = { by, within }`,
  `rearm` (`"leaves"`, `"ends"`, `{ above | below, for }`, or `{ still }`
  alone on a trigger with a `rise`, 1m to 1h: again only once the field has
  not risen for that long, #7668).
- `lively = true`: its `cooldown` and `rearm` follow the energy level
  ([skills.md](skills.md)); level 1 as written.
- `during` (a window), `days` (with `during`: `["mon", "fri"]`,
  `"weekdays"` or `"weekend"`, the days the window opens on),
  `once_per_day` (with a `name` and `during`), `unless_heard`.
- `yields_to = { skill, trigger }`: it gives way to another skill's
  trigger.
- `sooner = { topic, field, above, for }`: a shorter `for` while that
  topic's field is above the line, on a trigger with a `for` (#3709).
- `instead_of = "NAME"`: with `once_per_day`, this trigger's run takes the
  chance of a later trigger of the skill on the same topic, whose cooldown
  begins then: one run, not two (#5207, Welcome back's day's first hello).
- `stands_in_for_group = true`: with `follows`, in a skill with a
  `[budget]` group, this word stands in for the group's other nudges: while
  it is still to come their due chances wait (never a `warning`), and their
  cooldowns begin with the word. A window that closes without the word
  holds nothing again until it runs (#5620, Quiet focus's until the owner,
  27 Nov, when it left the `[budget]`: no shipped skill has it now).

A `[[while]]` condition takes `topic`, `field`, `equals`, `not_equals`,
`above`, `below`, `for`, `present = true` or `faces_at_most` (1 to 8) on
`humans/faces/tracked`, `unknown = "holds"` or `unknown = "holds_stale"`
(#6543: also holds on a value that has run out), `through` with
`broken_by`, and `drops_kept = true` (#6543, #7668: only on `voice/privacy`,
a field's test without `for` or `unknown`; the slide is told by lamp-skills on
a change, never subscribed, and its closing drops every chance the skill
keeps for its `wait`, and a `rise` forgets what it read before).

### Steps: the actions

Each `[[do]]` is one step: one of the kinds below, and the modifiers
`on` (a trigger's `name`), `after = "say"` (it waits for the say before
it) or `if_choice` (the tool's values it runs for).

| protocol action | the step | grant |
|---|---|---|
| `gesture` | `body = { gesture = "nod" }`, or a map from the choice's values to gestures | `body` |
| `play` | `body = { move = "NAME" }`: `moves/NAME.json` | `body` |
| `look` (`at = "face"`) | `body = { look_at = "face" }` | `body`, and `humans/faces/tracked` in `topics` (the protocol asks `body` and `look`) |
| (none) | `body = { mood = "reading", for, toward }`: the reading pose | `body` |
| `light` | `light = "NAME"` (`lights/NAME.toml`) or `light = { colour, level 1–5, for ≤ 10m, pattern, … }` | `light` |
| (none) | `show = "NAME"`: `shows/NAME.toml`, 2 to 30 frames, 60 s at most; only in a skill its tool, or its own words (`asks`, `LAMP_MADE_SKILL_ASKS`), alone starts | `light` |
| `express` | (none yet: a feeling is the `feelings` skill's, #3691) | `body` and `light` |
| `say` | `say = "a note the model speaks from"`, `say = { note = "…" }`, or `say = { text = "said as it is" }`, each with `priority` (0 to 8) and `expires` (1 s to 1 h); `text` or `note` may be a list of 2 to 16 different lines, one said each run (#3997); a `note` may name one number field every trigger running it tests, `{drank_seen}`, filled as a whole number or dropped; any other brace is said as written, and refused only for a new skill ([skills.md](skills.md), "A number from the reading in a note"); a `note` may add `may_end_unsaid = true` (#6543): the voice lets it go, unsaid, once someone talks or the face leaves before it begins, and the run is given back | `speak` |
| `sound` | `sound = "NAME"`: `sounds/NAME.wav`; not with a tool | `speak` |
| (none) | `cue = "hum"`: the lamp's own hum; not with a tool | `speak` |
| (none) | `look = true`: the full look's picture to the model; tool only | `camera` (format 1's `look` still gives it: "The camera", below) |
| (none) | `stand = N`: a percent of the lamp's own stand, 1 to 100, kept until the next ask; tool only | `body` |
| (none) | `rest = { op = "rest"\|"wake"\|"cancel", during, resettle }` | `body` |
| (none) | `remind = { in = "25m", words = "…" }`, `remind = { at = "22:00", words = "…" }` or `remind = { every = "30m", words = "…" }`: one timer, reminder or repeating reminder (every 15 m to 24 h, until cancelled by voice) set in the lamp's schedule, said when due; its words fixed (at most 120 characters, one or two sentences); at most 3 a day, none stacked; never in a skill with a tool | `actions = ["set_timer"]` for `in`, `["set_reminder"]` for `at`, `["repeat_reminder"]` for `every` |
| (none) | `run = "scripts/main.py"`: the skill's own Python script, a plain file in its `scripts/`, run by lamp-tasks with no agent in its own fence for at most 30 s; it succeeds when it exits 0 and something it asked `lamp.say` for was said, and a failure started by the person's words says "<name> couldn't finish this time."; alone in its `[[do]]`, the skill's one task, never beside a `task` (#8158; skills.md, "A skill's `run` step"); a made skill has one only when the person's words alone start it, never with a trigger but a hand's (#8610; a touch, a pat or a button press, #8651) | the top-level `grants`, as a `task`'s |
| (none) | `read = { service, what, ... }`: a read of one of the owner's linked services, said to them alone behind its gate; the skill's only step, alone, from a trigger, no tool or `each`; only with `LAMP_SKILL_READS=on` ("Reading a linked service", below) | `speak` and `services = { <service> = "read" }` |

Light values are the protocol's: colours `yellow`, `red`, `green`,
`blue`, `cyan`, `purple`, `orange`, `pink`, `white`, `warm`, levels 1 to 5,
patterns `breathe`, `candle`, `pulse`. A light never blinks or flashes.
A skill's light may last up to 10 minutes, while the protocol's `light` is
at most 30 s (`for_ms`) and is kept by renewing it. Both bounds are right
for what they are: a skill's light is the lamp's own rule, and a computer's
light must lapse if the computer goes. So the 10 minutes is no bound of
the protocol's.
Gestures are the body's clips that a skill may name ([control.md](control.md),
"Gestures"): the schema holds a gesture to those 19, so a misspelt one is
caught before install.

`say = { from = "schedule" | "tasks" | "onboarding" }` and
`requested_audio` are core.

### Reading a linked service

Proposal #5288's read half, only with `LAMP_SKILL_READS=on`, which the
product units set ([services.md](services.md), "A made skill's read"):

```toml
[permissions]
speak = true
services = { google_calendar = "read" }

[[do]]
read = { service = "google_calendar", what = "events", day = "tomorrow" }
```

- `service`: any linked service with a fixed read: `gmail`,
  `google_calendar`, `google_drive`, `figma`, `figma-api`,
  `github`, `linear`, `asana`, `facebook`; never `gmail-app`, which only
  sends, nor the MCP services (Notion among them since #5308) or `ahrefs`,
  whose reads are all free-form.
- `what`: one of the service's reads as `service_read` lists them, but one
  that gives a whole text (`gmail`'s `message`, `google_drive`'s `text`,
  `figma`'s and `figma-api`'s `comments`) or a
  free-form one (`query`, `get`, `call`).
- `day = "today"` or `"tomorrow"`: a calendar's `events` only, and needed
  there; `count` 1 to 10 for anything else (mail's `recent` 5 if left out);
  `query`, `id`, `repo`, `calendar`, `project` and `workspace` (1 to 1,000
  bytes each), as `service_read` takes them. `query` is only words to
  search for (Drive looks for them in its files' text), never an order:
  Drive's files and mail come newest first, so a read of the latest leaves
  `query` out. An order ("order by modifiedTime desc", "sorted by", `desc`)
  or the latest alone ("newest", "my recent files") is refused
  (`service_read::ordering`), so a skill made by voice is asked again.
- `[permissions] services` lists its service as `"read"`, and only
  `"read"`: a skill never writes.

The schema says every key but three rules, which `lamp-skills` alone holds:
a whole text or a free-form `what`, a calendar's `events` with no
`day`, and a `query` that is an order. What is said is the
count, then each event's time and title, each mail's sender and subject,
or any other item's title or name; never a body.

### Add-ons

A skill of `kind = "addon"` never acts: each of its steps is a `propose`,
which the lamp's judge takes or drops ([addons.md](addons.md)). It needs a
`version`, a trigger and `[permissions] propose`, may read only the
add-on topics (summaries, never what a person said), and has no tool and
no output permission.

```toml
[[do]]
propose = { act = "light", why = "evening", sure = 0.7, holds = "20s",
            light = { colour = "warm", level = 2 } }
```

- `act`: `say`, `light`, `move`, `mood` or `note`;
- `why`: one of `music`, `laughter`, `evening`, `morning`, `arrived`,
  `left`, `quiet`, `long_sitting`, `mood`;
- `sure`: 0 to 1;
- `holds`: 1 to 30 s;
- the act's own part: `light`, `gesture` (`nod`, `curious`, `stretching`),
  `mood` (`energy`, `warmth` each ±0.1, and `for`) or `note`.

## Permissions

`[permissions]` is the skill's manifest. A skill without it may do
nothing. It is read at load, where a skill that reads or does more than
it declares is not loaded and the journal says what it lacks, and again
at every call where the call leaves `lamp-skills`
([skills.md](skills.md), "Permissions"). Before install, the app and the
Store show it as plain words.

```toml
[permissions]
body  = true                      # gestures, moves, the face look, the reading pose, rest
light = true                      # light steps and shows
speak = true                      # say, sound, the hum
topics = ["humans/faces/tracked"] # every topic its triggers and conditions read
```

### The camera

`look` and `camera` are two grants (#3822's gap 1; the helper's decision
for the first builder on #3504, 27 Oct, from Ten's proposal there):

- **`look`** is presence and face position only: whether someone is
  there, how near, which way they face. This is the protocol's `look`
  (control.md), and it is never the picture. In format 1, a skill asks
  presence through the topics alone, since a format 1 `look = true` is
  the camera (below).
- **`camera`** is the picture: the model may see what the lamp's camera
  sees when the skill runs (a `look = true` step). It is its own grant.
  - The app and the Store show it apart, with a strong warning.
  - It is never given by default, and the owner can take it back.
  - On the lamp, the owner's yes is kept by name in `lamp-skills`'
    state folder (`/var/lib/lampos-skills-state/camera`, written by the
    manage helper at the app's `skills.camera`; #3504's piece C,
    [skills.md](skills.md), "The manage helper"). A skill that is not core
    gets the picture only while its name is there, read at each call, and
    the Store installs a package that asks `camera` only once it is.
  - lamp-control has no such grant: a client never gets a frame.
- **Format 1 keeps working.** A skill written before `camera` that says
  `look = true` for the picture still loads and runs. Its `look` is read
  as the camera too (`Permissions::sees_picture`), and it is shown to the
  person as the camera, never as presence.
- **Format 2** (`format = 2`) drops that reading. There, `look` is
  presence alone, and `camera` is the only picture:
  - a `look = true` step needs `camera`;
  - `look = true` gives the presence topics without `topics` naming them
    (`humans/faces/tracked`, `room/stood_up`; `lamp_skills::PRESENCE_TOPICS`,
    the same two a pushed skill's `look` reads);
  - the app shows it as presence, never as the camera.
- **The repo's skills** say what they really use:

  | skill | what it uses | `[permissions]` |
  |---|---|---|
  | desk-tutor | the full look's still of the page, to read handwriting | `camera = true`, `body = true`, `light = true`, `speak = true` |
  | point-light | the look's picture, to aim the light at what was asked | `camera = true`, `body = true`, `light = true`, `speak = true` |
  | look-for-things | each look's picture, to find what the person lost | `camera = true`, `body = true`, `light = true`, `speak = true` |

  None of them reads presence through `look`, so none asks it. Every
  other repo skill asks neither: the ones that notice faces read
  `humans/faces/tracked` through `topics`, as the grant table below says.
- **An add-on** may ask neither `look` nor `camera`, as it may ask no
  other grant but `propose`.

**The protocol's grants, and what the format has for each:**

| grant (control.md) | the format | shown before install | enforced on the lamp |
|---|---|---|---|
| `body` | `body = true` | "moves the lamp's body" | yes: at load for every body and rest step, and at the body's sockets |
| `light` | `light = true` | "changes the light" | yes: at load, at `light/request` and the actions part's light functions |
| `speak` | `speak = true` | "speaks" | yes: at load for say, sound and cue, and at the say service |
| `look` | format 2: `look = true`, which gives the presence topics; format 1: the presence topics in `topics` (`humans/faces/tracked`, `room/stood_up`), since a format 1 `look = true` is the camera ("The camera", above) | "knows when someone arrives" | yes, as topics: a trigger or condition on a topic not listed doesn't load |
| (none: never through lamp-control) | `camera = true` | "can see a picture of your room through the lamp's camera when it runs", apart, with a strong warning | yes: at load for every `look = true` step, and at each call (`Call::Look`) |
| `hear` | `voice/heard` or `name/heard` in `topics` | "hears its phrases" | partly: the topic is checked, the phrases aren't (see the gaps) |
| `sound` | `ears/classes` in `topics` | "hears knocks, music…" | partly: the topic is checked, the classes aren't (see the gaps) |

Format 1 also has, beyond the protocol's six:
- `topics` and `actions`: raw topics and the actions part's functions;
- `messages` and `known_faces`: a watch's;
- `who`: Welcome back's note told who is at the lamp; with it, a say table's `question = true` lets that hello ask the one question its note asks (#5207);
- `output_limits`: private light and volume ceilings;
- `say = "quoted"`: an add-on's grant only, with `propose` naming `say`, for a proposed say's words;
- `propose`: an add-on's acts;
- `services`: a read step's linked service, as `"read"` ("Reading a linked service", above);
- `core`: `onboarding`, `prepare_unplug`, `sleep`, `hold_to_sleep`, `startle` and `body_reflex`, for core skills only.

### The gaps

What the protocol's grants say that the format doesn't yet enforce. Each
gap's code change is its own follow-up PR.

1. **`look` meant two things**, and it's now split ("The camera", above):
   `camera` is the picture, and `look` is presence. Format 2's `look` is
   presence alone, with the presence topics. Only format 1 still reads its
   `look` as the camera, so that skills written before keep working.
2. **`hear` is a topic, not phrases.** A skill granted `voice/heard`
   could match any phrase. The protocol's `hear` grants only the
   package's own listed phrases (`hear = ["good night lamp"]`), matched on
   the lamp, never the words around them.
3. **`sound` is a topic, not classes.** `ears/classes` gives every class.
   The protocol's `sound = ["knock"]` gives only those listed.
4. **The grant names aren't the keys.** `look`, `hear` and `sound` have no
   `[permissions]` key of their own. Format 2 adds them, each mapped onto
   its topics, so the install screen shows the protocol's words and not
   raw topic names.
5. **`night`** (may speak in quiet hours, Nine's §7) isn't a permission.
   Today `[quiet]` and `[active]` are the skill's own choice, and the
   voice's quiet hours hold every say.
6. ~~**`net`** is for script skills, a later format.~~ Done: `net` among a `task`/`run` step's top-level `grants` (#7200).
7. ~~**No `format` key.**~~ Done in format 2: `format = 2` is read, and a
   format a lamp doesn't read is refused by name.
8. ~~**No check without installing.**~~ Done: `lamp-skills check [--dir
   DIR] SKILL_DIR...` holds each folder to every check a push from the
   developer kit meets, and installs nothing and writes no package: its
   files plain and within bounds, every `skill.toml` and `SKILL.md` rule as
   a kit skill is loaded, a package's rules (a `version`, a new skill's
   bounds, a skill a trigger starts telling only through the lamp's
   answer), and never a name of the lamp's own skills in `--dir` (the
   product's skills folder unless given). It says one plain line a folder,
   ready to push or why not, and exits 1 if one is not ready. The kit's
   `lm skill check` runs it on the lamp ([the kit's guide](../dev/tutorials/skills/02-first-skill.md)).

## Checking a skill

`lamp skill check` (the SDKs, phase 2) and the Store hold a package to the
schema for its shape, and a lamp holds it to `lamp-skills`' load check for
the rest:
- the rules between keys;
- that the permissions cover every read and call;
- the moves' bounds and the sounds' form.

On a lamp, `lamp-skills install DIR` runs the same load before it
installs, and refuses with why a skill wouldn't load. `lamp-skills check
DIR` runs it with nothing installed (gap 8, done): every check a push from
the developer kit meets, a `version` and the lamp's own skills' names among
them, one plain line a folder, such as `pep-talk 1.0.0: ready to push. It
may use: speak, light, body. The voice's model may call it in a
conversation, as its function pep_talk.`, and exit 1 if one is not ready.
The developer kit's `lm skill check FOLDER` sends the folder to the lamp's
bridge, which runs it there.
