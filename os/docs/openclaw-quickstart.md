# OpenClaw with a virtual lamp

Use Python 3.10 or later on the computer running OpenClaw. From the repository root, install the kit and server together.

```sh
python3 -m venv ~/lampos-venv
. ~/lampos-venv/bin/activate
python -m pip install ./sdk/python ./sdk/mcp
pai sim
```

Leave the simulator running. In OpenClaw’s configuration, replace the example executable path with the absolute path to your environment.

```json
{
  "mcp": {
    "servers": {
      "lamp": {
        "command": "/home/you/lampos-venv/bin/lamp-mcp",
        "args": ["--robot", "127.0.0.1:8765"]
      }
    }
  }
}
```

Run `openclaw mcp probe` and check that the lamp server starts. Ask OpenClaw to read the lamp state. To test the ring, append `"--allow-actions"` to the argument list, reload the gateway and ask for a short green light. This also permits motion, speech, volume changes and skill removal. Leave it off for read-only sessions.

The bridge uses the address above without pairing. A paired lamp on port 7731 is a different protocol. See [lamp-mcp](../../sdk/mcp/README.md) for the access flags and tool limits.

## 5. Let OpenClaw write lamp programs too (optional)

Copy `sdk/agent-skill/physical-ai/` into OpenClaw's skills folder
(`<config folder>/workspace/skills/`). This optional
[agent skill](https://github.com/autonomous-ai/physical-ai/tree/main/sdk/agent-skill)
teaches the separate developer kit (`import pai`, `ROBOT`, `pai sim`).
It does not configure the MCP connection above. Loading it into OpenClaw is untested.
