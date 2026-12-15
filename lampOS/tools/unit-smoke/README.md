# Product unit startup smoke

Run `bash lampOS/tools/unit-smoke/run.sh lampOS/arm64-out` at the repository
root on a disposable Linux ARM64 VM with Docker, sudo and systemd-container.
For a rootful Podman CLI set ENGINE=podman. Use a fresh, flat export from
lampos-publish-artifact.py with SHA256SUMS. Never run on a lamp. The launcher
creates a new Ubuntu 24.04 root filesystem and boots systemd with nspawn.
The guest has loopback only and no workspace bind mount. Run only on an
isolated build VM without secrets. A container shares the VM kernel.

The fixture copies product unit files verbatim and uses the product tmpfiles
rules, users and setup marker. The zone is UTC, credentials are synthetic
and no models or paired account are installed. Two transient units verify
the bus is read-only under ProtectSystem=strict and writable when explicitly
allowed. If either control fails the guest cannot certify the build.

Persistent services must remain running with the same PID and invocation
and zero restarts for 30 seconds together. Sockets must listen. One-shot
tasks must execute successfully. Addons and peek exit when disabled, and
play is a compatibility stub. They must exit cleanly too. The log lists
every exclusion and reason. A new unclassified service fails the check.
This exercises startup only. Registration, inference, audio and physical
device behavior still require their own checks.

Run `python3 -B lampOS/tools/unit-smoke/test_smoke.py` for offline tests.
For the regression trial use the same binary export twice. Change only
lamp-npu.service between the pre-10905 version and the fixed version.
Require the original read-only bus failure and a clean fixed run before
enabling a blocking step in the ARM64 release job.
