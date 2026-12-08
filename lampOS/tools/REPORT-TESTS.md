# Offline report tests

The `lampOS report tool tests` workflow runs five existing shell suites on
Ubuntu 24.04 with Bash, jq, Python 3.12, coreutils and the `C` locale. Run a suite locally with
`bash lampOS/tools/<name>-test.sh` from the repository root.

| Name | Named assertions at introduction | Inputs |
| --- | ---: | --- |
| call-times | 17 | Generated journal, fake journalctl |
| day-stages | 51 | Generated session timing records |
| mood-tone-run | 36 | Generated taps, fake say/sleep, scripted keyboard input |
| sound-shape | 6 | Generated sound-level records, no PCM or playback |
| switch-drift | 18 | Temporary environment and unit files |

The workflow retains logs for seven days. Each suite must exit successfully,
finish within 60 seconds (five more seconds before forced cleanup), print its
completion marker, and report at least its table count with unique assertion
names. Failure, skip and todo markers are rejected. These are 128 named shell
assertions, not pytest/node/Rust test cases.

Tests get a clean environment and temporary home. Command guards reject
accidental SSH, service, account, speech and playback fallbacks, including a
fallback whose exit code a test ignores. The guards are not a network sandbox;
future test changes still need a review of their command paths. Production
scripts are unchanged. The switch-drift privacy assertion excludes only the
first line, which intentionally names input files and is checked separately.
A runner path such as `/home/runner` must not be mistaken for a leaked
environment value; every comparison row still gets the privacy check. `mood-tone-run` also reads
`tone-lines.sh` and Voice's word lists in `voice_tone.rs`; both trigger this lane.

This is five report suites only. Other shell tests, live journals, people's
voices, sound quality, timing on a lamp and device behavior are not qualified
by this lane. The broader gap audit remains on #9674.
