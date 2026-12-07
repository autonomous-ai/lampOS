#!/bin/bash
# Cho web app test HAT tự chạy khi boot (cổng 8080). Chạy: sudo bash install_hat_test_service.sh
# Gỡ: sudo systemctl disable --now hat-test
set -e
[ "$(id -u)" = 0 ] || { echo "Hãy chạy bằng sudo"; exit 1; }
DIR="$(cd "$(dirname "$0")" && pwd)"
pkill -f "[p]ython3 $DIR/hat_test.py" || true

cat > /etc/systemd/system/hat-test.service <<UNIT
[Unit]
Description=Lamp HAT v2 hardware test web app (port 8080)
After=network-online.target sound.target

[Service]
Type=simple
ExecStart=/usr/bin/python3 $DIR/hat_test.py --port 8080
Restart=always
RestartSec=2

[Install]
WantedBy=multi-user.target
UNIT

systemctl daemon-reload
systemctl enable --now hat-test.service
sync
systemctl --no-pager status hat-test.service | head -4
