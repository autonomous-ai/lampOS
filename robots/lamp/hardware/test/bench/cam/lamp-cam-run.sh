#!/bin/bash
exec >/tmp/lamp-cam.log 2>&1
KH=/tmp/lamp-off-kh; L="orangepi@192.168.100.1"; O="-o UserKnownHostsFile=$KH -o StrictHostKeyChecking=accept-new -o ConnectTimeout=8"; rc=0
for id in "$@"; do
  echo "== lamp-$id $(date +%T)"; rm -f $KH /tmp/cam-$id.jpg
  wpa_cli -i wlan0 remove_network all >/dev/null; n=$(wpa_cli -i wlan0 add_network | tail -1)
  wpa_cli -i wlan0 set_network $n ssid "\"lamp-$id\"" >/dev/null; wpa_cli -i wlan0 set_network $n key_mgmt NONE >/dev/null; wpa_cli -i wlan0 select_network $n >/dev/null
  ok=""; for i in $(seq 40); do timeout 2 bash -c '</dev/tcp/192.168.100.1/22' 2>/dev/null && { ok=1; break; }; sleep 2; done
  [ -n "$ok" ] || { echo "lamp-$id: no ssh on 192.168.100.1"; rc=1; continue; }
  h=$(sshpass -p orangepi ssh $O $L hostname 2>/dev/null)
  [ "$h" = "lamp-$id" ] || { echo "lamp-$id: hostname is '$h', skipped"; rc=1; continue; }
  # copy only a frame camchk.sh took in this run; a failed check copies nothing
  if sshpass -p orangepi scp -q $O /tmp/camchk.sh $L:/tmp/ && sshpass -p orangepi ssh $O $L "echo orangepi | sudo -S -p \"\" bash /tmp/camchk.sh"; then
    sshpass -p orangepi scp -q $O $L:/tmp/cam.jpg /tmp/cam-$id.jpg 2>/dev/null && echo "copied /tmp/cam-$id.jpg" || { echo "lamp-$id: camera FAIL, frame copy failed"; rc=1; }
  else echo "lamp-$id: camera FAIL, no frame this run, nothing copied"; rc=1; fi
done
wpa_cli -i wlan0 reconfigure >/dev/null
for i in $(seq 30); do wpa_cli -i wlan0 status | grep -q "ssid=Autonomous" && ip -4 a show wlan0 | grep -q "inet 192.168.111" && break; sleep 2; done
echo "== back: $(wpa_cli -i wlan0 status | grep ^ssid) $(date +%T)"
exit $rc
