# Guide parity: do the guide's programs act the same on the virtual lamp as on a real one?

The [developer guide](../../../sdk/README.md) lives in `sdk/`. The virtual lamp that is measured is the project's
container ([virtual-lamp-docker.sh](../virtual-lamp-docker.sh) with `--body mujoco`); `pai sim` is the
quick stand-in that needs no container.

    pip install -e sdk/python
    cd os/tools/guide-parity
    python run.py                      # each program on pai sim, compared with real/<id>.json
    python run.py --virtual 127.0.0.1:8765   # the same against the running container
    python run.py --lamp HOST:8765     # record a real lamp into real/ (see below)
    python run.py --out /tmp/v && python run.py --real /tmp/v     # pai sim against itself: is a row steady?

Recording a real lamp moves it, makes it speak, and spends model turns (the think fast and think
slow rows). Its light is put back afterwards.

- `relay.py` sits between a program and the lamp and keeps what the program asks: service calls and
  publishes, in order. What the lamp senses is never kept; words a model made are kept as their
  shape only.
- `scenarios.py` scripts the senses a program waits for, the same on both lamps. Nothing scripted is
  published onto a lamp's bus. So this compares what a program does with what it senses, not the
  lamp's own senses.
- `compare.py` is the match rule: the same actions in order, poses within 3 degrees, the same fixed
  words, gaps within max(0.5 s, 20 %), a move's step within 20 ms or 2 % (TEST.md, "What may differ in
  time"), the same exit, joints and light at the end (read once no joint has
  moved for 2 s, or after 30 s).
- `programs.py` lists the 28 rows: Part 3's lessons, Part 1's CLI pages (excluding network discovery
  with `pai robots` or `pai find` and browser launch with `pai mirror`) and Part 4's programs.
  Each row starts from a warm light; a real lamp's own light is put back after the run.
  Physical Skills are left out (`pai sim` runs none) and named in every
  report. `KNOWN` names a row that differs, with why, on pai sim. The container is held to every row but for the
  differences `KNOWN_VIRTUAL` names, each with why; any other difference of such a row still fails `--strict`.
  A row that repeats an action while something lasts (`edge`) may say it once more or fewer in a row.
  `KNOWN_STALE` names a row whose real recording is of an older program and cannot be recorded again yet, by that
  recording's digest and why: it is reported STALE with its reason and fails no run. A new recording ends the mark.

A row with no real recording, or one that differs, is reported and does not fail the run. A program
that ends in an error on the virtual side (and did not on the real lamp), or that changed since it was
recorded, fails it. `--strict` makes every difference fail: the container job runs with it, the `pai sim` job does not.
A run that fails ends by naming each failed row, its program and what differed (on GitHub Actions each as an error too).
On a virtual run each row's last 20 output lines are under its name and in its recording; a real lamp's are never kept.
