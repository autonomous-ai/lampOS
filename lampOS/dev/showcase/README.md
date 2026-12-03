# The lamp, seven small programs

From a 15-line reflex to a program that lives on the lamp all day. Each folder has `main.py` and its card.

| Level | Program | What the lamp does |
|---|---|---|
| 1 · Simple · a reflex, about 15 lines | [Hello nod](hello-nod/README.md) | Back at your desk: a small nod and a warm glow. |
| 2 · Simple+ · a reflex with sound and light | [Clap twice for light](clap-light/README.md) | Two claps within an arm's length (or knocks on the desk beside it) switch the light, in your own colour. |
| 3 · Intermediate · `lamp.move` | [A little dance](little-dance/README.md) | Music plays: it sways in time, a few bars, then listens. |
| 4 · Intermediate · think fast | [See you](see-you/README.md) | You leave after a long sitting: it turns your way, one warm line. |
| 5 · Advanced · think slow with the lamp's agent (OpenClaw) | [Plan my evening](plan-evening/README.md) | Its agent plans your evening; you watch it think, then hear it. |
| 6 · Advanced · deploy: it runs on the lamp all day | [Focus buddy](focus-buddy/README.md) | A quiet pomodoro that lives on the lamp: stretch, break, pride. |
| Build in five minutes · works on `lm sim` | [Pocket quest](pocket-quest/README.md) | A tiny desk quest, a curious peek and a green glow; keep the quest in Mirror. |

[Set up](../README.md#1-set-up), then run any of them with `python main.py` in its folder. Ctrl-C ends each quietly.

Each program sends all its moves under one fixed name, its own: the body keeps at most 64 move names until it restarts, and drops a new name past that. A changed move under a known name simply replaces it.
