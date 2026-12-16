#!/bin/bash
# On a lamp, as root: read-only check, then power off only if everything is ok.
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
grep -qs "device_cmedia ] && exit 0" /etc/systemd/system/$SPK_UNIT.d/*.conf || bad="$bad no-boot-wait"
if [ -z "$bad" ]; then echo "VERDICT: all ok (left on)"; else echo "VERDICT: NOT ok:$bad"; fi
