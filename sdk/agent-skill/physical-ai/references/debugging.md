# Diagnose the connection

1. Compare `pai --version` with `python -m pai --version`. Use the same
   virtual environment for both terminals and the program.
2. Confirm the target. `pai --robot HOST:PORT doctor` overrides `ROBOT`,
   which overrides the CLI's saved selection. Python only uses an explicit
   host or `ROBOT`. A long-lived process needs a new connection after a change.
3. For a simulation, read the `robot` address from `pai sim status --json`. Avoid
   guessing 8765. For hardware, check the robot's label, network and Connect
   SDK setting with the owner. Use `pai robots` for requested discovery.
   `pai hello` can move a named robot. Diagnose with `pai doctor` first.
4. Compare `pai ls` and `pai ls --services` with the expected profile.
   Check the first missing message, advertised tool or refusal before
   changing timing. See [outcomes](outcomes.md).

## Agent tools

The plugin supplies instructions. To use the kit's separate stdio MCP
server, configure the client to start the installed `pai` executable with
argument `mcp` and pass `ROBOT` in its environment. Test the default
tool list with `pai mcp --try`. Leave `--allow-actions` and `--allow-private`
off unless the user specifically needs and authorizes those capabilities.
See the [CLI reference](https://github.com/autonomous-ai/physical-ai/blob/main/sdk/guide/cli.md).
