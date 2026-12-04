# Lamp School

Teach the lamp a new move by talking to it. The lamp on its desk fills the window, its moves are a row at the foot (as
a game keeps its hotbar), and the plus opens a chat in which the lamp tries what it is told right there and keeps what
you like.

It is a site of its own, kept in this folder at the owner's ask (1 December 2026). Nothing here is built into a lamp,
installed on one or run by one.

**This is stage 1** (the owner, 1 December 2026: the site where people teach a new move, released first, "stage by
stage"). A move is made, checked as the lamp's body checks one, played on the page and kept. Getting a move onto a real
lamp is a later stage: see "Not done".

## A move, a gesture, a skill

- A **gesture** is a move the lamp comes with: yes, no, curious. The body has 21 (`crates/body/src/clips/data.rs`).
- A **move** is one somebody made: Big sneeze. Lamp School makes these.
- A **skill** is something else: rules, with a trigger, steps and permissions (`docs/skill-format.md`). A skill may use
  a move. Lamp School makes no skills.

## Run it

    cd lampOS/lamp-school
    pnpm install
    pnpm dev            # the page on http://127.0.0.1:5273, its backend on 8810

It needs Node 24, pnpm, and Claude Code signed in on this computer: a chat with the lamp is a Claude Code session.
Without it the page still works (the lamp, its row, every move it starts with); only the chat says what it needs.
The first run puts the lamp's 3D model in place (see "The lamp's model").

    pnpm build && pnpm start     # the built page and the backend together, on 8810
    pnpm test                    # the body's checks, a move's making and its file, the row, the backend, the AIs, the model
    pnpm test:e2e                # the page in the Chrome on this computer, the backend stood in for
    node scripts/try-agent.mjs "a sneaky peek" "slower" "good lamp"          # a real chat from the command line
    node scripts/try-agent.mjs --ai=claude:claude-haiku-5-5 "a sneaky peek"   # the same, on an AI of your choice

What is set by the environment (all optional):

    LAMP_SCHOOL_DEEPSEEK_KEY     the free AI's key, a relay key; or put it, alone on a line, in data/deepseek.key (never committed)
    LAMP_SCHOOL_DEEPSEEK_URL     where the free AI is asked (the company relay's DeepSeek); LAMP_SCHOOL_DEEPSEEK_MODEL its model
    LAMP_SCHOOL_FREE_TURNS       free messages a visitor may send in a day (120)
    LAMP_SCHOOL_MODEL            the Claude model a new visitor starts on where there is no free AI (claude-opus-5-5)
    LAMP_SCHOOL_EFFORT           how hard the lamp thinks (low)
    LAMP_SCHOOL_PORT             the backend's port (8810); LAMP_SCHOOL_PAGE_PORT the page's while it is worked on (5273)
    LAMP_SCHOOL_LOG              set: every tool call the lamp makes is printed, with the move it wrote
    LAMP_SCHOOL_GLB              a file that is the lamp's 3D model; LAMP_SCHOOL_GLB_URL another address for it;
                                 LAMP_SCHOOL_NO_DOWNLOAD set: it is never fetched

## On the page

- **The row.** Nine slots, each a move: a press, or its number key, and the lamp does it. A new row holds four of the
  lamp's own gestures and four moves taught at the school, with the ninth free.
- **The search** (E). Every move there is: yours, the 15 taught at the school, the lamp's 21 gestures. Press one and
  then a slot or a number, or drag it to a slot. A move picked there can be downloaded as the file a lamp takes, and,
  if it is your own, forgotten.
- **The plus** (T). A new chat. Say a move or a feeling; the lamp tries it on the desk and asks; say what should
  change; say "good lamp" and it is kept under a name, in the first free slot.
- **The AI**, in the chat's head: its name alone ("Opus 5.5"), which opens the choice. See below.
- Esc puts the chat away with what is written in it kept; the round button at the bottom right, or T, brings it back.

## The lamp's body, as the page has it

Everything about the body is the lamp's own software's, read from this repository and cited where it is used
(`src/lamp/body.ts`):

- **Five joints**, in a move's own order: the head's pitch and roll, the base's yaw, the shoulder and the elbow
  (`crates/body/src/moves.rs`). On the page a pose is each joint's degrees from the pose a standing lamp is in; at the
  lamp it is whole encoder counts, 4,096 to a turn.
- **A move** is 1.5 to 10 s long, begins and ends with the lamp standing, and is at most 251 poses. The page makes 25
  poses a second, 40 ms apart.
- **How fast:** 900, 1,300, 1,000, 800 and 800 counts a second for the five joints (79, 114, 88, 70 and 70 degrees).
  A draft that asks for more is slowed, never refused.
- **How far (the reach).** Two are kept, both from the body's own numbers:
  - `TODAY`, what any lamp takes today: 17.5 degrees of pitch and of roll either way, 21.9 of yaw, 30.7 of the
    shoulder and of the elbow.
  - `WIDE`, what a lamp takes once it is on its own hardware's ranges (`LAMP_BODY_APP_REACH` with the lamp's reach
    map; the numbers are the reference lamp's): pitch 89 down to 35 up, roll 91 and 88, yaw 94 and 99, the shoulder
    and the elbow 78 and 75 toward the fold and 33 past the stand.

  A move is made at `WIDE`, so nobody is held to less than the lamp can do, and fitted to a lamp's own reach when it
  is given to one: made smaller by one factor, its shape and its timing kept (`fitted` in `src/lamp/motion.ts`).
- **Tipping over.** The body's centre of gravity may not sit more than 22 mm off the base's axis
  (`crates/body/src/cog.rs`, ported). A draft that would is refused, the lamp is told which pose, and it tries again
  by itself. This is the real bound on a big pose.

**Checked against the lamp's own software** (1 December 2026, `lamp-sim` on a Mac, its real `lamp-control` and
`lamp-body`, through the SDK's `move`): all 36 moves the page ships (the 15 fitted to `TODAY`, and the 21 gestures)
were sent. 34 were taken and played to the end. Two, exactly 10 s long, were refused as 57 ms too long by the wider
steps the test sent them in, and the page's own mirror of the body's check (`check` in `motion.ts`) gave the same
words for all 36. Moves of more than 90 poses were sent in wider steps, because `lamp-sim` on a Mac hands a move to
its body in one datagram of 2 kB. The mirror works a speed out in single precision, as the body does: on 272 moves
right at the speed bound (every joint, 18 step lengths, a count under, on and over) the two gave the same answer.
**Not tried:** a real lamp; a move of 251 poses at 40 ms.

## How a move is made

A chat is one Claude Code session that answers as the lamp and has three tools (`server/mcp.ts`): `try_move`,
`keep_move` and `look_at`. The lamp writes a draft (`src/lamp/motion.ts`): parts in order, each a piece of one of its
own gestures bent (slower, bigger, mirrored), key poses, or a hold; the ring's light; small sounds. `made()` turns the
draft into 25 poses a second and holds it to the body's rules above. What does not fit is flattened or slowed and
said, or refused, and the lamp reads why. A draft is read whole before anything is made of it (how many parts, keys,
lights and sounds it has, every time and angle in it, and its length worked out from its keys and the distances), so
no number in a draft can set the backend working without end.

Nothing is trained: there is no reinforcement learning and there are no model weights. The lamp stands on its base
and each joint goes to the angle it is given, so a written motion is already one it can do. A move is the words and
numbers of its draft, checked, and kept when a person says it is good.

## The moves taught at the school

Fifteen, taught in a chat on this page in Chrome on 1 December 2026:

| Move | What the lamp does | Seconds | Its size on a lamp today |
|---|---|---|---|
| Big sneeze | Three gulps of air, a big ACHOO forward, then a quick shake off | 6.1 | 96% |
| Spy peek | Creeps round to spy, gasps, ducks low in the dark, then pops back up | 9.2 | 40% |
| Double take | Glances left, looks away like it's nothing, then snaps back in shock and leans in to stare | 7.8 | 68% |
| Big idea | Ponders with a slow head tilt, then pops up bright with a happy wiggle | 7.6 | 75% |
| Peekaboo | Hides low in the dark, pops up, then hides again and pops up bigger | 8.4 | 89% |
| Read book | Leans out over the book, reads two lines, then nods because it's good | 9.4 | 100% |
| Lighthouse | Stands tall and sweeps a bright white beam across the room and back, winking as it passes the front | 9.9 | 36% |
| Disco | Points up high to one side, down low to the other, four times, then strikes a pose | 9.4 | 93% |
| Sulk | Huffs away, peeks back to check, then turns away again drooping | 10.0 | 29% |
| Dizzy | Rolls its head in three faster circles, wobbles side to side, then shakes it off | 10.0 | 43% |
| Cobra | Rises from the basket swaying to the pipe, hoods up, then strikes | 8.3 | 92% |
| Fly snap | Follows a buzzing fly with quick looks, freezes, then snaps at it | 7.1 | 75% |
| Smitten | Looks up, leans in, tilts with a sigh glowing pink, then looks away shy | 8.2 | 61% |
| Robot dance | Stiff, jerky moves one at a time, with a dead stop and a beep after each | 8.4 | 63% |
| Champion | Puffs up proud, glances at the crowd left and right, then takes a slow deep bow | 8.5 | 92% |

To see them: `pnpm dev`, open the page, press E, and press any of them.

They were first written for the lamp's earlier software, whose joints, units and limits were other ones.
`scripts/convert-v1-taught.mjs` brought them over once (`data/taught-v1.json` is the file as it was), each made
smaller by one factor until the body's checks passed it at the wide reach: between 0.42 and 1. "Its size on a lamp
today" is how much smaller again a lamp held to `TODAY` plays it. They ship as drafts (`src/lamp/taught.json`), made
into moves and checked each time the page loads, and held to the body's rules by `tests/taught.test.ts`.

A move's draft is about 1 kB of JSON: its name, a line saying what it is, key poses with their times, holds, pieces
of the lamp's gestures, the ring's light at its times and small sounds at theirs. The file a lamp takes
(`lampMove` in `motion.ts`, the download in the search) is the body's own move format, motion only:

    {"name": "big_sneeze", "step_ms": 40, "frames": [[0, 0, 0, 0, 0], ... , [0, 0, 0, 0, 0]]}

The lamp's 21 gestures are the body's own clips as they are (`src/lamp/clips.json`, written from
`crates/body/src/clips/data.rs` by `scripts/import-clips.mjs`).

## Which AI answers (the chat's head)

- **A Claude model, on your own Claude plan** (Fable 5.2, Opus 5.5, Sonnet 5.5, Haiku 5.5): the Claude Code signed in
  on the computer the backend runs on. Not signed in, the chat's foot says how. Seconds to the first try, measured on
  1 December 2026 on the earlier body, one phrase each: Haiku 6.0, Sonnet 7.4, Opus 9.2, Fable 11.5.
- **DeepSeek, free**, through the lamp project's own relay (the one a lamp's voice asks DeepSeek through:
  `docs/second-voice.md`). The turn is the same Claude Code, pointed by its environment at the backend's own door
  (`server/llm.ts`), which adds the relay key. The key never reaches the page, nor Claude Code, whose process is
  started with none of the backend's own settings, and a turn's end ends the requests it had under way. It is named in
  the menu only where a key is set. **Not tried:** there was no relay key for Lamp School, so no turn has gone through
  the relay, and whether it passes DeepSeek's Anthropic-compatible path is not known.

The choice is the player's, kept in their browser, and holds from their next message.

## The lamp's model

The lamp on the page is the lamp's own CAD model (`robots/lamp/hardware/cad/glb/lamp.glb` at the repository's root):
22 MB and 459,000 triangles. It is kept once, in the repository's large-file store, and not a second time here:
`public/lamp.glb` is not committed. `scripts/model.mjs` (run first by `pnpm dev`, `pnpm build` and `pnpm test:e2e`;
alone as `pnpm model`) puts it there and checks its SHA-256, from the first of these that holds the right bytes: a
file you name (`LAMP_SCHOOL_GLB`), this computer's cache (`~/.cache/lamp-school`), the checkout itself, and last
GitHub, at a fixed commit. One computer fetches it once.

Its bones are turned as the SDK's twin turns them (`docs/lamp.model.json`: each joint's bone, axis and sign), a
standing lamp being the pose the model was drawn in. Two things the page had to settle, neither measured on a lamp:
the model file's yaw turns the lamp to its left for a rising yaw where `docs/control.md` says right, and the page
draws right; and the model's head is drawn at a folded lamp's pitch, so the page lifts it by what a standing lamp
holds it higher. The page is built against the model as it was on 24 August 2026; the newer one (18 November 2026,
two meshes renamed) has not been tried here.

## What is where

    src/lamp/body.ts        the lamp's body: joints, counts, reach, speed, the tip-over check
    src/lamp/motion.ts      a draft, how it becomes poses, the body's check mirrored, a move fitted, the file a lamp takes
    src/lamp/moves.ts       a move with its name; the lamp's 21 gestures (clips.json) and the 15 taught here (taught.json)
    src/lamp/led.ts         the ring of 32 lights as the page draws it
    src/lamp/stage.ts       the lamp on its desk, in three.js: the real model, driven bone by bone
    stage-test.html         the lamp alone, in any pose or move, for looking at it (dev only: src/lamp/stage-test.ts)
    src/lamp/sound.ts       its small sounds
    src/lamp/wire.ts        what the page and the backend say to each other
    src/App.tsx             the one screen
    src/moverow.tsx         the row, the search, the plus
    src/chat.tsx            the chat; src/aipicker.tsx the AI in its head
    src/store.ts            what a player has, kept in their browser
    server/index.ts         the backend's doors; server/chats.ts the chats it holds
    server/agent.ts         the lamp's turn (Claude Code); server/prompt.ts what it is told; server/mcp.ts its tools
    server/ais.ts           which AIs are offered, and the free one's limit; server/llm.ts the free one's way to the relay
    scripts/                the lamp's model, the body's clips brought in, chats from the command line, the taught moves
    data/                   the taught moves as first written, and the log they came from; the relay key, where there is one

## What was run

On 1 December 2026, on a Mac, in this folder: `pnpm typecheck`, clean; `pnpm test`, 83 pass; `pnpm test:e2e`, 10 pass
(Chrome, the backend stood in for); `pnpm build`. The page was played in Chrome on this body the same day: gestures
and taught moves by their keys, the list, and a new move taught in the chat (two tries, then kept) on Opus 5.5. The
moves were sent to `lamp-sim` as said above. Not run: the free AI through the relay, and a real lamp.

## Not done

- **A move on a real lamp.** That is the next stage. Today a move reaches a lamp only through the SDK's door (a paired
  computer's `move`, or a skill pushed with its own `moves/NAME.json`): both were tried on `lamp-sim`, outside this
  folder, and neither is built into the page. The phone app's "add a skill from a file" takes no move file. What a
  lamp needs is small, one file a move; how it is delivered, kept and asked for by name is the lamp's own work.
- **A lamp's own reach.** The page fits a downloaded move to `TODAY`. A lamp says its own ranges (`get body`), and
  nothing here reads them yet.
- **Light and sound on the lamp.** The file a lamp takes is motion only. The page's light (its effects are the page's
  own drawing, not the ring's patterns) and its sounds stay on the page.
- **Seeing the fifteen again.** They were watched when they were taught, on the earlier body. As converted they pass
  every check; two were looked at again in the play test (Big sneeze, Disco), and the other thirteen were not.
- **A public site.** The backend answers the page on the computer it runs on. A public one needs accounts (the free
  AI's limit is by where a request comes from; a player's moves are in their browser only), a sign-in to Claude that
  is the visitor's own, and a sandbox for the turn.
- **The model's weight.** 22 MB and 459,000 triangles: fine on a laptop, too heavy for a phone on a slow line.
- **Nobody has heard the sounds.** They are made in the browser and were only measured.
- **A chat's own record.** Claude Code keeps a file for each chat in its own folder, which nothing here clears.
