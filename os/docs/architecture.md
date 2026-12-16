# pai architecture

> The updater `lamp-update` keeps its original program name, paths and settings.

**The system as it runs, as of 1 Dec 2026** (stable 17015; pai-voice 17097).

This is the map: what the parts are, how they talk, and where each one's own document is. It's kept up to date (see [Keeping this document current](#keeping-this-document-current)). The October design record, from before the second voice route, skills, tasks, setup, updates and the core loop, is [architecture-2026-10.md](architecture-2026-10.md). The core loop has its own document, [core-loop.md](core-loop.md), with the terms, the target and the rules each step is judged by.

## Start here

pai is the software of a desk lamp that moves, listens, sees and talks. The lamp has a head on servos, a ring light, two microphones, a camera, a speaker, a button, touch pads on its head, an air sensor and a privacy slide. On the lamp, pai is about thirty small programs, each its own systemd unit with one owner and one document. They never reach into each other: they meet on one local bus of named topics (`/run/pai-bus`), by direct calls on local sockets, and through a few small files. Senses turn sound, pictures and touch into topics, and reflexes answer them at once. The voice holds the conversation, and reaches speech-to-text, the chat model and speech through the company's relay. The body, the light and the actions do the work; skills, apps and agents' tasks add to what the lamp can do; memory keeps what it learns across days. Another group of programs runs the lamp's own life: setup, the link to the phone app, updates, health and the self-test. A change reaches the lamps through two reads, a row on a real lamp, the train, the gate and a promote.

**Read the diagrams in this order** (about 20 minutes; the tables under them are for later):

| # | Diagram | What it shows |
|---|---|---|
| 1 | [The lamp in one picture](#the-lamp-in-one-picture) | senses, world, deciding and acting |
| 2 | [How the lamp's thinking fits together](#how-the-lamps-thinking-fits-together) | reflexes, quick answers, long tasks and Jev, today and next |
| 3 | [The programs](#the-programs) | every part in its group, around the bus, and what is off the lamp |
| 4 | [Inside the bus](#inside-the-bus) | a topic as a folder: kept values, events and leases |
| 5 | [One topic end to end](#one-topic-end-to-end) | `name/heard`, from the microphone to its readers |
| 6 | [One voice turn](#one-voice-turn) | "Hey Lamp" to the answer, the 20 s window and where the time goes |
| 7 | [Privacy and data](#privacy-and-data) | the slide, and what stays on the lamp or leaves it |
| 8 | [The core loop](#the-core-loop) | the target the product owner approved |
| 9 | [What skips the loop today](#what-skips-the-loop-today) | today's real paths beside the target |
| 10 | [Skills, apps and tasks](#skills-apps-tasks-and-the-developer-platform) | how a skill is installed and asked, and how work reaches an app or an agent |
| 11 | [Setup and first run](#setup-and-first-run) | from the box to a lamp that knows its person |
| 12 | [How a change reaches the lamps](#how-a-change-reaches-the-lamps) | from a pull request to the stable feed |
| 13 | [How a lamp updates itself](#how-a-lamp-updates-itself) | a round, the updater's two rounds, and models |
| 14 | [Health, crash reports and the self-test](#health-crash-reports-and-the-self-test) | how the lamp tells how it is |
| — | [Glossary](#glossary) | every word a newcomer meets |

In the diagrams, a solid line or box is how the product runs on `main` today. A dashed one is in review, or merged with its switch off or planned, and says so.

## The lamp in one picture

```mermaid
flowchart LR
    S["SENSES<br/>mic2 → pai-voice: wake, words<br/>mic1 → pai-ears: sound classes<br/>camera → pai-eyes: faces, look<br/>touch → pai-controls<br/>air → pai-air<br/>activity → pai-seen"]
    W["WORLD<br/>pai-world: world/state<br/>counts and states"]
    D["DECIDING, in three places today<br/>reflexes, instant: wake word,<br/>privacy cut, perk-up, light<br/>each program's own rules,<br/>the voice's call rules among them<br/>pai-policy: the hello by rule<br/>trial: asks, goals"]
    A["ACTING<br/>voice: speech-to-text → chat (DeepSeek)<br/>→ speech, and the ring<br/>actions: volume, light, timers, apps<br/>body + expression: pose, glances, nods<br/>skills · apps · tasks<br/>agents: OpenClaw, Hermes, Claude Code"]
    P(("the person"))
    P -- "sound, face, touch" --> S
    S -- "topics" --> D
    S -- "topics" --> W
    W -.-> D
    D --> A
    A -- "voice, light, movement" --> P
    A -. "actions/done and the person's goals: merged, off;<br/>the lamp's own score: in review" .-> W
```

- **Senses** publish what they notice on the bus.
- **pai-world** merges them into one snapshot of the moment (`world/state`), with counts and states only. The product unit enables it after setup (#9161).
- **Deciding** happens in three places today:
  - reflexes, which never wait;
  - each program's own rules, the voice's call rules among them;
  - **pai-policy**, which in the product decides the lamp's greeting (Welcome back) by hard rules and by the people's own rules about speaking first. In the core loop's trial it also answers the skill runs that triggers start (not a run a person asks for, an add-on, or the lamp's own sleep) and keeps the person's goals.
- **Actors** do the work and report it. Feedback and goals come back in.

The core loop moves deciding into the Policy step by step. Each step has an off switch and a measurement ([core-loop.md](core-loop.md)).

## How the lamp's thinking fits together

The lamp thinks in three ways, at three speeds, and has one chooser:

| Layer | What it is | Where | How fast |
|---|---|---|---|
| **Reflexes** | No thinking. "Hey Lamp" makes the lamp look up and perk up; a hand on its head runs the ring's countdown to sleep, and a tap stops its talk; a sudden sound gives a startle; the privacy slide cuts the microphones and the camera. | on the lamp, inside each program | milliseconds |
| **Quick answers** | The voice with its chat model, DeepSeek (`deepseek-flash`), reached through the relay: what to say, and simple actions such as the light or a timer. | pai-voice | seconds: the target is 1.5 s to the first answer audio, and 2.9–3.3 s p50 was measured on 1 Dec ([The voice](#the-voice)) |
| **Long tasks** | An agent working in a loop with tools: Hermes or OpenClaw on the lamp, or Claude Code on the person's computer through Harness. The voice hands it work after a heard yes, a skill's task hands it work, and so does the phone app (a skill to make, or a skill file to run). | pai-tasks | minutes |
| **Jev, the chooser** | Not a fourth thinker but the Policy's judge: a decision model (TypeSafe `jev-1.13`), not a language model. It chooses whether and which part acts (look up? answer or stay quiet? nudge now?), never what to say. pai-policy runs on the lamp; Jev is a service it asks through the relay. | pai-policy | about 0.35–0.51 s a decision on one lamp on 1 Dec (its own `took_ms`), so it is never on the answer's path |

**Today, each part decides for itself,** so they can clash. Jev runs only in shadow, on attention questions (about 80 a day on one lamp), and in the core loop's A/B on one lamp.

```mermaid
flowchart LR
    S["Senses"] --> R["Reflexes, instant, on the lamp<br/>look up · startle · privacy cut"]
    S --> V["Quick answers: pai-voice<br/>its own call rules decide to answer,<br/>DeepSeek says what"]
    S --> K["pai-skills, pai-expression and others<br/>each with its own rules"]
    S --> P["pai-policy<br/>the Welcome back hello, by rule"]
    P -- "policy/decisions" --> K
    P -. "asked in shadow:<br/>attention, about 80 a day" .-> J(["Jev<br/>0.35 to 0.51 s a decision"])
    V -- "a long job, after a yes" --> T["Long tasks: pai-tasks<br/>an agent, for minutes"]
    K -- "a skill's task" --> T
```

**Next, parts propose and one Policy grants:** today's rules first, adding under 10 ms, and Jev only where it measurably wins. Reflexes stay outside the Policy. What happens after each action feeds the lamp's own self-scoring, then the fleet's ([The core loop](#the-core-loop)).

```mermaid
flowchart LR
    S["Senses"] --> R["Reflexes stay outside the Policy:<br/>instant, on the lamp"]
    S --> W["World state<br/>one picture of the moment"]
    W --> P{"One Policy<br/>rules first, under 10 ms<br/>Jev where it measurably wins"}
    PR["Parts propose<br/>the voice: answer this<br/>skills: remind now"] --> P
    P -- "grant or hold" --> Q["Quick answers<br/>the voice and DeepSeek"]
    P -- "grant or hold" --> L["Long tasks<br/>an agent"]
    P -- "grant or hold" --> B["Body, light, skills, actions"]
    Q --> F["Self-scoring<br/>on the lamp, then the fleet's"]
    L --> F
    B --> F
    F -. "learns" .-> P
    classDef planned stroke-dasharray: 5 5
    class W,P,PR,F planned
```

## The kinds of part

| Kind | What it is | Examples |
|---|---|---|
| Hardware | a physical part | two microphones, camera, servos, speaker, ring light, button, head touch pads, air sensor |
| Driver | the one program that owns a piece of hardware | pai-voice (mic2, speaker, ring), pai-ears (mic1), pai-eyes (camera), pai-body (servos), pai-controls (button, pads), pai-air |
| Topic | a named stream on the bus that any part may read | `voice/state`, `humans/faces/tracked`, `world/state` |
| Consumer | reads topics, works something out, publishes a new topic | pai-name (hears "Hey Lamp"), pai-world, pai-seen, pai-health |
| Behaviour | continuous local code that turns topics into movement or light | pai-expression |
| Service | something asked by a direct call that answers done or not | pai-actions, pai-memory, pai-schedule, the voice's say service |
| Model | intelligence off the lamp, called over the network | speech-to-text (Deepgram), chat (DeepSeek), speech (ElevenLabs), Jev (the Policy's judge) |
| Agent | a worker that takes a task and does it over minutes | OpenClaw, Hermes and Claude Code, through pai-tasks |

## The programs

**One folder is one component, builds one program, runs as one service, and has one document and one owner.** Programs run as separate processes and meet only over the bus, a direct call (a local socket) or a small file. Code is shared as libraries: the libraries listed below this table, and often a program's own crate for its client and types (pai-voice builds with pai-actions', pai-schedule's and pai-body's crates, for example). On 1 Dec `deploy/product/` declares 64 systemd unit files: 48 services, 7 sockets, 3 timers, 2 paths, 1 target and 3 slices. The table groups them by what they do.

```mermaid
flowchart TB
    subgraph LAMP["On the lamp"]
        senses["SENSES<br/>pai-name · pai-ears · pai-eyes<br/>pai-controls · pai-seen · pai-air<br/>pai-npu · pai-voice's capture half"]
        bus{{"THE BUS<br/>/run/pai-bus"}}
        deciding["WORLD AND DECIDING<br/>pai-policy · pai-mood<br/>pai-world"]
        acting["ACTING<br/>pai-voice · pai-actions · pai-body<br/>pai-expression · pai-waking · pai-play<br/>pai-schedule · pai-skills · apps (pai-app@, one per app)<br/>pai-addons · pai-tasks · pai-services"]
        memory["MEMORY AND IDENTITY<br/>pai-memory<br/>known faces, in pai-eyes<br/>voice prints, in pai-voice"]
        life["THE LAMP'S OWN LIFE<br/>pai-setup · pai-cloud · lamp-update<br/>pai-health · pai-selftest · pai-records<br/>pai-control · pai-peek<br/>systemd keeps them all: pai.target"]
    end
    relay(["The company relay<br/>speech-to-text · chat · speech · Jev"])
    broker(["The company broker<br/>and the phone app"])
    feed(["The update feed<br/>signed builds"])
    senses -- "publish" --> bus
    bus -- "subscribe" --> deciding
    deciding -- "publish" --> bus
    bus -- "subscribe" --> acting
    acting -- "direct calls" --> memory
    bus -- "diagnostics" --> life
    acting <--> relay
    deciding -.-> relay
    life <--> broker
    feed --> life
```

- **Each box is a group of programs, each its own unit.** Most parts are `PartOf=pai.target`, restart on failure, and start only once setup's marker exists ([Setup and first run](#setup-and-first-run)). There is no keeper program on a product lamp: systemd starts, watches and stops the parts.
- **Off the lamp:** the voice and the Policy reach their models through the company's relay, which holds the provider accounts; pai-cloud keeps the lamp on the company's broker, where the phone app sees it; lamp-update reads signed builds from the update feed.

**Senses**

| Program | What it does | Doc |
|---|---|---|
| pai-voice (its capture half) | mic2 with echo cancelling; publishes `mic2/audio` for the wake word and the voice's own state | [second-voice.md](second-voice.md) |
| pai-name | hears the call in `mic2/audio` ("Hey Lamp"; "Hi Lamp" and "Hello Lamp" are calls too, by the product owner's rule) and publishes `name/heard` | [name.md](name.md) |
| pai-ears | mic1: sound classes, sudden sounds, the room's sound; `microphone.stream` for developer access | [ears.md](ears.md) |
| pai-eyes (+ camera helper) | the camera: faces, where they are, turned to the lamp or not, mouth moving, known faces; the picture for a look | [eyes.md](eyes.md) |
| pai-controls | the button and the head's touch pads: taps, holds, strokes; and the privacy slide's position, on `controls/state` | [controls.md](controls.md), [privacy-switch.md](privacy-switch.md) |
| pai-seen | activity at the desk and sitting time; posture, off in the product since 30 Nov | [seen.md](seen.md) |
| pai-air (+ its bus clock) | the air sensor | [air.md](air.md) |
| pai-npu | the only owner of the board's NPU (`/dev/vipcore`); runs the pose model today, and the eyes' face models are meant to move onto it | [npu.md](npu.md) |

**World and deciding**

| Program | What it does | Doc |
|---|---|---|
| pai-world | one snapshot of the moment, `world/state`, from 17 topics, about once a second and on change. Counts and closed states only. Run by the product unit | world.md (#9161) |
| pai-policy | in the product: the lamp's hello (Welcome back), decided by hard rules (`--hello-by-rule`) and the people's rules about speaking first (`--rules`), as the answer to the one skill that asks (`skills/ask`). Jev, its judge, is asked only in shadow and never acted on. The core loop's trial adds the runs that triggers start, except add-ons (their judge decides) and the lamp's own sleep, and the person's goals (`PAI_SKILLS_ASK=policy`, `--gate-by-rule`; #9160, not merged) | [policy.md](policy.md) |
| pai-mood | a small, deterministic inner state, published for others to read; it commands nothing | [mood.md](mood.md) |

**Acting**

| Program | What it does | Doc |
|---|---|---|
| pai-voice | the conversation: whose turn it is and whom to answer (the call rules), speech-to-text, chat, speech, the say service, and due reminders | [second-voice.md](second-voice.md), [switches.md](switches.md) |
| pai-actions | the executive: carries out what the lamp is asked to do to itself (volume, light, timers, apps), checks it happened, and reports the true result | [actions.md](actions.md) |
| pai-body (+ body-port) | the servos: standing, turning, gestures and their limits; the lean check before a pose | [body.md](body.md), [lean.md](lean.md) |
| pai-expression | posture, glances, nods and the light's face, on one clock with the voice | [expression.md](expression.md) |
| pai-waking | the waking face on the ring, until the voice takes it | [ring-choreography.md](ring-choreography.md) |
| pai-play | exits immediately for installation compatibility | — |
| pai-schedule | reminders and timers: kept, made due, delivered | [schedule.md](schedule.md) |
| pai-skills (+ manage helper) | runs installed skills: their triggers, their asks to the Policy, their steps | [skills.md](skills.md), [skill-format.md](skill-format.md) |
| pai-apps (folders, start, manage, one unit per app) | apps: programs a developer writes with the SDK, published to the Skills Store and installed from the phone app; each runs as its own unprivileged unit (`pai-app@<name>`) with its grants | [apps.md](apps.md) |
| pai-addons | the add-ons' judge | [addons.md](addons.md) |
| pai-tasks | long tasks handed to an agent: OpenClaw, Hermes or Claude Code, through their gateways | [tasks.md](tasks.md) |
| pai-services | the services a person links in the app (Gmail, Calendar, Drive, Slack, GitHub and others). In the product whoever speaks is taken as the owner (`PAI_PRIVATE_ROOM=on` in pai-voice and pai-skills, the lamp as a private room); the owner-only checks stay in the code, off | [services.md](services.md) |

**Memory and identity**

| Program | What it does | Doc |
|---|---|---|
| pai-memory | what the lamp remembers across days: remember, recall, forget, scoped to a person or the room | [memory.md](memory.md) |
| (in pai-eyes) | known faces, kept on the lamp only | [eyes.md](eyes.md) |
| (in pai-voice) | the same voice: voice prints, kept on the lamp only | [same-voice.md](same-voice.md) |

**The lamp's life**

| Program | What it does | Doc |
|---|---|---|
| pai-setup (+ wifi, keys, change, reset, recover) | first-time setup (hotspot, page, the home's Wi-Fi) and every change after it, including the restarts the app asks for. The voice's first walk then asks the person's name and face; the face is required by the product owner's rule, which the code doesn't enforce yet ([Setup and first run](#setup-and-first-run)) | [setup.md](setup.md), [onboarding.md](onboarding.md), [own-keys.md](own-keys.md) |
| pai-cloud | the lamp on the company broker: the app sees it and can ask it things; account state | [cloud.md](cloud.md) |
| lamp-update (+ apply, back, region) | over-the-air updates: signed builds from a channel, a switch that can go back, the region's servers | [updates.md](updates.md), [install.md](install.md) |
| pai-health | one answer to "how is the lamp", from every part's report and the board's | [health.md](health.md) |
| keeper (systemd, and the keeper crate's code) | how the parts are started, watched, paused and stopped as one. A product lamp runs no keeper program: systemd does it with `pai.target` and the pai slices, and the restart units `pai-keeper-restart.*` are left out of the install (#2193). The app's restart and shutdown go to setup's change helper, which answers with the keeper crate's code | [keeper.md](keeper.md) |
| pai-records (+ timer) | keeps the lamp's own records within a bound | [records.md](records.md) |
| pai-selftest (+ timer) | a passive check five minutes after start and every six hours | [selftest.md](selftest.md) |
| pai-control | the developer door: paired computers, grants and leases | [control.md](control.md), [develop.md](develop.md) |
| pai-peek | the owner's development monitor | [peek.md](peek.md) |

The code has 58 folders under `crates/`. Besides these programs it holds libraries: `msgs` (every bus message, defined once), `bus`, `ipc`, `audio`, `ring`, `camera`, `gemini` (the first route's link), `turn-end` (Smart Turn), `turn-owner`, `agent-gateway`, `local-time`, `environment`, `checked-replace`. There are also test tools: `voice-eval`, `sim` (the virtual lamp), `sound-fixtures`, `observer`, `memory-bench`, `station`.

## How the parts talk

**Three ways, and only these:**
1. **The bus,** for anything others may want to know.
   - A publisher posts a message on a topic without knowing who reads it.
   - A topic either keeps its latest value (a state, such as `voice/state`) or carries events (such as `name/heard`).
   - Every message type is declared once in `crates/msgs` with its own check.
   - A publisher holds a lease and renews it; when it stops, readers get a "source gone" notice.
   - Each subscriber has a bounded queue, and a full queue counts drops rather than blocking the publisher. A failing reader never freezes a writer.
   - A message may carry a lifetime (`expires_ms`, from the publisher's declared `lifespan_ms`) and, when the publisher declares it, the boot its time was taken on (`clock`). A reader can tell a stale or foreign value only where these are given; a kept value without a lifespan stays the latest until its publisher replaces it.
   - See [bus.md](bus.md), [msgs.md](msgs.md).
2. **A direct call,** for "do this and tell me". A local socket under `/run/pai-*`, one per service: actions, memory, schedule, the body's gaze and mood, say, skills' and apps' manage helpers, setup's changes, and others. About 30 of them were live on lamp-dbda on 30 Nov.
3. **A small file,** for what must outlive a restart: settings, the goals file, the schedule, the face store. Each file has one owner.

**On lamp-dbda on 1 Dec at 07:30 the bus held 113 topics, 54 with a live publisher.** [Topics on the bus](#topics-on-the-bus) lists them, with who publishes and who reads each.

**Rule: a part never reaches into another part's process or files.** Raw sound and pictures move only on explicit paths (`mic2/audio`, pai-eyes' gated readers). Everything else another part sees is a summary. The full list of what leaves the lamp, and when, is in [core-loop.md, Communication](core-loop.md).

### Inside the bus

There is no broker, so no single process all the others need. A topic is a folder under `/run/pai-bus`, which is in memory and empty after a restart ([bus.md](bus.md), `crates/bus`):
- each reader has its own socket in the topic's `subs/`;
- each publisher keeps a lease file in `pubs/` and renews it about once a second. Silent for 3 s, it is taken as gone, and its readers get a "source gone" notice;
- a **kept** topic (`voice/state`) also has a `latest` file with the newest value, so a reader that starts late knows the state at once. An **event** topic (`name/heard`) keeps nothing: a reader that wasn't listening doesn't get it.

A publisher sends a copy of each message to every socket it finds and never waits. A reader that is slow or stopped loses messages, and the next one it gets says how many it missed. `pai-bus topics` and `pai-bus info` show all of this on a lamp.

```mermaid
flowchart LR
    V["pai-voice"]
    N["pai-name"]
    subgraph ROOT["/run/pai-bus"]
        subgraph K["voice/state/ (kept)"]
            kp["pubs/voice.PID.BOOT<br/>the publisher's lease"]
            kl[("latest<br/>the newest value")]
            ks["subs/<br/>a socket per reader:<br/>expression, policy, skills, …"]
        end
        subgraph E["name/heard/ (event)"]
            ep["pubs/name.PID.BOOT"]
            es["subs/<br/>second, body,<br/>expression, policy, …"]
        end
    end
    V -- "renews it each second" --> kp
    V -- "replaces" --> kl
    V -- "a copy to each socket,<br/>never waits" --> ks
    N --> ep
    N -- "a copy to each socket" --> es
    L["a reader that starts late"] -. "reads latest at once" .-> kl
```

### One topic end to end

`name/heard`, "the lamp's name was heard", from the microphone to its readers:

```mermaid
flowchart LR
    mic(["mic2"]) --> V["pai-voice<br/>echo cancel"]
    V -- "mic2/audio · event<br/>20 ms blocks, 50 a second" --> N["pai-name<br/>the name model"]
    N -- "name/rising · event<br/>the first sign" --> VR["pai-voice<br/>holds the line's end<br/>up to 2 s for the rest"]
    N -- "name/heard · event<br/>score 0 to 1, ago_ms" --> T{{"name/heard"}}
    T --> C["pai-voice: the call rules<br/>a call if heard at the line's start"]
    T --> B["pai-body<br/>turns to the call"]
    T --> X["pai-expression<br/>perks up"]
    T --> P["pai-policy<br/>attention, in shadow"]
    T --> M["pai-mood"]
    T --> D["pai-control<br/>a paired computer's watch"]
```

1. **Declared once,** as `NameHeard` in `crates/msgs`: type `pai_msgs/NameHeard` v1, an event, with a score from 0 to 1 and `ago_ms`, how long before sending the name began. Its check refuses a score outside 0 to 1, and a reader asks for that type when it subscribes.
2. **The sound:** pai-voice publishes mic2's echo-cancelled sound on `mic2/audio`, 16 kHz mono in 20 ms blocks, about 50 a second (`PAI_BUS_AUDIO`, on in the product). pai-name is its reader in the product; with `PAI_EYES_SPEECH_OWN=on` (off unless set) pai-eyes reads it too, for whether someone is talking (eyes.md).
3. **The hearing:** pai-name scores the sound with the name model. While the name is being said it publishes `name/rising`, the first sign, which lets the voice wait up to 2 s for the rest after a bare "Hey Lamp" (`--call-wait-ms 2000`). When the name is over it publishes `name/heard` with the highest score.
4. **The readers,** each with its own copy on its own socket: pai-voice's call rules (as `second` and `second_wordless`), pai-body, pai-expression, pai-policy, pai-mood, pai-control and the voice's first walk (`onboarding`). On the lamp measured on 1 Dec, the A/B's pai-world read it too.
5. **Nothing is kept,** which is right for "the name was just said": a late reader must not take an old call for a new one. What a late reader must know, such as whether the voice is listening, is a kept topic (`voice/state`).

## The voice

The product runs the **second route** (`PAI_VOICE_ROUTE=second`). Speech-to-text (Deepgram), the chat (DeepSeek) and speech (ElevenLabs) are reached through the company's relay, which holds the provider accounts; the lamp holds only its own relay key, unless the person gave their own keys ([own-keys.md](own-keys.md)).

### One voice turn

```mermaid
sequenceDiagram
    autonumber
    actor P as Person
    participant V as pai-voice
    participant N as pai-name
    participant B as pai-body, pai-expression
    participant R as The relay (Deepgram, DeepSeek, ElevenLabs)
    P->>V: "Hey Lamp, what's on today?"
    V->>N: mic2/audio: echo-cancelled, 20 ms blocks, all the time
    Note over V: its speech detector opens a line
    V->>R: the line's sound, streamed from its start (speech-to-text)
    N-->>V: name/rising, then name/heard
    N-->>B: name/heard
    B-->>P: reflexes: it looks up and perks up
    V-->>P: the ring shows listening
    Note over N,B: reflexes stay local and instant: no Policy, no network
    Note over V: the person stops: Smart Turn on the lamp<br/>and silence timers decide, about 1.4 s
    R-->>V: the final words, about 0.3 s
    Note over V: the call rules: the name was heard at the line's start, so answer it.<br/>By design the Policy grants this by today's rules, adding under 10 ms.<br/>Jev (0.35 to 0.51 s) and the world's picture (once a second) stay off this path.
    V->>R: the words and their context to the chat (DeepSeek), with tools
    R-->>V: the first text, about 1.0 s (a tool round adds about 1.1 s)
    V->>R: the answer's text to speech (ElevenLabs)
    R-->>V: the first audio, about 0.4 s, then a stream
    V-->>P: the answer plays on the speaker
    Note over P,V: the 20 s window: a follow-up begun within 20 s of the lamp's last words<br/>needs no name, and each answer renews it
```

- **The call** (`PAI_SIMPLE_CALL`, the product owner's rule of 27 Nov):
  - a line is answered when pai-name heard "Hey Lamp" (or "Hi Lamp", "Hello Lamp") at its start. The words alone decide nothing;
  - after any answer, and after the lamp's own reminders, a 20 s window lets a follow-up in without the name, and each answer renews it;
  - "OK Lamp" isn't a call.
- **Where the time goes,** from speech end to the first answer audio (Builder #2's map, #9176; the played eval on lamp-dbda on 1 Dec, direct answers):
  - deciding the person has finished: about 1.4 s on call lines (Smart Turn v3.2 on the lamp, plus silence timers);
  - the final transcript: about 0.3 s;
  - the chat's first event: about 1.0 s;
  - first text to first speech audio: about 0.4 s;
  - a tool round adds about 1.1 s.
  - **Total:** 2.9–3.3 s p50 and 3.5–3.9 s p90, against a target of 1.5 s.
- **The core loop keeps off this path, by design:**
  - reflexes stay local and instant: the wake word, the privacy cut, the perk-up, the light;
  - the voice's own call rules decide whether to answer. The comparison trial (#9146) ended without handing that choice to the Policy;
  - Jev is never on the answer's critical path: its decisions took about 0.35–0.51 s on one lamp on 1 Dec (its own `took_ms`), so it decides in parallel or in shadow;
  - the world's picture, once a second, isn't on the voice path.
  - The real cost comes from #9199's interleaved A/B: the first answer audio with the loop on against off.
- **The say service:** other parts (skills, schedule, tasks) ask the voice to say something. A due reminder waits up to 10 s for its skill to ask. With `PAI_REMINDER_WAITS_FOR_POLICY` (#9186, merged 2 Dec with its switch off) it would wait for the Policy's say at a pause.
- **The first route** (Gemini Live, `crates/gemini`) stays in the code and is off in the product.

## Privacy and data

**The privacy slide stops sound and pictures at the source** ([privacy-switch.md](privacy-switch.md)):

```mermaid
flowchart LR
    slide["The privacy slide"] --> controls["pai-controls<br/>reads its pin"]
    controls -- "controls/state" --> voice["pai-voice<br/>closes mic2"]
    voice -- "voice/privacy: a permission that<br/>lasts 50 ms, renewed every 10 ms" --> ears["pai-ears<br/>drops mic1"]
    voice -- "voice/privacy" --> others["pai-seen: no frames<br/>pai-control: no camera, no sound"]
    voice -- "its camera permits stop" --> eyes["pai-eyes<br/>closes the camera"]
    voice -- "the ring" --> ring["a red breath"]
```

- pai-controls reads the slide and publishes its position on `controls/state`. pai-voice turns that into `voice/privacy`, a permission that lasts 50 ms and is renewed every 10 ms: a microphone or the camera works only while a fresh permission allows it.
- With the slide closed, pai-voice closes mic2, pai-ears drops mic1, pai-eyes closes the camera when the voice's camera permits stop, pai-seen takes no frames, and pai-control refuses a computer's camera and microphone. The ring shows a red breath; the owner can pick red, dim or off, which changes only the light.
- **The mute is not the slide.** `voice/mute` is the voice's own: asleep (a hold, or "Lamp, go to sleep"), or the guard after a fault. A tap or a press wakes it. In the product a sleeping lamp doesn't listen for its name.

**What stays on the lamp, and what leaves it, each for one job:**

```mermaid
flowchart LR
    subgraph LAMP["The lamp"]
        faces[("known faces: names and<br/>face prints, no pictures")]
        prints[("voice prints")]
        memory[("memory: pai-memory<br/>has no network")]
        voice["pai-voice"]
        policy["pai-policy"]
        seen["pai-seen"]
        cloud["pai-cloud"]
        tasks["pai-tasks"]
        control["pai-control"]
        services["pai-services"]
    end
    relay(["The company relay"])
    providers(["The speech and chat providers,<br/>with the person's own keys"])
    linked(["The person's linked services<br/>(Gmail, Calendar and others)"])
    perception(["The company's<br/>perception service"])
    broker(["The company broker"])
    agent(["An agent and its model"])
    computer(["A paired computer"])
    voice -- "a line's sound · the words it answers and their context<br/>· a picture when asked to look · at night, a known person's day as text" --> relay
    policy -- "heard lines as text, and the end of the lamp's<br/>own last words, for Jev, in shadow" --> relay
    seen -- "a desk frame, encrypted" --> perception
    cloud -- "health and crash reports:<br/>numbers from fixed lists" --> broker
    tasks -- "a task's words" --> agent
    control -- "camera pictures,<br/>with developer access on" --> computer
    voice -.->|"the same as to the relay,<br/>on the own-keys route"| providers
    services -- "a request the person's words need" --> linked
```

- **Never leaves the lamp:** known faces (names and face prints, no pictures), voice prints, and memory's store (pai-memory runs with no network).
- **Leaves, each for one job** (the full list with each path's switch is [core-loop.md, Communication](core-loop.md) and each program's own doc):
  - speech-to-text gets the sound of each line the voice transcribes. Today that is every line its detector opens; #9151 limits it to called lines and the 20 s window;
  - the chat model gets the line it answers with its context, and one picture when the person asks the lamp to look, only while the camera is open. The nightly memory pass (03:00–06:00, slide open) sends each known person's day before, as text;
  - Jev's service gets each heard line as text, in shadow;
  - pai-seen sends a desk frame, encrypted, for activity labels (eating, drinking, a break). Noticing is on by default, and "stop looking at my desk" keeps a no. The ring shows its mark before any frame goes out, as it does for a paired computer's camera ([seen.md](seen.md));
  - health and crash reports hold numbers, yes-or-no values and names from fixed lists, never words, sound or pictures. They are on by default, and the person's no stops them ([Health](#health-crash-reports-and-the-self-test));
  - a task's words go to its agent and the agent's model ([tasks.md](tasks.md));
  - the public SDK bridge accepts unpaired computers on the same network by default after setup. The privacy slide blocks camera access. Sending a frame on `camera/jpeg` requires confirmation that the ring drew its camera mark ([developer kit lifecycle](developer-kit-product.md));
  - the paired control service listens by default after setup and gives a paired computer on the local network the camera's pictures, and the microphone only with `PAI_CONTROL_MICROPHONE=on`, off by default ([control.md](control.md));
  - pai-peek's development monitor, when the owner turns it on, shows the lamp's log and each answered turn's words to a browser on the local network; nothing goes past it ([peek.md](peek.md));
  - pai-services sends the services the person linked in the app (Gmail, Calendar, Drive, Slack, GitHub and others) the requests their words ask for: reading the calendar, sending a mail;
  - on the own-keys route, with the person's own provider keys, the voice reaches the speech, chat and voice providers directly instead of through the relay. What it sends is the same as on the relay's line above.
- **The private room** (`PAI_PRIVATE_ROOM=on` in pai-voice and pai-skills): the lamp is a private room between it and its owner, so whoever speaks to it is taken as the owner. The linked services read and write for any spoken line, and each line hears and changes every reminder. Memory's scopes don't change, and the owner's typed name is still told only to the owner's own known face ([switches.md](switches.md)).

## The core loop

The architecture the product owner approved on 30 Nov ([core-loop.md](core-loop.md), parent #9152): **senses → world state → one Policy → actors → `actions/done` and feedback → goals.**

```mermaid
flowchart LR
    S["Senses<br/>topics"] --> W["World state<br/>pai-world → world/state"]
    S --> R["Reflexes stay outside:<br/>wake word · privacy cut<br/>perk-up · light follows voice"]
    W --> P{"One Policy<br/>pai-policy: rules first,<br/>Jev where it wins"}
    PR["Proposals<br/>the voice: answer this<br/>skills: remind now"] --> P
    G["Goals<br/>goals/set · goals/state"] --> P
    P -- "policy/decisions:<br/>grant or hold" --> A["Actors<br/>the voice and DeepSeek: what to say<br/>an agent: long tasks<br/>body · light · actions"]
    A -. "actions/done" .-> F["Self-scoring<br/>from what happens next"]
    F -. "on the lamp first,<br/>then the fleet" .-> P
    classDef planned stroke-dasharray: 5 5
    class PR,G,F planned
```

- **Reflexes stay outside the Policy** and never wait on it.
- **Feedback is the lamp judging itself, never a person asked to judge it** (#9147, re-scoped by the product owner on 1 Dec). Each lamp scores its own actions from what happens next: the action completed (`actions/done`), or the person repeated, rephrased or cut in, went quiet, left or said "stop". It learns on the lamp first; then the fleet learns from what each lamp learned, sharing only statistics or weights, never audio, frames, faces, voice prints or words. Every learning change goes through a fair interleaved A/B before it becomes the default.
- **Teaching isn't feedback:** "remember that I…" is the person telling the lamp something, and its rules reach the Policy on `memory/rules`.
- The dashed boxes are in review or planned: the proposals beyond today's Welcome back ask, goals and self-scoring.

| Step | Piece | State on 1 Dec |
|---|---|---|
| 1. Actions visible | `actions/done` (#9145, PR #9168) | two READ-OKs, CI green; its ROW and v2 (physical controls, volume direction) next |
| 2. World state | pai-world (#9161); the voice told the room (#9164); who faces the lamp (#9172, #9183) | ROW PASS on lamp-dbda (#9161); on lamp-dbda in the A/B |
| 3. Propose and grant | skills ask the Policy by rule (#9160); a reminder waits for the Policy at a 3 s pause (#9186) | the reminder part is on lamp-dbda; by rule is dropped from the trial until it's measured with #9186 |
| 4. The voice proposes | Jev beside the voice's verdict, in shadow (#9146) | measured, 184 lines: it stays shadow (as the decider it would lose 10 answered calls to rescue 5) |
| 5. Feedback | the lamp's own score of each action from what happens next, on the lamp, then across lamps (#9147, re-scoped on 1 Dec); implicit signals counted from the journals (#9158, PR #9163) | `feedback/given` (PR #9192) is held under the new scope; the implicit signals are in review |
| 6. Goals | `goals/set`, `goals/state` (#9160, #9164) | in review (#9160 not merged); not in the product's code |

### What skips the loop today

Measured on one lamp, 1 Dec, 15:20, on build 17097 with the core loop's A/B armed for pai-policy, pai-skills and pai-voice, from its live `pai-bus` data; each reader below is checked against the code on `main`. It is one lamp at one moment.

```mermaid
flowchart LR
    subgraph TARGET["The target"]
        direction LR
        gS["Senses"] --> gW["World state"] --> gP["One Policy"] --> gA["Actors"]
        gA -- "what happened next" --> gF["Self-scoring"] --> gP
    end
    subgraph TODAY["Today, on one lamp"]
        direction LR
        tS["Senses"] -- "most topics go<br/>straight to the actors" --> tA["Actors<br/>voice · body · expression · skills"]
        tS -- "faces, name, voice, room" --> tP["pai-policy"]
        tP -- "policy/decisions" --> tA
        tS --> tW["pai-world, A/B build<br/>world/state, once a second"]
        tW -.-> tN["no reader"]
    end
```

- **World state in the 1 Dec sample.** No reader used the A/B publisher at that instant. The product unit now publishes `world/state` after setup. Voice context remains separately controlled.
- **The Policy reads the senses directly, not the world:** `humans/faces/tracked`, `name/heard`, `room/state`, `voice/heard`, `voice/said`, `voice/state` and `attention/addressed`, and with its options `skills/ask`, `memory/rules`, `tasks/status`, `voice/turn` and `voice/arrival`.
- **Its decisions reach few actors.** In the product only pai-skills acts on `policy/decisions`, for the Welcome back hello. On the measured lamp pai-voice read them too, only because the A/B was armed. Jev's answers are shadow: nothing acts on them.
- **The voice decides for itself** whether to answer, by its own call rules. The A/B compared the two verdicts in the journal (#9146, PR #9164). The voice observer has since been removed.
- **The actors listen to the senses themselves:**

| Sense topic (from) | Read directly by | What it does for the person |
|---|---|---|
| `name/heard` (pai-name) | pai-body, pai-expression, pai-voice's call rules | the lamp looks up and perks up at "Hey Lamp", and the line is answered |
| `name/rising` (pai-name) | pai-voice | after "Hey Lamp" and a pause, the voice waits up to 2 s for the question |
| `controls/touch`, `controls/touch_state` (pai-controls, about 10 a second) | pai-expression, pai-voice's hand controls and its first walk | a touch on the head gets a reaction; a hold puts the lamp to sleep, and a tap wakes it or stops its talk; petting ends the walk's touch step |
| `controls/state` (pai-controls, about 49 a second) | pai-voice (the privacy slide, the button), pai-skills (head-pat-wiggle) | closing the slide cuts the microphones and the camera at once; the button stops the lamp talking |
| `humans/faces/tracked` (pai-eyes, about 4 a second) | pai-expression, pai-skills | the lamp looks at the person; a skill speaks only with someone there |
| `ears/sudden` (pai-ears) | pai-expression | a startle at a sudden sound |
| `ears/classes` (pai-ears, 2 a second) | pai-skills (music-sway, laugh-glance, guard-mode) | it sways to music and glances at a laugh |
| `room/activity` (pai-eyes), `humans/doing` (pai-seen) | pai-skills (stretch-break, sip-of-water, seen-drink and others) | a wellbeing nudge at a sensible moment |
| `air/state` (pai-air) | pai-skills (stuffy-air, smoky-air, dusty-air) | it says when the air is stuffy, smoky or dusty |
| `light/mark` (pai-seen) | pai-voice's ring | a dot on the ring before a camera frame goes out |

pai-skills reads only the topics its installed skills' triggers name, so its rows change with the skills.

- **Nothing closes the loop yet:** `actions/done` (PR #9168) isn't on this build, and `feedback/given` (PR #9192) is held.

**The plan to close it** (#9152):
1. **Every action is visible:** each direct call publishes `actions/done` (#9145, PR #9168).
2. **The Policy reads only the world:** pai-world gives one picture of the moment (#9154, PR #9161), and the Policy moves onto it.
3. **The actors act on the Policy's grants, not on raw senses,** for the lamp's own initiative and for answers: skills ask by rule (PR #9160), and the voice proposes "answer this" (#9146, PR #9164).
4. **Self-scoring closes the loop:** what happens after each action is scored on the lamp, then across lamps (#9147).

Reflexes stay direct by design: the look-up at "Hey Lamp", the privacy cut, the perk-up and the light following the voice never wait on the Policy ([core-loop.md](core-loop.md), rule 2).

## Skills, apps, tasks and the developer platform

- **Skills** ([skills.md](skills.md)): a folder in the open `SKILL.md` format plus `skill.toml` (triggers on bus topics, steps that call services, its own moves and lights). pai-skills runs them. In the product (`PAI_SKILLS_ASK=skip`) a skill acts on its own triggers without asking, except the Welcome back hello, which still asks the Policy (`skills/ask`) and acts only on its yes. In the core loop's trial (`policy`) every run a trigger starts asks. A run a person asks for never asks, and neither do add-ons (their judge decides) nor the lamp's own sleep. A skill is data and steps. A script step (a task's script, or a `run` step) runs under the skill's own grants in either format; format 2 changes only how `look` and `camera` are read ([skills.md](skills.md), [skill-format.md](skill-format.md)).
- **Apps** ([apps.md](apps.md)): programs written with the SDK, from the Skills Store, each running as its own unprivileged unit with the grants the owner gave it.
- **Tasks** ([tasks.md](tasks.md)): the voice hands a long job to an agent (OpenClaw, Hermes or Claude Code) through pai-tasks and the agent's gateway, and the lamp says the result when it's done.
- **The developer platform** ([develop.md](develop.md), [control.md](control.md), [cheat-sheet.md](cheat-sheet.md)):
  - `pai-bridge` serves the public SDK on port 8765 after setup. Any computer on the robot's own network can connect and deploy programs without pairing or approval.
  - `pai-control` serves a separate WebSocket over TLS on port 7731. It still uses a pairing code, spoken PIN, grants and leases. The person can always take control back.
  - Both listeners start by default. The app's **Connect SDK** switch closes or reopens them together.
  - Clients: the Python and JavaScript SDKs, an MCP server and an agent skill. A virtual lamp (pai-sim, with the real pai-control and pai-body) runs on a computer.
- **Memory** ([memory.md](memory.md)): pai-memory keeps what the lamp remembers across days. The voice asks it by a direct call (`/run/pai-memory/memory.sock`, one JSON line a request) to remember, recall or forget, scoped to a known person or to everyone in the room. pai-memory runs with no network. A forget is said on `memory/forgot`, and the rules a person teaches reach the Policy on `memory/rules`.

**A skill, from the app to a run:**

```mermaid
sequenceDiagram
    participant App as Phone app
    participant C as pai-cloud
    participant M as pai-skills-manage
    participant S as pai-skills
    participant P as pai-policy
    participant V as pai-voice
    App->>C: install a skill (skills.install)
    C->>M: the package, on the manage socket
    Note over M: fetch it, check its SHA-256 and signature,<br/>put it in the skills folder
    Note over S: loads it, and subscribes to the topics its triggers name
    Note over S: a trigger fires, for example someone sits at the desk
    opt the run asks: Welcome back in the product, every triggered run in the trial
        S->>P: skills/ask
        P-->>S: policy/decisions: yes or hold
    end
    S->>V: its steps call services, for example the say service
    Note over S,V: a run a person asks for (the model's use_skill) never asks the Policy
```

**Work handed to an app or an agent:**

```mermaid
sequenceDiagram
    actor P as Person
    participant V as pai-voice and its model
    participant C as pai-control
    participant A as An app (pai-app@name)
    participant T as pai-tasks
    participant G as An agent
    A->>C: its tools, on the apps socket
    C-->>V: apps/tools (kept)
    P->>V: a request one of the app's tools can do
    V->>C: apps/call: the tool and its checked arguments
    C->>A: the call
    A-->>C: the result
    C-->>V: apps/called
    V-->>P: the answer
    P->>V: "Hey Lamp, plan my week"
    V->>T: start_agent_task, then confirm_agent_task on a heard yes
    T->>G: the task: Hermes or OpenClaw on the lamp,<br/>or Claude Code through Harness
    G-->>T: progress, then the result
    T-->>V: tasks/status
    V-->>P: the result, said when it's ready
```

- **An app gives Lamp's model tools.** The person talks to one Lamp, and Lamp's model holds the conversation ([app-tools.md](app-tools.md)); the voice's side of both, an app's tools and its spoken trigger, is always on, as is pai-control's side. An app reaches the lamp only through pai-control's apps socket.
- **Work reaches an agent three ways:** from the voice, after the person's heard yes; from a skill's task (`do.task`); and from the phone app, which can ask the lamp to make a skill or upload a skill file that runs through the lamp's Hermes. The task-news skill tells the result through the say service, and the voice tells it itself if no skill asks within 10 s.

## Setup and first run

A new lamp is set up by its person with a phone, with no engineer ([setup.md](setup.md), [onboarding.md](onboarding.md)):

```mermaid
flowchart TB
    on(["Power on, no setup marker"]) --> hs["pai-setup<br/>the hotspot lamp-xxxx and the setup page"]
    phone(["The person's phone"]) -- "the home Wi-Fi, a name, the time zone,<br/>health reports yes or no, the voice's key" --> hs
    hs --> join["The lamp joins the home Wi-Fi<br/>and writes the setup marker"]
    join -- "pai-setup-done.path" --> target["pai.target starts the parts<br/>each waits for the marker"]
    target --> WALK
    subgraph WALK["The voice's first walk"]
        direction LR
        w1["Where you sit"] --> w2["Who you are:<br/>the name, then the face"] --> w3["Touch:<br/>pet my head"] --> w4["How you call me:<br/>Hey Lamp"]
    end
```

- **pai-setup runs only while the marker is missing** (`/var/lib/pai-setup/done`): it raises the hotspot, serves the setup page, joins the home's Wi-Fi and writes the marker. After that its helpers make the changes: the app asks through pai-cloud for a new Wi-Fi network (wifi), the person's own keys (keys) and other changes (change); recover raises the hotspot again when the saved network is gone; and holding the reset button for 5 s takes the lamp back to setup and wipes the person's data (reset).
- **The marker starts the lamp:** `pai-setup-done.path` starts `pai.target`, and each part waits for the marker.
- **The voice's first walk** (the `onboarding` skill) takes the person through where they sit, who they are, a touch on the head, and how to call the lamp.
- **Face enrolment is required in setup** (the product owner's rule of 28 Nov, #8971): setup doesn't end without the person's face, and the lamp never asks "may I?". **The code on `main` doesn't enforce it yet:** the walk asks "May I remember your face, so I know you next time?" after the name, and the step can be skipped and is offered again later. The required-face walk is PR #9013, a draft behind `PAI_ONBOARDING_WALK_V2`, which is off. Meanwhile, while the lamp doesn't know who is there, it keeps nothing about a person in memory (`PAI_MEMORY_PERSONAL_NEEDS_FACE`).

## How a change reaches the lamps

```mermaid
flowchart LR
    PR["A builder's<br/>pull request"] --> R["Two reads:<br/>READ-OK from two<br/>different readers"]
    PR --> ROW["A ROW on a real lamp,<br/>or no row needed"]
    R --> T["The train bot<br/>rebase-merges a train<br/>onto main"]
    ROW --> T
    T --> B["ARM64 build and tests,<br/>signed: build N,<br/>lampos-lamp-voice-N"]
    B --> CHK["Each builder takes N<br/>on its own lamp: PASS N"]
    B --> GATE["The gate on the<br/>release-gate lamp:<br/>N against stable"]
    CHK --> PRO["Promote<br/>07:00 to 21:00 GMT+7"]
    GATE --> PRO
    PRO --> ST["The stable feed:<br/>the same signed bytes"]
    ST --> L["Lamps update<br/>themselves"]
```

1. A builder's branch, then a PR with two READ-OKs from independent readers and the builder's own ROW on a lamp (or "no row needed").
2. The train bot merges named PRs onto `main` in trains.
3. Each `main` push builds, tests and signs an ARM64 release.
4. Fifth's gate on lamp-52e6 compares the candidate with stable on the core rows.
5. The first builder promotes a gated build to the stable feed, 07:00–21:00. A changed updater needs two rounds: stable's updater taking the candidate, and the candidate's updater taking a later build.
6. Lamps update over the air ([updates.md](updates.md)).

No step is waived ([joining.md](joining.md)).

### How a lamp updates itself

```mermaid
sequenceDiagram
    participant U as lamp-update
    participant F as The stable feed
    participant P as The parts
    participant H as pai-health
    participant B as lamp-update-back
    loop every 15 min, or at once when the app asks (update/check)
        U->>F: read the signed manifest
        Note over U: check the key, the signature, the updater it needs<br/>and a higher build number, or stop here
        U->>F: fetch what changed, and the models it lists
        Note over U: each file checked by its SHA-256,<br/>installed beside the old build
        Note over U: wait until the lamp has neither heard<br/>nor said anything for 45 s
        U->>P: switch each part's current link and unit, restart them in order
        H-->>U: a minute's watch: systemd and robot/health
        opt a part is not well
            U->>P: put the old build back, refuse the new one
        end
    end
    Note over U,B: a changed lamp-update switches itself last, then confirms with a dry round
    B->>U: still unconfirmed and failed, or 10 min gone: the old updater back
```

- **A round** ([updates.md](updates.md)): lamp-update reads the stable feed every 15 minutes, or at once when the app asks (`update/check`). The feed is on the company's CDN, with GitHub's `lampos-stable` release as its fallback. lamp-update checks the manifest's key and Ed25519 signature, fetches only what changed, checks every file's SHA-256 and installs each part beside the old one. It switches at a quiet moment (45 s with nothing heard or said), watches each part for a minute, and puts the old build back by itself if a part isn't well. A switch moves each part's `current` link; it isn't an A/B partition.
- **The updater's two rounds:** lamp-update switches itself only after the round's parts already run the new build, and the new updater then confirms itself with a dry round. lamp-update-back puts the old updater back if the new one fails first or 10 minutes pass. So a build that changes the updater is proven in two rounds: stable's updater taking the candidate, then the candidate's updater taking a later build. The gate runs both.
- **Models are published as releases.** A model isn't built into a program. `deploy/product/models.json` names each model file's release URL, size and SHA-256 (the `models-YYYY-MM-DD` releases of this repository), a build's signed manifest lists them, and a round fetches what is missing, checks it and puts it beside its part. The name model, for example, is `name.onnx` from the `models-2026-10-16` release (#8907).

## Health, crash reports and the self-test

```mermaid
flowchart LR
    parts["Every part<br/>reports on diagnostics"] --> H["pai-health"]
    board["The board<br/>heat, CPU, memory"] --> H
    ST["pai-selftest<br/>5 min after start,<br/>then every 6 h"] -- "robot/selftest" --> H
    H -- "robot/health · board/state<br/>board/heat · robot/online" --> R["skills and the voice"]
    H -- "the kept values" --> C["pai-cloud"]
    X["systemd: each stop of a part,<br/>its exit note"] --> C
    C -- "a health report every 15 min,<br/>crash reports, at most 12 an hour" --> CO(["The company,<br/>over the broker"])
```

- **pai-health** ([health.md](health.md)) gives one answer to "how is the lamp". It reads every part's reports on `diagnostics`, the board from the kernel, and the self-test's verdict, and publishes `robot/health`, `board/state`, `board/heat` and `robot/online`.
- **The self-test** ([selftest.md](selftest.md)) runs five minutes after the lamp starts and every six hours after. It checks whether each part works and says pass, fail, not fitted or not checked, each with one plain reason, on `robot/selftest`.
- **Crash reports:** each part's unit runs `pai-cloud exit-note` when it stops, which records systemd's result: the unit, how it ended, its run time and its restarts.
- **Reports to the company** ([cloud.md](cloud.md)): pai-cloud sends a health report every 15 minutes, and crash reports, at most 12 an hour, over its broker connection. They hold numbers, yes-or-no values and names from fixed lists, never words, sound or pictures. They are on by default; the person's no, in setup or by voice, stops them.
- **pai-records** ([records.md](records.md)) runs hourly and keeps the voice's session records under 2 GB and 14 days.

## How quality is measured

- **The scorecard:** eight rows, posted every four hours on #7570.
  - "Hey Lamp" works
  - quiet when not called
  - answers right
  - answers fast
  - knows you
  - setup works
  - never sees ghosts
  - ships
- **The experience eval:** a played set of scenes on lamp-dbda, scored from the lamp's journals in counts and times only:
  - calls;
  - a call, a pause, then the question;
  - follow-ups in the window;
  - room talk with a timer;
  - room questions.
- **The core loop is climbed against the current loop:** the score is bad moments per hour, and the target is the current loop's count ÷ the new loop's ≥ 100. Each change is kept only if it improves the score and no one-person row gets worse (#9152).

## Glossary

| Word | What it means here |
|---|---|
| **part** | One component: a folder under `crates/` that builds one program, runs as one unit, and has one document and one owner. pai-eyes is a part. |
| **unit** | A systemd unit file in `deploy/product/`: a service, socket, timer, path, target or slice (64 on 1 Dec). |
| **topic** | A named stream on the bus, such as `voice/state`: a folder under `/run/pai-bus` that any part may read. |
| **kept** | A topic whose newest message stays in its `latest` file and replaces the one before: a state, such as `voice/state`. `pai-bus` calls this kind `latest`. |
| **event** | A topic of things that happened and are over, such as `name/heard`. Nothing is kept: a reader that wasn't listening misses it. |
| **direct call** | "Do this and tell me": a request with an answer, on a local socket under `/run/pai-*`. |
| **lease** | A publisher's sign of life on a topic, renewed about once a second. After 3 s without it, its readers hear "source gone". |
| **reflex** | An instant reaction inside one program that never waits on the Policy: the look-up at "Hey Lamp", the privacy cut, the perk-up, the light following the voice. |
| **world** | `world/state`, from pai-world: one picture of the moment, counts and closed states only. Enabled after setup (#9161). |
| **Policy** | pai-policy: decides whether and when the lamp acts, never what it says. Rules first, Jev where it wins. |
| **Jev** | A decision model (TypeSafe `jev-1.13`), not a language model. Given a situation and a small multiple-choice question, it returns a choice with a probability. The Policy asks it through the relay; today only in shadow. |
| **shadow** | Run and logged beside the real decider, and never acted on. |
| **actor** | A part that does the work: the voice, the body, expression, the ring, pai-actions, skills, an agent. |
| **self-scoring** | The core loop's feedback: each lamp scoring its own actions from what happens next (#9147). Not built yet. |
| **the call** | "Hey Lamp", "Hi Lamp" or "Hello Lamp", heard by pai-name at a line's start, or a tap on the head. "OK Lamp" isn't one. |
| **the window** | The 20 s after the lamp's last words, when a follow-up needs no name. Each answer renews it. |
| **the slide** | The privacy slide on the lamp. Closed, the microphones and the camera are off at the source. |
| **the private room** | `PAI_PRIVATE_ROOM=on`: whoever speaks to the lamp is taken as its owner. |
| **switch** | A `LAMP_…` setting in a product unit that turns one behaviour on or off. Each has its row in [switches.md](switches.md). |
| **skill** | A folder in the open `SKILL.md` format plus `skill.toml`: triggers on topics, and steps that call services. pai-skills runs it ([skills.md](skills.md)). |
| **app** | A program a developer writes with the SDK, from the Skills Store, running as its own unprivileged unit (`pai-app@<name>`) with the grants the owner gave it. It gives Lamp's model tools ([apps.md](apps.md)). |
| **task** | A long job handed to an agent through pai-tasks. The lamp says the result when it's done ([tasks.md](tasks.md)). |
| **agent** | A worker that takes a task and works on it for minutes, with tools: Hermes or OpenClaw on the lamp, or Claude Code through Harness. |
| **the relay** | The company's server between the lamp and its cloud models (Deepgram, DeepSeek, ElevenLabs, Jev). It holds the provider accounts; the lamp holds only its own relay key. |
| **A/B** | Some parts of a lamp running a pull request's build and switches, to compare with the product. The core loop's A/B ran on one lamp on 1 Dec. |
| **builder** | An agent session that builds pai, with a role file in `team/builders/`. |
| **pai-voice** | The voice program. The signed update channel keeps the name `lamp-voice`. |
| **READ-OK** | A reader's sign-off on a pull request: a comment whose first line is `READ-OK <sha>` for the head it read. The reader is never the builder, and two different readers are needed. `HOLD <sha>` is the opposite. |
| **ROW** | A lamp row: the builder's proof on a real lamp before the train, a comment `ROW #<pull request> <sha> on lamp-xxxx build N: PASS …` with the journal lines that show the behaviour. A docs, tests or switched-off change needs none, and a reader writes "no row needed". |
| **train** | A batch of ready pull requests that the train bot rebase-merges onto `main` after one ARM64 run. |
| **build N** | A signed ARM64 build of `main`, numbered by its workflow run and published as the release `lampos-lamp-voice-N`. |
| **gate** | The promote gate: build N on the release-gate lamp, against stable on the core rows, through the updater's two rounds. Each builder also posts `PASS N` from its own lamp. |
| **promote** | Putting a gated build's same signed bytes on the stable feed, between 07:00 and 21:00 GMT+7. |
| **stable** | The feed product lamps update from: GitHub's `lampos-stable` release, mirrored to the company's CDN. |
| **round** | One pass of lamp-update: read the feed, fetch, wait for quiet, switch, watch, then keep or put back. Every 15 minutes. |
| **the virtual lamp, pai-sim** | A lamp that runs on a computer: `pai-sim` runs the real pai-body on a simulated servo bus, the ring, the voice and the volume, and the real pai-control, so the SDKs and pai-mcp see a lamp ([simulator-lamp.md](simulator-lamp.md)). |

## Keeping this document current

**This document describes what runs, so it changes with the code:**
- **A PR that adds, removes or renames a program, a product unit, a topic family or a direct call updates this document in the same PR.** A reader of that PR checks it.
- **The diagrams are part of the document:** a PR that changes what a diagram shows (a part, a topic, a path or a step) updates the diagram in the same PR, and a planned box stays dashed until it lands.
- **The first builder re-reads it against the lamp** (the unit list, `pai-bus topics`) at least once a week and after each promote that adds a part. The date at the top says when.
- [Topics on the bus](#topics-on-the-bus) is generated from `pai-bus topics` and `pai-bus info` on a lamp, never written by hand.

## Topics on the bus

From lamp-dbda (17042 plus the core loop's A/B overrides) on 1 Dec 2026 at 07:30, by `pai-bus topics` and `pai-bus info`.
- "Published by" and "Read by" are the live publishers and subscribers at that moment, by their bus names.
- "—" means none was live. A topic can be declared by a reader before any writer, as with `goals/set`.
- `world/state` and `goals/*` came from A/B overrides in this sample. The product unit now enables `world/state`.

| Topic | Published by | Read by | Kind |
|---|---|---|---|
| `account/state` | cloud | — | kept value |
| `air/state` | air | control, skills | kept value |
| `apps/call` | — | control | events |
| `apps/called` | — | — | events |
| `apps/context` | — | — | events |
| `apps/help` | — | — | kept value |
| `apps/remember` | — | — | events |
| `apps/remembered` | — | control | events |
| `apps/took` | — | — | events |
| `apps/tools` | — | control | kept value |
| `apps/trigger` | — | control | events |
| `apps/triggers` | control | — | kept value |
| `attention/addressed` | — | — | events |
| `board/heat` | health | — | kept value |
| `board/state` | health | control | kept value |
| `body/gesture` | — | control, inside_view | events |
| `body/hand` | body | control, onboarding, skills | kept value |
| `body/joint_states` | body | control, expression, onboarding | kept value |
| `body/limits` | — | control | kept value |
| `body/unplug_state` | — | — | events |
| `character/energy` | cloud | — | kept value |
| `controls/gesture` | controls | control | events |
| `controls/pet` | — | control | events |
| `controls/state` | controls | skills, voice_hand, voice_privacy | kept value |
| `controls/touch` | controls | control | events |
| `controls/touch_state` | controls | expression, voice_hand | kept value |
| `diagnostics` | — | — | events |
| `ears/classes` | ears | control, skills, world | kept value |
| `ears/level` | ears | onboarding | kept value |
| `ears/sudden` | ears | expression | events |
| `expression/body` | expression | body | kept value |
| `expression/light` | expression | — | kept value |
| `expression/rest_request` | — | expression | events |
| `expression/rest_state` | expression | — | kept value |
| `expression/sleep_claim` | — | — | kept value |
| `expression/state` | expression | lamp_seen, skills | kept value |
| `eyes/camera_closed` | eyes | — | events |
| `goals/set` | — | — | events |
| `goals/state` | — | — | kept value |
| `humans/doing` | — | skills | kept value |
| `humans/doing_more` | — | — | kept value |
| `humans/doing_seen` | — | — | events |
| `humans/faces/tracked` | eyes | control, expression, lamp_seen, policy, skills | kept value |
| `humans/familiar` | eyes | world | kept value |
| `humans/hands/tracked` | — | control | events |
| `humans/hands/wanted` | — | — | kept value |
| `humans/posture` | — | — | kept value |
| `humans/seems` | — | — | kept value |
| `robot/health` | health | skills | kept value |
| `robot/online` | health | — | kept value |
| `robot/pause` | — | control | events |
| `robot/selftest` | — | health | kept value |
| `robot/shutdown_request` | — | hz | events |
| `light/command` | — | expression, ring | kept value |
| `light/drawn` | ring | control | kept value |
| `light/mark` | — | hz, voice_ring_mark | events |
| `light/mark_drawn` | — | control, lamp_seen | events |
| `light/outranked` | — | — | events |
| `light/reached` | — | — | events |
| `light/request` | — | — | events |
| `light/state` | ring | control | kept value |
| `light/test` | — | ring | events |
| `memory/forgot` | — | lamp_seen, voice | events |
| `memory/rules` | — | policy | kept value |
| `messages/out` | — | cloud | events |
| `mic2/audio` | voice | name (and eyes, with `PAI_EYES_SPEECH_OWN=on`) | events |
| `mood/state` | — | control | events |
| `name/heard` | name | body, control, expression, inside_view, onboarding | events |
| `name/near` | name | second | events |
| `name/rising` | name | inside_view, voice | events |
| `onboarding/pending` | voice | skills | kept value |
| `output/caps` | actions | — | kept value |
| `policy/decisions` | policy | inside_view, skills, voice | events |
| `privacy/observation` | — | — | events |
| `privacy/state` | — | — | events |
| `privacy/switch` | — | — | events |
| `reports/request` | — | cloud_reports | events |
| `reports/state` | cloud | — | kept value |
| `room/activity` | eyes | lamp_seen, skills | kept value |
| `room/presence` | eyes | lamp_seen, world | kept value |
| `room/state` | voice | expression, policy, world | kept value |
| `room/stood_up` | — | control | events |
| `schedule/due` | schedule | expression, skills, world | kept value |
| `selftest/speaker` | — | — | events |
| `selftest/speaker/request` | — | voice | events |
| `skills/ask` | — | inside_view, policy, voice | events |
| `skills/events` | skills | inside_view | events |
| `skills/tasks` | — | — | events |
| `speaker/audio` | — | — | events |
| `speaker/state` | actions | — | kept value |
| `speaker/volume` | — | control | kept value |
| `tasks/status` | tasks | — | kept value |
| `update/check` | — | update | events |
| `update/engine_install` | — | — | events |
| `update/status` | — | — | kept value |
| `voice/activity` | voice | expression (and eyes, with `PAI_EYES_SPEECH_OWN=on`) | kept value |
| `voice/arrival` | — | — | events |
| `voice/decision` | — | — | events |
| `voice/heard` | voice | control, expression, inside_view, policy, skills | events |
| `voice/line` | voice | control, world | events |
| `voice/link` | voice | — | kept value |
| `voice/mute` | voice | control, expression, update, update_hermes, world | kept value |
| `voice/permission` | — | — | events |
| `voice/playout` | voice | world | events |
| `voice/privacy` | voice | control, ears_privacy, lamp_seen, world | kept value |
| `voice/progress` | voice | expression | kept value |
| `voice/said` | voice | expression, inside_view, policy, update, update_hermes | events |
| `voice/sound` | voice | expression, inside_view | events |
| `voice/state` | voice | control, expression, inside_view, onboarding, policy | kept value |
| `voice/timing` | voice | inside_view | kept value |
| `voice/turn` | — | eyes_presence, inside_view, world | events |
| `voice/turn_record` | — | control | events |
| `world/state` | lamp_world | inside_view | kept value |
