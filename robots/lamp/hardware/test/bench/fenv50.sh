# usage: fenv50.sh ID IP — factory env only, rerun at 50 on accel-50 firmware; no burn-in, no reset
D=$(dirname "$0"); ID=$1; IP=$2; O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
st(){ sshpass -p orangepi ssh $O $H "echo orangepi | sudo -S -p '' cat /var/lib/lamp-test/factory-run.status" 2>/dev/null; }
bash "$D/fenv.sh" $ID $IP </dev/null || { echo "STOPPED: the factory run did not start: left on, not reset"; exit 1; }
s=$(st)
if [[ $s == FAIL*"arm stand"* ]] && sshpass -p orangepi ssh $O $H "echo orangepi | sudo -S -p '' tail -40 /var/lib/lamp-test/factory-run.log" | grep -q "read back as \[(1, 50"; then echo "accel-50 firmware: rerunning at 50"; bash "$D/frun50.sh" $ID $IP </dev/null | tail -8; s=$(st); fi
sshpass -p orangepi ssh $O $H "echo orangepi | sudo -S -p '' grep -E '^(SPEAKER_LEVEL|LAMP_VOLUME|INPUTS|HEAD_PAD_LINES|RESULT_UNSET)=' /var/lib/lamp-test/factory.env"
echo "FINAL: $s"
