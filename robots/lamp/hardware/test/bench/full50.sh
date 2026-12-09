# usage: full50.sh ID IP — full round; if the arm stand stops on the accel-50 read-back, rerun at 50; finish only on PASS
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
st(){ sshpass -p orangepi ssh $O $H "echo orangepi | sudo -S -p '' cat /var/lib/lamp-test/factory-run.status" 2>/dev/null; }
bash "$D/fenv.sh" $ID $IP </dev/null || { echo "STOPPED: the factory run did not start: left on, not reset"; exit 1; }
s=$(st)
if [[ $s == FAIL*"arm stand"* ]] && sshpass -p orangepi ssh $O $H 'echo orangepi | sudo -S -p "" tail -40 /var/lib/lamp-test/factory-run.log' 2>/dev/null | grep -q "read back as \[(1, 50"; then
  echo "accel-50 firmware: rerunning at 50"; bash "$D/frun50.sh" $ID $IP </dev/null | tail -8; [ "${PIPESTATUS[0]}" = 0 ] || { echo "STOPPED: the rerun at 50 did not start"; exit 1; }; s=$(st)
fi
case "$s" in PASS*) bash "$D/finish.sh" $ID $IP;; *) echo "STOPPED: factory '$s', left on, not reset"; exit 1;; esac
