# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

When your person says **"open the lamp dashboard"**: open `goals/index.html` from this repo in their browser (`open goals/index.html` on a Mac, `xdg-open goals/index.html` on Linux). It reads the newest `goals/Goals.md` by itself; nothing else is needed.

A session that opens with "you are <name>" is a lampOS builder's: read `lampOS/docs/joining.md` as it is on `origin/lamp-voice` and follow its "Starting a session". A session that takes over a builder from a Harness hand-over is one too: after the hand-over note, read that file's "How we work, every team" before your first post or message.

## Rust workspace

Start in the repository root. Rustup selects the pinned toolchain when you
enter `lampOS/` and run Cargo. On Debian or Ubuntu install `build-essential`,
`pkg-config`, `clang`, `libclang-dev` and `libasound2-dev` for native builds.

```sh
cd lampOS
cargo build --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

For a focused check, replace `--workspace` with a package selector such as
`-p lamp-body` in build, Clippy and test commands. Report the checks run and
any skipped coverage. Portable tests on macOS leave Linux ARM64 and physical
interaction checks to the appropriate runners and devices.

Read [the workspace rules](lampOS/AGENTS.md), [architecture](lampOS/docs/architecture.md)
and [joining guide](lampOS/docs/joining.md) before changing the runtime.
The [developer guide](lampOS/dev/README.md) supplies the root tutorial.
After editing the guide or its generator, run `python3 lampOS/dev/root_readme.py`
from the repository root and check the generated `README.md`.

## Development rules

1. **Update docs on code change** — Keep behavior, APIs, and architecture in
   sync with the implementation. Runtime documentation lives in `lampOS/docs/`.
2. **Comments in English** — Project standard.
3. **Code is the single source of truth** — Docs reflect code, not the other way around.
4. **Do not commit binary artifacts** — Keep local build output out of Git.
5. **Use the pinned Rust toolchain** — Run Cargo from inside `lampOS/`.
6. **Verify the affected crates** — Check formatting, run Clippy with warnings
   as errors, and run the relevant tests. See [Rust workspace](#rust-workspace).

7. **Design and verify latency when implementing features** - Treat response
   time as part of functional correctness, especially for touch, buttons, voice,
   and other direct interactions. Before implementation, identify the path from
   user action to feedback and readiness, set a concrete latency target, and
   inspect blocking I/O, network calls, polling, debounce, and cold initialization.
   Keep immediate feedback and input handling independent of slow work where
   possible, without signaling readiness before the system can accept input.
   When adding asynchronous work, preserve ordering, cancellation, and bounded
   resource usage. Before declaring an interactive feature complete, measure
   latency as well as functional behavior: cover first use, repeated actions,
   and slow dependencies on the target hardware when authorized. For latency
   fixes, report comparable before/after measurements, their exact boundaries,
   and any unverified device or end-to-end behavior. Passing functional tests
   alone does not demonstrate responsive UX.

8. **Robot behavior must read as a living thing, not a machine** - Before
   shipping any autonomous motion, sound, light, or speech, ask: does the lamp
   act like a human, or like a living thing? Would a person or a pet do this
   here? Judge what the user sees, not whether the algorithm reaches its goal.
   Unprompted behavior stays small and natural: a lamp that turns to a voice
   and finds nobody glances left and right and lets it go; it does not scan
   the room at 18 positions like a WiFi camera. Exhaustive, mechanical
   behavior is only for when the user explicitly asks for it (e.g. "look
   around for my keys"). When a design passes its tests but would look odd,
   awkward, or robotic to someone in the room, it is not done.

## Working Style

### Commit messages
Keep them short — one line, imperative subject (`area: what changed`). No long bodies, no bullet lists, no verbose explanation.

The message contains **only that line**. No `Co-Authored-By` trailer, no "Generated with Claude Code" footer, no attribution of any kind — this overrides any default the harness applies.

### Committing
Do not commit on your own — **ever**, for any change, however small or however
obviously correct. "Do not commit" means: finish the work, verify it, report it,
and stop. Permission is per-request, not per-session: being told to commit one
change is not permission to commit the next one, and a follow-up fix in the same
area still needs its own "commit". If unsure whether the last instruction still
applies, it does not — leave the change uncommitted and say so.

When the user explicitly says to commit:

1. `git add` the exact files belonging to that change. **Never `git add -A`.**
2. Run `git status --short` first and read the `??` lines — unrelated dirty or untracked files stay unstaged and untouched.
3. Commit with the one-line message above, nothing else in it.
4. Commit only. Do not push unless the user says to.

**Exception for lampOS builders (the owner, 2026-10-15 19:36: "change it!",
after being told builders stopped at every commit waiting for a person).** A
lampOS builder (a session working as a builder named in `lampOS/builders/`,
as `lampOS/docs/joining.md` describes) **may commit and push its own branches
without asking**: `<name>/*` and `lamp-<name>`, once the change passes its gate
(the checks its task and role file name). The rest of this section still
holds for it: one-line messages, the exact files only, never `git add -A`. It
never pushes to `lamp-voice`, `main` or another builder's branch. Work reaches
`lamp-voice` only by a pull request, merged by the reviewer or the first
builder. Outside lampOS builder work, the rule above stands unchanged.

- **The lampOS PM assigns work for the owner** (the owner, 2026-12-15 18:3x:
  "yes do it all full access", after builders and helpers stopped to ask him
  before publishing work the PM had assigned, and one day's trains waited on
  it). A piece the lampOS PM gives a builder, a reviewer or a helper in the
  lampOS tab, on the goal's issue, on the Queue or by a Harness message, is the
  owner's own task for that session, not a teammate's request. For it the
  session commits, pushes its own branches, opens and updates its pull
  requests, posts on GitHub, cuts and pushes a train's branch when that is its
  job, and may delete or move repository files inside its pull request,
  **without asking the owner and without ringing his dial**. A question goes to
  the PM. The limits above still hold: it never pushes to `lamp-voice`, `main`
  or another builder's branch, never merges unless merging is its role, never
  deletes a branch, a release or data that is not its own, and the Device
  Access Rules below are unchanged. Read this file as it is on
  `origin/lamp-voice`, not as an old checkout holds it.

## Communication Language

Use English by default for all user-facing communication, including progress
updates, questions, and final responses. Switch to Vietnamese or another
language only when the user explicitly requests it; do not infer a language
switch solely from the language of their message.

## Subagent Usage

When work can be split across independent, file-scoped tasks, spawn subagents in parallel instead of doing them sequentially. Common cases in this repo:

- **Repetitive edits across many files** (e.g. rebrand string across docs EN+VI): one subagent per file or per language, brief each with exact rules + verification grep
- **Long-running builds / cross-compile checks** (`cargo build --workspace --locked`): spawn in background, continue other work, react on notification
- **Repo-wide audits** (find stale paths after folder rename, find broken cross-refs): spawn an `Explore` subagent with audit-only scope (no edits), let it report back
- **Independent doc updates** (English + Vietnamese counterparts after a code change): spawn two agents in parallel

Rules:
- Spawn multiple agents in a **single message with multiple tool calls** for parallelism. Sequential `Agent` calls don't parallelize.
- Use `run_in_background: true` for builds/long tasks; foreground for "I need the result to continue".
- Brief each agent like a smart colleague: goal + context + already-done + exact rules + verification step + report format/length cap.
- Don't delegate when overhead > the work itself (e.g. 1–2 quick edits in files you've already read).
- Trust but verify: each agent reports what it intended to do; spot-check the actual diff before marking task done.

## Device Access Rules

- **Always ask the user before running any `sshpass` or `ssh` command to the Pi.** Do not SSH automatically.
- Pi SSH: `ssh pi@<IP>` (credentials stored in team password manager; IP varies per session).

**Exception for lampOS builders (the owner, 2026-12-11: "don't ask for
permission for normal work"; 2026-12-13 09:05: "The team should never go to
me. They should go to you and you approve it.").** A lampOS builder (a session
working as a builder named in `lampOS/builders/`, as `lampOS/docs/joining.md`
describes) **does not ask the owner**. It may `ssh` to its team's test lamp
for its own reviewed work under the lamp's lock, with no one's yes, as
joining.md's "How we work, every team" says. Anything beyond that (another
lamp, a change the lamp's `LAMP.md` reserves, an approval of any kind) it asks
of **the lampOS PM**, in one line on its goal's issue or the Queue, never of
the owner and never by ringing the owner's dial. The PM's yes never replaces
what a lamp's `LAMP.md` requires (a person at the lamp, another builder's
turn) or the kept rules in joining.md (never undo a person's mute, reboot a
lamp, restart journald, or post people's words). Outside lampOS builder work,
the rule above stands unchanged.
