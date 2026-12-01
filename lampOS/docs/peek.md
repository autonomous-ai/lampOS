# Peek: a read-only page on an office lamp

`lamp-peek` (`crates/peek`, #2141) is a page for builders and testers to see
what an office lamp sees and is doing. It came out of `where_you_sit` failing
twice on lamp-52e6 on 20 Oct 2026. The cause was a person sitting to the side,
and only a Mac's camera pointed at the lamp showed it.

It is **off unless `LAMP_PEEK=on`**. The office page (`on`) is **never on a
person's lamp**: putting it there would loosen privacy, which is the owner's
call. Monitor mode (`LAMP_PEEK=monitor`, [below](#monitor-mode-lamp_peekmonitor-5883-first-piece))
is the way the owner's own lamp offers it: `deploy/product/lamp-peek.service`
is on every lamp with neither set, and only the owner's switch in the app
writes `monitor` (#5883).

## The one page

`/` is one page with a sidebar: **Overview, Timeline, Turns, Tasks, Camera,
Body, Health** (the lead's second step on #1711, 20 Oct, after V1's monitor;
Timeline is #5883's second piece; Tasks is #7208's third step). One event
stream (`GET /events`, server-sent events) keeps every section fresh: the
camera's frame four times a second (`serve::PUSH_EVERY`), the others once a
second. The sections are built once a second however many pages are open
(`serve::sections_now`), and each stream sends a section only when its
text differs from the one it sent last, so a page open on a quiet lamp
gets nothing new (a task's "ago" says "under a minute" rather than
counting seconds, so it does not change every push). Each section is HTML made and escaped on the lamp (`crates/peek/src/page.rs`).
The page's few lines of script only put it in its place, and read nothing
from the address but which section is shown.

It looks like V1's Flow Monitor (#7208): V1's dark tokens
(`system/web/src/index.css`, `.lm-root`) copied as CSS variables, a left nav
with an icon per section and the shown one highlighted, and a top bar with
the lamp's host name, lamp-peek's build (its release folder), `read only`,
and a live dot that turns grey within 3 s of the stream stopping. A quiet
lamp sends no section that hasn't changed, so the stream sends an empty
`alive` event every 2 s when nothing else went, and the dot stays green
while the page is connected. Each
section sits in a card. Under 640 px the nav is a strip on top. Everything is
inline: no font, script, stylesheet or picture comes from anywhere else, so
the page works with the lamp offline. The shared classes for the sections
are `card`, `badge` with `badge-amber` (the device), `badge-teal` (the lamp's
parts), `badge-blue` (the agent), `badge-green`, `badge-red`, `badge-grey`,
and `chip`.

Timeline and Turns show each turn as V1's turn card (#7208, step 2;
`docs/flow-monitor.md`'s "Turn Item Display" in the V1 repo), newest first.
A Timeline card's header line has the type icon (🎙 someone's words, ✦ the
lamp's own) and what took the turn, the path badge from the voice's
decision (#7267, [below](#what-the-lamp-decided-and-what-its-agent-did-7267)):
**LOCAL · weather** green (with the tools it called), **AGENT · OpenClaw ·
task 2 · started** blue, **AGENT · OpenClaw · task 1795056147468-853891-0 ·
started** blue for a turn that ran a skill whose `do.task` lamp-tasks began
([below](#a-skills-task-and-its-answer-at-its-gate-7873)), **HELD BACK** grey, an error's code red, or,
where no `voice/decision` came for the turn's request, **no decision came
for request N** grey (`page::NO_DECISION`, #9211, once `PATH ?`; nothing is
guessed). Then the status badge (`page::turn_status`): **ERROR** red when
the record says the answer failed, or the decision, a step of its task or
the task's settling (`failed`) is an error; **NEEDS INPUT** or **STOPPED**
grey when its task settled so; **DONE** green once the turn ended and any
task it handed over replied or settled; **ACTIVE** amber and pulsing while
the newest turn, or a task it handed over, goes on; **STALE** grey for an
ACTIVE one with no event for over 5 min (`page::STALE_MS`: its own steps
come within a minute, an agent's step within ~2 s, and `tasks/status`
lists a going task each second, so 5 min of none means peek lost track,
say it restarted or a task was prepared and never started); an older turn
with no finished `voice/said` and no held-back verdict says **NEVER SAID**
in grey, with the request in its tooltip (`page::NEVER_SAID`, #9211, once
`NO END`). Then **⏱** and **⚡**
with V1's colours: ⏱ green to 5 s, amber to 15 s, red past it; ⚡ green to
3 s, amber to 8 s, red past it (`page::total`, `page::first_token`). ⏱ is
V1's whole run: from the turn's first step (the words heard) to its end,
its last line or held-back verdict, or for a task handed over its agent's
final reply, error or settling when later (`page::turn_total`); it shows
once the run ended. ⚡ is the time to the first reply, and says which one
in its tooltip: the decision's `first_reply_ms` (words heard to the
answer's first audio, what a person hears), else the record's first token
(V1's own ⚡, words heard to the model's first token); neither on the bus,
none shown. Then the **IN** line (the words heard), the **DID**
chips (the light, each skill's stage) and the **OUT** line (the words said,
the record's first audio and how it ended). Neither ever shows `""`
(#9211): a finished line that came back empty says "nothing heard: the
finished line was empty" or "nothing said: no words came for the reply";
a turn with no words heard under its request says "no words heard with
this request: begun by the lamp (a reminder, task news, a written turn), or
heard under another request" (`page::NONE_HEARD`; the voice tags a heard
line with the request whose input began last, so a written turn or a
reminder can take a person's line; once "the lamp began it"); one with no
said step yet says "nothing said yet". Clicking the card opens its
events (a `<details>`, kept open across the stream's refreshes): each step
as a chip with its time from the end of speech, the slowest marked, then
each step of the task's agent. The words show only in monitor mode;
otherwise IN and OUT say "words hidden", whatever a turn carries. A
follow-up steered under another turn shows inside that turn's card. More
than 60 s between one turn's end and the next
one's start draws a break, as V1's session grouping does
(`page::BREAK_MS`). A Turns card has the type icon, what took the turn, the
status (DONE once the record has an outcome, **NO OUTCOME** for an older one
whose records have none), ⚡, the three steps as chips and an **END** line.

**A task made outside a voice turn** (#9211: on lamp-52e6 tasks 102 and 103
showed nothing, since a task joined a card only through a hand-over on
`voice/decision`) has a Timeline card of its own once `tasks/status` lists
it going (`tasks` or `unread`) or `tasks/step` has a step of it, and no kept
turn handed it over (`Timeline::task_card`, `Entry::own_task`): ⚙, **task**,
its engine and number, its state (settled as `tasks/status` let it go, done
or failed by its agent's reply or error, working while listed, STALE after
5 min with no word), when it was first seen, ⏱ once it ended, a **FROM**
line saying it is not a voice turn, and its agent's steps (or that none are
on the bus: `tasks/step` is OpenClaw's only, while this page's monitor mode
is on or with `LAMP_TASKS_STEPS=on`, #9211). A
hand-over that names the task later takes it to its turn's card, and the
task's own card goes unless it was kept already. One only seen settled gets
none: `settled` lists any task of the last two minutes. What the lamp did
(the light, a skill's stage) never joins a task's card. It is kept in the
history as kind **task**.

| Section | What it shows | Where it comes from |
|---|---|---|
| Overview | The voice's state; the light shown (`on, blue at 3`, `off`); someone here or not; the camera's state, faces in view and who is followed; the lamp's health level and its worst item; the newest turn's first audio and the median of the last ten; any unit running another build than its release; the Harness tasks working, per engine, and how many were just handed over (`1 working (OpenClaw 1, Hermes 0)`, `none working, 1 just handed over`, `none working`) | the kept values below, `light/state`, the turns, `/status`'s rows, `tasks/status` |
| Timeline | The newest 500 turns, newest first (in monitor mode, older kept ones on `/history`, [below](#kept-turns-7-days-across-a-restart-9211)), step by step as V1's Flow Monitor: **heard**, **understood** (answered or held back, with the record's `admission_basis` and final words' time), **decided** (the path: the tools, or the engine and task handed to), **exchanged** (the second route's exchange with its model: the line sent, each tool with its arguments and result, the reply, and the stages' times, #9211), **did** (the light asked for, when it changes, and each skill's stage), **said** (with the record's first audio and how it ended); in the card's events, each step of the task's agent (its number and tool; in monitor mode its arguments and result), its reply or error, at most 50 a task, each with its UTC time. A task's steps show on one card only (#9211: on lamp-52e6 task 108's reply showed on both its prepared and its started card): the newest that started it, else the newest whose task it is; another card naming it says "STEPS on request N's card", linked (`page::steps_card`). Each step's time from the end of speech, the slowest wait marked, and the clock time in UTC. In monitor mode only, the words heard and said and the agent's words, and once, on top of the page, "Words anyone says to the lamp show here while this is on." | the bus ([below](#the-timeline-from-the-bus-5883-second-piece)): `voice/decision`, `voice/exchange`, `tasks/step`, `tasks/status` too, joined with the turns' records; in monitor mode the exchange's and the steps' words from the [words socket](#words-in-monitor-mode-the-flag-and-the-words-socket-9211) |
| Turns | In monitor mode (#9211), the kept turns by UTC day, newest first, and by kind (voice turns, begun by the lamp, tasks), each count opening `/history` on that day and kind, and every kept turn (`page::kept_turns`), from the counts the history's writer keeps (no file is read for it). Otherwise, the newest 20 turns, newest first, as V1's Flow: what took the turn (`local_speech`, or the lamp's own: `skill_says`, `lamp_tells_news`...; `lamp_speaks_first` in records from before #2825), then from the end of speech the final words, the first token and the first audio, each with its own time in brackets and the slowest marked; then how it ended (`played`, `no audio`, `failed`, or why it was cut) and what held it, if anything did | monitor mode: `history::History`'s counts ([below](#kept-turns-7-days-across-a-restart-9211)); otherwise the voice's own session records ([below](#turns-from-the-voices-records)) where peek can read them, else the bus's turns, as the Timeline's cards |
| Tasks | A card for each Harness task the lamp handed over: its number, its engine (OpenClaw, Hermes, Claude, Codex, OpenCode, Devin, Devin Cloud, else the bus name escaped), its state as a badge (working blue; starting, installing, needs input amber; idle green; failed red; stopped, offline, unknown, missing grey), "started N min ago" (`working_s`), "last active N ago" (`last_active_unix_ms`), its progress line's changes and new signs as chips (tests pass, fixed, pull request ...). A task not read yet is "just handed over". Under **Ended**, greyed, each that settled: done (idle), needs input, stopped or failed, with the UTC time and how long ago. No status on the bus says "No word from lamp-tasks"; an empty one "Nothing is being worked on."; one that does not read, that it can't be read. Never a task's words, prompt, folder or answer: `tasks/status` carries none, and nothing else about tasks is read. Each task's card ends with links to its turns in the Timeline (#9211): "turns: request 32, request 37", oldest first, each to its card's own id (`Entry::id`), the cards whose decision on `voice/decision` names the task (prepared, started, the lamp's turn telling its result; `page::tasks_in`, `Entry::names_task`); none when no turn shown names it. Under the links, its agent's steps (the prompt, each call with its tool, arguments and result, the reply, an error), each with its UTC time, rendered as on the turn card that shows them (`page::agent_lines`, the same step lines, words only in monitor mode). Under **Skill tasks**, each skill's `do.task` run and each skill's answer at its gate ([below](#a-skills-task-and-its-answer-at-its-gate-7873)) | `tasks/status`, the kept value `lamp-tasks serve --progress` publishes, read each push like the others (no subscriber); `skills/tasks`, through the timeline |
| Camera | The frame `/cam.svg` draws, faces as boxes | as `/cam` |
| Body | Each joint where it is against where it was last asked to be (`commanded`), how far off (marked past 0.05 rad) and its effort; the body's own word: its level and sentence, its state (`ready`, `paused`, `stopping`), `standing` from 0 folded to 1 standing, the warmest joint, "met resistance" in the last minute and since it started; its last stop and why, as it said it | `body/joint_states`; the body's diagnostic, sent by the body about the body (`watch::body_of`) |
| Health | Each part's item as `lamp-health show` gives it: its level, its message as it says it (cut to 160 characters, escaped), and how long ago; the parts never heard from; each unit's build | `lamp/health`; `/status`'s rows |

### The timeline from the bus (#5883, second piece)

`timeline::Timeline` is fed by the same watcher as `/bus`, from the request
number `voice/heard`, `voice/turn` and `voice/said` share (the records'
`turn` is the same number). A voice restart is a new session that counts
from 1 again, so a record joins a card only when the card began after the
records' session did (`turns::Snapshot::record`): when its folder was made,
or, where the filesystem does not say, about when peek first saw a session
that followed another. Until peek's next read sees the new session, a new
card can still meet the old session's record of its number, for at most a
second.

- **heard**: `voice/heard`, finished, with a request number; the end of
  speech is its bus time. A turn the lamp began itself has no heard, and
  its first step stands for the end of speech.
- **understood**: `voice/turn`'s verdict. Held back ends the turn.
- **did**: `light/command` when it differs from the light last asked for
  (it is asked for again each second), and `skills/events`' skill and
  stage (`triggered`, `asked`, `allowed`, `not allowed`, `done`), never its
  `why`. Each goes to the newest turn that holds its time: from the turn's
  first step until it ended, at most 60 s (`timeline::TURN_LASTS_MS`).
  Outside a turn it is not shown, and never on a task's own card. Joined by
  time, not by request: neither `light/command` nor `skills/events` carries
  a request (#9211 asked for a join by request where a message carries one;
  none of these does yet, so a skill's stage, task news's say, can still
  sit on the turn that holds its time).
- **decided**: `voice/decision` ([below](#what-the-lamp-decided-and-what-its-agent-did-7267)).
- **said**: `voice/said`, finished. It ends the turn. With words on, its
  words are the reply's (#9211): the second route says the reply in pieces
  (`finished: false`) and then one empty finished piece, so the pieces of
  its request are gathered (the newest `timeline::MOST_REPLIES` requests,
  each cut to 300 characters) and are the said step's words; and the whole
  reply on `voice/line` (`SaidLine`, by the lamp, with the request, on the
  Live route too) joins them once, or is them where none came. A second
  reply to the same request joins the first: a turn has one OUT. A
  computer's or a skill's line has no request and is no reply. Without
  words neither is kept.

A request number seen again more than 60 s after its turn began is another
turn: the voice counts again from its start. The newest 500 turns are kept
in memory (`timeline::KEPT`, 30 before #9211); in monitor mode each is kept
on the lamp too, for 7 days ([below](#kept-turns-7-days-across-a-restart-9211)).
A card's id on the page is its request and the
time of the first step that came (`timeline::Entry::id`): a step timed
earlier that comes later moves the turn's start, not the id, so an opened
card stays open. `light/command`, `skills/events`,
`voice/decision`, `tasks/step`, `tasks/status`, `skills/tasks` and
`voice/line` are read only for the timeline (`timeline::TOPICS`): `/bus` neither counts nor lists them. A
topic nobody publishes (an older lamp) leaves its part of the card empty.

### A skill's task and its answer at its gate (#7873)

A skill's `do.task` run is no task in lamp-tasks' store, so `tasks/status`
never lists it: on lamp-52e6 (19 Nov) Tasks said "Nothing is being worked
on" while mail-check's run went on OpenClaw. `skills/tasks`
([msgs.md](msgs.md) `SkillTask`) says it, kept in memory as the newest 30
(`timeline::SkillRun`, `timeline::TASKS_KEPT`):

- **Its run**, from `lamp-tasks` (with `serve --progress`): `started`, with
  the run's id as lamp-tasks' journal names it and the engine it began on,
  then `ran` or `failed`. Tasks shows it under **Skill tasks**: `task
  <ms>-<pid>-<n>`, the engine, working (blue), done (green) or failed (red),
  the skill's name and when it began; while one works, Tasks no longer says
  nothing is being worked on.
- **The turn that began it**: a run goes to the nearest turn begun before
  it, within that turn's minute (`timeline::TURN_LASTS_MS` from its first
  step), whose decision called `make_skill` or `use_skill`
  (`timeline::RUNS_A_SKILL`) and that has no run yet, the newest run first:
  a run goes to one turn at most, so two such turns in one minute never
  both show one run. That turn's path
  reads **AGENT · <engine> · task <ms>-<pid>-<n> · started** (then `ran` or
  `failed`) instead of `LOCAL · make_skill`. No number joins them, so they
  are joined by time.
- **Its answer at its gate**, from `lamp-skills`: `held` with the gate's
  own reason each time it changes (`not alone`, `a voice heard`, `private`,
  `quiet hours` ...), then `told` or `dropped`, for a told answer of a run
  and for a read's lines alike. Its card says "held for its gate: <why>",
  then ", then told" or ", then dropped"; an answer with no run kept (a
  read's) is a card of its own, "an answer".

Names, the run's id, the engine and the gate's fixed reasons only: never a
word of the task's, the agent's or the answer's. Empty after a restart of
lamp-peek; a turn read back from monitor mode's kept turns keeps the run it
began.

### What the lamp decided, and what its agent did (#7267)

- **The decision**, `voice/decision`, joined by the request number: the
  kind (answered, handed, held back, error), the tools' names (at most 8,
  40 bytes each), the task and engine of a hand-over and its stage
  (prepared, started, declined), the first reply's time (⚡), the request a
  steered follow-up belongs under, and an error's code. Names, numbers and
  codes only: shown in every mode. The newest decision of a turn is its
  path.
- **The agent's steps**, `tasks/step`, joined to the turn by the task's
  number (`voice/decision`'s `task` is `tasks/step`'s `task`): each step's
  number and tool (40 bytes), its kind (the prompt, step 0, #9211; a call;
  the reply; an error) and, in monitor mode only, its arguments and result
  (a call's or an error's cut to 120 bytes, the reply, the agent's whole
  answer, and the prompt to 4,096, each on a whole character). Since #9211
  those words never come on the bus: in monitor mode they come from the
  [words socket](#words-in-monitor-mode-the-flag-and-the-words-socket-9211),
  and a step's bus copy, with none, keeps the words its number already
  had. Outside monitor mode those words are never kept. The prompt is
  no end: only a reply or an error ends the agent's work. A
  step whose number came before replaces it. The first 50 steps of a task
  show, by number (`timeline::MOST_STEPS`); later calls are counted ("9
  more"), and a later reply or error is kept as the task's end and shown
  after them, so the card's status and ⏱ still know how it ended. A call
  that says it failed (`ok: false`) is marked ✗. 30 tasks are kept in
  memory (`timeline::TASKS_KEPT`; a turn in monitor mode's kept turns
  keeps its task's agent with it): a task no kept turn handed over goes first, and
  `tasks/status` news of such a task is let go rather than push out one a
  turn handed over. A turn's task that still has to go leaves its agent
  with the turn, so the card keeps its steps, how it ended and when (DONE,
  not ACTIVE then STALE).
- **Settled** and **going**, `tasks/status` (once a second while the tasks
  part runs): a task in its `settled` list keeps its state and time
  (`failed` reads ERROR, `needs_input` NEEDS INPUT, `stopped` STOPPED,
  `idle` ends the turn DONE); one in `tasks` or `unread` is still going,
  which keeps its turn from reading STALE.
- **The exchange with the model** (#9211), `voice/exchange`, joined by the
  request number: in the card's events, SENT (the person's line as the
  second route sent it to its model), a TOOL line for each call in the
  order called (its name; its arguments → its result), REPLY (the model's
  whole reply), each piece cut at 2,048 bytes and marked "(cut)" when it
  was, and STAGES (final words, cue, first token, first audio, from
  the line's end). On the bus it carries the names and times only; the
  words come in monitor mode from the words socket, and the copy with
  words stays whichever comes first (`Timeline::exchanged`). Outside
  monitor mode the words read "words hidden". A turn held back has none.
  The Gemini Live route has none: its heard and said words are the card's
  IN and OUT, as before. Drawn by `page::exchange_lines`.
- The topics are read as `lamp_msgs`' own `VoiceDecision`, `TaskStep` and
  `VoiceExchange` (#7267's PR 1, #9211, `crates/msgs`).

These come in the same stream push as every section: no new poll.

**What V1's card shows that this one does not:** the person (👤), the run
id, the snapshot strip and the memory badge. None of them is on the bus.

**Words, in monitor mode only.** `main.rs` makes the timeline with words
only for `LAMP_PEEK=monitor`. Then it keeps the finished words heard and
said, each cut to 300 characters (`timeline::WORD_CHARS`), and the page
shows them escaped. With `LAMP_PEEK=on` the words are never kept, so the
office page shows the steps and times only. They are everyone's words in
the room, not only the owner's (the first builder on #5883, 10 Nov), as
the line on top of the page says. In monitor mode the words of the turns
the lamp answered, or began itself, are kept on the lamp with their turn
for 7 days; a held turn's never are (below).

### Kept turns: 7 days across a restart (#9211)

V1's Flow Monitor kept 7 days of turns; before #9211 lamp-peek kept 30, in
memory, and lost them on a restart. Now, **in monitor mode only**, each turn
is kept on the lamp (`crates/peek/src/history.rs`), under the first
builder's conditions on #9211 (09:35, 1 Dec):

- **Where:** one append-only file, `/var/lib/lampos-peek/turns.jsonl`, in
  the unit's `StateDirectory=lampos-peek` (0700; lamp-peek finds it by
  systemd's `STATE_DIRECTORY`, and without it keeps nothing). lamp-peek
  makes the file itself with mode 0600 (`OpenOptions::mode`), and each
  rewrite's `turns.jsonl.new` new with 0600 (one left behind is removed
  first), so it is owned by lamp-peek's user, `lampos`, and readable by
  `lampos` and root only. `lampos` is shared with the lamp's other parts:
  the file is not private from them, only from other users.
- **Never off the lamp:** nothing in the repository but lamp-peek reads it
  (`git grep` for `turns.jsonl` and `lampos-peek`, 1 Dec: only lamp-peek,
  its units, root's change helper, which removes it, and the reset plan,
  which wipes it). Records, reports, uploads and the app never name it, and
  an agent's run has `/var/lib` hidden (`tasks::gateway::HIDDEN`). Only
  `/history`, behind monitor mode's gate, shows it.
- **What:** one JSON line per turn, the same `timeline::Entry` the page
  shows: its steps with their times, its decision, and the agent of the
  task it handed over or the skill's run it began. Such a turn's task is
  kept in its turn's line, not in a line of its own.
- **Words only of the lamp's own turns** (`history::as_kept`): a turn the
  lamp answered (`voice/turn` answered, never held back) keeps the words
  heard and said, its exchange's words (the line sent, each call's
  arguments and result, the reply) and its agent's arguments, results,
  answer and prompt; so does a turn the
  lamp began itself (no words heard: what it said is its own). A turn it
  held back (room talk not meant for it, the 20 s window not taken), or one
  with no verdict, keeps its steps, times, decision and reason, never a
  word (its exchange keeps its tools and times only): a guest talking
  near the lamp is not kept for 7 days. The live page
  still shows them while they are in memory, as before.
- **When:** the watcher looks once a second (`watch::KEEP_EVERY`) for kept
  turns not written yet that are over (`Timeline::store_finished`): ended
  (said or held back) with any task it handed over ended too
  (`Entry::finished`, the page's DONE), or with no sign of life for over
  5 min (`page::STALE_MS`, the page's STALE or NEVER SAID). Each is written
  once. On a stop, those over since the last look are written before the
  binary exits. A turn still going when lamp-peek stops is not kept.
- **How long:** 7 days by its first step (`history::KEEP_MS`) and at most
  32 MB (`history::MOST_BYTES`), whichever comes first, enforced at start
  (before anything is read back, `History::load`), every hour whether or
  not a turn came (`history::TIDY_EVERY_MS`: the writer waits for a turn at
  most until the hour is due, then `History::tidy`), and the size on every
  append. Past 32 MB the oldest lines go until the file is three quarters
  of it (24 MB); past 7 days a turn goes. So no turn stays in the file more
  than an hour past its 7 days, and none past 7 days is read back or shown.
- **Back at start:** the newest 500 within 7 days are read into the
  timeline, as before the restart, and not written again. A line that does
  not read (half a line from a full disk, say) is skipped.
- **Paged:** `/history?page=N` shows the kept turns newest first, 50 a page
  (`history::PAGE`; page 0 the newest, so it starts with the live
  Timeline's newest), as the Timeline's cards with their words escaped,
  with links to the newer and older pages; the one page's nav links it
  (**older turns**) in monitor mode. `day=YYYY-MM-DD` (UTC) and
  `kind=voice|lamp|task` keep a day's or a kind's turns alone
  (`history::Filter`, `history::page_where`; anything else in the address
  is ignored), and the page's links keep them. Kinds (`history::Kind`):
  **voice** a turn with words heard, **lamp** one with none (begun by the
  lamp, or heard under another request), **task** a task's own card.
- **The Turns tab** (#9211, Leo: "the Turns tab is not a pointer to the
  Timeline"): the kept turns by UTC day, newest first, and by kind, each
  count opening `/history` on it (`page::kept_turns`). The counts are kept
  by the history's writer: counted at start (the whole file parsed once),
  on each append and after each prune, so the tab reads no file. Outside
  monitor mode Turns stays the voice's records ([below](#turns-from-the-voices-records)). Outside monitor mode it says "Turns
  are kept only in monitor mode."; a file that can't be read, a fixed
  sentence, never the error or the path.
- **Never in the way:** the watcher hands a turn to a writer thread of its
  own through a queue of 64 (`history::QUEUE`) and never waits: a full queue
  leaves the turn for the next second, said once in the journal. A write
  that fails (a full disk, an unwritable folder) is said once, until one
  succeeds, and the page goes on; an unreadable file at start is said and
  the timeline starts empty. No fsync per line. Writing the file again
  (at most once per 8 MB, or once an hour for age) goes to
  `turns.jsonl.new`, synced, then renamed over it, so a stop or a power cut
  leaves the old file or the new. `/history` reads the file on a blocking
  thread, at most 32 MB, never the stream's. Not yet timed on a lamp.

**Words on disk in monitor mode only; gone when it goes off.** Three
removals, each of `turns.jsonl` and a `turns.jsonl.new` left over:

1. **At the owner's Off, at once:** root's change helper removes the
   drop-in, stops lamp-peek, and only once the stop succeeded removes the
   kept turns (`change::close_before_answer`, `monitor_kept` in setup's
   configuration, setup.md): never before, since lamp-peek's stop writes
   the turns over since its last look. A removal that fails is answered
   (`change::MONITOR_KEPT_STAYS`), never claimed; a stop that fails leaves
   them to the next start. `lamp-setup-change@.service` may write
   `/var/lib/lampos-peek` for it.
2. **Before any start but monitor mode's, by the unit itself:** both units'
   `ExecStartPre=-/bin/sh -c 'test "$$LAMP_PEEK" = monitor || /bin/rm -f
   ...'` removes them unless the drop-in's `LAMP_PEEK=monitor` is there, so
   a start after the Off removes them even if lamp-peek then fails to
   start. The `-`: a failed removal never blocks the start.
3. **lamp-peek's own start:** with `LAMP_PEEK=on`, or the switch off, it
   removes them before anything else (`history::forget`) and writes none.

The reset plan wipes `/var/lib/lampos-peek` (setup.md).

### Turns from the voice's records

The newest session's `metadata/events-*.jsonl` is read on from where the
last read ended, at most once a second whoever asks (`turns::Turns`). Only
these kinds are taken, and of each only the fields named:

- `input_admitted`: `admission_basis`;
- `answer_stages` (the second route's own count, each from the end of
  speech): `words_ms`, `chat_first_ms`, `first_answer_audio_ms`;
- `answer_first_audio`: `after_decision_ms`, the first audio on either route;
- `turn_finished`: `outcome`;
- what held a turn or a sound in it: `floor_held`, `answer_waits`,
  `input_let_go_answer_waits`, `input_let_go_own_line`,
  `input_let_go_body_moving`, `asker_first_answer_held`,
  `provider_turn_unclear`, `provider_turn_failed`.

Peek ignores a `transcript` record or any field not named. This reader-side
filter does not make a file safe for another account to open: shared files
use the producer projection described below. A name that is not plain (letters, digits, `-_./`) shows as `?`. A newer session starts
the turns again. The voice fills its segments in turn and empties one
before filling it again, so the files are read in the order they were last
written, not by name, and a file shorter than was read, or whose first line
(the segment's `service_segment` line) changed, is read again from its
start, dropping any half line kept of it. A file first read when it is longer than 4 MB is read from
4 MB before its end: only the newest turns are kept. On this Mac, in
release, the first read of a 63 MB session took 7.5 ms, a read of one more
turn 0.26 ms, a read with nothing new 0.08 ms, and making the section of 20
turns 0.03 ms. Not yet timed on a lamp.

The rows carry a read status (#2789, piece 1). On a product lamp the
records are never readable: lamp-voice keeps `/var/lib/lampOS/voice` and
its `sessions` folder `root:root 0700` by design, and peek runs as
`User=lampos` (#7208, seen on lamp-52e6 13309). No permission is added for
peek. So when the sessions root, the newest session's metadata folder, or
an event file refuses access, or the sessions are missing, and no row was
read before, the bus's turns are the Timeline's cards, and Turns says so
with a link there (`page::TURNS_IN_TIMELINE`) instead of drawing the same
cards again: that doubled each push and gave two cards one id, so a card
opened in Turns closed within a second. The records stay a source only
where readable, which is dev. Overview's first-audio summary then says
**"not known from the bus"**: the bus has no timing peek joins to a turn.
Neither ever shows the permission error on a product lamp. Another I/O
failure still says the read failed. Timeline only joins the records to
its cards and shows no read status; `/status`'s end-of-speech worker line
says "no state in the newest session" when it can't read them. These are fixed messages: no path, OS error text, or record's words
are sent to the browser. A readable empty session still says there is no
turn yet, so emptiness is distinct from a failed read.

Previously read rows remain visible with **"Last read is stale."** while
access is denied. This also holds when a newer session cannot yet be read:
its first successful read replaces the old session's rows. Overview marks
its first-audio summary stale instead of presenting old
numbers as current. The next successful read clears the warning, including
on an already open event stream; no restart or page reload is needed.

One blocking worker reads the files, shared by all streams and cached for
one second after completion. Waiting streams yield the runtime thread, and
closing the requesting stream does not release the in-flight read or start
another one. The host target is under 2 s from a permission change to the
changed Turns and Overview events, with ordinary local file reads and a
responsive or cached unit-status read. The existing unit-status deadline
can still delay an entire push by up to 10 s ([below](#what-status-costs));
this is not a deadline for arbitrary filesystem stalls or a lamp timing
claim. This status reporting grants no new filesystem permission. The dedicated
reader policy is described below; the deployment unit and authorized lamp
check remain separate parts of #2789.

### Session-reader access

#2789's service-event permission contract pairs Voice's explicit
`LAMP_SESSION_READ_GROUP` with the same per-root `session_read_group` in
Records. Unset remains private. A dedicated local group can read only new
service-session event files (0640) through their invocation and metadata
directories (0750); health stays 0600. Records also accepts private historical
sessions and retains its ownership, filesystem, link, ACL and deletion
identity checks. [Records](records.md#optional-session-reader-group-2789)
describes the exact policy and rollout order.

After a successful grant, Voice serializes a separate flat metadata
projection before an event enters the writer queue (#3211). Every data row
has `shared_metadata: 1`. Only the twelve Turns kinds listed above retain
their kind; every other kind, including transcripts and malformed/unknown
kinds, becomes the fixed `service_event`. `service_sequence`, `turn` and
`at_us` are kept only as unsigned integers. The stage kinds may also keep
unsigned `decided_at_us`, `words_ms`, `cue_ms`, `chat_first_ms`,
`first_answer_audio_ms` and `after_decision_ms`; `turn_finished` may keep
unsigned `playback_gaps`. `admission_basis` and `outcome` come only from
fixed producer vocabularies. Unknown values and wrong types are omitted.
No nested data, transcript words, names, person/face/worker identifiers,
paths, arbitrary status text or unlisted fields are serialized. Segment
headers contain only the writer's fixed evidence label and counters.

This deliberately is not the full diagnostic trace. Generic rows preserve
sequence/count observations without revealing their original kind or data;
tools needing endpoint, yield or other detailed receipts must use a private
trace. New diagnostic fields need an explicit producer-schema review before
sharing. Peek's existing numeric Turns reader needs no schema change.

Unset, finite runs, failed group lookup and verified private grant rollback
keep their existing private trace format. The projection changes no live
bookkeeping, receipt, cue, admission or output authority. Health remains
private and uses its existing schema. It applies only to newly created
shared invocations, and does not redact any historical file already shared
by an older build.

An authorized office installation must prepare the voice parent for only
that group's traversal (0710) and the sessions root for its read/traversal
(0750), with trusted ownership and no ACL. Voice validates this preparation;
it does not widen ancestors or historical sessions. Group lookup and grants
happen before service workers, never on each turn or rotation. A failed
grant reports degraded access and verifies a private rollback before allowing
metadata writing to continue. If rollback cannot be verified, metadata writing
stops; healthy voice continues. Finite/diagnostic sessions do not opt in.

Projection uses fixed field lookups and bounded serialization with the existing
32 KiB packet, 64-packet queue and four 4 MiB segment limits. It performs no
filesystem work on the control/capture thread. The host target is under 1 ms
per record for record admission, projection and enqueue, measured separately
from asynchronous file writing. This is not a filesystem or device latency
bound. The permission setup still runs only at service startup.

Voice's service-trace tests keep a constant-size, per-writer phase snapshot
only in test builds. A failed completion observation reports fixed phase
labels, counts, microseconds relative to writer creation, segment slot indexes (0..n, not generations) and numeric health;
it carries no event values, words, identities or paths. The phases distinguish
event/header writes, segment syncs, final health write/sync, the writer-loop
and destructor return boundary, and acknowledgement. Counts are concurrent
observations, not a filesystem latency or scheduling diagnosis. Production
has no diagnostic fields or calls, and keeps its 500 ms finish limit. Test
observation budgets and the existing assertions stay unchanged: a timeout
still fails.
The stalled-writer handshake checks that a zero-budget observation reports
failure before release, cannot rewrite the original bounded report, and only
reports completion after the real acknowledgement. These diagnostics do not
explain or waive the earlier ARM64 timeout.

Before granting parent traversal, the installer must verify that every other
immediate child is an owned private 0700 directory or single-link 0600 file,
with no ACL. A known filename can be opened through a search-only parent
without listing it. Voice checks these siblings before preparing and granting
the new session and refuses extra-readable files, links or special nodes;
it never repairs their permissions. Its refusal cannot undo exposure from
an already unsafe external setup.

This does not give the reader membership in `lampos` or authorize a product
default. The dedicated account still needs a separate bus contract that
excludes raw speech and private state before delivery. Peek currently filters
raw `voice/heard` and `voice/said` payloads after receiving them, so a
subscriber-only grant alone would not protect their contents. Its own socket
must also prevent write/unlink access to another subscriber. The producer-side
metadata view and its owner remain a separate decision for #2789. The
own-account unit and an authorized lamp install/restart showing Turns plus an
unreadable outside
file remain separate acceptance steps. No physical acceptance is implied by
host permissions tests.

### Two sessions' stages side by side: `tools/day-stages.sh`

For comparing two sessions stage by stage (the first builder, 22 Oct: day
lines whose median grew from 1.59 s to 2.06 s), `tools/day-stages.sh
[--turns 3,5,7] [--last N] [--lines [GAP_MS]] SESSION [SESSION_B]` reads a session's
`metadata/events-*.jsonl` (its folder, its `metadata/`, or one file; a copy
with text blanked does). One row a turn, in ms: **wait**, end of speech to
the line's end; **words**, **cue**, **chat** and **audio** after the line's
end; **sound**, the first sound written after the end of speech. Then each
column's median and p90, and with two sessions the second's medians less
the first's. Of a record it keeps only `kind` and these fields:

- `local_endpoint`: `at_us` (the line's end, the decision),
  `last_block_host_read_us` less `includes_silence_wait_ms` (the end of
  speech), `early_end.before_this_ms`; one with `not_speech` or
  `onboarding_near_call` is no line;
- `answer_stages`: `decided_at_us`, `words_ms`, `cue_ms`, `chat_first_ms`,
  each less `early_end.before_this_ms` when the line went early (row
  marked `e`), so all count from the decision;
- `answer_first_audio`: `after_decision_ms`;
- `speaker_first_write`: the turn's earliest `at_us` (a wait cue counts).

A folder's `events-0..3.jsonl` are one run's rolling segments (one turn's
records can span two), so turns are joined across them by number; a voice
restart is a new session folder, and two sessions are never merged.

`--lines [GAP_MS]` (the first builder, 22 Oct: twelve day lines heard as
23 turns against 18) then groups the kept turns (after `--turns` and
`--last`) into the lines said: in time order, a turn whose speech start
(`input_admitted.prefix_first_host_read_us`, else its `at_us`) is less than
GAP_MS (default 2000) after the previous turn's end of speech is the same
line. One row a line: its first turn, its turns, each turn's
`endpoint.basis` (`-` if none) and whether it was answered
(`answer_first_audio`). Under it: `lines N`, `heard as 2+ turns M (turns in
them K)`, the bases that ended a line's non-last parts (fragment ends) and
all turn ends; with two sessions, one line comparing "heard as 2+ turns".

Tests: `tools/day-stages-test.sh`. Needs `jq`.

Every time the page shows reads one way (`view::duration`, #9211): under a
second in ms (`840 ms`), to a minute in seconds with a tenth (`2.3 s`), past
it in minutes and seconds (`5 m 42 s`). A task's ages (`started 3 min ago`)
stay in whole minutes, so the section does not change every second.

## The views

| View | What it shows | Where it comes from |
|---|---|---|
| `/cam` | The camera's frame (320 × 256, the detector's picture) with each face as a box, asked for again four times a second (`/cam.svg`). Each box shows its passing id (`f3`), `facing` or `turned away`, and `speaking`. The face the lamp follows is marked `(followed)`, with its point. The caption says `someone here` or `nobody for N s`. | `humans/faces/tracked`, `expression/body`'s gaze, `room/presence`: kept values, read when asked |
| `/bus` | The kept values of `voice/state`, `humans/faces/tracked` (a count), `room/presence`, `expression/body` (who it follows) and `body/joint_states` (positions). Then the events' counts, and the newest 60 events, filtered by `?topic=`. | Kept values when asked; `voice/heard`, `voice/said`, `voice/turn` and `diagnostics` by a subscriber |
| `/history` | Monitor mode only: the kept turns, newest first, 50 a page (`?page=N`), as the Timeline's cards ([above](#kept-turns-7-days-across-a-restart-9211)) | `/var/lib/lampos-peek/turns.jsonl` |
| `/status` | Each `lamp-*` unit and `lampos.target`: its state, the build its main process runs against the build its unit starts (a row in red when they differ), and systemd's last error line about it. Then the voice's end-of-speech worker's newest state. Read at most every 30 s, and the page says how long ago. | `systemctl show`, `/proc/<pid>/exe`, `journalctl -p err`; the newest session's `endpoint_worker` records |

### What it never shows

- **No picture.** The page never opens the camera: the eyes keep it. A box is
  four numbers, and the frame is a plain rectangle.
- **No names.** The faces topic carries none: the eyes keep names to
  themselves. Putting names on the page would need the eyes to publish them,
  which is the lead's to decide (#1711).
- **Nothing while the camera is closed.** Boxes are drawn only while the eyes'
  own `diagnostics` (sent by the eyes, about the eyes) say `camera open` and
  have said so within 3 s. When they
  say `closed` (the privacy switch, a mute), `not opening` or `failed`, or say
  nothing, the frame shows just that, with no box, point or presence. The
  faces kept on the bus are not even read.
- **No words, except monitor mode's timeline.** On `/bus`, and anywhere with
  `LAMP_PEEK=on`, of `voice/heard` and `voice/said` it keeps only whether the
  piece is finished, the request number and the locale, never `text`. In
  monitor mode the Timeline shows the finished words heard and said
  ([above](#the-timeline-from-the-bus-5883-second-piece)), and nowhere else. Of a
  diagnostic it keeps the part's name and level, and the eyes' `camera`
  value. A diagnostic's message is never shown on `/bus`. The one page
  shows two sentences the lamp makes about itself: the body's own (its
  diagnostic, sent by the body about the body, with only its named values),
  and each part's health item, as the lead asked (#1711, 20 Oct). Both are
  cut to 160 characters and escaped. The turns are numbers and kinds only.
- **No audio, no recording, and nothing kept but monitor mode's turns.** What
  `/bus` holds is in memory, 60 lines at most; the timeline, 500 turns. Only
  in monitor mode are the turns kept on the lamp, 7 days at most, words
  only of the turns the lamp answered or began itself ([above](#kept-turns-7-days-across-a-restart-9211)).

## It reads, it never writes

- Every view, and the one page's stream, is a GET, and every other method is
  refused (405).
- It never publishes on the bus. Its one mark there is the subscriber socket
  each reader of an event topic binds (`peek.*` in `<topic>/subs/`). In
  monitor mode it makes its flag and words socket in its own runtime folder
  (#9211, [above](#words-in-monitor-mode-the-flag-and-the-words-socket-9211)).
- No setting, no button, no update. V1's `/monitor` lost a lamp's install to
  two clicks.
- Its unit makes the whole system read-only to it (`ProtectSystem=strict`),
  except the bus root and its own folders, `/run/lampos-peek` and
  `/var/lib/lampos-peek`. Its one file of its own is monitor mode's kept
  turns ([above](#kept-turns-7-days-across-a-restart-9211)).

## Turning it on (office lamps)

The unit is a template beside the crate, `crates/peek/lamp-peek.service`. It is
filled in as `deploy/units/README.md` says, and is not part of
`lampos.target`. A drop-in switches it on:

```ini
# /etc/systemd/system/lamp-peek.service.d/on.conf
[Service]
Environment=LAMP_PEEK=on
```

It answers on `127.0.0.1:8077`. **Reach it through ssh:**
`ssh -L 8077:127.0.0.1:8077 <lamp>`, then open `http://127.0.0.1:8077/`.

### One address on an office lamp: `http://lamp-xxxx.local/`

On an office lamp the drop-in can put it on port 80, as V1's monitor was,
with the token (below):

```ini
# /etc/systemd/system/lamp-peek.service.d/on.conf
[Service]
Environment=LAMP_PEEK=on
Environment=LAMP_PEEK_LISTEN=0.0.0.0:80
LoadCredential=peek-token:/etc/lampOS/peek/token
```

avahi already announces the lamp's name (`lamp-xxxx`, `docs/setup.md`). The
unit takes port 80 with one capability, `CAP_NET_BIND_SERVICE`, and no
other (`AmbientCapabilities=` and `CapabilityBoundingSet=`). It never runs
beside setup, whose hotspot page and nginx have port 80:
`ConditionPathExists=/var/lib/lampos-setup/done` keeps it off a lamp not
set up, and a reset that reboots leaves it off with that marker gone. A
reset started in place (#4500, setup.md) stops it with the lamp: it is not
part of `lampos.target`, so it is among the reset's `WRITERS` (`reset.rs`),
and it is not started again, since on port 80 it would keep the port from
setup, which ends serving at once on a port still held (`serve.rs`). It
comes back at the lamp's next boot once setup is done. Before this, an
in-place reset on such a lamp left setup with no page on the hotspot
(#4536). The product's unit (`deploy/product/lamp-peek.service`, monitor mode only) sits outside `lampos.target` for the same reasons. It has no `Conflicts=`
with `lamp-setup.service`: both are wanted by `multi-user.target`, and at
boot after a reset systemd would keep this unit's start and drop setup's,
and then this unit's condition fails and nothing listens (the reviewer on
#2259). A lamp set up while it was off starts it at the next boot, or by
hand.

Before the drop-in, check nothing else holds port 80 on that lamp: an
office lamp that still has V1's nginx enabled keeps it, and the page then
fails to bind until its start limit (`StartLimitBurst=5`).

Without a token it answers only when `Host` is `127.0.0.1`, `localhost` or
`[::1]` (403 otherwise). Then no other page in the same browser can reach it
under a name of its own pointed at `127.0.0.1` (DNS rebinding).

### Beyond the lamp: the token

**The page is plain HTTP.** On the network, the token in the form, and then
the cookie, cross it in clear with every request. Anyone on that network can
read the token and open the page. The ssh tunnel above is the way to reach
it. A token is only for a network the office trusts.

To answer on the network (`LAMP_PEEK_LISTEN=0.0.0.0:8077`) it needs a token,
passed by `LoadCredential=peek-token:/etc/lampOS/peek/token`. The token is 16
characters at least, made of letters, digits, `-`, `_` and `.`. Without a
token, or with one too short, it refuses to start (exit 2).

- **The token is never in the address.** An address lands in a browser's
  history and a proxy's log, so `?token=` is refused (400) even when it is the
  right one. The page asks for the token in a form (POST `/token`), then keeps
  it in a cookie (`HttpOnly`, `SameSite=Strict`). A script may send
  `Authorization: Bearer <token>` instead.
- Without the token, a request gets only the form: nothing of the lamp.
- Every answer is `Cache-Control: no-store`, `Referrer-Policy: no-referrer`,
  `X-Frame-Options: DENY`.

## Monitor mode: `LAMP_PEEK=monitor` (#5883, first piece)

A developer who owns the lamp opens the same page from a computer or phone
on the same Wi-Fi, by a one-time link from the app. The product installs
`deploy/product/lamp-peek.service` (outside `lampos.target`, as `lampos`)
with no `LAMP_PEEK`, so nothing listens; lamp-cloud's `monitor.set` (with
`LAMP_APP_MONITOR=on`, cloud.md, "The dev monitor") has root's helper write
the drop-in below and restart it, or stop it and remove the drop-in, and
`monitor.link` asks the admin socket for the code. Its second piece, the
[timeline](#the-timeline-from-the-bus-5883-second-piece), shows the words
heard and said in this mode only, and keeps its turns 7 days across a
restart ([above](#kept-turns-7-days-across-a-restart-9211)); camera frames
are a later piece of #5883's plan. **Off by default:** with `LAMP_PEEK` unset, or anything but `on` or
`monitor` exactly, the binary ends at once, nothing listens and no admin
socket is made.

```ini
# /etc/systemd/system/lamp-peek.service.d/monitor.conf
[Service]
Environment=LAMP_PEEK=monitor
```

- **Where:** `0.0.0.0:80` unless `LAMP_PEEK_LISTEN` says otherwise, so the
  page is `http://lamp-xxxx.local/`. The static token is not read: no
  `/token` form or `Authorization` header opens it.
- **Local network only.** A request from a peer outside 10/8, 172.16/12,
  192.168/16, 169.254/16, fe80::/10, fc00::/7, loopback, or the subnet of
  the lamp's own interface the request came to (its address and prefix, read
  with `getifaddrs`; never a /0; #7208: the office LAN, 172.168.20.0/24, is
  no RFC1918 range), IPv4 mapped in IPv6 read as IPv4, gets 403 and nothing
  of the lamp. glibc's `getifaddrs` reads the interface list over a netlink
  socket, so the unit's `RestrictAddressFamilies=` allows `AF_NETLINK` beside
  `AF_INET AF_INET6 AF_UNIX`; without it the list is unreadable, no prefix is
  found and a same-subnet peer outside those ranges is refused (#7456). Each
  refusal writes one journal line, `lamp-peek: monitor peer <peer> refused,
  local <address>, prefix /<n>` (or `no prefix (no interface holds the local
  address)`, or `no prefix (interface list unreadable: <error>)`), and
  nothing more. `Host` must be the
  lamp's host name, its `.local` name (`/proc/sys/kernel/hostname`), or the
  address the request came to, with or without a port; any other name gets
  403 (DNS rebinding). Both checks come before anything else, on every path.
- **The way in, a one-time code.** lamp-cloud asks on the admin socket,
  `/run/lampos-peek/admin.sock` (`LAMP_PEEK_ADMIN_SOCKET`; the unit's
  `RuntimeDirectory=lampos-peek`, mode 0700, socket 0600: the lamp's user
  and root only). Each connection gets one code, 32 random bytes as 64 hex
  digits, followed by a newline. A code is good **once**, for **5 minutes**
  (`monitor::CODE_LASTS`); at most 8 wait at once, the oldest going first.
- **The link carries the code in its fragment**, `http://lamp-xxxx.local/in#<code>`,
  so it is never in a request line or a log. `/in`'s few lines of script
  wipe the fragment from the address and history, post the code once
  (`POST /in`, `code=...`), and open `/`. A code in the address (`?code=`)
  is refused (400) and not spent.
- **A session cookie, in memory only:** `peek_session=<64 hex>; HttpOnly;
  SameSite=Strict; Path=/`, a random value, not the code. It opens every
  view and the stream. Sessions end after 12 hours, when peek stops or
  restarts (nothing is written), or when the switch goes off; a stream
  already open ends with its session, checked before each push and again
  before a push's sections are sent; a push still reading when the session
  ends is dropped there and sends nothing. **A stop ends every open
  stream at once** (#6401, P1): on SIGTERM (the owner's Off) each `/events`
  stream ends, a response still open after 1 s (`serve::STOP_WITHIN`) is
  dropped and the binary exits, under the unit's `TimeoutStopSec=2s`; an
  open stream once held a stop 81 s, until its client gave up. At most 4 are
  open; a fifth code gets 429 and is kept for when one ends.
- A used, expired or unknown code gets 401: "This link was used or is out of
  date: get a new one in the app." Without a session, every view gets 401 and
  only "Open the dev monitor from its link in the app."
- **Its flag and words socket** (#9211): [below](#words-in-monitor-mode-the-flag-and-the-words-socket-9211).
- **Plain HTTP, as V1's monitor was:** on the home network the cookie
  crosses in clear; anyone on that Wi-Fi who reads it can open the page
  until it ends.

### Words in monitor mode: the flag and the words socket (#9211)

The voice and lamp-tasks don't know lamp-peek's mode, and the bus is a
folder any lamp part may subscribe in. So a turn's exchange with the model
(`voice/exchange`) and a task's steps (`tasks/step`) go on the bus with
names, numbers and times only, and their words go to lamp-peek alone
(`crates/peek/src/words.rs`, `lamp_ipc::monitor`), as the eyes' frames go
to lamp-control alone (`crates/eyes/src/tap.rs`).

- **The flag**, `/run/lampos-peek/monitor` (beside the admin socket, in
  the unit's `RuntimeDirectory=lampos-peek`, mode 0700): an empty file,
  0600, made in monitor mode once the words socket listens, and removed
  at start in any other mode and when lamp-peek stops. systemd removes the
  whole folder whenever the unit stops, so turning monitor mode off removes
  it even if lamp-peek then fails to start. The voice (root) and lamp-tasks
  (`lampos`, the folder's owner) only look whether it is there (one
  `lstat`, a plain file only, never kept), before each hand-over: with it
  gone, nothing connects, and a flag removed mid-turn stops the next.
  The folder stays 0700: root and its owner are the only lookers, so it
  needs no wider mode.
- **The words socket**, `/run/lampos-peek/words.sock`, 0600: one line a
  connection, `{"topic":…,"message":…}`, the exchange or the step whole,
  at most 128 KiB, read within 200 ms. A writer hands words over only to a
  listener the kernel names `lamp-peek.service` as `lampos`
  (`SO_PEERCRED` and the pid's cgroup). Never waiting: the caller only puts the line in a queue of 8; a thread of its own, `monitor-words`, connects and writes (a write waits at most 50 ms), so a hung lamp-peek or a full backlog never holds a turn or a step. A line that finds the queue full is dropped, and the journal says so once (`lamp_ipc::monitor::Handover`). lamp-peek
  takes a line only from a connector the kernel names
  `lamp-voice.service` as root or `lamp-tasks.service` as `lampos`; any
  other is closed before a byte is read.
- **Who can turn words on:** only lamp-peek. lamp-tasks runs as `lampos`
  as lamp-peek does, so it could write in the folder, but a flag or a
  socket it or any other process put there gets no words: the writers
  hand them only to `lamp-peek.service`. No app, skill, add-on or
  lamp-control reads them: they are on no bus topic, and `voice/exchange`
  is in `lamp-skills`' `NEVER_READ` beside `tasks/step`.
- **Only the lamp's own turns:** the voice keeps a turn's words only for a
  turn it answered; a line held back, or declined before any call, gives
  no exchange at all, so its words go nowhere even with the flag there.
- **Kept as heard and said words are:** in the timeline's memory, and in
  the kept history under its rules ([above](#kept-turns-7-days-across-a-restart-9211)):
  only an answered turn's, or one the lamp began itself.

## What it cannot see

- **A part's own errors.** "systemd's last error" is the unit's newest line at
  priority error (`journalctl -p err`). The parts write their errors to
  stderr at info priority, so the column holds only systemd's own lines about
  a unit: a main process that exited, a start limit hit. A part's own error,
  or a panic, never shows there. An empty column is not "no trouble".
- **Builds of parts that run as another user.** `/proc/<pid>/exe` is readable
  only for its own user's processes, so a part running as another user shows
  `?` for its running build. Its release still shows.
- **The turn's owner.** It lives inside the voice, not on the bus.
- **Torque on or off.** The body doesn't say it on the bus. Its state says
  `stopping` as it stops, and its sentence then says why, "stopped with
  its torque off" for an overload. `effort` is how hard each joint works.
- **Seated.** The body says `standing`, from 0 folded to 1 standing; the
  seated measure (#2163) isn't on the bus.
- **A Live turn's steps.** Gemini Live sends no `answer_stages`, so a Live
  turn shows only its first audio after the decision.

## What `/status` costs

A read runs `systemctl show` once and `journalctl` once per unit (20 to 30
on a lamp), and reads the newest session's `events-*.jsonl` for its
`endpoint_worker` lines. So the rows are kept for 30 s
(`serve::STATUS_KEPT`), and a tab refreshing every 5 s reads them at most
twice a minute. A read hasn't been timed on a lamp yet. Time one on the
office lamp before a `/status` tab stays open beside a timed row. The one
page's Overview and Health use the same rows, kept the same 30 s, and one
read runs while the others wait for it (the reviewer on #2259), so an open
page reads them twice a minute however many tabs show it.

**A read has a deadline** (`units::READ_WITHIN`, 10 s in all; the reviewer
on #2259). While it runs, every `/status` and every push of the one page
waits for it, so a hung `systemctl` or `journalctl` would hold them all.
Each command is killed at the read's deadline (`units::output_by`), and
then tells nothing. The rows not read by then have no last error, and a
`systemctl show` past it gives no rows. So the page waits at most 10 s,
then goes on. A command's output is read as it comes, so a long one never
fills its pipe and stalls.

## Tests

`cargo test -p lamp-peek` runs the page on a real bus in a directory of its
own, and asks for it over HTTP:

- `every_view_reads_only_and_answers_only_get`: the bus's directory is the
  same after every view is asked for twice; POST, PUT, DELETE and PATCH get
  405; and no topic lists `peek` as a publisher.
- `with_the_camera_closed_no_box_is_drawn`: another part saying the eyes'
  camera is open is not taken; no word from the eyes means no box; `open` draws both faces; `closed` draws no box, id, point or presence,
  though the faces are still kept on the bus.
- `the_face_the_lamp_follows_is_marked_with_its_point`.
- `a_word_heard_never_reaches_any_view`: a planted word, sent heard, said and
  in a diagnostic's message, is on no view, while the counts are.
- `without_a_token_it_answers_only_as_this_machine`: `localhost`,
  `127.0.0.1` and `[::1]`, with or without the port, get 200; other names get
  403. With a token, any name does, the token being the gate.
- `with_a_token_only_the_form_or_the_header_opens_it`: a token in the address
  is refused, even the right one; the form sets the cookie; the cookie and the
  header open the views; a wrong token does not.
- `units::tests::a_unit_running_another_build_than_its_release_shows_both`:
  a unit running another build than its release is the one red row, and an
  error line of `<script>…` is shown escaped, never as markup.
- `beyond_this_machine_without_a_token_it_does_not_start`: the binary exits 2
  for the network with no token or a short one, and 0, saying it is off,
  without `LAMP_PEEK=on`.
- `the_one_page_streams_each_section_and_never_a_word`: on a real bus and a
  session folder of its own, the stream carries all seven sections:
  - a turn's steps with their own times and the slowest marked;
  - a turn the lamp began itself, and what held it;
  - an elbow 0.2 off where it was asked to be;
  - the body's values, and not another part's speaking as the body;
  - a health item's `<script>` escaped, and a part never heard from.

  A word planted in a `transcript` record, in `voice/heard` and among the
  body's values is in no section, nor on the page; the timeline has the
  turn heard without its words, and no words line.
- `the_stream_shows_the_lamps_harness_tasks_from_tasks_status`: a
  `tasks/status` with OpenClaw working shows its card in Tasks and
  `1 working (OpenClaw 1)` in Overview; a value with a `<script>` state is
  said to be unreadable, and no `<script>` reaches any section.
- `tests/tasks.rs` (#7208): OpenClaw working, Hermes settled idle and one
  unread task are three cards with their engine and state badges, the
  Hermes one greyed under Ended as done; each state's colour; an empty
  status says nothing is being worked on; the overview line counts working
  tasks per engine, with or without ones just handed over, and never
  empty brackets; a hostile engine name is escaped;
  `a_tasks_card_links_to_its_turns_in_the_timeline` (#9211: requests 32
  and 37 name task 1, 40 names task 2, the unread task 3 none);
  `a_tasks_card_lists_its_agents_steps_as_its_turn_card_does` (#9211: the
  prompt, a call and the reply with their time; words hidden outside
  monitor mode).
- `a_tasks_steps_show_on_its_started_card_only` (#9211: a reply on the
  started card, request 18, once, the prepared one, request 14, linking
  there; with no started card, on the newest naming the task).
- `a_lines_label_never_wraps_and_its_column_fits_every_label` (#9211:
  PROMPT once read "PRO / MPT"): `.lbl` is `white-space:nowrap`, its width
  (5.2em) fits every label the page draws, PROMPT and STAGES the longest.
- `the_stream_reads_only_and_asks_for_the_token`: POST, PUT, DELETE and
  PATCH get 405; without the token, 401 and no event; with its cookie, the
  sections.
- `the_page_looks_like_v1_and_loads_nothing_from_outside`: the page carries
  V1's token values, the shared classes and the phone layout, keeps every
  section's id, place and nav link, and has no `src=`, `href="http`,
  `@import`, `url(` or `@font-face`.
- `a_hostile_lamp_name_and_build_stay_escaped`: a `<script>` host name and an
  `<img>` build show as text in the top bar, never as markup.
- `turns::tests::a_turns_steps_and_end_are_read_from_its_records_and_nothing_else`
  and `turns::tests::the_records_are_read_on_from_where_the_last_read_ended`:
  - only new lines are taken, and half a line waits for its end;
  - only the newest 20 turns are kept;
  - a long file is first read from near its end;
  - a newer session starts again.
- `tests::the_unit_takes_port_80_only_once_setup_is_done`: the unit's
  setup condition, no `Conflicts=` with setup, its one capability, and its
  0700 state folder (#9211).
- `the_units_are_read_once_however_many_ask_at_once`: four asking at once
  while the rows have run out make one read.
- Monitor mode (#5883):
  - `monitor_mode_is_off_by_default_and_nothing_listens`: `LAMP_PEEK`
    unset, `off`, `MONITOR` or `monitor ` ends the binary at 0; nothing
    answers on the port and no admin socket is made; a monitor flag left
    there is removed, and no words socket is made (#9211).
  - `monitor_mode_makes_its_flag_and_removes_it_when_stopped` (#9211): the
    flag and the words socket (0600) are there once it listens, and the
    flag is gone after a SIGTERM.
  - `words::tests` (#9211):
    `the_flag_is_made_in_monitor_mode_and_removed_otherwise`;
    `only_a_writer_let_in_reaches_the_timeline` (a connector not named the
    voice or lamp-tasks hands nothing over; without words on, nothing is
    kept). `lamp_ipc::monitor::tests`:
    `the_flag_is_a_plain_file_looked_at_each_time`,
    `a_listener_that_is_not_lamp_peek_is_handed_no_words`,
    `the_flag_removed_stops_the_next_hand_over`,
    `a_hand_over_never_waits_on_lamp_peek`,
    `only_lamp_peek_reads_and_only_the_voice_and_lamp_tasks_write`.
  - `timeline::tests` (#9211):
    `an_exchanges_words_stay_whichever_copy_comes_first`,
    `a_prompt_ends_nothing_and_a_reply_keeps_its_answer`;
    `a_card_shows_its_exchange_words_only_in_monitor_mode`.
  - `monitor_mode_refuses_an_off_lan_peer_and_a_foreign_host`: a peer at
    203.0.113.9 gets 403 on every view, `/in` and the stream; from the
    LAN, `Host` other than the lamp's names or address gets 403, and the
    lamp's own gets the way in, the views 401 without a session.
  - `monitor::tests::a_peer_on_the_lamps_own_subnet_is_answered` (#7208):
    172.168.20.239 to a lamp at 172.168.20.21/24 is answered, 172.168.21.5
    and 8.8.8.8 are not, a /0 answers nobody; and
    `monitor::tests::loopback_is_its_own_interface`: the interface's prefix
    is read for 127.0.0.1, none for an address no interface holds.
  - `monitor_mode_a_code_opens_once_and_its_cookie_dies_with_a_restart`:
    the binary on a real socket; the admin socket is 0600; `?code=` is 400;
    the code posted once sets the cookie, which opens every view; posted
    again it is 401; the token's form opens nothing; after a restart the
    cookie gets 401.
  - `monitor_mode_a_stop_ends_every_open_stream_and_the_binary_within_2_s`
    (#6401): the binary with two `/events` streams open; after SIGTERM
    both streams end and the binary exits 0, all within 2 s.
  - `monitor_mode_an_open_stream_ends_with_its_session`: an open `/events`
    ends when its session does; then `/bus` with the cookie is 401.
  - `monitor_mode_a_session_ending_during_a_read_sends_nothing_read_after`:
    units read slowly, returning a row of their own 1 s after the session's
    end; the stream ends within 500 ms of the end without that row, and
    `/bus` is 401.
  - `monitor::tests`: a code works once; on a fake clock it is good at
    4:59 and refused at 5:00; a fifth browser is refused and sessions end at
    12 h; a new gate (a restart) knows no session or code; the LAN and
    `Host` tables.
  - `tests::only_monitor_asks_for_monitor_mode`.
  - `monitor_mode_the_timeline_shows_a_turn_in_order_with_its_words_escaped`:
    a turn planted on a real bus (heard, verdict, light, the same light
    again, a skill, said) and a record of its stages: the timeline shows
    heard, understood with the final words' time, the light once, the
    skill, said with the first audio, in that order with rising times from
    +0 ms and one step marked slowest; `<script>` in the words is escaped;
    the skill's `why` is not shown; `/bus` has no word; the page carries the
    words line.
  - `timeline::tests`: the newest 500 kept; what the lamp did goes to the
    turn that holds its time, and not before it, after it ended or after a
    held-back verdict; a number seen again 60 s later is another turn;
    words cut to 300 characters; a handed turn keeps its task's end past
    the kept tasks, and tasks no turn handed over never push its task out.
  - `a_cards_id_stays_when_an_earlier_step_comes_late`: the words heard
    after the line said keep the card's id.
  - #7267, on a real bus with a weather turn, a turn handed to OpenClaw
    whose task's steps come out of order and end in a reply, a turn with no
    decision, a steered follow-up, an error, a task of 59 calls ending in
    an error, and two tasks settled failed and needing input:
    `a_weather_turn_reads_local_weather_with_its_first_reply` (LOCAL ·
    weather, DONE, ⚡ from the decision);
    `a_handed_turn_shows_its_task_steps_in_order_with_the_reply` (AGENT ·
    OpenClaw · task 2, the steps by number, the reply, `<script>` escaped);
    `without_monitor_mode_step_words_are_absent_and_tool_names_shown`;
    `a_task_shows_at_most_fifty_steps_and_keeps_its_final_error` (50 shown,
    "9 more", the error past them, the card ERROR);
    `a_task_settled_failed_reads_error_and_needing_input_its_own_label`;
    `no_decision_shows_a_neutral_path_and_an_error_its_code` ("no decision came for request 6", never
    a guessed LOCAL, AGENT or SKILL);
    `a_steered_follow_up_nests_under_its_host_turn`. On made cards:
    `a_handed_turn_times_to_its_agent_reply_and_labels_its_first_reply` (⏱
    to the agent's reply, ⚡ labelled first reply or first token) and
    `an_active_card_with_no_event_for_five_minutes_reads_stale` (a fake
    clock at 5 min and 5 min + 1 ms; a task still listed stays ACTIVE).
  - #9211, Leo's goal: `timeline::tests::the_out_line_is_the_reply_from_its_pieces_or_its_line_never_empty`
    (the pieces, `voice/line` joined once or alone, a second reply
    joined, a skill's line no reply, none without words);
    `timeline::tests::a_task_made_outside_a_voice_turn_has_its_own_card`
    (tasks 102 and 103 going get cards with their engine; a hand-over takes
    103; 102 settled is kept); `timeline::tests::what_the_lamp_did_never_joins_a_tasks_card`;
    `a_card_never_shows_empty_quotes_and_explains_what_it_lacks` (no `“”`,
    `PATH ?`, `NO END`, "the lamp began it" or bare `?`; each sentence that
    replaces them); `the_turns_tab_lists_the_kept_turns_by_day_and_kind`
    (newest day first, each count's link, a filtered page's links);
    `history::tests::a_day_is_its_utc_date`;
    `history::tests::kept_turns_are_counted_and_paged_by_day_and_kind`
    (counts on append, at start and after a prune; a day's and a kind's
    pages).
  - Kept turns (#9211):
    `history::tests::the_bounds_are_seven_days_32_mb_and_an_hour`;
    `history::tests::kept_turns_are_read_back_after_a_restart` (a new
    history on the same file reads them back, words and all, 0600);
    `history::tests::the_hourly_tidy_drops_a_turn_older_than_seven_days` (a
    fake clock: never read back past 7 days, kept by an append, dropped by
    the tidy; the writer's wait until the hour is due);
    `history::tests::the_bounds_are_enforced_at_start` (a fake clock and a
    smaller cap: the file written again before anything is read back);
    `history::tests::at_the_size_cap_the_oldest_turns_go` (a 4 KB cap, never
    passed, the newest kept, a stale `.new` made again 0600);
    `history::tests::only_the_lamps_own_turns_keep_their_words` (held back
    and unjudged turns read back with no word, nor their agent's; answered
    and the lamp's own whole); `history::tests::the_history_pages_newest_first`
    (120 turns, three pages); `history::tests::a_line_that_does_not_read_is_skipped`;
    `history::tests::forget_removes_the_kept_turns`;
    `history::tests::a_failed_append_never_stops_the_writer`;
    `timeline::tests::a_turn_is_kept_once_when_it_is_over` (said at once, a
    handed one when its task ends, one that never ended after 5 min quiet,
    one read back never again, none without a history);
    `monitor_mode_history_pages_the_kept_turns` (`/history`, 50 a page,
    escaped, the older and newer links; outside monitor mode none);
    `monitor_mode_keeps_a_turn_across_a_restart_and_no_other_mode_keeps_any`
    (the binary: a turn said is in `turns.jsonl`, 0600, and on `/history`
    after a restart; `LAMP_PEEK=on` and off remove it at start, and on
    writes none);
    `tests::the_units_remove_the_kept_turns_before_any_start_but_monitor_modes`
    (both units' `ExecStartPre=` run by `/bin/sh` as systemd runs it: the
    file and its `.new` removed with the switch unset, `on` or `monitor `,
    kept with `monitor`); and in setup's tests
    `the_dev_monitor_off_removes_the_kept_turns_after_lamp_peek_stopped`
    (`tests/update_lock.rs`: still there at the stop, gone after it; kept
    when the stop fails; a failed removal said; root's unit may write the
    folder and the reset wipes it).
  - `one_skill_run_is_taken_by_one_turn_only` (#7873): a `use_skill` and a
    `make_skill` turn in one minute and one run: only the later turn shows
    it; a second run goes to the other turn.
- `units::tests::a_command_past_its_deadline_is_killed_and_tells_nothing`:
  a command that ends tells its output; `sleep 30` with a 200 ms deadline
  tells nothing, well within 5 s; past the deadline none is started.
- `turns::tests::denied_root_metadata_and_file_keep_the_read_status_and_recover`:
  real permission refusals at all three boundaries, first-read unavailable
  and later stale rows, and an unfinished line recovered without losing bytes.
  Permission tests assert that the OS refuses the read; run them as an ordinary
  user, as native ARM64 CI does.
- `turns::tests::a_denied_new_session_keeps_the_old_rows_stale_until_it_can_be_read`
  and `turns::tests::missing_and_failed_reads_are_distinct_from_an_empty_readable_session`:
  a denied new session keeps the old rows until recovery; missing, failed,
  and successfully empty reads stay distinct.
- `a_record_joins_only_a_card_of_its_own_voice_session`: a card begun
  before the records' session keeps its own timings and status (DONE, no
  ERROR, no first audio) where the new session has a failed turn of its
  number.
- `turns::tests::a_segment_emptied_and_filled_again_is_read_from_its_start`
  and `turns::tests::segments_are_read_in_the_order_they_were_written`: a
  segment filled again past the last read's end is read from its start
  without the old half line; what held a turn is its newest file's record.
- `serve::tests::a_cancelled_turn_read_keeps_its_cache_lock_without_blocking_the_runtime`:
  a held filesystem-side lock and a cancelled requester keep one read in
  flight while another task can still run on the single runtime thread.
- `the_stream_reports_denied_sessions_and_recovers_without_words_or_paths`:
  one authenticated HTTP event stream moves from denied to readable, then
  stale and recovered; an unauthenticated request sees no events or error
  status. Synthetic words and paths stay out, old metrics are marked stale,
  and unread bytes appear once after recovery. It prints the first denied
  read and each permission-change-to-event duration and checks the host's
  under-2-second target with a fast synthetic unit-status reader. While
  denied with no row read, Turns points to Timeline, whose bus state is
  empty, and Overview's first audio is "not known from the bus", never the
  error.
- `with_the_voices_sessions_private_turns_shows_the_bus_turns` (#7208): with
  the sessions folder at mode 0, Turns points to Timeline, which says "No
  turn heard yet.", then, once a turn is heard and said on the bus, shows
  its card there, once, with no permission error and no words outside
  monitor mode; Overview's first audio says "not known from the bus".
- `a_quiet_section_is_sent_once_and_again_when_it_changes`: on a quiet lamp
  an open stream gets Timeline, Turns and Tasks once and not again for
  2.5 s, then the Timeline again when a turn is heard.
