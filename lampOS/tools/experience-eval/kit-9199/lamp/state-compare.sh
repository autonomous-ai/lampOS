#!/bin/sh
# Validate two complete state.sh snapshots, then compare them without printing
# their contents. Caller bounds capture and this comparison; no state is changed.
set -eu
export LC_ALL=C
incomplete() { echo 'RECOVERY-STATE-INCOMPLETE' >&2; exit 3; }
[ "$#" = 2 ] || incomplete
valid() {
  [ -f "$1" ] && [ ! -L "$1" ] || return 1
  /usr/bin/awk '
    function digest(s) { return length(s)==64 && s !~ /[^0-9a-f]/ }
    BEGIN { split("lamp-voice lamp-name lamp-policy lamp-actions lamp-controls lamp-schedule", names); for (i in names) required[names[i]]=1 }
    { if (ended || NR>4096 || length($0)>1024) exit 1 }
    $0=="STATE-READ" { ended=1; next }
    $1=="build" { if (NF!=2 || $2 !~ /^[1-9][0-9]*$/ || length($2)>20 || seen["build"]++) exit 1; next }
    $1=="exe" {
      if (NF!=4 || !required[$2] || $3!="active" || !digest($4) || seen[$2]++) exit 1
      units++; next
    }
    $1=="run" {
      if (NF!=4 || $2 !~ /^\/run\/systemd\/system\/[A-Za-z0-9_.@:-]+(\/[A-Za-z0-9_.@:-]+)*$/ ||
          $2 ~ /\/\.\.?(\/|$)|\/\// || !digest($3) || ($4!="file" && $4!="link") || seen[$2]++) exit 1
      next
    }
    $1=="speaker" {
      if (($2!="card0" && $2!="card2") || NF<4 || NF>66 || NF%2!=0 || seen[$2]++) exit 1
      # Card 0 can report two channel levels without playback switches.
      step = ($2=="card0" && NF==4 && $4 ~ /%\]$/) ? 1 : 2
      for (i=3;i<=NF;i+=step) {
        if ($i !~ /^\[[0-9][0-9]?[0-9]?%\]$/ || (step==2 && $(i+1) !~ /^\[(on|off)\]$/)) exit 1
        percent=$i; gsub(/[^0-9]/,"",percent); if (percent+0>100) exit 1
      }
      speakers++; next
    }
    $1=="mute" { if (NF!=2 || ($2!="\"muted\":true" && $2!="\"muted\":false") || seen["mute"]++) exit 1; next }
    { exit 1 }
    END { if (!ended || units!=6 || speakers!=2 || !seen["build"] || !seen["mute"]) exit 1 }
  ' "$1"
}
valid "$1" && valid "$2" || incomplete
/usr/bin/cmp -s "$1" "$2" || incomplete
printf '%s\n' '{"version":1,"state_equal":1}'
