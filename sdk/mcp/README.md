# Lamp tools for MCP agents

Run `pai-mcp` on the computer that hosts your agent. It opens one connection to the robot’s [developer bridge](../reference/services.md) using [physical-ai-sdk](../python/README.md). It lists 37 `robot_*` tools. The previous command, tool names and resource URLs remain available for one release. The kit’s separate `pai mcp` command exposes the general topic and service catalog.

## Connect

Use Python 3.10 or newer in a fresh environment. From this directory in a checkout run

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install ../python .
pai doctor --robot lamp-xxxx.local
pai-mcp --robot lamp-xxxx.local
```

Replace the host with the name or address of your robot. The bridge starts automatically after setup. Use a trusted network because anyone on it can control the robot. The server speaks MCP over standard input and output and waits for a client. You can also set `ROBOT` to the host or host:port. Restart the server to reconnect after a disconnect. Use a separate environment for the internal paired simulator, which installs the same command name.

On Intel Macs, pip may build `cryptography` from source and download a Rust toolchain.
To prefer compatible binary wheels, use `python -m pip install --prefer-binary ../python .` in the fresh environment.

### Test without a configured MCP host

In one terminal, activate the environment and run `pai sim`. In a second terminal,
activate the same environment and run `pai sim status --json`. Set `ROBOT` to the simulator’s
`robot` value, for example `export ROBOT=127.0.0.1:51234` with your actual port.
The following client starts its own read-only server over stdio. It lists the tools,
reads light and air from the simulator, then closes the server.

```sh
python - <<'PYTHON'
import asyncio
import os
from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client

async def check():
    server = StdioServerParameters(command="pai-mcp", args=["--robot", os.environ["ROBOT"]])
    async with stdio_client(server) as (reader, writer):
        async with ClientSession(reader, writer) as session:
            await session.initialize()
            tools = (await session.list_tools()).tools
            print(len(tools), "tools")
            result = await session.call_tool("robot_state", {"which": ["light", "air"]})
            if result.isError:
                raise SystemExit(str(result.content))
            print(result.content[0].text)

asyncio.run(check())
PYTHON
```

Expect `37 tools` and a response with light and air readings.

### Configure your client

For a client with an `mcpServers` configuration, start with read-only access.

```json
{
  "mcpServers": {
    "lamp": {
      "command": "/absolute/path/to/.venv/bin/pai-mcp",
      "args": ["--robot", "lamp-xxxx.local"]
    }
  }
}
```

Ask the agent to call `robot_state` with `{"which":["light","air"]}`. A missing reading is null. A failed connection or rejected request is an error.

## Choose access

- `--allow-actions` allows light, motion, speech, volume changes and skill removal. A skill push also needs `--skill-root /absolute/path`. Use a dedicated directory containing only skill folders the agent may send. The kit uploads all eligible files in a selected folder.
- `--allow-private` allows a camera snapshot and private topics including speech and hand events. The robot’s camera and privacy controls still apply. No tool reads microphone audio, ambient transcripts or face identities.
- `--allow-jobs` requires both flags above. **It submits real work** to the robot’s agent. Admission can outlive the connection. A lost answer is no reason to retry automatically.

These switches limit this MCP server only. They do not enable the bridge or change the robot’s permissions.

## Tools and limits

Names below omit `robot_`. An unsupported call returns an MCP error containing **not available on the kit yet** and names the missing capability. The server never falls back to the internal control protocol.

|Tools|Behavior|
|---|---|
|`state`, `events`, `wait_for`|Read [topics](../reference/topics.md) in kit field names. State groups are presence, light, mood, lamp, air, device, volume and body. Events contain `ev`, `seq`, `topic` and `data`. Read after `since` or wait up to 120 seconds. The 200-event buffer starts with the first event request or subscription. Missing producer data stays unknown. Phrase matches and time-zone events need new producers.|
|`gesture`, `move`, `move_poses`|Wait for the body’s outcome. Move frames are five encoder offsets, converted to degrees for the kit. Poses use degrees.|
|`express`|Dispatch glad, lively or low using the shipped feelings skill’s moves and relative light. The reply reports dispatch. An off light stays off.|
|`play`|Play a recorded move from one of the last 16 skill packages with moves pushed in this session. The installed SHA-256 must still match. Specify `skill` when lookup is ambiguous. The bridge cannot fetch files from earlier sessions.|
|`light`, `ring`|Ask at skill priority for a named colour, pattern or 32 RGB pixels. A null `shown` means display was unconfirmed.|
|`stop`|Release this session’s light and report success. Speech and motion continue.|
|`say`, `sound`, `volume`|Exact or rephrased speech and the built-in hum use `voice/say`. The bridge waits for a terminal outcome even with `wait=false`. Change volume by level, step or mute.|
|`camera_snapshot`|One marked JPEG via `camera/jpeg`.|
|`skills`, `skill_push`, `skill_remove`|Manage kit skills only. Pass a direct child folder of the configured root.|
|`agent_task`|Submit via `think/slow` with speech disabled. Match progress and results by store and task ID. Only jobs submitted here appear in `task.progress` and `task.done`. Check the reported state and completion.|
|`look`, `joints`, `follow_hand`, `follow_stop`|Missing calibrated targets, owned poses and hand following.|
|`upload_sound`, `sounds`, `remove_sound`, `play_audio`|Missing private clip store and speaker input stream.|
|`notes_set`, `notes_get`, `notes_delete`, `notes_list`|Missing persistent per-computer notes.|
|`app_push`, `apps`, `app_remove`|Missing Store package management. Kit program deployment has different ownership.|
|`start_turn`, `end_turn`, `set_listening`|Missing caller-owned voice turns and mute.|

Read or subscribe to `robot://state/<group>`, `robot://events` and `robot://events/recent`. The latter keeps the latest 20. `robot://lease` reports the absence of caller-owned leases.

## Test

From this directory run `python -m pip install ../python '.[test]'` and `python -I -m pytest -q tests`. Tests use the kit’s loopback bridge, a separate stdio process and simulated hardware. They do not exercise a physical robot.
