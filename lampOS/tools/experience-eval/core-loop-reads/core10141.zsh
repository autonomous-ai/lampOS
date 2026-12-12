#!/bin/zsh -f
# core10141 (#10173, Core Loop): the card #9697 c7641794960 with B' = B + #10141, the PM's c7649428148; slot as carded.
# A copy of the helper's coreb.zsh with this card's kit, arm and home pinned. Usage: core10285.zsh status|preflight|drill|live
setopt err_return
W=~/code/lampos-core10141; K=$W/lampOS/tools/experience-eval/kit-9199; KH=~/lamp-voice-data/heylamp-9697/baseline/core10141-1212
[[ $(cd $W && git rev-parse --short=10 HEAD) == b9f6e28dc7 ]] || { print "REFUSED: the kit worktree is not b9f6e28dc7"; exit 9; }
[[ $(bash $K/row-9784.sh sha | tail -n 1) == 4d8ac0c086fc ]] || { print "REFUSED: kit sha is not 4d8ac0c086fc"; exit 9; }
[[ $(shasum -a 256 $W/lampOS/tools/lamp-lock.sh | cut -c1-12) == a55b878c0665 ]] || { print "REFUSED: lamp-lock.sh is not a55b878c0665"; exit 9; }
source ~/lamp-voice-data/row-9711-20261208/env.sh; A=$LAMP_SSH; unset LAMP_SSH
cfg=$(ssh -G "$A"); u=$(awk '$1=="user"{print $2; exit}' <<<"$cfg"); h=$(awk '$1=="hostname"{print $2; exit}' <<<"$cfg"); p=$(awk '$1=="port"{print $2; exit}' <<<"$cfg")
o=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o HostKeyAlias=$h)
for i in ${(f)"$(awk '$1=="identityfile"{print $2}' <<<"$cfg")"}; do i=${i/#\~/$HOME}; [[ -f $i ]] && { o+=(-i $i -o IdentitiesOnly=yes); break; }; done
[[ $p != 22 ]] && o+=(-p $p)
mkdir -p -m 0700 $KH
export LAMP_USER=$u LAMP_SSH_OPTS="${o[*]}" KIT_HOME=$KH LAMPS_TSV=$KH/lamps.tsv TURNF=$KH/dbda-next LOCK_CMD=$W/lampOS/tools/lamp-lock.sh
( umask 077; print -r -- "Dbda	lamp-dbda	$h	-	-	second	Mac 2 beside the lamp (the helper's private table)" > $LAMPS_TSV ); [[ -e $TURNF ]] || : > $TURNF
( umask 077; Y=$KH/KIT9784-YES-dbda; [[ -e $Y ]] || printf '%s\n%s\n' 4d8ac0c086fc "core10141 by the PM's c7649428148 (#9697): A against B' tonight, in core10285's place, from 20:25 after the one hop's put-back" > $Y )
cd $W
case ${1:-} in
  status) $LOCK_CMD lamp-dbda status; print "lock status exit $?" ;;
  preflight) LAMP=lamp-dbda AB=1 AB_ARM=core10141 PAIRS=2 DAYTIME_OK=1 PREFLIGHT_ONLY=1 lampOS/tools/experience-eval/kit-9199/row-9784.sh ;;
  drill) LAMP=lamp-dbda AB=1 AB_ARM=core10141 AB_DRILL=1 DAYTIME_OK=1 lampOS/tools/experience-eval/kit-9199/row-9784.sh ;;
  live) LAMP=lamp-dbda AB=1 AB_ARM=core10141 PAIRS=2 DAYTIME_OK=1 lampOS/tools/experience-eval/kit-9199/row-9784.sh ;;
  # A lamp run never runs as a child of an agent session (#9697 c7652336014): `detach` starts `live` in a session of its
  # own (setsid, by python, as macOS has no setsid command), under nohup, its output in the kit home; an agent only
  # watches the log. `drill` runs the same way with `detach-drill`.
  detach|detach-drill) m=live; [[ $1 == detach-drill ]] && m=drill; L=$KH/runner-$m-$(date +%m%d-%H%M%S).log
    nohup python3 -c 'import os, sys; os.setsid(); os.execvp(sys.argv[1], sys.argv[1:])' zsh ${0:A} $m >$L 2>&1 </dev/null &
    print "detached $m: pid $! (its own session), log $L" ;;
  *) print "usage: core10141.zsh status|preflight|drill|live|detach|detach-drill"; exit 2 ;;
esac
