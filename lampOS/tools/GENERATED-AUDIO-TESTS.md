# Generated audio tests in CI

The `lampOS generated audio tests` workflow runs two existing shell suites on
Ubuntu 24.04 with Python 3.12 and ffmpeg:

| Suite | Minimum named assertions | Required ffmpeg coverage |
| --- | ---: | --- |
| `tone-lines-test.sh` | 36 | Six Piper-path checks using a fake synthesizer and file-copy player |
| `played/level-test.sh` | 32 | Three ebur128 comparisons against the Python loudness meter |

Each suite must exit successfully, print its completion marker, and have unique
assertion names with no FAIL, SKIP or TODO lines. Required branch names are checked
in addition to the minimum counts, so missing ffmpeg coverage cannot pass silently.
The workflow runs for both tests and their transitive source files, including
`voice_tone.rs`, `night.py` and `night_compare.py`.

WAVs are generated from mathematical signals. The tone test replaces speech and
playback commands; the level test replaces `night.py`'s subprocess call before
calling its play function. It never runs the night-round entry point. No recorded
speech, model weights, microphone, sound device or lamp is required. Temporary
home and output directories prevent inherited user configuration. PATH guards
fail unexpected command fallbacks and are checked even if a suite swallows an
exit; they are not a network sandbox or a substitute for reviewing mock boundaries.

Suites run sequentially with a 120-second TERM deadline and five-second KILL
grace. ffmpeg/filter and numerical pools are limited to two threads. Text logs
are retained for seven days, including failure logs; synthetic WAVs are temporary.
These checks qualify file processing and fixtures, not physical loudness, speech
recognition, hardware timing or a real night run.
