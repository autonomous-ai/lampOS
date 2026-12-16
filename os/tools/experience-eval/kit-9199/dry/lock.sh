#!/bin/bash
# DRY stub lamp-lock.sh (#9784): the lock is $DRY_WORLD_DIR/lock (absent = free), every call logged.
W=${DRY_WORLD_DIR:?}; echo "lock $*" >>"$W/lock.log"; L=$W/lock
case $2 in
  status) [[ -e $L ]] && { cat "$L"; exit 1; }; echo "$1 is free" ;;
  try) [[ -e $L && $(head -n 1 "$L") != "$3 $4" ]] && exit 1; echo "$3 $4" >"$L"; echo "$1 acquired by $3" ;;
  renew) [[ $(head -n 1 "$L" 2>/dev/null) == "$3 $4" ]] ;;
  release) [[ $(head -n 1 "$L" 2>/dev/null) == "$3 $4" ]] && rm -f "$L" && echo "$1 released" ;;
esac
