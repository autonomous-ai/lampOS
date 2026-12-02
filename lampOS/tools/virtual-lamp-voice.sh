#!/usr/bin/env bash
# The virtual lamp with its REAL voice on a Linux computer (h3, 1 Dec): the lamp, its 3D page, and a spoken turn through this
# computer's browser (the browser is the microphone and the speaker) on a team's one relay key.
#   lampOS/tools/virtual-lamp-voice.sh            build what is needed, ask for the key once, start
#   BUILD=no lampOS/tools/virtual-lamp-voice.sh   start without building (binaries from an earlier run)
# The key is typed by you at a hidden prompt (`lamp-sim keys set relay`) into ~/.config/lampos/voice-keys.toml, mode 0600;
# this script never reads, prints or passes it. Wear headphones the first time (the speaker feeds the microphone).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."          # the lampOS folder
[ "$(uname -s)" = Linux ] || { echo "virtual-lamp-voice: Linux only (on a Mac use the container)" >&2; exit 2; }
command -v node >/dev/null || { echo "virtual-lamp-voice: node is needed (version 20 or newer)" >&2; exit 2; }
BIN="$PWD/target/release"
if [ "${BUILD:-yes}" != no ]; then
  echo "building lamp-sim, the lamp's parts and the real voice (the first build takes a while)..."
  cargo build --release -q -p lamp-sim -p lamp-body -p lamp-control -p lamp-skills -p lamp-voice -p lamp-controls
fi
for part in lamp-sim lamp-body lamp-control lamp-skills lamp-voice lamp-controls; do
  [ -x "$BIN/$part" ] || { echo "virtual-lamp-voice: $BIN/$part is missing (run without BUILD=no)" >&2; exit 2; }
done
# Which keys are set (never a value). The relay key is the one this run needs.
if ! "$BIN/lamp-sim" voice-keys 2>&1 | grep -q '^relay\.key: set'; then
  echo
  echo "The team's relay key is not set. Type it at the hidden prompt (nothing shows as you type):"
  "$BIN/lamp-sim" keys set relay
fi
echo
echo "Starting. Open the page it prints, allow the microphone, and speak; the lamp answers through the page."
exec node sdk/js/examples/twin/try.js --lamp-sim "$BIN/lamp-sim" --bin-dir "$BIN" --page-audio --controls --real-voice=second "$@"
