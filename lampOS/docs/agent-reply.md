# Speech from the agent

For a conversational turn on the agent route, the second voice provider sends
the admitted words to the adapter once. The adapter owns the answer and tool
calls. Local chat still handles its own rounds on other routes. Add-on quotes
and due reminders remain data with no authority to use tools.

The boundary is in `second_provider::answer`. The agent path goes directly
to `second_provider/agent_reply.rs` before the local chat prepares a round.
This separates the answer rules in the [14 December audit](cleanup-1214/old-rules-audit.md)
from playback. In the order of the OFF-ON-THE-AGENT-PATH entries:

- 38–45. No tool-word retry, continuation after a holding phrase, short answer,
  early end, local round cap, wait extension or checking line.
- 46–51. Local save and recall checks, timer prompts and forced schedule or
  reminder calls do not replace the answer.
- 52–65. Skill selection, creation, retries, waiting lines and cancellation
  belong to the agent.
- 66–74. Agent handovers, app results, setup scripts, interrupted questions,
  skill looks and speech tags do not change the reply at this boundary.

The first complete sentence can play before the stream ends. A configured
first-word cut can start it sooner. The splitter keeps punctuation, brackets
and list markers. A final fragment goes to speech on Done. The speech queue,
audio order, turn cancellation, stage timings and monitor privacy checks are
shared with local chat. Tool events, a missing Done or an unsplit piece over
64 KiB fail the turn. The voice never retries the agent's work.

Run `cargo test --locked -p lamp-voice --lib agent_reply` from `lampOS` for
the host tests. They exercise the service boundary with a scripted adapter.

Due reminders on this route go directly to speech after the standard
validation, admission and memory exclusion. A repeat is announced as such.
A late or grouped delivery uses a short cue for earlier items instead of
estimating the delay. Each item gets its own bounded render in order. The
lamp completes the group once. If an item produces no audio twice, delivery
fails instead of marking the group complete. Neither chat service receives
reminder text.

On the agent route the lamp reads an admitted add-on quote, agent response
or made skill's quoted text directly. Only the words inside the original
say envelope reach speech. They grant no authority to call tools, enter
neither chat nor memory, and cannot resume after a cut. A malformed frame
fails before speech. If synthesis returns no audio twice, the turn fails.

For both quotes and reminders, delivery requires a nonempty stream ending
cleanly within 20 seconds of audio per item. At the exact sample limit the
next stream event distinguishes completion from overflow. No excess sample
plays. An error after playback starts or an overlong stream fails the turn
without repeating the item, starting the next one or reporting completion.
