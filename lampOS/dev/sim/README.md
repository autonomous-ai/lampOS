# The simulated lamp in 3D: `lm sim --3d`

`lm sim` answers like a lamp but has no body. `lm sim --3d` is the same lamp with one: MuJoCo
plays each gesture and move under the lamp's real joint limits, and a page shows it. A program
that runs on one runs unchanged on the other, and on a real lamp.

```sh
pip install 'lampos-kit[sim3d] @ https://github.com/autonomous-ai/lampOS/releases/download/lampos-kit-0.1.40/lampos_kit-0.1.40-py3-none-any.whl'
lm sim --3d
```

It prints `export LAMP=127.0.0.1:PORT` and opens the 3D view (`http://127.0.0.1:PORT/`; drag to
look around, scroll to zoom). Run that `export` line in another terminal, then use `lm` and your
programs as usual. Ctrl-C ends it. The plain install has no MuJoCo: `--3d` then says how to get it.

| Flag | What it does |
|---|---|
| `--port N` | Its port (default: a free one). |
| `--no-open` | Print the view's address without opening a browser. |
| `--fast` | `voice/say`, think slow and the ring's word answer at once. The body keeps its time. |
| `--speak` | Say `voice/say`'s lines with this computer's voice (default: printed, in a lamp's time). |

## What it has

Everything `lm sim` has, with the same answers: `voice/say`, `body/mood` (`began`, `over`,
`dropped` on `body/gesture`), `think/fast`, `think/slow` and its events, `actions/call`'s
`light_colour`, the ring (`light/drawn`, `light/reached`, `light/outranked`), `room/presence`,
latest and event topics of your own.

What the body adds:

- `body/joint_states` 12.5 a second, from the physics: position, velocity, effort, commanded.
- `body/limits` with each joint's window and reach, and the body's 21 gesture names. A move past
  a reach is dropped with its reason, as on a lamp.
- A gesture lasts its clip's time (a nod 3.1 s). One asker at a time: a second ask of the same
  or lower priority is dropped `busy`.
- A scripted room: someone sits down 4 s into every 36 s and leaves at 25 s; music, a clap
  every 16 s. `camera/jpeg` is the head's own view; `mic1/audio` and `mic2/audio` are silence.
- `lm deploy` runs your program on this computer, with `lm apps` and `lm logs`.

## What it is not

- Gestures are sketches of the lamp's clips, not their recorded frames. Inertia, motor gains
  and the camera's mount are estimates. One lamp, standing: no folding, no hand, no sleep.
- Think fast and slow are canned answers, as in `lm sim`. No model runs.
- Light patterns (breathe, pulse) show as a steady light.
- The other services (`skills/call`, `schedule/call`, `eyes/who`, …) are listed and fail with
  `not in the sim`.

## For maintainers

The code is `lampOS/dev/python/src/lamp/sim3d`, in the kit's wheel; its extra packages come only
with `[sim3d]`. Tests, from `lampOS/dev/python`:

```sh
pip install -e '.[sim3d,test]' && pytest tests/sim3d
```

`tests/sim3d/test_lm_sim_3d.py` runs the same checks against `lm sim` and `lm sim --3d`.
`python -m lamp.sim3d.server --help` has the older flags (`--moves`, `--apps`, `--mirror-dir`).
