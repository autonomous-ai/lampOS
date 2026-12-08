#!/bin/bash
# Cài service quạt theo nhiệt độ.  Chạy: sudo bash install_fan.sh
# Trong chroot của imager: bỏ dòng "systemctl restart" (chỉ cần enable).
set -e
[ "$(id -u)" = 0 ] || { echo "Hãy chạy bằng sudo"; exit 1; }
DIR="$(cd "$(dirname "$0")" && pwd)"

install -d /usr/local/lib/lamp-hat
install -m 644 "$DIR/../drivers/hat_fan.py" /usr/local/lib/lamp-hat/hat_fan.py
install -m 755 "$DIR/lamp_fan.py" /usr/local/bin/lamp_fan.py

cat > /etc/systemd/system/lamp-fan.service <<'UNIT'
[Unit]
Description=Lamp HAT v2 - fan control by SoC temperature (PWM PD5, inverted)
DefaultDependencies=no
After=sysinit.target
Before=lamp-lelamp.service

[Service]
Type=simple
ExecStart=/usr/bin/python3 /usr/local/bin/lamp_fan.py
Restart=always
RestartSec=1

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable lamp-fan.service
# restart (không dùng "enable --now"): nếu service đang chạy bản cũ, --now KHÔNG nạp code mới
systemctl restart lamp-fan.service
systemctl --no-pager status lamp-fan.service | head -5
