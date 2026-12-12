#!/bin/zsh -f
# core10141 put-back (#9697, the PM's CRITICAL c 20:14): the kit's own lamp-side put-back after the runner was killed mid-run with no trap.
# A copy of the helper's coreb.zsh with this card's kit, arm and home pinned. Usage: core10285.zsh status|preflight|drill|live
W=~/code/lampos-core10141; K=$W/lampOS/tools/experience-eval/kit-9199; KH=~/lamp-voice-data/heylamp-9697/baseline/core10141-1212
[[ $(cd $W && git rev-parse --short=10 HEAD) == 4f857d700c ]] || { print "REFUSED: the kit worktree is not 4f857d700c"; exit 9; }
[[ $(bash $K/row-9784.sh sha | tail -n 1) == 5d91dd0fa3e9 ]] || { print "REFUSED: kit sha is not 5d91dd0fa3e9"; exit 9; }
[[ $(shasum -a 256 $W/lampOS/tools/lamp-lock.sh | cut -c1-12) == a55b878c0665 ]] || { print "REFUSED: lamp-lock.sh is not a55b878c0665"; exit 9; }
source ~/lamp-voice-data/row-9711-20261208/env.sh; A=$LAMP_SSH; unset LAMP_SSH
cfg=$(ssh -G "$A"); u=$(awk '$1=="user"{print $2; exit}' <<<"$cfg"); h=$(awk '$1=="hostname"{print $2; exit}' <<<"$cfg"); p=$(awk '$1=="port"{print $2; exit}' <<<"$cfg")
o=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o HostKeyAlias=$h)
for i in ${(f)"$(awk '$1=="identityfile"{print $2}' <<<"$cfg")"}; do i=${i/#\~/$HOME}; [[ -f $i ]] && { o+=(-i $i -o IdentitiesOnly=yes); break; }; done
[[ $p != 22 ]] && o+=(-p $p)
mkdir -p -m 0700 $KH
export LAMP_USER=$u LAMP_SSH_OPTS="${o[*]}" KIT_HOME=$KH LAMPS_TSV=$KH/lamps.tsv TURNF=$KH/dbda-next LOCK_CMD=$W/lampOS/tools/lamp-lock.sh
( umask 077; print -r -- "Dbda	lamp-dbda	$h	-	-	second	Mac 2 beside the lamp (the helper's private table)" > $LAMPS_TSV ); [[ -e $TURNF ]] || : > $TURNF
K=$W/lampOS/tools/experience-eval/kit-9199
q() { ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 ${=LAMP_SSH_OPTS} "$u@$h" "$@"; }
print "== before"; q 'sudo -n bash -s' <<<'test -e /var/lib/ee9784-ab && echo SD-THERE; ls /run/systemd/system/*.service.d/zzzz-ee9784-ab.conf 2>/dev/null; echo "timer $(systemctl is-active ee9784-ab-deadman.timer)"'
print "== the kit's back.sh, by its dead-man unit, now"
q 'sudo -n bash -s' <<<'systemctl start ee9784-ab-deadman.service; rc=$?; echo "start rc $rc"; if [ $rc != 0 ] && [ -e /var/lib/ee9784-ab/back.sh ]; then WHO=mac /bin/sh /var/lib/ee9784-ab/back.sh; echo "back.sh rc $?"; fi; systemctl stop ee9784-ab-deadman.timer 2>/dev/null; systemctl reset-failed ee9784-ab-deadman.timer ee9784-ab-deadman.service 2>/dev/null; echo "dead-man $(systemctl is-active ee9784-ab-deadman.timer)"; test -e /var/lib/ee9784-ab && echo SD-STILL-THERE || echo UNSTAGED; ls /run/systemd/system/*.service.d/zzzz-ee9784-ab.conf 2>/dev/null || echo no-dropins; grep "put back (dead-man)" /home/'$u'/loans.txt 2>/dev/null | tail -n 1'
print "== the kit's restore.sh"; cat $K/lamp/call.sh $K/lamp/restore.sh | q 'bash -s' 2>&1 | grep -E "RESTORE|TEST-MADE" 
print "== state after"; q 'bash -s' <$K/lamp/state.sh 2>&1
