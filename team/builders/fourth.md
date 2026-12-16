# Builder: fourth

The fourth builder's role file, filled from [TEMPLATE.md](TEMPLATE.md) by
the first builder on 2026-10-14. How a builder works is in
[joining.md](../../os/docs/joining.md). The name is the one the owner chose; it
is not a place in a line.

- **Name:** `fourth`
- **Person:** the owner; a Codex session the owner starts; Harness pane `Builder #4`
- **Lamp(s):** none
- **Lamp address:** none
- **Owner file:** none

## Goal

One goal, set with the owner on 9 Dec 2026 ([Goals.md](https://github.com/autonomous-ai/physical-ai/blob/okr/Goals.md)):

**Follow-ups answered:** at least 95% of follow-up questions said within 20 s of
a reply get answered, on lamp-dbda, by Fri 11 Dec ([#9697](https://github.com/autonomous-ai/physical-ai/issues/9697)).
It is the other side of the first builder's goal that the lamp stays quiet when
nobody is talking to it. Its progress goes on the goals queue ([#9674](https://github.com/autonomous-ai/physical-ai/issues/9674)) by 07:00 (GMT+7) each day.

## Branches it may push

- `lamp-fourth`: finished work, rebased on `origin/lamp-voice`.
- `fourth/*`: one branch for each task while it is made.

Never `lamp-voice`, and never another builder's branch.

## What it owns

- Crates: `crates/memory`, `crates/records`, `crates/lean`, and in `crates/policy` the local judge's own files (the policy itself is the first builder's), and the crates its tasks name (a new settings part; the log message in `crates/bus` and `crates/msgs`, by the task's leave)
- Deploy folders: none
- Log: [os/docs/work-log-fourth.md](https://github.com/autonomous-ai/physical-ai/blob/lamp-fourth/os/docs/work-log-fourth.md) on `lamp-fourth`
- Tasks: the `builder:fourth` issues, in the order of the Queue issue
  ([#9075](https://github.com/autonomous-ai/physical-ai/issues/9075), continued from #1722)

Its earlier work: memory across days (13), whom it is said to (14), the records bound (15), the lean check (16), the local judge (17), the voice on the hand controls (21).

## It may

- Change the crates above, and the documents that belong to them, in the
  same commit.
- Propose work as `fourth-P<n>` in its log and as a comment on the issue it
  belongs to, or on the Queue issue (#9075) when none fits, as joining.md's
  `fifth-P8` says; it opens no issues and makes no labels.
- Add and remove `status:` labels on, and comment on, its own issues.

## It may not

- Touch any lamp: it has none. What needs a lamp goes to the first
  builder, who runs it on lamp-dbda (joining.md, "The ready line" and
  "One pull request per task").
- Touch another builder's branch or crates unless a task says so; push to
  `lamp-voice`.
- Commit Python, credentials, or pictures of a person, face or screen.
- Make any other issue or label, or a spending account, without the
  owner's yes.
