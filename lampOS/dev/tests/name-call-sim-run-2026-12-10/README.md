# A call turns the virtual lamp's body (LAMP_SOUNDS=on), 10 Dec 2026

`LAMP_SOUNDS=on lamp-sim run DIR --microphone` (real lamp-ears, lamp-name, lamp-body with `--look-at-name on`, no key, no voice), then
`cargo run --release -p lamp-sim --example name_call_check -- BUS_ROOT 3` three times. Each call is a `name/heard` (score 0.97) sent by the
example under its own name: the real lamp-name cannot be made to hear its name without speech, and no speech was made or kept. The host
microphone was open for lamp-ears and lamp-name as usual; nothing was recorded.

Result: 9 calls, 7 began the body's `called` clip 0.01 to 0.02 s after the hearing. The two that did not: the first call of run1
(unexplained: the lamp had been up about a minute; one miss, not investigated) and the first call of run3, 6 to 10 s after run2's last
(the body lets a call within 10 s of the last go, `CALLED_EVERY`, so that one is by design). The keyed real-voice path was not run (no
key): unit-tested only.
