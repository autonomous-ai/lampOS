#!/bin/sh
# Only in the disposable, disconnected test container.
set -eu
test "$PWD" = /fixture
test -f /run/.containerenv || test -f /.dockerenv
test "$(uname -m)" = aarch64
test "$(cat /sys/fs/cgroup/memory.max)" = 805306368
test "$(cat /sys/fs/cgroup/memory.swap.max)" = 0
root=/var/lib/pai-codex
export HOME=$root/home CODEX_HOME=$root/home PAI_HERMES_TOKEN=fixture
export PATH=/var/lib/pai-openclaw/node/bin:/usr/bin:/bin
if [ "$(id -u)" = 0 ]; then
    /usr/sbin/useradd --system --user-group --home-dir /var/lib/pai-tasks --shell /usr/sbin/nologin pai
    install -d -m700 -o pai -g pai "$root" "$HOME" "$root/work" "$root/work/test"
    npm=$root/npm/node_modules/@openai
    mkdir -p "$npm/codex" "$npm/codex-linux-arm64" /var/lib/pai-openclaw/node /etc/pai
    tar xzf node.tgz --strip-components=1 -C /var/lib/pai-openclaw/node node-v24.22.2-linux-arm64/bin/node
    tar xzf codex.tgz --strip-components=1 -C "$npm/codex"
    tar xzf arm.tgz --strip-components=1 -C "$npm/codex-linux-arm64"
    rm node.tgz codex.tgz arm.tgz
    printf 'id="reachy-mini"\nname="Test Mini"\n[voice]\n' >/etc/pai/robot.toml
    echo 'I am Test Mini. See robot.toml for my parts.' >/etc/pai/ROBOT.md
    cp config.toml "$HOME/"
    cp /etc/pai/ROBOT.md "$HOME/AGENTS.md"
    echo "Read /etc/pai/robot.toml for this robot’s parts and limits." >>"$HOME/AGENTS.md"
    exec setpriv --reuid=pai --regid=pai --clear-groups sh /fixture/turn.sh "$@"
fi
test "$(id -un)" = pai
cd "$root/work/test"
node /fixture/model.mjs &
model=$!
trap 'kill "$model" 2>/dev/null || :' EXIT
until test -s /tmp/model-ready; do kill -0 "$model"; sleep 0.2; done
echo "Debian $(cat /etc/debian_version) $(uname -m) user=$(id -un) cap=$(cat /sys/fs/cgroup/memory.max)" >&2
node "$root/npm/node_modules/@openai/codex/bin/codex.js" "$@" </dev/null >events
grep -qx 'oom_kill 0' /sys/fs/cgroup/memory.events
grep -q '"type":"turn.completed"' events
cat events
echo "Container peak including extraction and cache, bytes=$(cat /sys/fs/cgroup/memory.peak)" >&2
