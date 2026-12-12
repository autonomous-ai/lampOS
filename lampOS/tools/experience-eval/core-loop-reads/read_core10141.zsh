#!/bin/zsh -f
# core10141's reading (#10173, as pre-registered in #9697 c7649332858): on a scratch copy of the run's out folder, never the
# kept one. Numbers and codes only. Usage: read_core10141.zsh OUT_DIR
set -e
O=${1:?OUT_DIR}; [[ -d $O/blocks ]] || { print "no blocks in $O"; exit 2; }
C=$(mktemp -d /tmp/core10141-read.XXXXXX); cp -Rp $O $C/out; O=$C/out
R=$(dirname $0)
print "== RESULT"; grep -h "^RESULT" $O/log.txt 2>/dev/null | tail -n 2
print "== order"; cat $O/order.txt 2>/dev/null
print "== goal lines"; grep -h "goal #10173" $O/ab-report.txt 2>/dev/null
print "== paired, held_by, call moved, by voice"; grep -hE "paired|held_by|moved|by voice|scene B|scene G" $O/ab-report.txt 2>/dev/null | head -n 40
print "== scene B split"; python3 -B -I $R/scene_b_split.py $O/blocks
print "== playing"; cat $O/playing.txt 2>/dev/null | head -n 12
print "== test-made reminders"; grep -hE "TEST-MADE|reminder id|set_timer" $O/log.txt 2>/dev/null | head -n 8
rm -rf $C
