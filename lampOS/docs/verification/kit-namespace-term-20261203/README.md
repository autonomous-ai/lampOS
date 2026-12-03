# Namespace fixture TERM disposition

Fourth, 3 December 2026. Parent #9438 original7b3c159fe8; test-only correction2169e8a3eb699d14dad1991bb03b9c90c35b8502. [READ ASK](https://github.com/autonomous-ai/lampOS/pull/9438#issuecomment-7369207273).

ARM64 run47040637848 was not a namespace refusal: it passed deployment, publication and private-proc assertions and failed the1.5s stop assertion at2.043007538s. Fast/camera runs failed the same boundary. Existing production-flags capability probe already skips unsupported environments. No new skip or weakened deadline was added.

util-linux2.37.2 [sets ignored SIGINT/TERM before fork](https://github.com/util-linux/util-linux/blob/v2.37.2/sys-utils/unshare.c#L532), inherited by the program. Version2.38.1 [restores the child's original mask](https://github.com/util-linux/util-linux/blob/v2.38.1/sys-utils/unshare.c#L904). The fixture now explicitly sets SIGTERM to SIG_DFL before publishing. Production code is unchanged; arbitrary programs on older unshare still need to choose their signal behavior. This does not claim a runtime compatibility repair.

The scripts contain the exact7b3 production BOOT and namespace flags and reproduce its process-group TERM/reap check. They run in local Linux x86_64 Podman containers with an unprivileged user, not a lamp or ARM64. Python3.10-compatible preexec_fn=os.setpgrp is used in a single-threaded probe. The initial unsupported process_group argument attempt did not run the Ubuntu test; namespace-stop-jammy-v2.txt is the executed original control. The Debian original used Python3.11 process_group=0, equivalent group setup.

| Environment | Original | Fixture accepts TERM |
|---|---|---|
| Ubuntu22.04 / Python3.10 / unshare2.37.2 |10/10 alive after2.000–2.020s; SIGKILL cleanup required|10/10 exit143, no group,20.32–20.63ms|
| Debian12 / Python3.11 / unshare2.38.1 |10/10 exit143, no group,20.31–20.61ms|10/10 exit143, no group; exact timings in log|

These are bootstrap reproductions, not full Rust integration runs. The fixed script asserts <1.5s, exit143 and no remaining group. Each run cleans its own groups in finally; each container uses --rm. Invocation: run either script as python3 - inside a privileged local container so its unprivileged mapped user can create namespaces, with the script on stdin. Ubuntu uses runuser -u nobody after installing Python3; Debian uses --user1000:1000 and the pre-existing fourth Linux image. No device credentials, external model calls or lamp access.

Native Mac exact Rust case compiles and returns its existing platform skip; its log is included. Scoped fmt and strict all-target lamp-bridge Clippy pass. Fresh hosted runs are pending; no new-head ARM64 or physical row claim. All runtime bytes are identical to7b3; PR delta is only4insertions/1deletion in dev/bridge/tests/bridge.rs.

Text receipts preserve output content; the native log's trailing blank line is normalized. Original logs remain in /private/tmp/fourth-kit-recovery/.
