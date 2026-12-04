D=$(dirname "$0"); O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"
for pair in 0ee9:192.168.111.111 609a:192.168.111.153; do id=${pair%:*}; ip=${pair#*:}
  sshpass -p orangepi ssh $O orangepi@$ip 'P(){ echo orangepi | sudo -S -p "" "$@"; }; h=$(hostname); [ "$h" = lamp-'$id' ] || { echo "wrong host $h"; exit 1; }; P bash /home/orangepi/factory-run.sh note '$id' BURN_IN=FAIL BURN_IN_PEAK_C=87; P grep -c "^BURN_IN=FAIL" /var/lib/lamp-test/factory.env; P systemctl stop lampos-setup-done.path; P systemctl stop lampos.target $(systemctl show lampos.target -p ConsistsOf --value); P systemd-run --no-block --collect --unit=lamp-setup-wipe --property=Type=oneshot /opt/lampOS/setup/current/lamp-setup reset-now --plan /etc/lampOS/setup/reset-plan.json --enable >/dev/null 2>&1; echo "$h reset-started"' 2>&1 | tail -2
done
for pair in 0ee9:192.168.111.111 609a:192.168.111.153; do bash "$D/rstoff.sh" ${pair%:*} ${pair#*:}; done
