#!/bin/bash
# Runtime baseline transition for #9199. Preserves all integration binaries and evidence.
set -eu
S=/run/systemd/system
TAG=zzz-core-loop.conf
sudo -n systemctl stop pai-world 2>/dev/null || true
for u in pai-voice pai-policy pai-skills; do
  sudo -n rm -f "$S/$u.service.d/$TAG"
done
sudo -n rm -f "$S/pai-world.service"
sudo -n systemctl daemon-reload
sudo -n systemctl restart pai-policy pai-skills pai-voice
# systemctl restart waits for each unit's startup job. Verify separately before playback.
echo baseline_transition_complete
