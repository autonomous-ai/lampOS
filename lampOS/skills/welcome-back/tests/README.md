# Welcome back's tests

**Run** with `lamp-skills test lampOS/skills/welcome-back` (or `cargo test -p
lamp-skills`, which runs every skill's cases). Times are from each case's
first message.

| Case | How it was made | What it holds | Result (since #10683, no talk hold) |
|---|---|---|---|
| `back-after-ten-minutes` | Synthetic: `lamp-bus pub --at-us` on a private bus (#938) | Nobody near for ten minutes (a face across the room at 0.10), someone sits down at 600 s; away and back within and after the cooldown | Pass: a hello at 603 s and 2,403 s |
| `there-at-start-then-talking` | Synthetic, as above | Someone there from the start; the lamp speaks at 440–445 s; back at 450 s; back again at 900 s | Pass: one hello, at 453 s; the 900 s arrival is within its 20-minute cooldown |
| `back-at-the-desk-while-the-room-talks` | **Recorded on lamp-06c1**, 2026-10-16 17:50:00–17:58:00 (#995), `lamp-bus record humans/faces/tracked voice/state`, cut to the window | The person sits down at 17:56:39.4 (399.3 s) while the office talks near the lamp, and the lamp speaks at 406.2–408.4 s | Pass: a hello moment at 402.4 s, at once; the brain is told the room talks and greets by a glance or a nod |
| `the-room-talks-the-lamp-does-not` | **Derived** from the recorded case: the lamp's one reply turned into `thinking` | The same arrival, the office's talk only | Pass: a hello moment at 402.4 s |
| `the-room-never-rests-within-the-minute` | Synthetic, as above (#1140) | Someone sits down at 400 s while the room talks | Pass: a hello moment at 403 s |
| `gone-before-the-room-rests` | Synthetic, as above (#1140) | Someone sits down at 400 s while the room talks and leaves at 431 s | Pass: a hello moment at 403 s |

Since #10683 (Leo's ruling on Q3) no talk holds the hello: the two
`[[while]]` on `voice/state` and the minute's `wait` are gone, and the
moment goes to the brain at once; with the room talking, it is told so
(`room/state` busy) and greets by a gesture only. `absent_for` and the
20-minute cooldown are unchanged.

Before #1140 the recorded case expected nothing for another reason: the
chance of an arrival was spent when the voice had not rested 30 s at that
moment, which in an office it seldom has, so nobody arriving was greeted.
Now the room's talk counts 5 s and the lamp's own speech 30 s, and the chance
waits up to a minute while the person stays.

The hello is asked with `expires_ms = 60000` (#2861): its say lives a
minute, as the chance's `wait` does, so a turn the lamp takes as it is asked
and the voice's 15 s quiet after it leave it time to begin.

The synthetic cases' faces are one box, 0.25 of the picture's height, every
second; `voice/state` every second. The recordings hold boxes and ids, no
pictures, and no `voice/heard`.
