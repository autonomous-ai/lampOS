# usage: burn.sh ID IP — burn-in --quick only, watched to its verdict; exit 1 when it did not end within the watch
D=$(cd "$(dirname "$0")" && pwd)  # this bench folder
T=$D/../tools
O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$2
h=$(sshpass -p orangepi ssh -n $O $H hostname 2>/dev/null); [ "$h" = "lamp-$1" ] || { echo "at $2: '${h:-no answer}', not lamp-$1; not started"; exit 1; }
sshpass -p orangepi scp -q $O $T/burn-in.sh $H:/home/orangepi/ || { echo "copy failed"; exit 1; }
sshpass -p orangepi ssh -n $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; chmod +x /home/orangepi/burn-in.sh; which memtester stress; for z in /sys/class/thermal/thermal_zone*/temp; do cat $z; done | sort -n | tail -1 | sed "s/^/start temp mC: /"; P rm -f /var/lib/autonomous/burn-in.json; P systemctl reset-failed lamp-burn-in 2>/dev/null; P systemd-run --unit=lamp-burn-in --collect /home/orangepi/burn-in.sh --quick'
sleep 5
for i in $(seq 120); do
  s=$(sshpass -p orangepi ssh -n $O $H 'systemctl is-active lamp-burn-in' 2>/dev/null)
  case "$s" in active|activating|"") sleep 5;; *) break;; esac
done
case "$s" in active|activating|"") echo "STOPPED: the burn-in did not end within the watch (${s:-no answer from the lamp}); result not read"; exit 1;; esac
sshpass -p orangepi ssh -n $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P jq -c "{verdict,memory:.memory.status,mismatches:.memory.mismatches,storage:.storage.status,thermal:.thermal}" /var/lib/autonomous/burn-in.json; P tail -9 /var/lib/autonomous/burn-in.log; echo "usb: $(lsusb | grep -cE "01da:5875|0d8c:0014|1a86:55d3|4c4a:4155")/4"; systemctl is-active lamp-body lamp-voice lamp-eyes | tr "\n" " "; echo; rm -f /home/orangepi/burn-in.sh'
