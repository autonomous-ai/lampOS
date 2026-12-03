# usage: holdsim-run.sh ID IP — wait for the factory result, then the hold simulation
D=$(cd "$(dirname "$0")" && pwd)  # this bench folder
ID=$1; IP=$2; D=$(dirname "$0"); O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8"; H=orangepi@$IP
P(){ sshpass -p orangepi ssh -n $O $H "echo orangepi | sudo -S -p '' sh -c '$1'" 2>/dev/null; }
last=
while :; do s=$(P "cat /var/lib/lamp-test/factory-run.status"); [ -n "$s" ] && [ "$s" != "$last" ] && { echo "$(date +%T) $s"; last=$s; }; case "$s" in PASS*|FAIL*) break;; esac; sleep 10; done
P "grep -E \"^(SERVO_STRESS|FACTORY_4H|RESULT_UNSET)\" /var/lib/lamp-test/factory.env"
case "$s" in PASS*) ;; *) echo "factory not PASS: no hold simulation"; exit 1;; esac
[ "$(sshpass -p orangepi ssh -n $O $H hostname)" = "lamp-$ID" ] || { echo wrong host; exit 1; }
echo "$(date +%T) letting the stress-test heat settle: 2 min"; sleep 120
sshpass -p orangepi scp -q $O $D/hold-sim.py $H:/tmp/hold-sim.py
P "cp /tmp/hold-sim.py /var/tmp/; : > /var/tmp/hold-sim.log; systemctl reset-failed hold-sim 2>/dev/null; systemd-run --unit=hold-sim --collect /bin/sh -c \"systemctl stop lamp-body; python3 /var/tmp/hold-sim.py 90 62; systemctl reset-failed lamp-body; systemctl start lamp-body\""
n=0
while :; do
  out=$(P "cat /var/tmp/hold-sim.log"); new=$(echo "$out" | tail -n +$((n+1))); [ -n "$new" ] && echo "$new"; n=$(echo "$out" | grep -c .)
  P "systemctl is-active -q hold-sim" || break
  sleep 20
done
echo "body: $(P "systemctl is-active lamp-body")"
