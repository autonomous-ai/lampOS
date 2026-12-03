# usage: st.sh ID IP — read-only lamp status, or a hotspot scan if it isn't at IP
D=$(cd "$(dirname "$0")" && pwd)  # this bench folder
SC=$D/lamp-check-ro.sh
O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$2
h=$(sshpass -p orangepi ssh $O $H hostname 2>/dev/null)
if [ "$h" != "lamp-$1" ]; then
  echo "at $2: '${h:-no answer}'"; K="-n -o UserKnownHostsFile=$HOME/.factory-lamp/kh-force-update -o ConnectTimeout=10"
  sshpass -p orangepi ssh $K orangepi@100.89.21.93 'P(){ echo orangepi | sudo -S -p "" "$@"; }; getent hosts lamp-'$1'.local; for i in 1 2; do P wpa_cli -i wlan0 scan >/dev/null; sleep 7; echo "hotspots: $(P wpa_cli -i wlan0 scan_results | grep -oE "lamp-[0-9a-f]{4}$" | sort -u | tr "\n" " ")"; done'
  exit
fi
sshpass -p orangepi scp -q ${O#-n } $SC $H:/tmp/lamp-check-ro.sh
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; hostname; uptime -p; P bash /tmp/lamp-check-ro.sh; echo; systemctl is-active lamp-voice lamp-eyes lamp-update factory-run 2>&1 | tr "\n" " "; echo; P grep -E "^(RESULT|INPUTS|HEAD|BURN)" /var/lib/lamp-test/factory.env | cut -c1-200; P jq -c "{verdict,finished_at,peak:.thermal.peak_c}" /var/lib/autonomous/burn-in.json 2>/dev/null || echo "no burn-in result"; echo "--- body"; P journalctl -u lamp-body -n 300 --no-pager -o cat | grep -iE "stand|tipped|refus" | tail -3 | cut -c1-200; rm -f /tmp/lamp-check-ro.sh'
