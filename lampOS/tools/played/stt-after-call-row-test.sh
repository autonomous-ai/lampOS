#!/usr/bin/env bash
# Exercise the field scorer and journal joins without audio or a lamp.
set -euo pipefail
export LC_ALL=C
row=${1:-"$(dirname "$0")/stt-after-call-row.sh"}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
failures=0

check() {
    local label=$1 status=$2 expected=$3 actual=0
    shift 3
    bash "$row" "$@" >"$tmp/result" 2>&1 || actual=$?
    if [[ $actual == "$status" ]] && grep -Fq -- "$expected" "$tmp/result"; then
        echo "PASS $label"
    else
        cat "$tmp/result" >&2
        echo "FAIL $label (expected exit $status and '$expected', got $actual)" >&2
        failures=$((failures + 1))
    fi
}

fixture() {
    awk -v delta="$1" 'BEGIN {
        OFS="\t"; print "arm","kind","trial","turn","speech_end_us","first_answer_us","result"
        split("off on",arms); split("pause followup reminder",extra)
        for (a=1;a<=2;a++) {
            for (i=1;i<=23;i++) {
                start=1800000000000000+i*10000000
                delay=1000000+(a==2 ? delta : 0)
                print arms[a],(i<=20?"call":extra[i-20]),(i<=20?i:1),i,sprintf("%.0f",start),sprintf("%.0f",start+delay),"ok"
            }
        }
    }' >"$tmp/times"
}
fixture 150001
check 'one microsecond over limit' 1 'limit +150 ms' score "$tmp/times"
fixture 150000
check 'exactly at limit' 0 'on minus off p50 150.0 ms' score "$tmp/times"
check 'quantiles' 0 'p50 1150.0 ms, p90 1150.0 ms' score "$tmp/times"

edit_rows() { awk -F '\t' -v OFS='\t' "$1" "$tmp/times" >"$tmp/edited"; }
edit_rows 'NR>1 {big=""; for(i=0;i<400;i++) big=big "9"; $5=$6=big} {print}'
check 'unrepresentable marks' 2 'acoustic marks' score "$tmp/edited"
edit_rows 'NR>1 {$5="9007199254740992"; $6=($1=="off"?"9007199255740992":"9007199255890993")} {print}'
check 'inexact marks near gate' 2 'acoustic marks' score "$tmp/edited"
for invalid in 0 01 1 18446744073709551616; do
    edit_rows "NR==3 {\$4=\"$invalid\"} {print}"
    check "noncanonical, repeated or out-of-range turn $invalid" 2 'turn' score "$tmp/edited"
done
edit_rows 'NR==2 {$4="18446744073709551615"} NR==3 {$4="18446744073709551614"} {print}'
check 'distinct large u64 turn IDs' 0 'limit +150 ms' score "$tmp/edited"
edit_rows 'NR!=2 {print}'
check 'missing attempt' 1 'Incomplete' score "$tmp/edited"
edit_rows 'NR==2 {print} {print}'
check 'duplicate attempt' 2 'duplicate attempt' score "$tmp/edited"
edit_rows 'NR==24 {$7="wrong"} {print}'
check 'wrong reminder reply' 1 'Incomplete' score "$tmp/edited"

opened="lamp-voice second: request 1: speech to text opened in 7 ms, 10 ms of the line's sound waiting"
answer='lamp-voice second: request 1 first answer audio 5 ms after the words were heard'
cycle='lamp-voice: the mute slide opened; starting a new voice runtime'
printf '%s\n' "$opened runtime=12-100" "$opened runtime=12-100" "$answer runtime=12-100" \
    "$cycle" "$opened runtime=13-201" "$answer runtime=13-201" >"$tmp/journal"
check 'two runtimes reuse turn 1' 0 'streams/h=2 answered_streamed_lines=2 held_locally=0 other_answer_audio=0' counts <"$tmp/journal"
printf '%s\n' "$opened runtime=12-100" "$cycle" "$answer runtime=12-201" >"$tmp/journal"
check 'unrelated reminder after a cycle' 0 'streams/h=1 answered_streamed_lines=0 held_locally=0 other_answer_audio=1' counts <"$tmp/journal"
printf '%s\n' "$opened runtime=12-100" "$cycle" "$answer" >"$tmp/journal"
check 'unverified runtime' 2 'runtime/request identity' counts <"$tmp/journal"
exit "$((failures != 0))"
