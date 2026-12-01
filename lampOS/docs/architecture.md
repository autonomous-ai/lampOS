# lampOS architecture

**The system as it runs, as of 1 Dec 2026** (stable 17015; lamp-voice 17097).

This is the map: what the parts are, how they talk, and where each one's own document is. It's kept up to date (see [Keeping this document current](#keeping-this-document-current)). The October design record, from before the second voice route, skills, tasks, setup, updates and the core loop, is [architecture-2026-10.md](architecture-2026-10.md). The core loop has its own document, [core-loop.md](core-loop.md), with the terms, the target and the rules each step is judged by.

## The lamp in one picture

```
 SENSES                       WORLD                  DECIDING                 ACTING
 mic2 ── voice (wake, words)  ┐                      ┌─ reflexes (instant):   voice: speech-to-text →
 mic1 ── ears (sound classes) │                      │  wake word, privacy     chat (DeepSeek) → speech
 camera ─ eyes (faces, look)  ├─ topics ─► lamp-world │  cut, perk-up, light   actions: volume, light,
 touch ── controls            │   (world/state)      ├─ lamp-policy:          timers, apps
 air ──── air                 │                      │  the hello by rule;    body + expression: pose,
 activity ─ seen              ┘                      │  trial: asks, goals    glances, nods, the ring
                                                     └─ the voice's own       skills · apps · tasks
                                                        call rules            (agents: OpenClaw,
                                                                              Hermes, Claude Code)
        ▲                                                                            │
        └──────── actions/done · feedback/given · the person's goals ◄───────────────┘
```

- **Senses** publish what they notice on the bus.
- **lamp-world** merges them into one snapshot of the moment (`world/state`), with counts and states only.
- **Deciding** happens in three places today:
  - reflexes, which never wait;
  - each program's own rules, the voice's call rules among them;
  - **lamp-policy**, which in the product decides the lamp's greeting (Welcome back) by hard rules and by the people's own rules about speaking first. In the core loop's trial it also answers every skill start and keeps the person's goals.
- **Actors** do the work and report it. Feedback and goals come back in.

The core loop moves deciding into the Policy step by step. Each step has an off switch and a measurement ([core-loop.md](core-loop.md)).

## The kinds of part

| Kind | What it is | Examples |
|---|---|---|
| Hardware | a physical part | two microphones, camera, servos, speaker, ring light, button, head touch pads, air sensor |
| Driver | the one program that owns a piece of hardware | lamp-voice (mic2, speaker, ring), lamp-ears (mic1), lamp-eyes (camera), lamp-body (servos), lamp-controls (button, pads), lamp-air |
| Topic | a named stream on the bus that any part may read | `voice/state`, `humans/faces/tracked`, `world/state` |
| Consumer | reads topics, works something out, publishes a new topic | lamp-name (hears "Hey Lamp"), lamp-world, lamp-seen, lamp-health |
| Behaviour | continuous local code that turns topics into movement or light | lamp-expression |
| Service | something asked by a direct call that answers done or not | lamp-actions, lamp-memory, lamp-schedule, the voice's say service |
| Model | intelligence off the lamp, called over the network | speech-to-text (Deepgram), chat (DeepSeek), speech (ElevenLabs), Jev (the Policy's judge) |
| Agent | a worker that takes a task and does it over minutes | OpenClaw, Hermes and Claude Code, through lamp-tasks |

## The programs

**One folder is one component, builds one program, runs as one service, and has one document and one owner.** Programs run as separate processes and meet only over the bus, a direct call (a local socket) or a small file. Code is shared as libraries: the libraries listed below this table, and often a program's own crate for its client and types (lamp-voice builds with lamp-actions', lamp-schedule's and lamp-body's crates, for example). On 1 Dec the product declares 64 systemd units from `deploy/product/`. The table groups them by what they do.

**Senses**

| Program | What it does | Doc |
|---|---|---|
| lamp-voice (its capture half) | mic2 with echo cancelling; publishes `mic2/audio` for the wake word and the voice's own state | [second-voice.md](second-voice.md) |
| lamp-name | hears the call in `mic2/audio` ("Hey Lamp"; "Hi Lamp" and "Hello Lamp" are calls too, by the product owner's rule) and publishes `name/heard` | [name.md](name.md) |
| lamp-ears | mic1: sound classes, sudden sounds, the room's sound; `microphone.stream` for developer access | [ears.md](ears.md) |
| lamp-eyes (+ camera helper) | the camera: faces, where they are, turned to the lamp or not, mouth moving, known faces; the picture for a look | [eyes.md](eyes.md) |
| lamp-controls | the button and the head's touch pads: taps, holds, strokes | [controls.md](controls.md) |
| lamp-seen | activity at the desk and sitting time; posture, off in the product since 30 Nov | [seen.md](seen.md) |
| lamp-air (+ its bus clock) | the air sensor | [air.md](air.md) |
| lamp-npu | the only owner of the board's NPU (`/dev/vipcore`); runs the pose model today, and the eyes' face models are meant to move onto it | [npu.md](npu.md) |

**World and deciding**

| Program | What it does | Doc |
|---|---|---|
| lamp-world | one snapshot of the moment, `world/state`, from 17 topics, about once a second and on change. Counts and closed states only. Off by default (`LAMP_WORLD`); in review as #9161 | world.md (#9161) |
| lamp-policy | in the product: the lamp's hello (Welcome back), decided by hard rules (`--hello-by-rule`) and the people's rules about speaking first (`--rules`), as the answer to the one skill that asks (`skills/ask`). Jev, its judge, is asked only in shadow and never acted on. The core loop's trial adds every skill start and the person's goals (`LAMP_SKILLS_ASK=policy`, `--gate-by-rule`; #9160, not merged) | [policy.md](policy.md) |
| lamp-mood | a small, deterministic inner state, published for others to read; it commands nothing | [mood.md](mood.md) |
| lamp-health | one answer to "how is the lamp", from every part's report and the board's | [health.md](health.md) |

**Acting**

| Program | What it does | Doc |
|---|---|---|
| lamp-voice | the conversation: whose turn it is and whom to answer (the call rules), speech-to-text, chat, speech, the say service, and due reminders | [second-voice.md](second-voice.md), [switches.md](switches.md) |
| lamp-actions | the executive: carries out what the lamp is asked to do to itself (volume, light, timers, apps), checks it happened, and reports the true result | [actions.md](actions.md) |
| lamp-body (+ body-port) | the servos: standing, turning, gestures and their limits; the lean check before a pose | [body.md](body.md), [lean.md](lean.md) |
| lamp-expression | posture, glances, nods and the light's face, on one clock with the voice | [expression.md](expression.md) |
| lamp-waking | the waking face on the ring, until the voice takes it | [ring-choreography.md](ring-choreography.md) |
| lamp-play | plays a URL's sound | — |
| lamp-schedule | reminders and timers: kept, made due, delivered | [schedule.md](schedule.md) |
| lamp-skills (+ manage helper) | runs installed skills: their triggers, their asks to the Policy, their steps | [skills.md](skills.md), [skill-format.md](skill-format.md) |
| lamp-apps (folders, start, manage, one unit per app) | apps: programs a developer writes with the SDK, published to the Skills Store and installed from the phone app; each runs as its own unprivileged unit (`lamp-app@<name>`) with its grants | [apps.md](apps.md) |
| lamp-addons | the add-ons' judge | [addons.md](addons.md) |
| lamp-tasks | long tasks handed to an agent: OpenClaw, Hermes or Claude Code, through their gateways | [tasks.md](tasks.md) |
| lamp-services | the services a person links in the app (Gmail, Calendar, Drive, Slack, GitHub and others). In the product whoever speaks is taken as the owner (`LAMP_PRIVATE_ROOM=on`, the lamp as a private room); the owner-only checks stay in the code, off | [services.md](services.md) |

**Memory and identity**

| Program | What it does | Doc |
|---|---|---|
| lamp-memory | what the lamp remembers across days: remember, recall, forget, scoped to a person or the room | [memory.md](memory.md) |
| (in lamp-eyes) | known faces, kept on the lamp only | [eyes.md](eyes.md) |
| (in lamp-voice) | the same voice: voice prints, kept on the lamp only | [same-voice.md](same-voice.md) |

**The lamp's life**

| Program | What it does | Doc |
|---|---|---|
| lamp-setup (+ wifi, keys, change, reset, recover) | first-time setup (hotspot, page, face enrolment, which is required) and every change after it | [setup.md](setup.md), [onboarding.md](onboarding.md), [own-keys.md](own-keys.md) |
| lamp-cloud | the lamp on the company broker: the app sees it and can ask it things; account state | [cloud.md](cloud.md) |
| lamp-update (+ apply, back, region) | over-the-air updates: signed builds from a channel, a switch that can go back, the region's servers | [updates.md](updates.md), [install.md](install.md) |
| lamp-keeper (restart from the app) | how the parts are started, watched, paused and stopped as one; restarts the app asks for | [keeper.md](keeper.md) |
| lamp-records (+ timer) | keeps the lamp's own records within a bound | [records.md](records.md) |
| lamp-selftest (+ timer) | a passive check five minutes after start and every six hours | [selftest.md](selftest.md) |
| lamp-control | the developer door: paired computers, grants and leases | [control.md](control.md), [develop.md](develop.md) |
| lamp-peek | the owner's development monitor | [peek.md](peek.md) |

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
2. **A direct call,** for "do this and tell me". A local socket under `/run/lampos-*`, one per service: actions, memory, schedule, the body's gaze and mood, say, skills' and apps' manage helpers, setup's changes, and others. About 30 of them were live on lamp-dbda on 30 Nov.
3. **A small file,** for what must outlive a restart: settings, the goals file, the schedule, the face store. Each file has one owner.

**On lamp-dbda on 1 Dec at 07:30 the bus held 113 topics, 54 with a live publisher.** [Topics on the bus](#topics-on-the-bus) lists them, with who publishes and who reads each.

**Rule: a part never reaches into another part's process or files.** Raw sound and pictures move only on explicit paths (`mic2/audio`, lamp-eyes' gated readers). Everything else another part sees is a summary. The full list of what leaves the lamp, and when, is in [core-loop.md, Communication](core-loop.md).

## The voice

The product runs the **second route** (`LAMP_VOICE_ROUTE=second`):

```
mic2 ─► echo cancel ─► speech detector     on the lamp
          ─► speech-to-text                 Deepgram, streaming from the line's start
          ─► the call rules ◄── name/heard  on the lamp, on the final words and lamp-name's "Hey Lamp"
          ─► chat                           DeepSeek, with tools
          ─► speech ─► speaker              ElevenLabs, streaming
```

- **The call** (`LAMP_SIMPLE_CALL`, the product owner's rule of 27 Nov):
  - a line is answered when lamp-name heard "Hey Lamp" (or "Hi Lamp", "Hello Lamp") at its start. The words alone decide nothing;
  - after any answer, and after the lamp's own reminders, a 20 s window lets a follow-up in without the name, and each answer renews it;
  - "OK Lamp" isn't a call.
- **Where the time goes,** from speech end to the first answer audio (Builder #2's map, #9176; the played eval on lamp-dbda on 1 Dec, direct answers):
  - deciding the person has finished: about 1.4 s on call lines (Smart Turn v3.2 on the lamp, plus silence timers);
  - the final transcript: about 0.3 s;
  - the chat's first event: about 1.0 s;
  - first text to first speech audio: about 0.4 s;
  - a tool round adds about 1.1 s.
  - **Total:** 2.9–3.3 s p50 and 3.5–3.9 s p90, against a target of 1.5 s.
- **The say service:** other parts (skills, schedule, tasks) ask the voice to say something. A due reminder waits up to 10 s for its skill to ask. With `LAMP_REMINDER_WAITS_FOR_POLICY` it waits for the Policy's say at a pause (#9186).
- **The first route** (Gemini Live, `crates/gemini`) stays in the code and is off in the product.

## The core loop

The architecture the product owner approved on 30 Nov ([core-loop.md](core-loop.md), parent #9152): **senses → world state → one Policy → actors → `actions/done` and feedback → goals.**

| Step | Piece | State on 1 Dec |
|---|---|---|
| 1. Actions visible | `actions/done` (#9145, PR #9168) | two READ-OKs, CI green; its ROW and v2 (physical controls, volume direction) next |
| 2. World state | lamp-world (#9161); the voice told the room (#9164); who faces the lamp (#9172, #9183) | ROW PASS on lamp-dbda (#9161); on lamp-dbda in the A/B |
| 3. Propose and grant | skills ask the Policy by rule (#9160); a reminder waits for the Policy at a 3 s pause (#9186) | the reminder part is on lamp-dbda; by rule is dropped from the trial until it's measured with #9186 |
| 4. The voice proposes | Jev beside the voice's verdict, in shadow (#9146) | measured, 184 lines: it stays shadow (as the decider it would lose 10 answered calls to rescue 5) |
| 5. Feedback | `feedback/given` (#9147, PR #9192); implicit signals (#9158, PR #9163) | built, off, in review |
| 6. Goals | `goals/set`, `goals/state` (#9160, #9164) | built; active with `--gate-by-rule` only |

## Skills, apps, tasks and the developer platform

- **Skills** ([skills.md](skills.md)): a folder in the open `SKILL.md` format plus `skill.toml` (triggers on bus topics, steps that call services, its own moves and lights). lamp-skills runs them. In the product (`LAMP_SKILLS_ASK=skip`) a skill acts on its own triggers without asking, except the Welcome back hello, which still asks the Policy (`skills/ask`) and acts only on its yes. In the core loop's trial (`policy`) every start asks. A skill is data and steps; only format 2 may add a script step, run under the skill's own grants ([skill-format.md](skill-format.md)).
- **Apps** ([apps.md](apps.md)): programs written with the SDK, from the Skills Store, each running as its own unprivileged unit with the grants the owner gave it.
- **Tasks** ([tasks.md](tasks.md)): the voice hands a long job to an agent (OpenClaw, Hermes or Claude Code) through lamp-tasks and the agent's gateway, and the lamp says the result when it's done.
- **The developer platform** ([develop.md](develop.md), [control.md](control.md), [cheat-sheet.md](cheat-sheet.md)):
  - lamp-control is the door: WebSocket over TLS on port 7731, paired with a code and a spoken pin. It's off until the owner turns developer access on in the app.
  - It gives grants per capability and leases, where the person always wins.
  - Clients: the Python and JavaScript SDKs, an MCP server and an agent skill. A virtual lamp (lamp-sim, with the real lamp-control and lamp-body) runs on a computer.

## How a change reaches the lamps

1. A builder's branch, then a PR with two READ-OKs from independent readers and the builder's own ROW on a lamp (or "no row needed").
2. The train bot merges named PRs onto `lamp-voice` in trains.
3. Each `lamp-voice` push builds, tests and signs an ARM64 release.
4. Fifth's gate on lamp-52e6 compares the candidate with stable on the core rows.
5. The first builder promotes a gated build to the stable feed, 07:00–21:00. A changed updater needs two rounds: stable's updater taking the candidate, and the candidate's updater taking a later build.
6. Lamps update over the air ([updates.md](updates.md)).

No step is waived ([joining.md](joining.md)).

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

## Keeping this document current

**This document describes what runs, so it changes with the code:**
- **A PR that adds, removes or renames a program, a product unit, a topic family or a direct call updates this document in the same PR.** A reader of that PR checks it.
- **The first builder re-reads it against the lamp** (the unit list, `lamp-bus topics`) at least once a week and after each promote that adds a part. The date at the top says when.
- [Topics on the bus](#topics-on-the-bus) is generated from `lamp-bus topics` and `lamp-bus info` on a lamp, never written by hand.


### Checked source inventory

The `lamp-msgs` architecture integration test requires each product unit filename
and crate directory below as an exact code span. Adding or renaming a part must
update this map in the same PR. ARM64 and clippy CI both run the check, including
when only this document changes. This inventory records source coverage, not
which optional services are active on a lamp.

Path units: `lamp-region.path`, `lampos-setup-done.path`.

Service units: `lamp-actions.service`, `lamp-addons.service`, `lamp-air-clock.service`, `lamp-air.service`, `lamp-app-net@.service`, `lamp-app@.service`, `lamp-apps-folders.service`, `lamp-apps-manage@.service`, `lamp-apps-start.service`, `lamp-body-port.service`, `lamp-body.service`, `lamp-cloud.service`, `lamp-control.service`, `lamp-controls.service`, `lamp-ears.service`, `lamp-expression.service`, `lamp-eyes-camera@.service`, `lamp-eyes.service`, `lamp-health.service`, `lamp-keeper-restart@.service`, `lamp-memory.service`, `lamp-mood.service`, `lamp-name.service`, `lamp-npu.service`, `lamp-peek.service`, `lamp-play.service`, `lamp-policy.service`, `lamp-records.service`, `lamp-region.service`, `lamp-schedule.service`, `lamp-seen.service`, `lamp-selftest.service`, `lamp-services.service`, `lamp-setup-change@.service`, `lamp-setup-keys@.service`, `lamp-setup-recover.service`, `lamp-setup-reset.service`, `lamp-setup-wifi-restore.service`, `lamp-setup-wifi@.service`, `lamp-setup.service`, `lamp-skills-manage@.service`, `lamp-skills.service`, `lamp-tasks.service`, `lamp-update-apply.service`, `lamp-update-back.service`, `lamp-update.service`, `lamp-voice.service`, `lamp-waking.service`.

Slice units: `lampos-parts.slice`, `lampos-voice.slice`, `lampos.slice`.

Socket units: `lamp-apps-manage.socket`, `lamp-eyes-camera.socket`, `lamp-keeper-restart.socket`, `lamp-setup-change.socket`, `lamp-setup-keys.socket`, `lamp-setup-wifi.socket`, `lamp-skills-manage.socket`.

Target units: `lampos.target`.

Timer units: `lamp-records.timer`, `lamp-selftest.timer`, `lamp-update-back.timer`.

Crate directories: `crates/actions`, `crates/addons`, `crates/agent-gateway`, `crates/air`, `crates/apps`, `crates/audio`, `crates/body`, `crates/bus`, `crates/camera`, `crates/checked-replace`, `crates/cloud`, `crates/control`, `crates/controls`, `crates/ears`, `crates/environment`, `crates/expression`, `crates/eyes`, `crates/gemini`, `crates/health`, `crates/ipc`, `crates/keeper`, `crates/lean`, `crates/local-time`, `crates/memory`, `crates/memory-bench`, `crates/memory-tiers`, `crates/mood`, `crates/msgs`, `crates/name`, `crates/near-call`, `crates/npu`, `crates/observer`, `crates/peek`, `crates/phonon`, `crates/play`, `crates/policy`, `crates/records`, `crates/ring`, `crates/same-voice`, `crates/schedule`, `crates/seen`, `crates/selftest`, `crates/services`, `crates/settings`, `crates/setup`, `crates/sim`, `crates/skills`, `crates/sound-fixtures`, `crates/station`, `crates/surround`, `crates/tasks`, `crates/turn-end`, `crates/turn-end-wire`, `crates/turn-owner`, `crates/update`, `crates/voice`, `crates/voice-eval`, `crates/voice-processes`.

## Topics on the bus

From lamp-dbda (17042 plus the core loop's A/B overrides) on 1 Dec 2026 at 07:30, by `lamp-bus topics` and `lamp-bus info`.
- "Published by" and "Read by" are the live publishers and subscribers at that moment, by their bus names.
- "—" means none was live. A topic can be declared by a reader before any writer, as with `goals/set`.
- `world/state` and `goals/*` are from the A/B overrides, not yet in the product.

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
| `lamp/health` | health | skills | kept value |
| `lamp/online` | health | — | kept value |
| `lamp/pause` | — | control | events |
| `lamp/selftest` | — | health | kept value |
| `lamp/shutdown_request` | — | hz | events |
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
| `mic2/audio` | voice | name | events |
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
| `voice/activity` | voice | expression | kept value |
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
