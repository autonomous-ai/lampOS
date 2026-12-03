P(){ echo orangepi | sudo -S -p "" "$@"; }
amixer -c allwinnerhdmi cget name="Speaker Playback Volume" | grep ": values"
P amixer -q -c allwinnerhdmi cset name="Speaker Playback Volume" 70,70 && P alsactl store
amixer -c allwinnerhdmi cget name="Speaker Playback Volume" | grep -E "max=|: values"
P bash /home/orangepi/factory-run.sh note "$1" "LAMP_VOLUME=70 (set by hand $(date '+%d %b %H:%M') at the lead's ask: 70 from now on, app and test; alsactl store)"
