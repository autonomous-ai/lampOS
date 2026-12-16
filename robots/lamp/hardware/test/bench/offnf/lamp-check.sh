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
if [ -e /dev/ttyACM0 ]; then systemctl stop lamp-body 2>/dev/null; python3 - <<'P'
import os, select, termios, time
fd=os.open("/dev/ttyACM0",os.O_RDWR|os.O_NOCTTY); t=termios.tcgetattr(fd); t[0]=0;t[1]=0;t[2]=termios.CS8|termios.CREAD|termios.CLOCAL;t[3]=0;t[4]=t[5]=termios.B1000000; termios.tcsetattr(fd,termios.TCSANOW,t)
def x(i,a,n):
    p=[0xFF,0xFF,i,4,2,a,n]; p.append((~sum(p[2:]))&0xFF); termios.tcflush(fd,termios.TCIOFLUSH); os.write(fd,bytes(p)); b=b""; e=time.time()+0.1
    while len(b)<6+n and time.time()<e:
        if select.select([fd],[],[],0.02)[0]: b+=os.read(fd,64)
    k=b.find(b"\xff\xff")
    if k<0 or len(b)<k+6+n: return None
    d=b[k+5:k+5+n]; return d[0]|(d[1]<<8) if n==2 else d[0]
for i in range(1,6):
    o=x(i,31,2); o=None if o is None else (-(o&0x7ff) if o&0x800 else o)
    print(f"servo {i}: pos {x(i,56,2)} offset {o} limits {x(i,9,2)}-{x(i,11,2)}")
P
systemctl start lamp-body 2>/dev/null; else echo "NO /dev/ttyACM0"; fi
