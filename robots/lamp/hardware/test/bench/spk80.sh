[ "$(hostname)" = lamp-dbda ] || exit 1
SPK_UNIT=pai-cmedia-speaker.service
if [ ! -f "/etc/systemd/system/$SPK_UNIT" ]; then
  SPK_UNIT=lamp-cmedia-speaker.service
fi
D=/etc/systemd/system/$SPK_UNIT.d; mkdir -p $D
cat > $D/zz-factory-speaker.conf <<'C'
[Service]
ExecStart=
ExecStart=-/bin/sh -c 'head -c 64 /dev/zero | aplay -q -D device_speaker -t raw -f S16_LE -c 2 -r 16000 -'
ExecStart=/usr/bin/amixer -q -c device_cmedia sset Speaker 80%
C
systemctl daemon-reload
amixer -q -c device_cmedia sset Speaker 80%
echo "hw now: $(amixer -c device_cmedia sget Speaker | grep -o '\[[0-9]*%\] \[[-0-9.]*dB\]' | head -1)  lamp volume: $(amixer -c allwinnerhdmi cget name='Speaker Playback Volume' | grep -o ': values=.*')"
