#!/bin/zsh -f
# lamp-test-lock.sh (first builder, 11 Dec): any agent may run tests on a test lamp, never two at once. The lock lives ON THE
# LAMP, so agents on any Mac share it: /run/pai-test-lock (a directory made atomically by mkdir) with an 'owner' file.
#   lamp-test-lock.sh take NAME "TEST"   -> prints TAKEN, or BUSY with who holds it and since when (exit 1)
#   lamp-test-lock.sh release NAME       -> releases only a lock NAME holds (exit 1 otherwise)
#   lamp-test-lock.sh status             -> FREE, or who holds it, what test, since when
# Needs LAMP_SSH (user@lamp) in the environment; it is never printed.
[[ -n ${LAMP_SSH:-} ]] || { print "export LAMP_SSH=<user@lamp> first (never printed)"; exit 2; }
SSHO=(-T -o BatchMode=yes -o StrictHostKeyChecking=yes -o ConnectTimeout=8)
L=/run/pai-test-lock
# The lock's name before the rename: an agent on an older checkout still takes it, so while it is held this one is busy.
O=/run/lampos-test-lock
case ${1:-} in
  take)
    [[ -n ${2:-} ]] || { print "usage: take NAME TEST"; exit 2; }
    ssh "${SSHO[@]}" "$LAMP_SSH" "if [ -d $O ]; then echo \"BUSY: \$(sudo -n cat $O/owner 2>/dev/null) ($O)\"; exit 1; fi; if sudo -n mkdir $L 2>/dev/null; then printf '%s\t%s\t%s\n' '$2' '${3:-}' \"\$(date '+%Y-%m-%d %H:%M:%S')\" | sudo -n tee $L/owner >/dev/null; echo TAKEN; else echo \"BUSY: \$(sudo -n cat $L/owner 2>/dev/null)\"; exit 1; fi" ;;
  release)
    [[ -n ${2:-} ]] || { print "usage: release NAME"; exit 2; }
    ssh "${SSHO[@]}" "$LAMP_SSH" "o=\$(sudo -n cut -f1 $L/owner 2>/dev/null); if [ \"\$o\" = '$2' ]; then sudo -n rm -f $L/owner && sudo -n rmdir $L && echo RELEASED; else echo \"NOT YOURS: held by \${o:-nobody}\"; exit 1; fi" ;;
  status)
    ssh "${SSHO[@]}" "$LAMP_SSH" "if [ -d $L ]; then echo \"HELD: \$(sudo -n cat $L/owner 2>/dev/null)\"; elif [ -d $O ]; then echo \"HELD: \$(sudo -n cat $O/owner 2>/dev/null) ($O)\"; else echo FREE; fi" ;;
  *) print "lamp-test-lock.sh take NAME TEST | release NAME | status"; exit 2 ;;
esac
