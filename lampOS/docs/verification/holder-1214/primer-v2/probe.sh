#!/bin/bash
set -euo pipefail
[[ $1 =~ ^[0-9a-f]{16}$ && $2 =~ ^(check|read)$ ]] || exit 7
[[ $(cut -f1,2 /run/lampos-test-lock/owner) == $'baseline\tmind10454 owner 1214 '"$1" ]] || exit 7
cd "/run/mind10454-owner-$1"
for unit in mind10454-owner-$1-back.timer c10175-arm-deadman.timer lamp-update lamp-name; do systemctl is-active --quiet "$unit"; done
for part in adapter voice tasks; do
  u=lamp-$part
  if [[ $part == adapter ]];then u=mind10454-owner-$1; fi
  systemctl is-active --quiet "$u"
  id=$(systemctl show -p InvocationID --value "$u")
  [[ $id =~ ^[0-9a-f]{32}$ && $id == "$(<"$part-id")" ]] || exit 7
done
[[ $(sha256sum /var/tmp/lamp-bus-lv|cut -c1-64) == 0f8aafa8802e83f1a4a9bea7a24d6e5d4649b7ca2e38d52a4683f37afb4dff93 ]]
[[ $(sha256sum /proc/$(systemctl show -p MainPID --value lamp-voice)/exe|cut -c1-64) == 5d62c3b0e6a95491b6a4d7ee1ac4199a46d015a0dba245fc86a6b92d764289b5 ]]
[[ $(cat /var/lib/lampos-tasks/store/engine-default.json) == '{"version":1,"engine":"claude"}' ]]
python3 -IB -c 'import json
assert json.load(open("/var/lib/lampos-update/state.json"))["installed"]["sequence"]==20508'
if [[ $2 == check ]]; then exit 0; fi
journalctl --no-pager -o json "_SYSTEMD_INVOCATION_ID=$(<voice-id)" | python3 -IB -c '"""Reduce journal JSON on the lamp. Never return unrecognized strings."""
import json,re,sys
WORD=re.compile(r'"'"'lamp-voice second: (?:request ([0-9]+)|no line): name words: (no call|call) path=(sure|line|line_vowel|segment|segment_greeting|segment_short|segment_near|line_high|ok_lamp|no_path|no_line|late)( shadow)? score=([01]\.\d{3}) line=[a-z_]+ line_words=([0-9]+) segment=[a-z_]+ segment_words=([0-9]+) after_ms=([0-9]+)(?: into_ms=([0-9]+) by=[a-z_]+)? \(LAMP_NAME_WORDS(_LATE)?\)'"'"')
QUIET=re.compile(r'"'"'lamp-voice: a hearing of the name in no line: score ([01]\.\d\d) .* quiet=(call_sure|call_bright|closed_under_the_bar|closed_dull|closed_not_measurable|closed_own_voice|closed_late|closed_short_window) \(path=no_line\)'"'"')
def project(s):
 m=re.fullmatch(r'"'"'lamp-voice second: loopback chat (answered|fallback ([0-9]{1,3}))'"'"',s)
 if m:return dict(kind='"'"'marker'"'"',answered=m[2] is None,status=int(m[2] or 200))
 m=WORD.fullmatch(s)
 if m:
  req,call,path,shadow,score,n,w,wait,into,late=m.groups()
  if bool(late)!=(path=='"'"'late'"'"') or bool(into)!=bool(late) or shadow and not late:return
  return dict(kind='"'"'words'"'"',request=int(req) if req else None,call=call=='"'"'call'"'"',path=path,shadow=bool(shadow),
              score=float(score),line_words=int(n),segment_words=int(w),after_ms=int(wait),into_ms=int(into) if into else None)
 q=QUIET.fullmatch(s)
 if q:return dict(kind='"'"'quiet'"'"',score=float(q[1]),code=q[2])
 m=re.fullmatch(r"lamp-voice second: request ([0-9]+): begun ([0-9]+) ms after a call lamp-name heard that no line took, the first line with words since: the call'"'"'s question \(LAMP_HEARD_CALL_TAKES_NEXT_LINE\)",s)
 if m:return dict(kind='"'"'eligible_next'"'"',request=int(m[1]),delay_ms=int(m[2]))
 m=re.match(r'"'"'lamp-voice second: request ([0-9]+): its answer is played: '"'"',s)
 if m:
  reason=s[m.end():]
  heard=reason.startswith("""lamp-name heard "Hey Lamp" just before it, with no line of its own: the call'"'"'s question (LAMP_HEARD_CALL_TAKES_NEXT_LINE)""")
  return dict(kind='"'"'play_verdict'"'"',request=int(m[1]),simple_heard_call=heard)
def read(lines):
 total=0
 for line in lines:
  v=json.loads(line)
  s=v.get('"'"'MESSAGE'"'"')
  if not isinstance(s,str):continue
  total+=1
  r=project(s)
  if r:yield dict(r,us=int(v['"'"'__REALTIME_TIMESTAMP'"'"']))
 yield dict(kind='"'"'end'"'"',read=total)
if __name__=='"'"'__main__'"'"':
 try:
  for row in read(sys.stdin): print(json.dumps(row,separators=('"'"','"'"','"'"':'"'"')))
 except Exception:sys.exit(7)
'
cd /
sudo -n -H -u "$SUDO_USER" python3 -IB - <<'PY'
import json,os,stat
fd=os.open(os.path.expanduser('~/mind/adapter-owner/adapter.log'),os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
s=os.fstat(fd)
assert stat.S_ISREG(s.st_mode) and s.st_uid==os.getuid() and s.st_size<2000000
for line in os.fdopen(fd,'rb'):
 d=json.loads(line)
 if d.get('chat') is not True:continue
 n=d['first_ms']
 assert n is None or type(n) in (int,float) and 0<=n<1000000
 assert type(d['status']) is int and 100<=d['status']<=599
 assert type(d['time']) in (int,float) and 1e9<=d['time']<1e10
 print(json.dumps(dict(kind='chat',claude=d['engine']=='claude',status=d['status'],first_ms=n,time=d['time'])))
PY
