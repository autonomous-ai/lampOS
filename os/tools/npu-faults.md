# `npu-faults.sh`: the NPU's faults on a lamp (#8964)

> The current units are `pai-npu` and `pai-eyes` and the setting is `PAI_EYES_NPU`. The script below targets the earlier units. Do not run it on a renamed installation.

`npu-faults.sh` checks that the eyes fall back to their CPU models
whenever lamp-npu fails (`docs/eyes.md`, "When the NPU doesn't work").

**Before you run it:**
- Install lamp-npu with `--faces-print-model`.
- Run lamp-eyes with `LAMP_EYES_NPU=on,mesh,print`, or any `on`.

**Where to look:** with nobody at the lamp, only the detector asks the NPU
on every look, so its lines carry the result. The mesh and the print fall
back the same way when a face is there.

```sh
sudo sh tools/npu-faults.sh [STEP_S] [OUT]
```

`STEP_S` defaults to 60 s, which makes a run of about 9 minutes. `OUT`
defaults to `/var/tmp/npu-faults-<time>`.

**What it does, in order, holding each step for `STEP_S`:**
1. baseline;
2. `systemctl stop lamp-npu`, then start it;
3. `kill -STOP` lamp-npu, then `kill -CONT`;
4. moves the print model away (`PRINT_MODEL`) and restarts lamp-npu, then
   puts the model back. These two steps hold `STEP_S + 30`.

**Whatever happens, on exit it:**
- lets lamp-npu go;
- puts the model back;
- starts lamp-npu.

**What it writes:** `steps.txt` (each step's time), `journal.txt` (the eyes'
and lamp-npu's NPU and look lines only: no frame, face or name), and
`summary.txt`. The summary gives each step's lines with their seconds from
the start:
- the eyes' looks a 10 s and ms a look;
- the detector's NPU and CPU looks and a look's detection time;
- every breaker line.

## What to expect

The breaker lines come from `pai_eyes::npu::Breaker`. Each op has its own
(`faces`, `mesh`, `print`).

### Baseline

Each 10 s:
- `LAMP_EYES_NPU=on, last 10 s: N looks by the NPU, 0 fell back to the CPU (NPU failed: none); a look's detection p50 ~6 p95 ~8 ms`;
- the eyes' `N frames, looked at N, … ms a look`.

### `stop lamp-npu`

- **Breaker opens:** at the first three looks, connecting fails at once.
  Then `LAMP_EYES_NPU faces: 3 failures in a row (failed): the CPU's alone for 30 s (breaker open)`.
- **Each 10 s:** `0 looks by the NPU, N fell back to the CPU (NPU failed: breaker open N, failed …)`.
  - A look's detection is the CPU's, about 57 to 67 ms.
  - The looks a 10 s stay as before unless the CPU's time limits them. No
    look waits.
- **Every 30 s:** `LAMP_EYES_NPU faces: the NPU failed again (failed): the CPU's alone for 30 s (breaker open)`.

### `start lamp-npu`

Within 30 s you see `LAMP_EYES_NPU faces: the NPU answered again after N s: back on the NPU (breaker closed)`.
The 10 s line goes back to the baseline.

### `SIGSTOP lamp-npu`

- **First asks:** the first three looks each wait 150 ms (the eyes' `WAIT`)
  and fall back. Then the breaker opens, with the same line, `failed`.
- **Every 30 s:** one look waits 150 ms (the probe), then `the NPU failed again`.
- **Queue full:** once lamp-npu's queue is full, a connect fails at once
  (`connect_now`); no look ever blocks.
- **Looks:** they keep their pace, apart from those 150 ms.

### `SIGCONT lamp-npu`

The queued asks are answered or dropped. The next probe closes the
breaker: `the NPU answered again after N s`. If the stop went past
lamp-npu's own 2 s run deadline in a run, its watchdog may end it, and
systemd restarts it (`[lamp-npu]` lines). The eyes stay on the CPU until
the next probe.

### `print model away, lamp-npu restarted`

- **lamp-npu:** journals `[lamp-npu] the print model did not load, again in 30 s: …`.
- **The detector:** back on the NPU within 30 s of the restart.
- **The print:** with nobody at the lamp, it is never asked. With a face,
  `print` is refused `unavailable` and the CPU prints. After three, `LAMP_EYES_NPU print: 3 failures in a row (unavailable): … (breaker open)`.

### `print model back`

- **lamp-npu:** its next try loads it, `[lamp-npu] print model … loaded`.
  That happens within 30 s, at the first ask after the retry time.
- **The eyes:** the print breaker closes at its next probe.

## Pass

- **Fallbacks:** in every step the eyes' looks a 10 s stay within a few of
  the baseline's, with the CPU's detection time in place of the NPU's.
- **No look takes longer than the wait:** no `ms a look` line above
  roughly the CPU's time plus 150 ms.
- **Recovery:** each breaker that opens closes within 30 s of lamp-npu
  answering again.
