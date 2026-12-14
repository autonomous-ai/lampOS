# Claude Code as the lamp’s mind · adapter 7.5

**Draft, experiment: stays out of every train; not released**

Handover #10528, experiment #10454. The agent receives the words the lamp heard,
a camera picture when the lamp looks, and the lamp’s state. Claude Code keeps its
own conversation, memory and tools. The adapter runs one headless process,
streams replies and exposes the lamp’s actions through MCP. The voice executes
each requested action and sends back the result for that turn.

## 1. Voice and startup

The experimental voice build (#10517) takes the adapter as its second chat
provider. With `LAMP_VOICE_LOOPBACK_SERVICES=on`, the setting
`LAMP_SECOND_DEEPSEEK_BASE_URL=http://127.0.0.1:<port>/v1` points the voice's
spoken chat at the adapter's loopback port (8765 below; any free port works).
The adapter names itself `lamp-mind` in its replies. The voice sends
`POST /v1/chat/completions` with streaming enabled. If the adapter refuses
the turn (503) or the agent has not started answering within four seconds,
the voice falls back to the lamp’s own mind. The voice owns this deadline.
This directory alone does not switch the voice.

Use a private working copy outside Git. Keep the same directory and Claude
configuration across restarts so the agent can resume via `run/claude.id` and
`run/claude/`. Keep logs, session data and generated function declarations local.
Use the published Claude Code installation and its own sign-in flow in the
test account. The handover used 2.1.346. Have two reviewers read each cut
before running it on a lamp.

From this directory, prepare a new working copy for a reviewed test window.

```sh
umask 077
mkdir -p "$HOME/mind"
work=$(mktemp -d "$HOME/mind/adapter.XXXXXX")
cp adapter.py instruction.txt read-world update-claude "$work/"
cd "$work"
export CLAUDE_CONFIG_DIR="$HOME/mind/claude-home"
./update-claude
"$HOME/.local/bin/claude" --version
printf '%s\n' '{"version":1,"engine":"claude"}' > engine.json
python3 -I -B adapter.py --port 8765 --engine-file engine.json \
  --claude-bin "$HOME/.local/bin/claude" --codex-bin none \
  --instruction instruction.txt --talk-model sonnet --world-reader ./read-world
```

- Python 3.11 or newer. The test lamp has 3.11.2, and every lamp run used it;
  the offline tests pass on 3.11 and 3.12.
- `-I` isolates Python imports and `-B` suppresses bytecode files.
- `--port` selects the loopback listener. `--engine-file` selects the mind per
  request. Optional `--engine-reader PATH` runs that program with the file path
  and reads its JSON output with a one-second timeout.
- `--claude-bin` points to the executable. `--codex-bin none` is the only
  accepted Codex setting in this cut.
- `--instruction` loads the selected text and appends the adapter’s body
  guidance. Always pass it here. The legacy default file is outside this draft.
- `--talk-model` selects the speaking model. Optional `--work-model MODEL`
  forces the subagent model.
- `--world-reader` runs the bus reader without arguments. It expects the
  trusted bus utility at `/var/tmp/lamp-bus-lv`, the bus at `/run/lampos-bus`
  and preconfigured noninteractive sudo. Omit it off-device. A read returned
  27 topics in about 0.1 s in the experiment (#10528 §2). The reader's `sudo`
  and the bus tool's place are scaffolding for the one test lamp: a product
  version reads the bus as a client under its own account (#10528 §6, step 7).
- Optional `--personal-state` includes familiarity, activity, presence details
  and eligible room notes. Optional `--full-access` enables the default tools
  including shell and bypasses approvals. A spoken request could change or
  delete files with the account’s privileges. Both options are off above.

The adapter caches function declarations from voice requests in `functions.json`
beside the script. It can learn them even on pass-through turns. For a first
start with tools ready, seed this file with reviewed declarations before launch.
The smoke example below provides a single simulated action.

Run `./update-claude` before each window. It calls `claude update`, logs versions
and elapsed time in `$HOME/mind/claude-update.log` and always exits zero so the
window can continue with the installed version. Check the binary separately.
The script needs GNU `timeout`. Its optional argument bounds the update (120 s),
`UPDATE_CLAUDE_PROBE` bounds each version check (10 s), and the outer timeout
adds five seconds to the sum. Record the version and recheck the instruction
when it changes (#10528 §3).

### Health and background results

Use the loopback origin without the `/v1` prefix. Keep responses private.

| Request | Meaning |
| --- | --- |
| `GET /health` | Check `engine` is `claude`, `ready.claude` is true and `session.claude` is present. |
| `GET /events` | Read up to four unheard results in order and the newest ID as `cursor`. |
| `POST /events/ack` | Send `{"id":"<oldest ID>"}` to acknowledge the oldest result. Check `acked`. |
| `POST /events/fence` | Send `{"through":"<cursor>"}` to discard through that ID. Check `fenced`. |

The outbox lives in memory. Successful HTTP delivery can clear covered results.
It cannot confirm that audio played.

## 2. Verification

From the source directory, run the offline suite with synthetic bus data,
fake child processes and loopback HTTP. It needs a writable directory.

```sh
python3 -I -B tests/test_v75.py
sh -n tests/test-update-claude.sh
# Optional on Linux with GNU timeout and setsid
sh tests/test-update-claude.sh ./update-claude
```

The smoke uses a real signed-in Claude Code instance and can incur charges.
Use a fresh private directory and test configuration, with no personal history.
It simulates function results, uses its own engine setting and leaves the voice
alone. From the source directory run

```sh
umask 077
work=$(mktemp -d)
cp adapter.py instruction.txt "$work/"
cat > "$work/functions.json" <<'JSON'
{"light":{"name":"light","description":"Set the lamp light colour","inputSchema":{"type":"object","properties":{"colour":{"type":"string"}},"required":["colour"]}}}
JSON
CLAUDE_CONFIG_DIR="$HOME/mind/claude-home" PYTHON=python3 \
  bash smoke/run-smoke.sh "$work" 18765 "$HOME/.local/bin/claude" \
  '--instruction instruction.txt --talk-model sonnet' ''
```

Look for zero exit codes on both starts. The client checks readiness, time
to HTTP headers, a light call, the outbox, session continuity and recall.
State questions need manual interpretation. The optional final argument
accepts `--image=PATH` for a synthetic red and blue JPEG, or `--web` for a live
lookup. The optional `--shell` probe requires shell access. Keep output local.
Header time differs from time to first streamed words and from time to audio.
The Long Sessions study (§1, Mac loopback, simulated functions) timed the
first nonblank streamed text from before request encoding.

## 3. Version history

**7.0** Kept a long-lived Claude Code session and resumed it after restart.<br>
Three loopback suites recovered all nine facts through conversation history.

**7.1** Added delivery notices and handled compaction during a turn.<br>
A forced compaction took 7.615 s and the voice fell back at four seconds.

**7.2** Kept accepted facts together and marked snapshots older than three seconds.<br>
Snapshots expired at 20 seconds and transient speech and touch cues were omitted.

**7.3** Scheduled a refresh 1.5 seconds after turn completion.<br>
A question arriving sooner could still use the previous snapshot.

**7.4** Required permission and both mute checks in the same read for observations.<br>
Lost observations retracted once and extra personal details required opt-in.

**7.5** Bound calls and results to their turn and checked freshness at line acquisition.<br>
Tracked delivery per HTTP segment so a late failure cannot overwrite a newer result.

The following list is reproduced from #10528 §4 as of 14 December 2026.

## 4. Known faults and limits, handed over as open work

1. **Getting the lamp's attention is the weak part, not the mind.** In the person's session the lamp took 15 calls and 12 follow-ups and held 50 lines as not the name. That is the wake goal's work on #10460, not this issue's, but every test of a mind depends on it.
2. **A follow-up in another voice is held** since build 20485. A played pair needs the call and the question in one voice.
3. **The lamp cannot speak a finished background result by itself;** the person hears it at the next turn. Draft #10503.
4. **A question that arrives while an interrupted lookup is ending can wait many seconds** (seen once at 17.6 s).
5. **The state the agent is told can lag a change by up to 20 seconds.** The lamp's own programs still enforce a mute at once.
6. **One more small request from the voice reaches the adapter on each turn** (two messages, no tools). What it is and whether it belongs with the agent is not yet checked.
7. **The test lamp gives the agent every tool with no approval step.** That is a decision for that one lamp. A level that is right for customers is not designed.
8. **The window keeps no timing record of its own;** today's first 25 minutes were lost when the lamp's journal rolled.
9. **Codex through the same adapter** answered plain questions in 1.9 to 2.5 s to first words but took longer than 4 s on every function request in an early trial, and was set aside.
