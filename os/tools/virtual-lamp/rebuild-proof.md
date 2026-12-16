# Voice rebuild proof

From the repository root on the revision under test, run

```sh
python3 os/tools/virtual-lamp/rebuild-proof.py
```

Use a Unix build host with Python 3 and the workspace Rust toolchain. Cargo builds
the checked-out sources with the lockfile. Use a clean checkout to reproduce the
printed revision. Expect sixteen ordered JSON records (13a and 13b count together) and `PASS 15/15`. Any nonzero
exit blocks the proof. Keep the first failing assertion and the revision.

The headless virtual lamp starts Actions and Schedule with private sockets,
storage and bus under a temporary directory. A test binary runs the Voice engine
with scripted recognition, model replies, synthesis and playback times. It checks
a call, a timer tool, a follow-up 19 seconds after playback, room speech after
21 seconds, an interrupted stream, a spoken stop, one-use consent and reminder
audio for the same timer ID. The stop uses a separate overlap fixture. The
consent gate uses the observed read-back and yes without sending a message.
The driver delivers the pending timer to Voice at its virtual deadline and checks
the fixed timer wording, audio and completion. This covers neither live
microphone and speaker timing nor the full device supervisor.

Actions uses a separate private `output-caps` directory (0700) under the temporary root. The proof passes it with `--caps-dir`.

Check nine, `name_pause_request`, feeds the detector 400 ms of “Lamp.”,
900 ms of silence and a 1 s question with distinct audio markers. The
scripted model waits 500 ms after receiving a line. The request must reach
recognition without call audio and the model with only its own words as the
current line. Only the request may produce an answer, with no audio during
either speech interval. A failure leaves the first eight records visible.

## Checks 10–15 (#10529)

10. A slow answer gives exactly one wait cue at 1.5 s and none after the answer begins.
11. A failed tool gets one spoken failure and no second confirmation.
12. A spoken save persists, is recalled later and is forgotten only after a clear yes.
13. Both parts must pass under [the corrected ruling](https://github.com/autonomous-ai/physical-ai/issues/10529#issuecomment-7747961917).
    - 13a. A reminder due during speech waits for one second of quiet, plays once and completes once.
    - 13b. An optional skill line waits through speech and 15 seconds of quiet, or 60 seconds after a conversation. The test uses a line that stays valid throughout.
14. An interrupted answer stops within the turn and the next answer knows where it was cut.
15. A stroke gives one pat reply without sleep and a stationary 3 s hold gives sleep.

The tool failure and model responses are scripted. Memory runs with an empty
Days store and a private socket. The proof checks that “no” keeps both facts
and “yes” removes only the umbrella, leaving a newer bicycle fact intact. Controls receives virtual
pad samples every 10 ms. Voice observes sleep and Skills produces the pat
speech request. The proof ends at that request, before physical playback.
Independent cases continue after a failure. Only a complete run prints PASS.
