#!/bin/bash
# On a lamp, as root: read-only check, then power off on the lead's order whatever the checks say.
# Park variant: "reset and turn it off" for a lamp whose factory record is not PASS; the record stays as it is.
bash /tmp/lamp-check.sh
bad=""
for id in 01da:5875 0d8c:0014 1a86:55d3 4c4a:4155; do lsusb | grep -q $id || bad="$bad missing-$id"; done
grep -q "^PASS" /var/lib/lamp-test/factory-run.status 2>/dev/null || bad="$bad factory-not-passed"
test -e /var/lib/lampos-setup/done && bad="$bad still-set-up"
SPK_UNIT=pai-cmedia-speaker.service
if [ ! -f "/etc/systemd/system/$SPK_UNIT" ]; then
  SPK_UNIT=lamp-cmedia-speaker.service
fi
grep -qs "sset Speaker" /etc/systemd/system/$SPK_UNIT.d/*.conf || bad="$bad no-speaker-level"
echo "VERDICT: powered off on the lead's order (not a ship verdict); notes:${bad:- none}"; systemctl poweroff
