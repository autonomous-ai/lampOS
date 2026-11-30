#!/usr/bin/env bash
# A/B field row for #9151. Use the same CI binary, wake model, fixture
# files, playback volume and placement in both arms. The holder sets the
# arm's environment. Only "play" makes sound. "hour" reads the lamp journal.
set -euo pipefail
export LC_ALL=C

usage() {
    echo "usage: $0 fixtures DIR | play DIR | hour | counts | score timings.tsv" >&2
    exit 2
}

fixtures() {
    local dir=$1 line name
    mkdir "$dir"  # Create once and reuse the exact same audio for both arms.
    while IFS='|' read -r name line; do
        /usr/bin/say -v Samantha -r 165 -o "$dir/$name.aiff" "$line"
    done <<'LINES'
time|Hey Lamp, what time is it?
week|Hey Lamp, how many days are in a week?
sky|Hey Lamp, what color is the sky on a clear day?
number|Hey Lamp, what is three plus four?
season|Hey Lamp, what season comes after summer?
wake|Hey Lamp.
paused|What time is it?
followup|And how many minutes are in an hour?
reminder|Thank you. What time is it now?
LINES
    (cd "$dir" && shasum -a 256 ./*.aiff > SHA256SUMS)
}

wait_for_holder() { echo "$1" >&2; IFS= read -r _; }

play() {
    local dir=$1 i name
    local names=(time week sky number season)
    (cd "$dir" && shasum -a 256 -c SHA256SUMS)
    for ((i=0; i<20; i++)); do
        name=${names[i % 5]}
        wait_for_holder "Trial $((i+1))/20 ($name). When the preceding lamp words have finished, press Enter."
        sleep 21
        date -u '+%FT%TZ'
        /usr/bin/afplay "$dir/$name.aiff"
    done
    wait_for_holder "After the 20th answer finishes, press Enter within 5 s for the unnamed follow-up."
    /usr/bin/afplay "$dir/followup.aiff"
    wait_for_holder "After that answer or its timeout, press Enter for a fresh wake."
    sleep 21
    /usr/bin/afplay "$dir/wake.aiff"
    wait_for_holder "When the lamp shows the call, press Enter within 15 s for the paused question."
    /usr/bin/afplay "$dir/paused.aiff"
    wait_for_holder "Let an actual spoken reminder finish in its own turn. Press Enter within 5 s for its unnamed reply."
    /usr/bin/afplay "$dir/reminder.aiff"
}

counts() {
    # Join the first answer to an opened personal request. A reminder or a cue
    # cannot inflate the number of transcribed lines that were answered.
    awk '
    function key(line,   id,runtime) {
        if (!match(line, /lamp-voice second: request [1-9][0-9]*/)) {bad=1; return ""}
        id=substr(line,RSTART,RLENGTH)
        sub(/^lamp-voice second: request /,"",id)
        runtime=$NF
        if (runtime !~ /^runtime=[1-9][0-9]*-[0-9]+$/) {bad=1; return ""}
        return runtime "/" id
    }
    /lamp-voice second: request [0-9]+: speech to text (opened|kept ready) in [0-9]+ ms/ {stream[key($0)] = 1}
    /lamp-voice second: request [0-9]+ first answer audio [0-9]+ ms/ {answer[key($0)] = 1}
    /lamp-voice second: request [0-9]+: kept on the lamp, no speech-to-text stream/ {held[key($0)] = 1}
    /lamp-voice second: request [0-9]+: speech to text failed to open/ {failed[key($0)] = 1}
    END {
        if (bad) {print "Missing or invalid voice runtime/request identity. No desk-hour counts." > "/dev/stderr"; exit 2}
        for (id in failed) failures++
        for (id in stream) {streams++; if (id in answer) answered++}
        for (id in held) local_lines++
        for (id in answer) if (!(id in stream)) other_audio++
        printf "streams/h=%d answered_streamed_lines=%d held_locally=%d other_answer_audio=%d input_open_failures=%d\n",
            streams, answered, local_lines, other_audio, failures
    }'
}

hour() {
    local since until invocation
    systemctl is-active --quiet lamp-voice.service
    invocation=$(systemctl show -p InvocationID --value lamp-voice.service)
    test -n "$invocation"
    journalctl -q --no-pager -u lamp-voice.service -n 1 -o cat | awk 'END {exit (NR == 0)}'
    since=$(date +%s)
    until=$((since + 3600))
    echo "desk hour start=$since stop=$until invocation=$invocation" >&2
    sleep 3600
    systemctl is-active --quiet lamp-voice.service
    if [[ $invocation != "$(systemctl show -p InvocationID --value lamp-voice.service)" ]]; then
        echo "Service restarted during the desk hour. Record the interrupted arm and repeat it." >&2
        return 1
    fi
    journalctl -q --no-pager -u lamp-voice.service --since "@$since" --until "@$until" -o cat | counts
}

score() {
    # Same recording clock for both acoustic marks. Include every attempt,
    # with result "miss" or "wrong" when appropriate. No speech text is read.
    awk -F '\t' '
    function issue(msg) {print "invalid field data at line " NR ": " msg > "/dev/stderr"; bad=1}
    # Two accepted microsecond marks can be added exactly in IEEE binary64.
    function mark(s) {return s~/^[0-9]+$/ && length(s)<=16 && s+0<=4503599627370495}
    function turn_id(s) {
        return s~/^[1-9][0-9]*$/ && (length(s)<20 || (length(s)==20 && ("x" s)<="x18446744073709551615"))
    }
    function sorted(arm, count,   i,j,v) {
        for (i=2; i<=count; i++) {
            v=times[arm,i]; j=i-1
            while (j>=1 && times[arm,j]>v) {times[arm,j+1]=times[arm,j]; j--}
            times[arm,j+1]=v
        }
    }
    NR==1 {if ($0!="arm\tkind\ttrial\tturn\tspeech_end_us\tfirst_answer_us\tresult") issue("header"); next}
    {
        arm=$1; kind=$2; n=$3; req=$4
        if (NF!=7 || (arm!="off" && arm!="on") ||
            (kind!="call" && kind!="pause" && kind!="followup" && kind!="reminder") ||
            n!~/^[1-9][0-9]*$/ || (kind=="call" ? n+0>20 : n!=1) ||
            ($7!="ok" && $7!="miss" && $7!="wrong")) {issue("arm, kind, trial or result"); next}
        if (listed[arm,kind,n]++) {issue("duplicate attempt"); next}
        if (req!="-" && (!turn_id(req) || turn[arm,"turn-" req]++)) {issue("turn"); next}
        if ($7=="ok") {
            if (req=="-" || !mark($5) || !mark($6) || $6+0<$5+0) {issue("acoustic marks"); next}
            ok[arm,kind]++
            if (kind=="call") times[arm,ok[arm,kind]]=$6-$5
        }
    }
    END {
        if (bad) exit 2
        split("off on",arms," ")
        for (a=1; a<=2; a++) {
            arm=arms[a]; attempted=0
            for (i=1; i<=20; i++) attempted+=listed[arm,"call",i]
            total=ok[arm,"call"]+0
            printf "%s %d/20 called attempts recorded, %d answered correctly",arm,attempted,total
            if (total) {
                sorted(arm,total)
                median[arm]=(times[arm,int((total+1)/2)]+times[arm,int((total+2)/2)])/2
                printf ", p50 %.1f ms, p90 %.1f ms",median[arm]/1000,times[arm,int((9*total+9)/10)]/1000
            }
            if (attempted!=20 || total!=20) incomplete=1
            split("pause followup reminder",kinds," ")
            for (i=1; i<=3; i++) {
                k=kinds[i]; printf ", %s %d/%d",k,ok[arm,k],listed[arm,k,1]
                if (!ok[arm,k]) incomplete=1
            }
            print ""
        }
        if (incomplete) {print "Incomplete or missed calls/follow-ups. No passing ROW."; exit 1}
        delta=median["on"]-median["off"]
        printf "on minus off p50 %.1f ms (limit +150 ms)\n",delta/1000
        exit (delta>150000)
    }' "$1"
}

case ${1:-} in
    fixtures) [[ $# == 2 ]] || usage; fixtures "$2" ;;
    play) [[ $# == 2 ]] || usage; play "$2" ;;
    hour) [[ $# == 1 ]] || usage; hour ;;
    counts) [[ $# == 1 ]] || usage; counts ;;
    score) [[ $# == 2 ]] || usage; score "$2" ;;
    *) usage ;;
esac
