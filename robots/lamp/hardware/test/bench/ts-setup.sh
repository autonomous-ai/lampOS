#!/bin/bash
# run as root: install tailscale (userspace networking, no TUN on sun60iw2), join with the key in /dev/shm/tsk
exec >/var/tmp/ts-setup.log 2>&1; set -x
echo 'Acquire::ForceIPv4 "true";' > /etc/apt/apt.conf.d/99ts-ipv4
command -v tailscale || sh /tmp/ts-install.sh
rm -f /etc/apt/apt.conf.d/99ts-ipv4
sed -i 's/^FLAGS=.*/FLAGS="--tun=userspace-networking"/' /etc/default/tailscaled
grep -q '^FLAGS=' /etc/default/tailscaled || echo 'FLAGS="--tun=userspace-networking"' >> /etc/default/tailscaled
systemctl enable tailscaled; systemctl restart tailscaled; sleep 5
# the auth key must never reach the trace or argv: trace off, and tailscale reads the file itself
{ set +x; } 2>/dev/null
tailscale up --auth-key=file:/dev/shm/tsk --hostname="$(hostname)"; rc=$?
rm -f /dev/shm/tsk
set -x
tailscale ip -4; echo "TS_DONE rc=$rc"
