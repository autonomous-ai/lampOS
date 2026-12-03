# usage: sench.sh ID — opidev1 joins lamp-ID's hotspot and reads its SEN63C (read-only)
L=${TMPDIR:-/tmp}/.opidev1.lock
until mkdir "$L" 2>/dev/null; do sleep 3; done; trap 'rmdir "$L"' EXIT
ID=$1; KIT=$(dirname "$0")/stress
K="-o UserKnownHostsFile=$HOME/.factory-lamp/kh-force-update -o StrictHostKeyChecking=accept-new -o ConnectTimeout=10"; J=orangepi@192.168.111.176
for f in lamp-sen.sh lamp-sen-run.sh servo-stress.py; do sshpass -p orangepi ssh $K $J "cat > /tmp/$f" < $KIT/$f || { echo "cannot reach opidev1"; exit 1; }; done
sshpass -p orangepi ssh -n $K $J "echo orangepi | sudo -S -p '' sh -c 'rm -f /tmp/lamp-sen.log; systemd-run --unit=lamp-sen-$ID --collect /bin/bash /tmp/lamp-sen-run.sh $ID'" >/dev/null 2>&1
sleep 20; for i in $(seq 40); do r=$(sshpass -p orangepi ssh -n $K -o ConnectTimeout=5 $J "grep -q '== back' /tmp/lamp-sen.log && cat /tmp/lamp-sen.log" 2>/dev/null) && [ -n "$r" ] && break; sleep 6; done
echo "${r:-opidev1 not back yet}"
