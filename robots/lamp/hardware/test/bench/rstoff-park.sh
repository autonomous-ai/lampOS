# usage: rstoff-park.sh (lead ordered reset + off, record not PASS) ID IP — factory reset over the office Wi-Fi, then opidev1 checks it over its hotspot and powers it off
L=${TMPDIR:-/tmp}/.opidev1.lock
until mkdir "$L" 2>/dev/null; do sleep 3; done; trap 'rmdir "$L"' EXIT
ID=$1; KIT=$(cd "$(dirname "$0")" && pwd)/park
O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; K="-o UserKnownHostsFile=$HOME/.factory-lamp/kh-force-update -o StrictHostKeyChecking=accept-new -o StrictHostKeyChecking=accept-new -o ConnectTimeout=10"; J=orangepi@192.168.111.176
# opidev1 is on Wi-Fi and drops out for a minute or so at a time.
for f in lamp-check.sh lamp-okoff.sh lamp-okoff-run.sh; do
  sent=; for t in 1 2 3 4 5 6 7 8; do sshpass -p orangepi ssh $K $J "cat > /tmp/$f" < $KIT/$f && { sent=1; break; }; sleep 15; done
  [ -n "$sent" ] || { echo "cannot reach opidev1"; exit 1; }
done
seen=; for i in $(seq 25); do
  sshpass -p orangepi ssh -n $K $J 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P wpa_cli -i wlan0 scan >/dev/null; sleep 7; P wpa_cli -i wlan0 scan_results' 2>/dev/null | grep -q "lamp-$ID\$" && { seen=1; break; }; sleep 3
done
[ -n "$seen" ] || { echo "no lamp-$ID hotspot after the reset"; exit 1; }
echo "lamp-$ID hotspot up"
sshpass -p orangepi ssh -n $K $J "echo orangepi | sudo -S -p '' sh -c 'rm -f /tmp/lamp-okoff.log; systemd-run --unit=lamp-okoff-$ID --collect /bin/bash /tmp/lamp-okoff-run.sh $ID'" >/dev/null 2>&1
sleep 20; for i in $(seq 40); do r=$(sshpass -p orangepi ssh -n $K -o ConnectTimeout=5 $J "grep -q '== back' /tmp/lamp-okoff.log && cat /tmp/lamp-okoff.log" 2>/dev/null) && [ -n "$r" ] && break; sleep 6; done
echo "${r:-opidev1 not back yet}"
