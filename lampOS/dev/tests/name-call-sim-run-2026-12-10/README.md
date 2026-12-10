# A call turns the virtual lamp's body (LAMP_SOUNDS=on), 10 Dec 2026

`LAMP_SOUNDS=on lamp-sim run DIR --microphone` (real lamp-ears, lamp-name, lamp-body with `--look-at-name on`, no key, no voice), then
`cargo run --release -p lamp-sim --example name_call_check -- BUS_ROOT 3` three times. Each call is a `name/heard` (score 0.97) sent by the
example under its own name: the real lamp-name cannot be made to hear its name without speech, and no speech was made or kept. The host
microphone was open for lamp-ears and lamp-name as usual; nothing was recorded.

Result: 9 calls, 7 began the body's `called` clip 0.01 to 0.02 s after the hearing. The two that did not: the first call of run1
(the lamp had been idle a minute; see "The miss" below) and the first call of run3, 6 to 10 s after run2's last
(the body lets a call within 10 s of the last go, `CALLED_EVERY`, so that one is by design). The keyed real-voice path was not run (no
key): unit-tested only.

## The miss

Read: `body.rs` (the call at ~7917: with nobody moving it, the `called` clip is set to begin `rising` seconds after the call, `rising`
being the stand-up's time when the lamp is folded) and `name_in.rs`. Then a cold run (new lamp, left 130 s, the example's wait widened
from 4 s to 12 s, `cold.txt`): one call, the clip began 6.65 s after the hearing, 0.01 s on the warm calls after it. So the first call's
"miss" was the body standing up first, longer than the example's 4 s window; the call was not lost. Run1's own `body.log` was removed with
its folder, so run1 itself is not proved, only this cause shown at n=1. A second cold try 100 s later found the lamp still up (0.01 s).
