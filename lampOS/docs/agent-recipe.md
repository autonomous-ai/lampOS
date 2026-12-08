# An agent drives the lamp: five minutes

A model chooses what the lamp says, where it looks and what colour it glows.
The lamp is the body; `lamp-mcp` is the wire. This is the SDK that pairs with a code (`sdk/`), not the developer kit (`dev/`). Two ways in, pick one:

- **Your own program** (below, `sdk/examples/agent-mcp/agent.py`, one file, any
  OpenAI-compatible model: DeepSeek, Qwen, OpenAI, a local server).
- **OpenClaw** as the brain: [openclaw-quickstart.md](openclaw-quickstart.md) has the config and
  the checks; this page's steps 1, 2 and 4 are the same.

## What was tried, and what was not

| Leg | Tried | When |
|---|---|---|
| `agent.py --scripted` against `lamp fake --everything` (no model) | yes: light, look, say all answered | 2 Dec |
| `agent.py` with a **stub** model endpoint (`stub_model.py`) against the fake lamp | yes: the loop sends the tools, runs the calls, feeds back the answers, stops | 2 Dec |
| the same two (scripted, stub model) against the **virtual desktop lamp** (`lamp-sim`, built from `lamp-voice` `1ca15ca58c`, with lamp-skills): the lamp took the light, the look (asked -25°, the body went to -22° and said `clamped`) and the say | yes | 2 Dec |
| the same two (scripted, stub model) against `lamp fake --everything`, on today's `lamp-voice`; `sdk/mcp`'s 76 tests pass | yes: light, look, say all answered | 7 Dec |
| a **real model** (DeepSeek or Qwen) choosing the calls | not yet | |
| a real lamp | not yet | |

Each row is filled in with the date and what was seen as it is tried.

## 1. A lamp to drive

No lamp: `LAMPOS_HOME=$HOME/.lampos-try lamp fake --everything` (needs the SDK:
[develop.md](develop.md), section 1). A real lamp: the owner turns developer access on
in the app, then `lamp pair CODE --pin PIN --host lamp-xxxx.local --name agent`
(a plain word as the name: letters, digits, `_`, `-`).

## 2. Install

From a checkout of the `lamp-voice` branch (neither package is on PyPI yet), Python 3.10+:

```sh
python3 -m venv ~/lampos-venv && . ~/lampos-venv/bin/activate
pip install ./lampOS/sdk/python ./lampOS/sdk/mcp
```

## 3. See it work without a model

```sh
python lampOS/sdk/examples/agent-mcp/agent.py --home ~/.lampos-try --scripted
```

It starts `lamp-mcp`, lists its tools, and calls `lamp_light` (warm, 3 s),
`lamp_look` (a little left) and `lamp_say`. A lamp that is busy or has a person
talking answers "taken: the lamp says it once the person isn't talking": that is
not an error.

## 4. Give it a model

The key is your own. **Never put it on a command line, in a
file in the repository, or in a chat**: put it in an environment variable you
type at a hidden prompt, or in a file only you can read.

```sh
read -rs LAMP_AGENT_KEY && export LAMP_AGENT_KEY       # types nothing on screen
python lampOS/sdk/examples/agent-mcp/agent.py --home ~/.lampos-try \
  --url https://api.deepseek.com/v1 --model deepseek-chat \
  "Greet me warmly, then look toward the window."
```

`--key-file PATH` reads the key from a file that must be mode 0600. Qwen: use its
compatible-mode URL and model name (DashScope's `.../compatible-mode/v1`,
`qwen-plus`); a local server: its `http://127.0.0.1:PORT/v1`.

The model is offered **four tools only**: `lamp_say`, `lamp_look`, `lamp_light`, `lamp_state`. Everything
else `lamp-mcp` serves (skills, apps, notes, camera, the other 30) stays out of its reach,
so a confused model cannot push a skill or read the camera. Widen `ALLOWED` in `agent.py` when you mean to.

## 5. Three things to try

- "What does the lamp see and feel right now?" (`lamp_state`)
- "Light the lamp warm for five seconds, then say hello." (`lamp_light`, `lamp_say`)
- "Look a little to the left." (`lamp_look` with `yaw` in degrees, right and up positive; the body clamps to its reach)

## What to know

- **The person always wins.** A hand on the head, "stop", privacy or sleep takes the
  body back, and a call is refused with the reason. The system prompt in `agent.py` says
  not to retry in a loop; keep that line if you change it.
- **A lamp is a living thing, not a screen.** A few small acts. A model that lights, looks and
  speaks every second reads as a machine, and the lamp's own rate limits will refuse it.
- A wrong argument is answered with the right ones, so a model can fix its call; a `look` takes `at` (`face`, `name`, `ahead`) or `yaw`/`pitch`, not a word like "left".
- Wiring check with no key: `python stub_model.py 8099 &`, then `--url http://127.0.0.1:8099 --model stub`. It chooses nothing; it only proves the loop.
