#!/bin/bash
# Cài service tự bật/mute ampli theo âm thanh.  Chạy: sudo bash install_amp_auto.sh
set -e
[ "$(id -u)" = 0 ] || { echo "Hãy chạy bằng sudo"; exit 1; }
DIR="$(cd "$(dirname "$0")" && pwd)"

install -m 755 "$DIR/lamp_amp_auto.py" /usr/local/bin/lamp_amp_auto.py

cat > /etc/systemd/system/lamp-amp-auto.service <<'UNIT'
[Unit]
Description=Lamp HAT v2 - auto unmute TPA3138 when audio plays (MUTE_AMP = PB5)
After=sound.target
Before=lamp-lelamp.service

[Service]
Type=simple
# Bản ReSpeaker: Lite. Bản basic: thêm id card USB DAC, vd. Lite,lamp_dac
Environment=LAMP_AMP_CARDS=Lite
Environment=LAMP_AMP_HOLD=2.0
ExecStart=/usr/bin/python3 /usr/local/bin/lamp_amp_auto.py
Restart=always
RestartSec=1

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable --now lamp-amp-auto.service
systemctl --no-pager status lamp-amp-auto.service | head -5
echo "Xem log: journalctl -u lamp-amp-auto -f"
