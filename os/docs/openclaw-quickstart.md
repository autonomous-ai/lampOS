# OpenClaw drives the lamp: a quick start

The brain is OpenClaw; the lamp is its body. OpenClaw runs on your computer
(or wherever you run it), reaches the lamp through **lamp-mcp** (35 tools on a pairing with every grant, fewer with fewer: light,
say, gesture, look, move, notes, camera, skills...), and may also load the
**Physical AI agent skill** so it can write lamp programs. The lamp does not
call OpenClaw in this path: OpenClaw acts, the lamp answers.

Checked (30 Nov 2026, OpenClaw 2026.11.2 on Linux, a stub model on 127.0.0.1, the virtual lamp):
OpenClaw starts lamp-mcp from the entry below, `openclaw mcp probe` lists its **35 tools** (the pairing's grants decide: the camera, skills and apps tools are offered only with their grants), and a model turn
that calls `lamp__lamp_say` reaches the lamp ("taken: the lamp says it once the person isn't talking"). Not checked:
a real model choosing the tools, and a real lamp. Tool names in OpenClaw carry the server's name: `lamp__lamp_say`, `lamp__lamp_light`...

## 0. OpenClaw itself

```sh
node --version        # OpenClaw 2026.11.2 needs Node 24.16+ (or 26.1+): Node 24.13 stops the install with "upgrade Node"
npm i -g openclaw@2026.11.2
```

The model key (the provider you give OpenClaw) is yours or the hackathon's; this page does not need one to check the wiring.

## 1. A lamp to drive (pick one)

- **No lamp:** `lamp fake --everything` (needs the SDK, [develop.md](develop.md) section 1). Give it its own folder:
  `LAMPOS_HOME=$HOME/.lampos-try lamp fake --everything`.
- **The virtual desktop lamp:** [simulator-lamp.md](simulator-lamp.md). Build **with lamp-skills** or skill push is refused:
  `cargo build -p pai-sim -p pai-body -p pai-control -p pai-skills`.
- **A real lamp:** the owner turns developer access on in the app and gives you a
  code: `lamp pair CODE --pin PIN --host lamp-xxxx.local --name openclaw` ([develop.md](develop.md), "Pairing").
  **Pair as `openclaw`**: the lamp writes a computer's name in its journal and the app only when it is a plain word (letters, digits, `_` and `-`, 32 at most); anything else, such as "My OpenClaw", shows as "a name the door doesn't write" and only the id is left.

## 2. Install lamp-mcp where OpenClaw runs

```sh
git clone --branch main https://github.com/autonomous-ai/physical-ai.git && cd physical-ai
python3 -m venv ~/lampos-venv && . ~/lampos-venv/bin/activate     # Python 3.10+
pip install ./os/sdk/python ./os/sdk/mcp
lamp-mcp --help
```

## 3. Tell OpenClaw about it

Add this to `openclaw.json` (OpenClaw's config folder, `~/.openclaw` by default) and restart OpenClaw's gateway.
Use **absolute paths**: the gateway starts servers with a short PATH and without your shell's environment,
so `--home` is how lamp-mcp finds the pairing (the folder `lamp pair` / `lamp fake` printed or used).

```json
{
  "mcp": {
    "servers": {
      "lamp": {
        "command": "/home/you/lampos-venv/bin/lamp-mcp",
        "args": ["--home", "/home/you/.lampos-try"]
      }
    }
  }
}
```

Check it: `openclaw mcp probe` prints `lamp: 35 tools, resources, prompts`. **Tool Search:** by default OpenClaw keeps MCP
tools behind its `tool_search` / `tool_describe` tools, so a model first finds `lamp__lamp_say` and then calls it. If your model
struggles with that, list them directly with `"tools": { "toolSearch": { "enabled": false } }` (that is the setting the check above used).
`openclaw mcp probe` also says "tools have no safety annotations; calls require approval in prompting session postures":
in an interactive session OpenClaw may ask before each lamp call; `openclaw mcp configure` sets the operator controls.

`"Connection closed"` from OpenClaw means lamp-mcp could not start: run the same command in a terminal; an unpaired
start says so in one line (`not_paired ... looked in <folder>`).

## 4. First things to ask

- "What does the lamp see and feel right now?" (`lamp_state`: presence, light, mood, air, body, volume)
- "Light the lamp warm for five seconds, then say hello." (`lamp_light`, `lamp_say`)
- "Nod, then look a little to the left." (`lamp_gesture`, `lamp_look`; the body clamps to its reach)
- "Wait until someone arrives, then greet them." (`lamp_wait_for`, `lamp_events`)
- A wrong argument name is answered with the right ones ("lamp_light takes no for_s; it takes colour, for_ms, ..."), so the agent fixes itself.

## 5. Let OpenClaw write lamp programs too (optional)

Copy `sdk/agent-skill/physical-ai/` into OpenClaw's skills folder
(`<config folder>/workspace/skills/`). This optional
[agent skill](https://github.com/autonomous-ai/physical-ai/tree/main/sdk/agent-skill)
teaches the separate developer kit (`import pai`, `ROBOT`, `pai sim`).
It does not configure the MCP connection above. Loading it into OpenClaw is untested.

## What to know

- **The person always wins:** a hand on the head, "stop", privacy or sleep takes the body back; a refused or lost lease says why. Do not loop on a refusal.
- **Ask for a feeling when something happened, not every few seconds**: a lamp that twitches reads as a machine.
- Camera, microphone and speaker need grants the owner gives; on the virtual lamp start it with `--camera` / `--microphone`.
- **The other way (lamp asks OpenClaw for a task) is not in this path.** The lamp's own voice hands spoken tasks to its OpenClaw on the lamp; an SDK or MCP client cannot send one. See what is planned with the lead.
- Cheat sheet for the Python/JS calls: PR [#9101](https://github.com/autonomous-ai/physical-ai/pull/9101) (a file link follows when it lands).

## Demo script: OpenClaw and the virtual lamp, start to end

Every command below was run on 30 Nov 2026 (Linux, OpenClaw 2026.11.2) except the last step's real model, which needs your provider key.
Folders live under `~/.lampsim`, not `/tmp` (lamp-body refuses a lock folder under a world-writable parent).

**1. Build the virtual lamp (once, minutes; cold about 25 on 4 jobs).** From `os/` of a `main` checkout:
`cargo build -p pai-sim -p pai-body -p pai-control -p pai-skills`. `lamp-skills` matters: without it a skill push is refused "not on this lamp".

**2. Start the lamp.** `mkdir -m 700 -p ~/.lampsim && target/debug/lamp-sim run ~/.lampsim/demo --bin-dir target/debug --listen 127.0.0.1:7741 &`.
Wait a few seconds for "lamp-control: ..." lines. For the 3D lamp on screen run `node sdk/js/examples/twin/virtual-lamp.js --lamp-sim target/debug/lamp-sim` instead (it needs the rigged CAD: `git lfs pull`, or `--glb`).

**3. Pair this computer with it** (the code is one-time and stays out of your shell history and screen):

```sh
export LAMPOS_HOME=$HOME/.lampsim/demo-sdk && mkdir -m 700 -p "$LAMPOS_HOME"
python3 - <<'PY'
import json, os, subprocess
out = subprocess.run(["target/debug/lamp-sim", "code", os.path.expanduser("~/.lampsim/demo"), "--bin-dir", "target/debug"], capture_output=True, text=True).stdout
g = json.loads(out.strip().splitlines()[-1])
print(subprocess.run(["lamp", "pair", g["code"], "--pin", g["pin"], "--host", "127.0.0.1", "--port", "7741", "--name", "openclaw"], capture_output=True, text=True).stdout.replace(g["code"], "<code>"))
PY
lamp hello        # lists the grants; try `lamp-mcp --help` too
```

**4. Connect OpenClaw.** Add the `mcp.servers.lamp` entry of step 3 above with `--home $HOME/.lampsim/demo-sdk` and absolute paths, then
`openclaw mcp probe`. Expect `lamp: 35 tools` with the default grants, fewer with fewer.

**5. Give OpenClaw a model.** Your provider's key in OpenClaw's own setup (`openclaw configure`), or for a wiring test only, any local OpenAI-compatible
endpoint as a `models.providers` entry. Without a model OpenClaw can list the tools but cannot choose one.

**6. Ask.** `openclaw agent --local --agent main -m "Light the lamp warm for five seconds, nod, then say hello."`
The lamp's light, body and voice answer on the virtual lamp (the twin moves if it is open). Then try "what does the lamp feel and see right now?",
"look a little to the left, then back" and "wait until someone arrives and greet them" (to make someone arrive:
`target/debug/lamp-sim people 1 ~/.lampsim/demo`; an arrival counts about 3 s after the last face, a leave after 5 s of nobody: `... people 0 ...`).

**7. Stop.** `lamp-sim` ends with its parent shell or `kill` its pid; delete `~/.lampsim/demo*`. Nothing was installed system-wide.
