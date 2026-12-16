# Connect an agent to a robot

Run the [kit MCP server](../../sdk/mcp/README.md) where the agent runs. For a local simulator start `pai sim` first. Point the MCP client at `lamp-mcp --robot 127.0.0.1:8765`. Ask it to read the robot’s state before enabling actions.

The old paired demo depended on the retired server. The kit reports missing operations explicitly. See the [OpenClaw walkthrough](openclaw-quickstart.md) for a working configuration.
