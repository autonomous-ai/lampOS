# S5 bench for the installed rename

Build on the host from `os/`. Only the generated Python file goes into the
disposable guest. The example uses temporary, synthetic stores.

```sh
cargo build --locked -p pai-update --example guest-agents
bench="${CARGO_TARGET_DIR:-target}/debug/examples/guest-agents"
"$bench" assets > s5.py
sha256sum s5.py  # on macOS use shasum -a 256
"$bench" links
```

The link check is independent of the launcher check. It tests preflight
before and after adding the relative npm executable link for each pinned
package. At 41c43dc4b3 the three regular trees pass and all three links
fail with `cannot seal private store` (exit 1). Keep S5 blocked on that
result. Never strip links from an installation to get a pass.

Run the generated file as root on a disposable Linux ARM64 guest with
Python 3.9+, util-linux and unprivileged user namespaces. Verify its digest
against the host before running. Keep the guest offline.

```sh
sha256sum /root/s5.py
unshare --mount --propagation private python3 /root/s5.py
```

The host copies and verifies six old stores through the updater's private
inventory, then embeds their regular file contents and this build's generated
wrappers in the script. The guest uses private tmpfs mounts, stand-in
executables and Unix listeners. Expect eight launches, two per engine,
and unchanged fixture bytes, inodes and modification times. This isolates
wrapper routing. A kept switch with installed packages, original ownership,
production services and no reinstall still requires separate proof.

## Separate 21233 → 21436 clone

Use an empty, offline S5 clone of the synthetic `m3-trusted-test` guest.
Require the same `/run/pai-guest-rollback` marker as guest-forward.
Never use a physical device or a clone with existing engine roots.
The host asset includes the build's Codex and Claude Code lockfiles plus
two package version records each. The host checks that the installer
recognizes both copied trees after refreshing just the wrapper and namespace.

1. After 21233 setup, before guest-forward preflight, copy the verified
   script into /root. With writers stopped, run as root.

   ```sh
   unshare --mount --propagation private python3 /root/s5.py seed
   ```

   This writes four synthetic lampos-* roots as the legacy user. They persist
   beyond this command. A second seed or an existing engine is refused.
2. Use the S1 pinned guest-forward procedure for preflight and keep.
   On the committed clone before reboot, with the pai account available,
   run the following as root.

   ```sh
   unshare --mount --propagation private python3 /root/s5.py kept
   ```

3. Require 16 matches against distinct originals (bytes, mode, UID, GID)
   and 8/8 launches. The process bind-mounts those four new roots directly,
   including the test executables, into its private view. The generated
   launchers, skill, token and listeners remain synthetic. Writes to the
   persistent Hermes and OpenClaw test homes survive the namespace, so
   discard this clone after verification. Do not reuse it for rollback.

These checks use regular files. They cannot clear the separate npm link
failure, prove retention of complete packages or certify production RPCs.
