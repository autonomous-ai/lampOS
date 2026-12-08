# Mocked control tool CI

`.github/workflows/lampos-mocked-controls.yml` runs exactly three suites,
sequentially on Ubuntu 24.04: `air-trace-test.sh` (55 base shell checks),
`speaking-ab-test.sh` (17), and `vision-session-test.sh` (19). Each suite needs
exit 0, its exact ordered assertion names/count (including air-trace's repeated
labels), one final completion marker, no failure/skip/TODO notice, and an empty
external-command canary log. Deadlines are 120, 120 and 30 seconds; the job has
an eight-minute limit. Logs, environments, dependency paths, versions and the
per-suite JSON summary are uploaded on success or failure and retained seven days.

The runner requires non-root execution, Bash, POSIX sh, Python 3.12, jq,
Perl/shasum, procps (`ps`, `pgrep`, `pkill`), nice and the standard file/text
utilities enumerated in the workflow. Missing dependencies fail the job; there
is no package installation, compilation, Cargo fallback or optional skip.
Each suite runs at nice 19 with worker pools limited to two, a fresh environment,
private HOME/TMPDIR, and a PATH containing only required utilities and deny
canaries. Any canary call fails the outer gate even if its exit is swallowed.
The Linux runner (`mocked_controls_ci.py`) signals descendants only through
pidfds opened for the owned session. If opening the direct child's handle fails,
its unreaped `Popen` identity is used only to stop that child. `waitid(WNOWAIT)` leaves the direct child unreaped until cleanup
ends, preventing its session ID from being reused. It rechecks session membership
after opening each handle; a later numeric PID/group reuse cannot redirect a
pidfd signal. Enumeration or signaling failures fail the suite and still attempt
the direct child's stop and bounded reap. SIGTERM/SIGINT record cancellation;
cleanup runs before cancellation is reported. The 3-second descendant cleanup
and 2-second child reap can themselves fail, which remains a failed job. SIGKILL,
host death and kernel stalls are outside this guarantee; this is not a process
namespace and does not claim to contain descendants that create new sessions.

Pidfds, `waitid` and `WNOWAIT` are mandatory; macOS refuses before suite launch.
CI runs signal-free ownership/reuse/error controls before any supplied suite.
PR and push filters include those tests, the runner, all six shell bodies,
both complete air-skill trees, this document and the workflow.

The identity and wait contracts follow Python's
[pidfd and WNOWAIT documentation](https://docs.python.org/3.12/library/os.html#os.pidfd_open).

The audited fakes are part of the test sources. Air-trace's fake SSH executes
its POSIX shell payload locally with a fake bus and temporary remote/output/skill
roots. Speaking-ab's fake SSH/SCP/sudo/setsid execute only the inspected local
payloads: fake services, journal, speech and bus, temporary unit/stage/incoming
paths and synthetic catalogues. Vision-session injects fake service/journal
commands and temporary drop-in, records and people paths; its unit command is
text, not a launched camera process. Review those transitive paths whenever the
tests or product scripts change. PATH canaries do not block absolute paths and
are not network, filesystem or process-namespace isolation.

`LAMP_SKILLS` is intentionally absent. **Air-trace's optional Rust replay is
unrun and uncovered by this lane.** The 55 checks cover synthetic capture/case
handling only. These tests do not establish real SSH, service control, device
capture, audio playback, model inference, hardware safety or end-to-end behavior.
No other shell suite is discovered or executed by this workflow.
