set -e
command -v tailscale >/dev/null || curl -fsSL https://tailscale.com/install.sh | sh >/tmp/ts-install.log 2>&1
[ -e /dev/net/tun ] || { sed -i 's/^FLAGS=.*/FLAGS="--tun=userspace-networking"/' /etc/default/tailscaled; grep -q '^FLAGS=' /etc/default/tailscaled || echo 'FLAGS="--tun=userspace-networking"' >> /etc/default/tailscaled; echo "no TUN: userspace mode"; }
systemctl enable tailscaled >/dev/null 2>&1; systemctl restart tailscaled; sleep 3
tailscale up --auth-key="$(cat /tmp/tskey)" --hostname=lamp-1aab
rm -f /tmp/tskey
tailscale ip -4; tailscale status | head -3
