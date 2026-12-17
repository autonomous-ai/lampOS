# Ask Grok's tests

**How they were made.** Not on a lamp, by hand: `ask` is the model's call
of the tool, as `[[call_tool]]` in `expect.toml`; `never-on-its-own`'s
`.jsonl` files are in `pai-bus record`'s shape (`voice/heard`,
`voice/state`), Look for things' recording with its words changed.

**Run** with `pai-skills test skills/ask-grok`.

| Case | What it holds |
|---|---|
| `ask` | `ask_grok`: the note that has the model call `service_read` (`grokbot`, `ask`, the person's words) |
| `never-on-its-own` | Talk of the news and X, no call: nothing |

The read itself (one call to xAI with its searches on, the key only to
`api.x.ai`, not linked, a refused key) is `pai-services`' and tested there
(`crates/services/src/serve.rs`). Whether news asks reach this skill and not
a task, and how soon "Let me check." and the answer come, is for a lamp
(kit-11312).
