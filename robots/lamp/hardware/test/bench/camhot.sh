# usage: camhot.sh ID — opidev1 joins lamp-ID's hotspot, checks its camera and grabs one frame (cam/cam-ID.jpg)
S=$(cd "$(dirname "$0")" && pwd); L=${TMPDIR:-/tmp}/.opidev1.lock
until mkdir "$L" 2>/dev/null; do sleep 3; done; trap 'rmdir "$L"' EXIT
ID=$1; K="-o UserKnownHostsFile=$HOME/.factory-lamp/kh-force-update -o StrictHostKeyChecking=accept-new -o ConnectTimeout=10"; J=orangepi@192.168.111.176
for f in lamp-cam-run.sh camchk.sh; do sshpass -p orangepi ssh $K $J "cat > /tmp/$f" < $S/cam/$f || { echo "cannot reach opidev1"; exit 1; }; done
sshpass -p orangepi ssh -n $K $J "rm -f /tmp/cam-$ID.jpg; echo orangepi | sudo -S -p '' sh -c 'rm -f /tmp/lamp-cam.log; systemd-run --unit=lamp-cam-$ID --collect /bin/bash /tmp/lamp-cam-run.sh $ID'" >/dev/null 2>&1
sleep 20; for i in $(seq 40); do r=$(sshpass -p orangepi ssh -n $K -o ConnectTimeout=5 $J "grep -q '== back' /tmp/lamp-cam.log && cat /tmp/lamp-cam.log" 2>/dev/null) && [ -n "$r" ] && break; sleep 6; done
echo "${r:-opidev1 not back yet}"
sshpass -p orangepi scp -q $K $J:/tmp/cam-$ID.jpg $S/cam/cam-$ID.jpg 2>/dev/null && echo "frame on Mac: $S/cam/cam-$ID.jpg"
