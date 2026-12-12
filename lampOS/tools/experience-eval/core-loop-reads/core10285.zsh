#!/bin/zsh -f
# core10285 (#10173, Core Loop): the sealed card #9697 c7641794960, tonight's slot by the PM's c7643160225/c7643251116.
# A copy of the helper's coreb.zsh with this card's kit, arm and home pinned. Usage: core10285.zsh status|preflight|drill|live
setopt err_return
W=~/code/lampos-core10285; K=$W/lampOS/tools/experience-eval/kit-9199; KH=~/lamp-voice-data/heylamp-9697/baseline/core10285-1212
[[ $(cd $W && git rev-parse --short=10 HEAD) == 0099016be9 ]] || { print "REFUSED: the kit worktree is not 0099016be9"; exit 9; }
[[ $(bash $K/row-9784.sh sha | tail -n 1) == c064a59292f2 ]] || { print "REFUSED: kit sha is not c064a59292f2"; exit 9; }
[[ $(shasum -a 256 $W/lampOS/tools/lamp-lock.sh | cut -c1-12) == a55b878c0665 ]] || { print "REFUSED: lamp-lock.sh is not a55b878c0665"; exit 9; }
source ~/lamp-voice-data/row-9711-20261208/env.sh; A=$LAMP_SSH; unset LAMP_SSH
cfg=$(ssh -G "$A"); u=$(awk '$1=="user"{print $2; exit}' <<<"$cfg"); h=$(awk '$1=="hostname"{print $2; exit}' <<<"$cfg"); p=$(awk '$1=="port"{print $2; exit}' <<<"$cfg")
o=(-o BatchMode=yes -o StrictHostKeyChecking=yes -o HostKeyAlias=$h)
for i in ${(f)"$(awk '$1=="identityfile"{print $2}' <<<"$cfg")"}; do i=${i/#\~/$HOME}; [[ -f $i ]] && { o+=(-i $i -o IdentitiesOnly=yes); break; }; done
[[ $p != 22 ]] && o+=(-p $p)
mkdir -p -m 0700 $KH
export LAMP_USER=$u LAMP_SSH_OPTS="${o[*]}" KIT_HOME=$KH LAMPS_TSV=$KH/lamps.tsv TURNF=$KH/dbda-next LOCK_CMD=$W/lampOS/tools/lamp-lock.sh
( umask 077; print -r -- "Dbda	lamp-dbda	$h	-	-	second	Mac 2 beside the lamp (the helper's private table)" > $LAMPS_TSV ); [[ -e $TURNF ]] || : > $TURNF
( umask 077; Y=$KH/KIT9784-YES-dbda; [[ -e $Y ]] || printf '%s\n%s\n' c064a59292f2 "core10285 by the PM's c7643251116 (#9697): you run core10285 yourself tonight, from 20:25 after the one hop's put-back" > $Y )
cd $W
case ${1:-} in
  status) $LOCK_CMD lamp-dbda status; print "lock status exit $?" ;;
  preflight) LAMP=lamp-dbda AB=1 AB_ARM=core10285 PAIRS=2 DAYTIME_OK=1 PREFLIGHT_ONLY=1 lampOS/tools/experience-eval/kit-9199/row-9784.sh ;;
  drill) LAMP=lamp-dbda AB=1 AB_ARM=core10285 AB_DRILL=1 DAYTIME_OK=1 lampOS/tools/experience-eval/kit-9199/row-9784.sh ;;
  live) LAMP=lamp-dbda AB=1 AB_ARM=core10285 PAIRS=2 DAYTIME_OK=1 lampOS/tools/experience-eval/kit-9199/row-9784.sh ;;
  *) print "usage: core10285.zsh status|preflight|drill|live"; exit 2 ;;
esac
