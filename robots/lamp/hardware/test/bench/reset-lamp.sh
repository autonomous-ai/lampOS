# usage: reset-lamp.sh ID IP MODE — the factory reset over ssh through remote/reset.sh (MODE pass, ship or any);
# exit 0 only when the lamp says its reset unit started. Gates (SEN63C, burn-in) are the caller's. Its test results
# are saved first (../tools/results.py); a lamp whose results did not reach this Mac is not reset.
D=$(cd "$(dirname "$0")" && pwd); ID=$1; IP=$2; MODE=$3
O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"
python3 "$D/../tools/results.py" save "$ID" "$IP"
case $? in 0|2|3) ;; *) echo "lamp-$ID not reset: its test results are not saved on this Mac"; exit 1;; esac  # 2: the backend gets them later; 3: none to save
r=$(sshpass -p orangepi ssh $O orangepi@$IP "bash -s -- $ID $MODE" < "$D/remote/reset.sh" 2>/dev/null | grep '^RESET|' | tail -1)
IFS='|' read -r _ k why <<<"$r"
if [ "$k" = started ]; then echo "$why reset-started"; else echo "lamp-$ID not reset: ${why:-no answer from $IP}"; exit 1; fi
