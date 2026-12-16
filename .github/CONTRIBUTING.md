# Contributing to PhysicalAI

| What you want to do | What you write | Where to start |
| --- | --- | --- |
| Teach a skill | A `skill.toml`, a `SKILL.md` and test cases under `skills/` | [Head pat](../skills/head-pat/) |
| Add a robot | A `robot.toml` for the OS and a `ROBOT.md` for the agent | [Template](../robots/_template/) · [Porting guide](../os/docs/porting.md) |
| Add an agent | A task adapter, its installer and recorded-output tests | [Agents](../agents/README.md) · [Task engine](../os/crates/tasks/src/engine.rs) |
| Extend the developer kit | A command or library change with a runnable example | [Kit](../sdk/README.md) |
| Change the OS | A Rust change and a test in the affected crate | [OS](../os/README.md) · [Bus](../os/docs/bus.md) |
| Check every robot | A shared assertion about the profiles | [Compliance tests](../os/crates/selftest/tests/robots.rs) |

Run the profile checks from the repository root.

```sh
(cd os && cargo test --locked -p pai-selftest --test robots --bin pai-selftest)
```

## Open a pull request

Target `main`. Describe what changes for the user, what you tested and what
still needs hardware. A reviewer reads the diff and records `READ-OK` for
that commit. Ask for another read after pushing changes. Maintainers merge
reviewed changes once checks pass, sometimes together in a train.

[Report security issues privately](SECURITY.md).
