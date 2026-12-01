# Lamp School

Teach the Autonomous Lamp a skill by talking to it. The lamp on its desk fills the window, its skills are a row at the
foot (as a game keeps its hotbar), and the plus opens a chat in which the lamp tries what it is told right there and
keeps what you like. A skill can then be sent to a lamp, which plays it.

It is a site of its own, kept in this folder at the owner's ask (1 December 2026). Nothing here is built into a lamp,
installed on one or run by one.

## Read this first: which lamp it knows

Lamp School was built against the **V1 lamp**: the tree at this repository's root (`hal/`, `system/`, `robots/`), with
its Python HAL and os-server. In this folder's code and comments, "lampOS", "HAL", `hal/...` and `robots/...` mean that
tree, not the Rust lampOS this folder sits in.

- The lamp's body on the page (its joints, limits, speed limit and tip-over check), its 28 own moves and its ring's
  effects are V1's.
- "Send to my lamp" speaks V1's web API. It was tried only on V1's simulator. **A lamp on the V2 image has no such
  API, so nothing here reaches a V2 lamp yet.**
- The way to a V2 lamp is the lamp SDK beside this folder (`../sdk`): its `move` op plays frames of five joints, and
  `skill.push` puts a skill on the lamp. Neither is used here yet, nor are V2's own model of the lamp
  (`../docs/lamp.model.json`) and its gestures. See "Not done".

## Run it

    cd lampOS/lamp-school
    pnpm install
    pnpm dev            # the page on http://127.0.0.1:5273, its backend on 8810

It needs Node 24, pnpm, and Claude Code signed in on this computer: a chat with the lamp is a Claude Code session.
Without it the page still works (the lamp, its row, every skill it starts with); only the chat says what it needs.
The first run puts the lamp's model in place (see "The lamp's model").

    pnpm build && pnpm start     # the built page and the backend together, on 8810
    pnpm test                    # the body's checks against V1's own answers, the move format, the row, the backend, the AIs, a lamp, the model
    pnpm test:e2e                # the page in the Chrome on this computer, the backend stood in for
    node scripts/try-agent.mjs "a sneaky peek" "slower" "good lamp"          # a real chat from the command line
    node scripts/try-agent.mjs --ai=claude:claude-haiku-5-5 "a sneaky peek"   # the same, on an AI of your choice
    node scripts/try-free.mjs    # the free AI's whole way with the real Claude Code and a stand-in for DeepSeek (no key)

What is set by the environment (all optional):

    LAMP_SCHOOL_DEEPSEEK_KEY     the free AI's key; or put it, alone on a line, in data/deepseek.key (never committed)
    LAMP_SCHOOL_DEEPSEEK_MODEL   the DeepSeek model (deepseek-v4-pro); LAMP_SCHOOL_DEEPSEEK_URL where it is asked
    LAMP_SCHOOL_FREE_TURNS       free messages a visitor may send in a day (120)
    LAMP_SCHOOL_MODEL            the Claude model a new visitor starts on where there is no free AI (claude-opus-5-5)
    LAMP_SCHOOL_EFFORT           how hard the lamp thinks (low)
    LAMP_SCHOOL_PORT             the backend's port (8810); LAMP_SCHOOL_PAGE_PORT the page's while it is worked on (5273)
    LAMP_SCHOOL_LOG              set: every tool call the lamp makes is printed, with the move it wrote
    LAMP_SCHOOL_GLB              a file that is the lamp's 3D model; LAMP_SCHOOL_GLB_URL another address for it;
                                 LAMP_SCHOOL_NO_DOWNLOAD set: it is never fetched

## On the page

- **The row.** Nine slots, each a skill: a press, or its number key, and the lamp does it. A new row holds four of the
  lamp's own and four taught at the school (Big sneeze, Peekaboo, Double take, Disco), with the ninth free.
- **The search** (E). Every skill there is: yours, the 15 taught at the school, the lamp's 28. Press one and then a slot
  or a number, or drag it to a slot. A skill picked there can be sent to your lamp, downloaded as the recording a V1
  lamp takes, and, if it is your own, forgotten.
- **The plus** (T). A new chat. Say a move or a feeling; the lamp tries it on the desk and asks; say what should change;
  say "good lamp" and it is kept under a name, in the first free slot. The skill being taught has a slot from its
  first try.
- **The AI**, in the chat's head: its name alone ("Opus 5.5"), which opens the choice. See below.
- **Your lamp**, the round button at the top right: connect a lamp once, then "Send to my lamp" on any skill. See below.
- Esc puts the chat away with what is written in it kept; the round button at the bottom right, or T, brings it back.

## How a skill is made

A chat is one Claude Code session that answers as the lamp and has three tools (`server/mcp.ts`): `try_move`,
`keep_skill` and `look_at`. The lamp writes a draft (`src/lamp/moves.ts`): parts in order, each one of its own recorded
moves bent (a piece of it, slower, bigger, mirrored), key poses, or a wait; the ring's light; small sounds. `made()`
turns the draft into 30 poses a second and holds it to what a V1 lamp holds a recording to (`src/lamp/body.ts`, ported
from V1's HAL and tested against its own answers):

- every joint inside its limit (`robots/lamp/SAFETY.md`): a pose past one is flattened there, and that is said;
- no joint faster than 120 degrees a second: the time is stretched, as the lamp stretches it;
- the body never leaning more than 22 mm off its base: a draft that does is refused, as the lamp refuses the recording,
  and the lamp is told which pose and what brings it back, and tries again by itself.

So a move that plays on the page is one a V1 lamp would take. Nothing here is trained: the lamp sits on its base with
five position servos, so a drawn motion is already one it can do.

## Which AI answers (the chat's head)

- **DeepSeek, free.** Lamp School pays for it with its own key. The turn is the same Claude Code, pointed by its
  environment at the backend's own way to DeepSeek (`server/llm.ts`, `/llm/deepseek/v1/messages`). The key never reaches
  Claude Code or the page; a request is let through only with a token made for one turn, while that turn runs; the model
  is the backend's choice; a turn has three requests at once at most. 120 free messages a day for a visitor, then:
  "That is today's 120 free messages. Come back tomorrow, or pick Claude with your own plan in the chat's menu."
  It is named in the menu only where a key is set, and is then what a new visitor starts on.
- **A Claude model, on your own Claude plan** (Fable 5.2, Opus 5.5, Sonnet 5.5, Haiku 5.5): the Claude Code signed in on
  the computer the backend runs on. Not signed in, the chat's foot says how.

The choice is the player's, kept in their browser, and holds from their next message: the chat goes on with the new AI
in a conversation of its own, told what was said. Measured on 1 December 2026, one phrase each, seconds to the first try
and to the lamp's words: Haiku 5.5 6.0 and 7.5, Sonnet 5.5 7.4 and 9.2, Opus 5.5 9.2 and 11.2, Fable 5.2 11.5 and 12.7.

**Not tried with the real DeepSeek:** no key was at hand. The whole way is tested with a stand-in that speaks DeepSeek's
API (`tests/ai.test.ts`), and proven with the real Claude Code through the relay (`scripts/try-free.mjs`: a real turn
tried a move and spoke). How well and how fast DeepSeek itself writes a lamp's moves is not known until a key is set:
time its models first (`LAMP_SCHOOL_DEEPSEEK_MODEL`).

## Sending a skill to a lamp (V1 only)

The round lamp button at the top right connects a lamp: its address (`lamp-xxxx.local`, or its numbers) and its admin
password, which is used once to sign in and never kept; what the browser keeps is where the lamp is and the session it
gave. Then "Send to my lamp" (on a skill picked in the search, and on the line of a chat that says a skill was kept)
puts the skill on that lamp and plays it there.

The backend does the sending (`server/lamp.ts`), through the V1 lamp's own web API, the one its settings page uses:
`POST /api/login`, then `/api/hardware/servo/upload`, `/servo/play` and `/led/*`. So the lamp has to be on the same
network as the computer the backend runs on. What it does, and why:

- the move is checked again on the backend, with the lamp's own limits, before anything is sent: HAL takes any
  well-formed file, refuses a leaning one only when it plays it, in its own log, and still answers "ok";
- a taught skill is written as `school_<name>`, never over a name the lamp has: an upload replaces whatever has its
  name. One of the lamp's own skills is played by its own name, with nothing uploaded;
- it is sent again every time it is played: the lamp loses an uploaded recording when it updates its HAL;
- the ring's light goes with it, each change at its time after the two seconds the lamp eases into a recording, at the
  brightness the lamp shows a feeling at, and the lamp's own light is given back at the end. Sounds are not sent;
- the lamp is asked afterwards whether it is playing it, and what it refuses is said in plain words (asleep, held
  still, its password asked again);
- the address must be on the person's own network (a name ending .local, or private numbers): the backend calls
  nothing else.

**Tried against V1's simulated lamp** (`make sim` at the repository's root, its HAL), from the page in Chrome on
1 December 2026: a skill taught in the chat (`school_strict_no`) and one of the school's (`school_spy_peek`) were
uploaded and played; `GET /servo` named the second as playing, its ring went through the move's lights and back, and
the simulator's own view showed it moving. That simulator connects by its address (`127.0.0.1:5131`) with no password.
**Not tried on a real lamp, of either kind.**

## The skills taught at the school

Fifteen, taught in a chat on this page in Chrome on 1 December 2026, each watched before it was kept:

| Skill | What the lamp does | Seconds |
|---|---|---|
| Big sneeze | Three gulps of air, a big ACHOO forward, then a quick shake off | 5.8 |
| Spy peek | Creeps round to spy, gasps, ducks low in the dark, then pops back up | 8.9 |
| Double take | Glances left, looks away like it's nothing, then snaps back in shock and leans in to stare | 7.6 |
| Big idea | Ponders with a slow head tilt, then pops up bright with a happy wiggle | 7.0 |
| Peekaboo | Hides low in the dark, pops up, then hides again and pops up bigger | 8.9 |
| Read book | Leans out over the book, reads two lines, then nods because it's good | 9.0 |
| Lighthouse | Stands tall and sweeps a bright white beam across the room and back, winking as it passes the front | 9.4 |
| Disco | Points up high to one side, down low to the other, four times, then strikes a pose | 8.4 |
| Sulk | Huffs away, peeks back to check, then turns away again drooping | 8.4 |
| Dizzy | Rolls its head in three faster circles, wobbles side to side, then shakes it off | 9.5 |
| Cobra | Rises from the basket swaying to the pipe, hoods up, then strikes | 8.1 |
| Fly snap | Follows a buzzing fly with quick looks, freezes, then snaps at it | 7.4 |
| Smitten | Looks up, leans in, tilts with a sigh glowing pink, then looks away shy | 8.1 |
| Robot dance | Stiff, jerky moves one at a time, with a dead stop and a beep after each | 7.2 |
| Champion | Puffs up proud, glances at the crowd left and right, then takes a slow deep bow | 8.5 |

To see them: `pnpm dev`, open the page, press E, and press any of them.

They ship with the page as the drafts the lamp wrote (`src/lamp/taught.json`), made into moves and checked each time
the page loads, and held to the lamp's limits by `tests/taught.test.ts`. `scripts/export-taught.mjs` writes that file
from a backend's log (`data/taught-2026-12-01.txt` is the session's).

Beside them are 28 of the V1 lamp's own 29 recorded moves (`src/lamp/recordings.json`: Hello, Yes, No, Curious and the
rest), each with the light the lamp shows that feeling in. Nobody taught those here: they are the lamp's, captured
from a person steering a V1 lamp (`robots/lamp/docs/motion-playback.md`: "teleop captures").

### What a skill is, on disk

A taught skill is about 1 kB of JSON (`taught.json` holds the fifteen in 28 kB): its name, a line saying what it is,
and the draft the lamp wrote. A draft is key poses with their times (each joint in degrees, and how it eases in),
waits, pieces of the lamp's own recorded moves, the ring's light at its times, and small sounds at theirs. When it is
played it is made into 30 poses a second of five joints (176 to 286 poses for these fifteen). When it is downloaded or
sent it is written as a V1 recording: a CSV, one line a pose, a time and five joints.

The lamp's own 28 are recordings as they are: 20 poses a second, 5,604 poses in all, 175 kB (`recordings.json`).

Nothing is trained, and there is no reinforcement learning and no model's weights: a skill is the words and numbers
above, written by the AI in the chat, checked by `body.ts`, and kept when a person says it is good.

## The lamp's model

The lamp on the page is the lamp's own CAD model (`robots/lamp/hardware/cad/glb/lamp.glb` at the repository's root):
22 MB and 459,000 triangles. It is kept once, in the repository's large-file store, and not a second time here:
`public/lamp.glb` is not committed. `scripts/model.mjs` (run first by `pnpm dev`, `pnpm build` and `pnpm test:e2e`;
alone as `pnpm model`) puts it there and checks its SHA-256, from the first of these that holds the right bytes: a file
you name (`LAMP_SCHOOL_GLB`), this computer's cache (`~/.cache/lamp-school`), the checkout itself, and last GitHub, at
a fixed commit. One computer fetches it once.

The page is built against the model as it was on 24 August 2026. The repository's newer one (18 November 2026, two
meshes renamed) has not been tried here.

## What is where

    src/lamp/body.ts        the lamp's body: joints, limits, speed, the tip-over check (from V1's HAL)
    src/lamp/moves.ts       a move, a draft, and how one becomes the other; the lamp's recorded moves
    src/lamp/led.ts         the ring of 32 lights and its effects (from hal/drivers/rgb/effects.py)
    src/lamp/skills.ts      a skill; the lamp's own 28 and the 15 taught at the school (taught.json)
    src/lamp/stage.ts       the lamp on its desk, in three.js: the real model, driven bone by bone
    stage-test.html         the lamp alone, in any pose or skill, for looking at it (dev only: src/lamp/stage-test.ts)
    src/lamp/sound.ts       its small sounds
    src/lamp/wire.ts        what the page and the backend say to each other
    src/App.tsx             the one screen
    src/skillrow.tsx        the row, the search, the plus
    src/chat.tsx            the chat; src/aipicker.tsx the AI in its head
    src/mylamp.tsx          your lamp: its button and panel, and "Send to my lamp"
    src/store.ts            what a player has, kept in their browser
    server/index.ts         the backend's doors; server/chats.ts the chats it holds
    server/agent.ts         the lamp's turn (Claude Code); server/prompt.ts what it is told; server/mcp.ts its tools
    server/ais.ts           which AIs are offered, and the free one's limit; server/llm.ts the free one's way to DeepSeek
    server/lamp.ts          the way to a V1 lamp
    scripts/                the lamp's model, bringing V1's recordings in, chats from the command line, the taught skills
    data/                   the log the taught skills were written from; the free AI's key, where there is one (never committed)

## What was run

On 1 December 2026, on a Mac, in this folder: `pnpm typecheck`, clean; `pnpm test`, 74 pass; `pnpm test:e2e`, 10 pass
(Chrome, the backend stood in for); `pnpm build`. Real chats ran on all four Claude models, and fifteen skills were
taught in one. Not run: the real DeepSeek, a real lamp, and anything of V2 (its simulator, its SDK, a V2 lamp).

## Found in the play test, and changed

Played in Chrome on 1 December 2026 (the row, keys, the search, placing, the chat, keeping, forgetting, looking round,
and fifteen skills taught):

- the line over the row went on naming a skill long after it had played: it now says what is pointed at or playing;
- the lamp said sorry for being "slowed" in most answers, and sometimes when nothing had been slowed: its tool no longer
  quotes a speed that changed nothing, and a slowing too small to see is said to be so;
- its springy arrivals start four times faster than their average speed, and what it was told about speed was a little
  off: it is now told how long a turn needs for each kind of easing;
- first tries ran long (six of fifteen took 10 to 14 s): it is told to keep a move to one idea, and a draft past 12 s
  is sent back to it once to be cut, unless the person asked for a long one;
- it did not know where the book is: it is told what is on its desk;
- the lamp's panel was see-through over the chat: it is solid.

Still so: a first try takes 5 to 10 s on Claude's larger models (Haiku is the quickest); a kept skill gets no slot once
all nine hold the player's own; a drag in the row is covered by the Playwright test only (placing by press was played).

## Two things about V1's simulator that the page had to settle

- **Which way the base turns.** V1's simulator turns the model's base the other way for a rising `base_yaw`
  (`hal/static/lamp-simulator.html`, `RIG_AXES`). On the lamp a rising `base_yaw` turns it to its own right: its
  tracker says so ("device-verified", `hal/drivers/tracking/servo_follow.py`), and so do the URDF and the `right` aim
  (+88). This page turns it to its right.
- **What the model's drawn pose is.** The simulator takes the pose the model was drawn in to be the `center` aim; the
  URDF takes it to be where the recordings begin. They differ by about 33 degrees at the head. This page draws as the
  simulator does, since the aims' names are only true that way (`wall` level, `user` a little up, `desk` down), and
  checks tip-over on the URDF, since that is what the lamp itself does. So the lean the check scores and the picture do
  not share a zero. A photo of a real lamp at a known pose would settle which is right.

## Not done

- **A V2 lamp.** The lamps that ship run the V2 image, and nothing here speaks to one. That is the next piece: the
  lamp's body and its own moves taken from V2 (`../docs/lamp.model.json`, its gestures), a skill played through the
  SDK's `move`, and a kept skill put on the lamp with `skill.push`, so the lamp can do it without the page.
- **A real lamp.** Nothing here has moved one. The checks are V1's own, ported and tested against it, and the way to a
  lamp is tried against V1's simulator; the way a drafted move looks on a real lamp has not been seen.
- **The lamp knowing a sent skill.** On V1 a sent skill is a recording the page plays on the lamp; the lamp's own agent
  does not know its name, so "do the sneaky peek", said to the lamp, does nothing.
- **A lamp that is not on the backend's network.** A public Lamp School cannot reach a lamp in someone's home.
- **A public site.** The backend answers the page on the computer it runs on. A public one needs accounts (the free AI's
  limit is by where a request comes from, which a person can walk round; a player's skills are in their browser only),
  a sign-in to Claude that is the visitor's own, and a sandbox for the turn. No leaderboard is wanted. A gallery (a page
  of skills other people taught, to try and take) waits on accounts.
- **Another provider's AI with your own key.**
- **The model's weight.** It is the CAD model as it is: 22 MB and 459,000 triangles. Fine on a laptop, too heavy for a
  phone on a slow line.
- **Nobody has heard the sounds.** They are made in the browser and were only measured.
- **A chat's own record.** Claude Code keeps a file for each chat in its own folder
  (`~/.claude/projects/...lamp-school-room`), which nothing here clears.
