# Move's tests

**How they were made.** Not on a lamp. Each case is the model's call of
the tool, as `[[call_tool]]` in `expect.toml`.

**Run** with `lamp-skills test lampOS/skills/move`.

| Case | What it holds |
|---|---|
| `move-left` | `move_lamp(move = "left")`: the note, and the move `turn-left` (base yaw -120 counts, about 2 s, back) |
| `move-right` | `move_lamp(move = "right")`: the note, and the move `turn-right` (base yaw 120) |
| `move-up` | `move_lamp(move = "up")`: the note, and the move `head-up` (head pitch -100) |
| `move-down` | `move_lamp(move = "down")`: the note, and the move `head-down` (head pitch 100) |
| `move-nod` | `move_lamp(move = "nod")`: the note, and the body's `nod` clip |
| `move-shake` | `move_lamp(move = "shake")`: the note, and the body's `headshake` clip |
| `move-centre` | `move_lamp(move = "centre")` with a face in view: the note, and a look at the face |
| `move-centre-nobody` | `move_lamp(move = "centre")` with nobody in view: the note alone, nothing moves |

That each move file is within what the body takes (its reach, speeds and
length) is checked as the skill loads (`lamp_body::moves::check`), and that
a held or faulted body refuses the call aloud is the program's
(`crates/skills/src/main.rs`, `CANNOT_MOVE`). Which way the base turns for
left on a given lamp, and how each move reads to someone at the desk, is
for a lamp (#10552).
