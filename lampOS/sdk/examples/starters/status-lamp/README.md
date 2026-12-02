# Status lamp: the ring shows what your agent is doing

The ring glows while an agent thinks, and the lamp turns to you with a steady light when the agent needs an answer. One small Python file (`status_lamp.py`) that watches a status file; whatever runs your agent writes one word to it.

| word | the lamp |
|---|---|
| `thinking` | a slow blue glow (`light`, `breathe`, level 2), renewed until the word changes |
| `needs-you` | one glance toward you (your face if the lamp sees it, else straight ahead), then a steady yellow light that holds until the word changes |
| `done` | a green light for 4 seconds, then the lamp's own light |
| `idle` (or no file) | the lamp's own light |

**Grants:** `light`. For the glance, `body` and `look`; without them the light still shows. No camera, microphone, speaker or `agent`.

## Run it

```sh
export LAMPOS_HOME=...            # a pairing: see ../README.md for the fake, the virtual and a real lamp
python status_lamp.py             # watches ./status
echo thinking  > status           # in another terminal, or from your agent
echo needs-you > status
echo done      > status
python status_lamp.py --demo      # one state after another, 3 s each, to see all four
python status_lamp.py --set done  # writes the file (the same as the echo)
```

A change shows within about a quarter of a second. Ctrl-C ends the program, and the lamp's own light comes back at once (it keeps no light of its own).

## Hook it to your agent

Anything that can run a shell command can drive it. With Claude Code, hooks in `.claude/settings.json` run it on their events (`UserPromptSubmit` → `thinking`, `Notification` → `needs-you`, `Stop` → `done`):

```json
{"hooks": {
  "UserPromptSubmit": [{"hooks": [{"type": "command", "command": "echo thinking > /tmp/agent-status"}]}],
  "Notification":     [{"hooks": [{"type": "command", "command": "echo needs-you > /tmp/agent-status"}]}],
  "Stop":             [{"hooks": [{"type": "command", "command": "echo done > /tmp/agent-status"}]}]
}}
```

and `python status_lamp.py --file /tmp/agent-status`. An OpenClaw or other agent does the same from its own hooks or from a small tool that writes the word. For an agent that drives the lamp itself through `lamp-mcp`, tell it in its prompt to call `light` while it works.

## Make it yours

`StatusLamp.apply` in `status_lamp.py` is the whole mapping from a word to the light: change the colours, add a word, or add a `say` when it needs you (`speak` grant). The glance is `StatusLamp._glance`. `python -m pytest .` (with `PYTHONPATH` at `sdk/python/src`) checks what each word asks of a fake lamp.

## What was tried

- **Fake lamp** (`lamp fake --everything`, 2 Dec): all four states, `--demo`, the four tests in `test_status_lamp.py`.
- **Virtual lamp** (the real lamp software, `lamp-sim run` built from `sim-2/mujoco-try` 80baeb4195, 2 Dec; no 3D room), paired with the real `lamp pair` command and the grants `light,body,look`: `--demo` made the lamp take, in order, a blue `breathe` light (level 2), a body lease, a `look` at the face (the lamp answered "no face in view", so the program looked straight ahead, which the body took), the lease let go and a steady yellow light, then a green light for 4000 ms. The lamp's own life came back when the lease went. This run found that a refused look arrives as a `done` of `dropped`, not as an error: the program now reads it and falls back (a test covers it).
- **Real lamp:** not run yet.
