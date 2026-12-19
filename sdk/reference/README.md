# The lamp developer reference

- [topics.md](topics.md): every topic the lamp's sources name (163; a lamp lists about 130, `pai ls`, as what runs on it adds its own and some are off on a product lamp), grouped by body, senses, people and the room, voice, light, brain, privacy and system, each with its type, kind, rate, fields (type, unit, meaning), who publishes and who listens, and an example: what a lamp really sent for its machine topics, a made-up one that says so for every other (below).
- [services.md](services.md): every service of the bridge (24), its request and response, with an example each.

**Most programs need only these:**

| Topic or service | Use it to |
|---|---|
| [`body/joint_states`](topics.md#topic-body-joint_states) | Read where the joints are. |
| [`body/limits`](topics.md#topic-body-limits) | Check this lamp's movement bounds. |
| [`room/presence`](topics.md#topic-room-presence) | Know whether someone is nearby. |
| [`voice/heard`](topics.md#topic-voice-heard) | Read what the lamp heard. |
| [`voice/said`](topics.md#topic-voice-said) | Read what the lamp said. |
| [`camera/jpeg`](topics.md#topic-camera-jpeg) | Get a camera frame. |
| [`voice/say`](services.md#topic-voice-say) | Say a line and wait for its outcome. |
| [`body/mood`](services.md#topic-body-mood) | Ask for a gesture; watch [`body/gesture`](topics.md#topic-body-gesture) for its outcome. |
| [`actions/call`](services.md#topic-actions-call) | Change the light or volume, or call another built-in tool. |
| [`think/fast`](services.md#topic-think-fast) | Get a short model answer, with the lamp's persona by default. |
| [`think/slow`](services.md#topic-think-slow) | Hand a longer job to the agent and follow its events. |
| [`apps/deploy`](services.md#topic-apps-deploy) | Put a Python program on the lamp and run it. |

## How these pages are made

Both pages are made by `gen.py` from the lamp's own sources, read fresh each run: the declarations in `os/crates/msgs` (evaluated by a small Rust program built against `pai-msgs`), the message types and their doc comments, `os/docs/msgs.md`, the publisher and reader tables in `os/docs/bus.md`, and the bridge's `sdk/bridge/src/services.rs`. A source that changed shape stops the run with why. Each service's request, response and example are curated by hand in `gen.py`'s `SERVICES` table, and checked against the bridge's list of services, not read from a schema. The Python on both pages is the kit's library (`import pai`); the first program on each page was run as written against library 0.1.0 (first/kit-python `836d95399a`) and its fake bridge. **What is checked where.** `gen.py` reads every example on the topics page, real or made up, back as its own Rust type each time it makes the pages, and `gen.py --check` says whether a page is still what the sources say; CI doesn't run `gen.py`. CI runs `sdk/bridge/tests/reference_examples.rs`, made with the pages, with `cargo test -p lamp-bridge` from `os/`: the same read-back for every example but those of what stays on the lamp (`STAYS_HOME`: `robot/did` and its history, #7757, a person's body sounds, #7685, how a face seems, `humans/seems`, #1671, and what the person at the desk is doing as the eyes read it, `humans/doing_now`, #10529, which only `gen.py` checks), so a type the examples no longer fit fails CI, and a page left behind its sources does not. A few made-up values the types' own code checks (a colour's name, a light's level) are written in `gen.py` (`EXAMPLES_OF_TYPES`), and a doc's words the code no longer bears out are mended there (`MEANING_FIXES`), each checked to be needed still.

From the repository root, generate the reference pages.

```sh
python3.12 sdk/reference/gen.py
```

Check them (exit 1 if a page is not what the sources say now):

```sh
python3.12 sdk/reference/gen.py --check
```

Read new examples from a lamp, with its name in place of `lamp-xxxx`:

```sh
python3.12 sdk/reference/gen.py --capture --url ws://lamp-xxxx.local:8765
```

**The examples.** Only the lamp's machine topics (`body/joint_states`, `body/limits`, `light/`, `air/state`, `board/`) show what a lamp really sent, read on 2026-12-02 into `examples.json`. Every other topic's example is made up from its type and says so; a topic about people or presence (`room/`, `humans/`, `people/`, `faces/`, `voice/heard`, `voice/said`, `attention/`, `eyes/`) never has a real one, and `gen.py` refuses an `examples.json` that holds one. The capture is read-only, through the bridge: subscribe and unsubscribe only, never a publish or a service call, and the camera is never read; for the other topics it keeps only how many messages came. A kept string is one the lamp's own code has (an enum's value, a joint's name) under no key that holds words; anything else is `<redacted>`; lists are cut to 8 items.
