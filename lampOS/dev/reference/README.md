# The lamp developer reference

- [topics.md](topics.md): every topic (143), grouped by body, senses, people and the room, voice, light, brain, privacy and system, each with its type, kind, rate, fields (type, unit, meaning), who publishes and who listens, and an example: what a lamp really sent for its machine topics, a made-up one that says so for every other (below).
- [services.md](services.md): every service of the bridge (20), its request and response, with an example each.

Both pages are made by `gen.py` from the lamp's own sources, read fresh each run: the declarations in `crates/msgs` (evaluated by a small Rust program built against `lamp-msgs`), the message types and their doc comments, `docs/msgs.md`, the publisher and reader tables in `docs/bus.md`, and the bridge's `dev/bridge/src/services.rs`. A source that changed shape stops the run with why. Each service's request, response and example are curated by hand in `gen.py`'s `SERVICES` table, and checked against the bridge's list of services, not read from a schema. The Python on both pages is the kit's library (`import lamp`); the first program on each page was run as written against library 0.1.0 (first/kit-python `836d95399a`) and its fake bridge.

```sh
python3.12 dev/reference/gen.py            # write the pages
python3.12 dev/reference/gen.py --check    # exit 1 if a page is not what the sources say now
python3.12 dev/reference/gen.py --capture --url ws://<lamp>:8765   # read new examples from a lamp
```

**The examples.** Only the lamp's machine topics (`body/joint_states`, `body/limits`, `light/`, `air/state`, `board/`) show what a lamp really sent, read on 2026-12-02 into `examples.json`. Every other topic's example is made up from its type and says so; a topic about people or presence (`room/`, `humans/`, `people/`, `faces/`, `voice/heard`, `voice/said`, `attention/`, `eyes/`) never has a real one, and `gen.py` refuses an `examples.json` that holds one. The capture is read-only, through the bridge: subscribe and unsubscribe only, never a publish or a service call, and the camera is never read; for the other topics it keeps only how many messages came. A kept string is one the lamp's own code has (an enum's value, a joint's name) under no key that holds words; anything else is `<redacted>`; lists are cut to 8 items.
