# Codex on Reachy Mini Wireless

[Tiếng Việt](README_vi.md) · [Product installer](../../../lampOS/docs/install.md) · [Task routing](../../../lampOS/docs/tasks.md)

Use this optional step after the signed Reachy install and owner setup. Keep
Pollen’s Debian image and daemon. First check voice, camera and audio without
an agent. Reserve the robot and use its lock for live checks.

## Account and budget

- Use the installer’s non-login lampOS service account `lampos`, separate from
  Pollen and the operator. Codex shares this host UID with lamp-tasks. Its
  wrapper creates private user, mount and PID namespaces per task. A separate
  Codex-only host UID would need launcher and file-permission changes.
- The service home is `/var/lib/lampos-tasks`. The updater owns the layout of
  `/var/lib/lampos-codex` (0700, owned by `lampos`). It installs under `npm/`.
  Each run gets a fresh tmpfs at `home/` for HOME and CODEX_HOME, with pinned
  config and, on a two-file robot, AGENTS.md. Each spoken task gets a temporary
  folder under `work/`. Keep personal logins and API keys out of these paths.
- [R4](https://github.com/autonomous-ai/lampOS/issues/10751#issuecomment-7733524869)
  measured Codex 0.177.4 at 401 MiB installed and 145 MiB peak RSS on one
  short loopback task. The updater currently pins **0.174.0** with Node
  24.22.2. Use the release pins. Check again with Pollen active.
- [limits.conf](limits.conf) starts reclaim at 512 MiB, caps the **whole
  lamp-tasks service** at 768 MiB and allows no swap. This leaves 3.25 GiB
  of nominal 4 GiB outside this budget. The cap covers the supervisor,
  workers and caches together. It excludes the updater and other gateways.
  An OOM can end a task or restart the service. Start with one short task.

## Install

On the robot, from the checkout root, check Debian 13 arm64, cgroup v2,
at least 2 GiB available on /var/lib and 1 GiB MemAvailable **after** the
other components are installed. Check that Harness, the OpenClaw Node
runtime, the lamp-cloud model forwarder and the signed updater are ready.

```sh
dpkg --print-architecture
cat /etc/debian_version
grep -w memory /sys/fs/cgroup/cgroup.controllers
df -h /var/lib
grep MemAvailable /proc/meminfo
id lampos
sudo -u lampos /var/lib/lampos-openclaw/node/bin/node --version
systemctl is-active lamp-cloud lamp-update lamp-tasks
systemctl show lamp-tasks -p User -p Group
```

When tasks are idle, install the drop-in on this Reachy only. Record the
previous agent choice. Stop if an existing drop-in would be overwritten.

```sh
(
  set -eu
  dst=/etc/systemd/system/lamp-tasks.service.d/90-reachy-codex.conf
  sudo test ! -e "$dst"
  sudo install -D -m 0644 robots/reachy-mini/codex/limits.conf "$dst"
  sudo systemctl daemon-reload
  sudo systemctl restart lamp-tasks
  systemctl show lamp-tasks -p MemoryHigh -p MemoryMax -p MemorySwapMax
)
```

Expect 536870912, 805306368 and 0 bytes respectively. In the paired app,
request **Install Codex** once (`update/engine_install`, engine `codex`).
The product setting `LAMP_CODEX_ON_LAMP=tap` permits the request. Wait for
the updater’s next eligible round and Harness one-shot. When installed,
select Codex as the robot’s default agent. Check the app reports
`default=codex` and `gateway=ready`. Leave the signed wrapper intact.

## Verify a live round trip

```sh
sudo -u lampos test -x /usr/local/bin/codex
sudo -u lampos test -x /usr/local/lib/lampos/codex-ns
cg=$(systemctl show lamp-tasks -p ControlGroup --value)
test -n "$cg" && cat "/sys/fs/cgroup$cg/memory.events"
systemctl show lamp-tasks -p NRestarts -p MemoryCurrent -p MemoryPeak
```

Ask the robot to **delegate to Codex on this robot** the task “Return the
sum of 173 and 294 as digits only.” Confirm the hand-off. Require a new
Codex start for this turn, a completed app task with **467**, and the
spoken answer. An immediate Voice answer alone does not count.

```sh
sudo journalctl -u lamp-tasks --since '3 min ago' -g 'codex: task .* started as' --no-pager
pgrep -u lampos -x codex
systemctl show lamp-tasks -p NRestarts -p MemoryCurrent -p MemoryPeak
test -n "$cg" && cat "/sys/fs/cgroup$cg/memory.events"
systemctl is-active lamp-tasks reachy-mini-daemon
```

lamp-tasks checks the installed wrapper and starts one
`/usr/local/bin/codex exec --json --skip-git-repo-check` per spoken task.
The wrapper starts Node and the pinned CLI. The adapter returns the final
agent message on turn completion. With no other work, expect no remaining
Codex PID (pgrep exits 1), no new OOM kills or restarts, and normal Pollen
operation. If any check fails, stop agent trials, restore the prior default
and keep the voice-only result separate. To undo just this budget while
idle, remove only the drop-in created above, reload systemd and restart
lamp-tasks. Leave the updater’s files alone.

## Reproduce the container check

On M2 with Podman or Docker, Python 3, curl, tar, Rust and cgroup v2, run
from the repository root with the container machine already running.

```sh
cd lampOS
CARGO_BUILD_JOBS=2 cargo test --locked -p lamp-agent-gateway --test reachy_codex -- --ignored --nocapture --test-threads=2
```

The host adapter sends a spoken turn into an isolated Debian 13 arm64
container with the hard cap and no swap. The fixture verifies downloaded
Node and npm payloads against repository pins, runs the CLI as `lampos`
without external networking, and checks the model received the task and
robot guidance. A local Responses fixture returns `REACHY_OK_9284`.
The test requires turn completion, the exact answer, no OOM kill and
child cleanup. Container peak includes extraction and page cache.
The fixture substitutes the app install, namespace wrapper and model.
The live check above covers the actual services, permissions and hardware.
