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
