#!/bin/bash
# Read-only lamp check (as root).
echo "build: $(jq -r .installed.sequence /var/lib/lampos-update/state.json)  updater: $(readlink /opt/lampOS/update/current | cut -c1-12)  up: $(cut -d. -f1 /proc/uptime)s"
echo "usb: $(lsusb | grep -iv hub | cut -c24- | cut -d' ' -f1 | tr '\n' ' ')"
for id in 01da:5875 0d8c:0014 1a86:55d3 4c4a:4155; do lsusb | grep -q $id || echo "MISSING $id"; done
SPK_UNIT=pai-cmedia-speaker.service
if [ ! -f "/etc/systemd/system/$SPK_UNIT" ]; then
  SPK_UNIT=lamp-cmedia-speaker.service
fi
SD=/etc/systemd/system/$SPK_UNIT.d
echo "speaker: $(amixer -c device_cmedia sget Speaker 2>&1 | grep -o '\[[0-9]*%\]' | head -1) service $(systemctl show "$SPK_UNIT" -p Result --value); drop-ins: $(ls $SD 2>/dev/null | tr '\n' ' ')"
echo "body: $(systemctl is-active lamp-body) lamp.env: $(test -f /etc/lampOS/body/lamp.env && echo yes || echo NO) body drop-ins: $(ls /etc/systemd/system/lamp-body.service.d 2>/dev/null | tr '\n' ' ')"
echo "factory: $(cat /var/lib/lamp-test/factory-run.status 2>/dev/null || echo 'no record')"
grep -E "^(HEAD_PAD_LINES|CAMERA_4B|SPEAKER_LEVEL|SERVO_ACCEL_CAP|RESULT_UNSET|BUILD)=" /var/lib/lamp-test/factory.env 2>/dev/null | cut -c1-120
echo "set-up: $(test -e /var/lib/lampos-setup/done && echo YES || echo no) wifi saved: $(grep -c ssid= /etc/wpa_supplicant/wpa_supplicant-wlan0.conf 2>/dev/null || echo 0)"
echo "temp: $(( $(cat /sys/class/thermal/thermal_zone0/temp)/1000 ))C"
