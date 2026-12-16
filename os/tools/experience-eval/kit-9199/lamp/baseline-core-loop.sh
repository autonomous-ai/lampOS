#!/bin/bash
# Runtime baseline transition for #9199. Preserves all integration binaries and evidence.
set -eu
S=/run/systemd/system
TAG=zzz-core-loop.conf
sudo -n systemctl stop lamp-world 2>/dev/null || true
for u in lamp-voice lamp-policy lamp-skills; do
  sudo -n rm -f "$S/$u.service.d/$TAG"
done
sudo -n rm -f "$S/lamp-world.service"
sudo -n systemctl daemon-reload
sudo -n systemctl restart lamp-policy lamp-skills lamp-voice
# systemctl restart waits for each unit's startup job. Verify separately before playback.
echo baseline_transition_complete
