set -u
[ "$(hostname)" = lamp-1aab ] || { echo "wrong host $(hostname)"; exit 1; }
systemctl stop lamp-update.service lamp-update.timer 2>/dev/null
systemctl stop lampos-setup-done.path 2>/dev/null
systemctl stop lampos.target 2>/dev/null
U=$(systemctl list-unit-files --no-legend 'lamp-*' 'lampos-*' 'lampos.*' | awk '{print $1}')
for u in $U; do systemctl stop "$u" 2>/dev/null; systemctl disable "$u" >/dev/null 2>&1
  d=/etc/systemd/system/$u.d; mkdir -p "$d"; printf '[Unit]\nConditionPathExists=!/etc/lampos-disabled\n' > "$d/zz-lampos-disabled.conf"; done
touch /etc/lampos-disabled
systemctl daemon-reload
echo "units held: $(echo $U | wc -w)"
echo "still active: $(systemctl list-units --no-legend --state=active 'lamp-*' 'lampos-*' 'lampos.*' | awk '{print $1}' | tr '\n' ' ')"
hostnamectl set-hostname doggy-1aab
sed -i 's/\blamp-1aab\b/doggy-1aab/g' /etc/hosts; grep -q doggy-1aab /etc/hosts || echo "127.0.1.1 doggy-1aab" >> /etc/hosts
tailscale set --hostname=doggy-1aab 2>&1
echo "hostname: $(hostname)  hosts: $(grep doggy /etc/hosts | tr '\n' ' ')"
systemd-run --on-active=3 --collect systemctl reboot >/dev/null && echo "rebooting in 3 s"
