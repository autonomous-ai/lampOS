#!/bin/bash
echo "== $(hostname) up $(cut -d. -f1 /proc/uptime)s: powering off"
systemd-run --on-active=2 --collect systemctl poweroff >/dev/null 2>&1
