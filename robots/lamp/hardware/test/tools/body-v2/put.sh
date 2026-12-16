#!/bin/bash
# put.sh ID IP on|off|status — from the Mac: lamp body v2 on a lamp on the network. on copies the v2 lamp-body kept on this
# Mac, checked against lamp-body.sha256, with install.sh, and runs it. HANDS OFF the lamp: the arm moves.
# The lamp must have been through the factory run and run the lampOS in lamp-body.commit.
set -u
HERE=$(cd "$(dirname "$0")" && pwd); ID=${1:-}; IP=${2:-}; DO=${3:-}; TARGET=aarch64-unknown-linux-gnu
case $DO in on|off|status) ;; *) sed -n '2,4p' "$0"; exit 2 ;; esac
command -v sshpass >/dev/null || { [ -x "$HERE/../../bench/sshpass" ] && PATH=$HERE/../../bench:$PATH; }
command -v sshpass >/dev/null && P="sshpass -p ${LAMP_PASS:-orangepi}" || P=""   # none: ssh asks for the password
O="-o UserKnownHostsFile=/dev/null -o StrictHostKeyChecking=no -o LogLevel=ERROR -o ConnectTimeout=8"; H=orangepi@$IP
files="$HERE/install.sh"
if [ "$DO" = on ]; then
  # The v2 lamp-body, built once from the source branch hw-first/lamp-body-v2-21233 and kept on this Mac for every agent.
  read -r want at < "$HERE/lamp-body.sha256"; B=$HOME/.factory-lamp/body-v2/$at
  [ -f "$B" ] || { echo "no $B: build it from hw-first/lamp-body-v2-21233 (its own put.sh does), or copy it from the bench Mac"; exit 1; }
  [ "$(shasum -a 256 "$B" | cut -d' ' -f1)" = "$want" ] || { echo "$B is not the lamp-body this kit was tested with (lamp-body.sha256)"; exit 1; }
  files="$files $B $HERE/lamp-body.commit"
fi
$P ssh $O "$H" 'rm -rf /tmp/body-v2 && mkdir /tmp/body-v2' && $P scp -q $O $files "$H:/tmp/body-v2/" \
  && $P ssh $O "$H" "echo ${LAMP_PASS:-orangepi} | sudo -S -p '' bash /tmp/body-v2/install.sh $ID $DO"
