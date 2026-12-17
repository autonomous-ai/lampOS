# Test the virtual lamp

Use the same active environment in each terminal. For manual tests run
`pai sim` in the first. In the others, run `pai sim status --json` and set
`ROBOT` to the simulator’s `robot` value.
`pai mirror` opens the view. Ctrl-C in the first terminal ends that sim.

Run the [return example](patterns.md) in a second terminal. After
`Listening` appears, send these samples from a third, **only on the sim**.

```sh
pai pub room/presence '{"someone":false,"nobody_s":90}'
pai pub room/presence '{"someone":true,"nobody_s":0,"by":"face"}'
```

Expect one `Shown True` on an idle virtual lamp. To test an event
instead, start `pai echo ears/sudden --once` before sending
`pai pub ears/sudden '{"short":true,"peak_db":-20,"floor_db":-60}'`.

## Repeatable runs

Run from the skill folder. The first run should succeed. The second
should report a dropped nod and exit nonzero before speech or light.

```sh
python scripts/try_sim.py
python scripts/try_sim.py --drop
```

[try_sim.py](../scripts/try_sim.py) requests a free port, waits for
the CLI's JSON address and runs a Python file with `ROBOT` set for that
child only. Pass `--timeout 90` for a longer program. Use `--fast` only when the test can skip
delays and periodic samples such as camera frames. This is a test target, not a sandbox.
Inspect unfamiliar scripts first. Hardcoded hosts can bypass the selection.

The simulator supplies synthetic sensors and model replies. A passing run
proves behavior against its bridge. It cannot verify a real microphone,
motor load, network conditions or acceptance by a person.
