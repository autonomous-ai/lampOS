# usage: fenv.sh ID IP — factory env only, watched to PASS or FAIL, its results saved (../tools/results.py); exit 1 when the run did not start
D=$(dirname "$0"); O="-n -o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=6"; H=orangepi@$2
h=$(sshpass -p orangepi ssh $O $H hostname 2>/dev/null); [ "$h" = "lamp-$1" ] || { echo "at $2: '${h:-no answer}', not lamp-$1; not started"; exit 1; }
bash "$D/frun.sh" "$1" "$2" </dev/null || { echo "STOPPED: the factory run did not start (no result read)"; exit 1; }
last=
for i in $(seq 900); do
  s=$(sshpass -p orangepi ssh $O $H 'echo orangepi | sudo -S -p "" cat /var/lib/lamp-test/factory-run.status' 2>/dev/null)
  [ -n "$s" ] && [ "$s" != "$last" ] && { echo "$(date +%T) $s"; last=$s; }
  case "$s" in PASS*|FAIL*) break;; esac
  sleep 4
done
sshpass -p orangepi ssh $O $H 'P(){ echo orangepi | sudo -S -p "" "$@"; }; P grep -E "^(HEAD_PAD_LINES|SPEAKER_LEVEL|INPUTS|HEAD_REST|CAMERA_4B|SERVO_ACCEL_CAP|BUILD)=" /var/lib/lamp-test/factory.env | cut -c1-160; echo "body: $(systemctl is-active lamp-body)"; P journalctl -u lamp-body -n 60 --no-pager -o cat | tail -1 | cut -c1-180'; rc=$?
python3 "$D/../tools/results.py" save "$1" "$2"
exit $rc
