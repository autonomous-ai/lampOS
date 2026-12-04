# ui.sh [tap X Y | back] [wait] — act, then list on-screen elements with tap centres
[ "$1" = tap ] && adb shell input tap $2 $3 && shift 3
[ "$1" = back ] && adb shell input keyevent 4 && shift
sleep ${1:-3}
adb shell uiautomator dump /sdcard/u.xml >/dev/null 2>&1
adb shell cat /sdcard/u.xml | grep -oE '(text|content-desc)="[^"]+"[^>]*clickable="(true|false)"[^>]*bounds="\[[0-9]+,[0-9]+\]\[[0-9]+,[0-9]+\]"' \
 | sed -E 's/^(text|content-desc)="([^"]*)".*clickable="(true|false)".*bounds="\[([0-9]+),([0-9]+)\]\[([0-9]+),([0-9]+)\]"/\2|\3|\4 \5 \6 \7/' \
 | awk -F'|' '{split($3,b," "); printf "%-50s %s @ %d %d\n", substr($1,1,50), ($2=="true"?"[btn]":""), (b[1]+b[3])/2, (b[2]+b[4])/2}'
