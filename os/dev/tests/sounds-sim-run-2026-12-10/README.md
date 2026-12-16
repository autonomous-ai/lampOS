# The sound chain on the simulator, a synthetic run (2026-12-10)

What it shows: with `LAMP_SOUNDS=on` the real `lamp-ears` (`--device bus:mic1`) and the real `lamp-name` read the host microphone's
topic `mic1/audio` and say `ears/level`, `ears/classes`, `ears/body`, `ears/sudden` and `name/heard`. The run used no key and no
host device: `crates/sim/examples/sounds_check.rs` starts the programs with the very launch lamp-sim gives them
(`sounds::ears`, `sounds::name`), beside the stand-in voice (which says the lease a keyless virtual lamp says) and the
microphone's own clock (`mic_feed`), and gives it 30 s of made-up sound in memory: quiet noise, one click at 12.0 s, a 440 Hz
tone 15-17 s, a noise burst 19-21 s. No speech, no recording, nothing written: the name is checked only for silence. The one
file the run keeps is the developer's yes, in its own temporary folder, and is deleted at the end.

Command (release build, x86-64 laptop, 3 runs, files `synthetic-run-N.txt`):

    cargo build --release -p lamp-ears -p lamp-name
    cargo build --release -p lamp-sim --example sounds_check
    target/release/examples/sounds_check target/release 30

| n = 3 runs | run 1 | run 2 | run 3 |
|---|---|---|---|
| `ears/level` messages in 30 s | 295 | 297 | 297 |
| `ears/classes` scored (first, after the feed began) | 55 (1.0 s) | 55 (1.0 s) | 56 (1.0 s) |
| `ears/classes` unavailable | 8 | 7 | 5 |
| `ears/sudden` at (s): click, tone onset, noise onset | 12.30, 15.30, 19.30 | 12.30, 15.30, 19.30 | 12.30, 15.32, 19.32 |
| `ears/body` | 0 | 0 | 0 |
| `name/heard` | 0 | 0 | 0 |
| lamp-ears CPU (25 s window, % of one core) / RSS | 6.1 / 42 MB | 5.8 / 46 MB | 5.8 / 41 MB |
| lamp-name CPU (25 s window, % of one core) / RSS | 30.1 / 24 MB | 27.8 / 24 MB | 28.4 / 24 MB |

Read it so:

- A sudden sound is told 0.30 to 0.32 s after its first block was given (the microphone's block, the bus, lamp-ears' own 0.3 s
  watch window): 0.30 in 7 of the 9 sounds, 0.32 in the other 2 (run 3). This is the whole chain on a laptop, not a lamp's number.
- The scores are low on made-up noise (highest speech 0.04, music 0.04, door 0.02, laughter 0.02): the model finds no
  speech, music, laughter, door or footstep in noise, a tone and a click, and none is expected. `ears/body` stays 0 for the same
  reason, and `name/heard` stays 0: a synthetic room never says the name. What the run proves is that the product's own
  classifier starts on the bus microphone, scores about two windows a second from the first second, and says nothing false.
  A spoken "Hey Lamp" and real speech scores are for a run on the host microphone, counted there with its n and no sound kept.
- "Unavailable" is the classifier's own message while its first windows fill (5 to 8 of the 61 to 63 `ears/classes` messages in these runs); I did not look at
  the reason it gives in each.
- lamp-name's 28 to 30 % of a core is its product setting (`--step-ms 10`, `--wake 0.03`) on a laptop core; a lamp's own
  figure is on its own CPUs (`CPUAffinity=6 7`) and was not measured here.
- Weights: fetched once on first use from the product's release by `models.json`'s pins (about 17 MB, 2.8 to 3.5 s here, n = 3; the
  `fetching` lines are left out of the run files), sizes and SHA-256 checked, kept whole or not at all.
- A first run, before the yes was written into the lamp's folder, ran the same chain with the classifier off (`0 scored`, "no yes
  to room sounds"): the yes is what turns it on, and it is the switch's alone.

Default off, checked on the real binary: `LAMP_SOUNDS` unset or `off` starts the lamp as before (no sound line, "speaker stream on");
`LAMP_SOUNDS=on` without `--microphone` is refused before anything starts, in words.
