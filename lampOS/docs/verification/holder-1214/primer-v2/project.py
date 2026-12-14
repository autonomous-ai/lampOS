"""Reduce journal JSON on the lamp. Never return unrecognized strings."""
import json,re,sys
WORD=re.compile(r'lamp-voice second: (?:request ([0-9]+)|no line): name words: (no call|call) path=(sure|line|line_vowel|segment|segment_greeting|segment_short|segment_near|line_high|ok_lamp|no_path|no_line|late)( shadow)? score=([01]\.\d{3}) line=[a-z_]+ line_words=([0-9]+) segment=[a-z_]+ segment_words=([0-9]+) after_ms=([0-9]+)(?: into_ms=([0-9]+) by=[a-z_]+)? \(LAMP_NAME_WORDS(_LATE)?\)')
QUIET=re.compile(r'lamp-voice: a hearing of the name in no line: score ([01]\.\d\d) .* quiet=(call_sure|call_bright|closed_under_the_bar|closed_dull|closed_not_measurable|closed_own_voice|closed_late|closed_short_window) \(path=no_line\)')
def project(s):
 m=re.fullmatch(r'lamp-voice second: loopback chat (answered|fallback ([0-9]{1,3}))',s)
 if m:return dict(kind='marker',answered=m[2] is None,status=int(m[2] or 200))
 m=WORD.fullmatch(s)
 if m:
  req,call,path,shadow,score,n,w,wait,into,late=m.groups()
  if bool(late)!=(path=='late') or bool(into)!=bool(late) or shadow and not late:return
  return dict(kind='words',request=int(req) if req else None,call=call=='call',path=path,shadow=bool(shadow),
              score=float(score),line_words=int(n),segment_words=int(w),after_ms=int(wait),into_ms=int(into) if into else None)
 q=QUIET.fullmatch(s)
 if q:return dict(kind='quiet',score=float(q[1]),code=q[2])
 m=re.fullmatch(r"lamp-voice second: request ([0-9]+): begun ([0-9]+) ms after a call lamp-name heard that no line took, the first line with words since: the call's question \(LAMP_HEARD_CALL_TAKES_NEXT_LINE\)",s)
 if m:return dict(kind='eligible_next',request=int(m[1]),delay_ms=int(m[2]))
 m=re.match(r'lamp-voice second: request ([0-9]+): its answer is played: ',s)
 if m:
  reason=s[m.end():]
  heard=reason.startswith("""lamp-name heard "Hey Lamp" just before it, with no line of its own: the call's question (LAMP_HEARD_CALL_TAKES_NEXT_LINE)""")
  return dict(kind='play_verdict',request=int(m[1]),simple_heard_call=heard)
def read(lines):
 total=0
 for line in lines:
  v=json.loads(line)
  s=v.get('MESSAGE')
  if not isinstance(s,str):continue
  total+=1
  r=project(s)
  if r:yield dict(r,us=int(v['__REALTIME_TIMESTAMP']))
 yield dict(kind='end',read=total)
if __name__=='__main__':
 try:
  for row in read(sys.stdin): print(json.dumps(row,separators=(',',':')))
 except Exception:sys.exit(7)
