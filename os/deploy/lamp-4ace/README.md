# The units lamp-4ace runs

These units use the renamed programs and paths for the lamp-4ace office
prototype. The original voice, body and eyes units date from 13 October 2026.
The controls unit dates from 14 October and watches only. The device names,
host condition (`ConditionHost=lamp-4ace`) and measured poses belong to this
lamp. The voice unit refers to a private credential file.

Run `sh tools-test.sh` to check the cloud and body dry runs. On Linux it also
samples a local process with a simulated eyes journal. No lamp is required.

`pai-selftest.service` is the self-test, a oneshot started only by hand
(`sudo systemctl start pai-selftest`), never at boot, with `CAP_SYSLOG` for
its storage part ([selftest.md](../../docs/selftest.md)).

The long hexadecimal directories in `ExecStart` are the SHA-256 of the binary
installed there. The character file the voice unit's configuration names is
[`../character/lamp.txt`](../character/lamp.txt).

`controls.json` and `controls-pins.json` are the hand controls' settings and
the board's wiring ([controls.md](../../docs/controls.md)). On the lamp they
sit beside the build they were installed with, not in `/etc/pai`, which
only root may read; the controls run as `orangepi`. `lean-first-software.json`
is the first software's body model in the lean check's form, a stand-in
([lean.md](../../docs/lean.md), "lamp-4ace, 14 October").

`fold-and-start.sh` is step 4a of the Sunday sheet, run on the lamp by the
operator with the owner at the arm: it checks the body is stopped and nothing
holds the servo port, reads the arm, waits while the arm is folded by hand,
re-reads it (shoulder and elbow within 80 of `--folded-arm`, torque on), asks
for the elbow and cable check, starts the body through the operator's
`body-integration.sh` and prints `pai-body exit-report`. It never writes to a
servo: the torque off and on for the shoulder and elbow are the operator's
manual steps. Run it with `--dry-run` first to see every command.

`eyes-cost.sh [SECONDS [INTERVAL]]` (default 1200 and 10) is read-only: every
INTERVAL seconds it prints pai-eyes' CPU (% of one core, from
`/proc/<pid>/stat`), the core it last ran on, the hottest thermal zone and the
mesh's runs (the journal's `pai-eyes: mouth open` lines, written only with
`--mouth-diagnostics on`), then a summary. It can be
run without copying it to the lamp: `ssh LAMP 'sh -s 1200 10' < eyes-cost.sh`.
