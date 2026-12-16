# Teach a coding agent to program a robot

The [physical-ai skill](physical-ai/SKILL.md) helps an agent write Python for the
Physical AI kit, inspect the robot's bridge and try its code on a virtual lamp.
It runs on your development computer. Installing the skill grants no robot access.

From the repository root, point the agent at `sdk/agent-skill/physical-ai/SKILL.md`
or copy the whole `physical-ai` folder, including its scripts and references,
to the agent's skills directory. For Claude Code you can install the plugin instead.

```sh
claude plugin marketplace add ./sdk/agent-skill
claude plugin install physical-ai@physical-ai
```

## Try it locally

Use Python 3.10 or newer. In a checkout containing the kit, run these commands
from the repository root. The first installation needs access to package dependencies.

```sh
python3 -m venv .venv
. .venv/bin/activate
python -m pip install ./sdk/python
python sdk/agent-skill/physical-ai/scripts/try_sim.py
```

Expect a presence reading, a completed nod, a spoken outcome and a cyan
light reading. All four are simulated. The runner uses a fresh loopback port
and stops only the process it starts. No robot, pairing, API key or microphone is needed.

Try asking your agent “Use the physical-ai skill to make the lamp nod once when
I come back to my desk. Test an absence and return on the simulator.”

Run the [skill checks](../python/tests/test_agent_skill.py) with the same interpreter.
The kit CI also runs them against the installed wheel.

```sh
python sdk/python/tests/test_agent_skill.py
```
