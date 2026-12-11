# A call turns the virtual lamp's body (LAMP_SOUNDS=on), 11 Dec 2026

`LAMP_SIM_MIC=lavfi:anullsrc=r=16000:cl=mono LAMP_SOUNDS=on lamp-sim run DIR --microphone` on a new DIR (real lamp-ears, lamp-name,
lamp-body with `--look-at-name on`, no key, no voice). The microphone is ffmpeg's own silence, so no host device was opened and the only
calls are the ones sent here. Each is a `name/heard` (score 0.97) from `cargo run --release -p lamp-sim --example name_call_check`: the
real lamp-name cannot be made to hear its name without speech, and none was made or kept. Each line gives the call's time on the
machine's monotonic clock.

One lamp, in this order: left 130 s, 1 call (`cold.txt`); 15 s later 3 calls (`run1.txt`); 15 s later 3 calls (`run2.txt`); at once 3
calls (`run3.txt`).

- `cold.txt`: 1/1 began the body's `called` clip, after 6.64 s.
- `run1.txt` to `run3.txt`: 8/9 began it, 0.00 to 0.02 s after the call.
- The 1/9 that did not is `run3.txt` call 1, 2.02 s after `run2.txt` call 3. The body lets a call within 10 s of the last go
  (`body.rs` `CALLED_EVERY`).

The 6.64 s fits `body.rs`: with the lamp folded, the `called` clip is set to begin when the stand-up is over (`rising`).

Not run: the keyed real-voice path (no key, unit tests only).
