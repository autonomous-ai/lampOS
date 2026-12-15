# usage: finish.sh ID IP — burn-in, record it, then rst.sh (SEN63C gate, guarded reset, power off). Goes on only on a pass or a
# heat-only failure, judged as remote/burnrec.sh judges it; stops on anything else (an INCOMPLETE soak too), USB not 4/4, or no measured peak.
D=$(dirname "$0"); ID=$1; IP=$2
O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$IP
bash "$D/burn.sh" $ID $IP </dev/null || { echo "STOPPED: burn-in did not run"; exit 1; }
r=$(sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P jq -r "[.verdict,.memory.status,.storage.status,.thermal.status,.thermal.peak_c,(.memory.mismatches // 0)]|@tsv" /var/lib/autonomous/burn-in.json; lsusb | grep -cE "01da:5875|0d8c:0014|1a86:55d3|4c4a:4155"' 2>/dev/null)
read -r v mem sd th peak mm usb <<<"$(echo $r)"
echo "parsed: verdict=$v memory=$mem storage=$sd thermal=$th peak=$peak usb=$usb/4"
kind=other
if [ "$v" = PASS ]; then kind=pass
elif [ "$th" = FAIL ] && [ "$sd" = PASS ] && { [ "$mem" = PASS ] || [ "$mem" = STOPPED ]; } && [ "$mm" = 0 ]; then kind=heat; fi
echo "burn-in: $kind"
[ "$kind" != other ] && [ "$usb" = 4 ] && [ "${peak%.*}" -gt 0 ] 2>/dev/null || { echo "STOPPED: left on, not reset"; exit 1; }
n=$(sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P bash /home/orangepi/factory-run.sh note '$ID' BURN_IN='$v' BURN_IN_PEAK_C='$peak' "BURN_IN_DETAIL=memory '$mem' ('$mm'), storage '$sd', thermal '$th'"; P grep -E "^BURN_IN" /var/lib/lamp-test/factory.env | tr "\n" " "' 2>/dev/null); echo "record: $n"
bash "$D/rst.sh" $ID $IP </dev/null  # SEN63C gate, PASS check, guarded reset, hotspot check and power-off
