# The lamp, six small programs

From a 15-line reflex to a program that lives on the lamp all day. Each folder has `main.py` and its card.

| Level | Program | What the lamp does |
|---|---|---|
| 1 · Simple · a reflex, about 15 lines | [Hello nod](hello-nod/README.md) | Back at your desk: a small nod and a warm glow. |
| 2 · Simple+ · a reflex with sound and light | [Clap twice for light](clap-light/README.md) | Two loud claps close by (or knocks on the desk beside it) switch the light between two warm looks. |
| 3 · Intermediate · `lamp.move` | [A little dance](little-dance/README.md) | Music plays: it sways in time, a few bars, then listens. |
| 4 · Intermediate · think fast | [See you](see-you/README.md) | You leave after a long sitting: it turns your way, one warm line. |
| 5 · Advanced · think slow with the lamp's agent (OpenClaw) | [Plan my evening](plan-evening/README.md) | Its agent plans your evening; you watch it think, then hear it. |
| 6 · Advanced · deploy: it runs on the lamp all day | [Focus buddy](focus-buddy/README.md) | A quiet pomodoro that lives on the lamp: stretch, break, pride. |

[Set up](../../../docs/ros-app.md#from-the-first-line-to-the-store) (pair once, with the `bus` grant), then run any of them with `python main.py` in its folder. Ctrl-C ends each quietly.

Each program sends all its moves under one fixed name, its own: the body keeps at most 64 move names until it restarts, and drops a new name past that. A changed move under a known name simply replaces it.

## What is changed from the kit's six programs (ours vs the kit's)

The programs are the kit's, run over our door (`import lamp` became `import lampos.ros as lamp`, and you pair first: `lamp pair`, grants with `bus`). Beyond that, only what our door's rules ([docs/ros-door.md](../../../docs/ros-door.md)) need:

- **focus-buddy:** its topics are `demo/focus/state` and `demo/focus/start` (the kit's: `focus/state`, `focus/start`). A program publishes only under `app/<id>/` or `demo/`. Its docstring and card say `lamp pub` / `lamp echo` and an installed app, not `lm deploy` / `lm apps` / `lm logs` (no `deploy` on our door).
- **clap-light:** it toggles a dim and a bright warm look of its own with `lamp.light(...)` (a temporary claim as a skill's), where the kit's set your saved light by publishing `light/command`. That topic is an actuator, not publishable here: a kit program that sets the saved light cannot here, it asks a temporary light. Its test counts the claims it asks (level 1, then 5), not the saved light. Its card says `lamp pub` for the claps example.
- **Topics our door does not give** (`room/activity`, `voice/state`): focus-buddy takes `room/presence` and `lamp/state`; little-dance takes `lamp/state` for talk. The room's sound (`ears/level`, `ears/classes`, `ears/sudden`) needs the `sound` grant and goes quiet while the lamp is private; without it, little-dance says it cannot hear music and ends, and clap-light hears nothing.
- **hello-nod, see-you, plan-evening:** nothing changed in the code beyond the import. `lamp.light()` asks on `light/request`, the one topic outside `app/`/`demo/` our door takes a publish on (it turns it into its light service call: the door's command topic); the fake door does the same.
- **Their tests:** run through the fake door (`FakeLamp(ros=True)`: pairing, then the kit's fake lamp behind it), each program in a subprocess with `LAMPOS_HOME` set and no `LAMP`; the namespace rule is on, as on a real door.
