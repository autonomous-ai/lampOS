from project import project,read
import json
s='lamp-voice second: request 240: name words: call path=late score=0.914 line=none line_words=0 segment=greeting_lamp segment_words=2 after_ms=2640 into_ms=3400 by=segment (LAMP_NAME_WORDS_LATE)'
assert project(s)['into_ms']==3400
assert project(s.replace('late score','late shadow score'))['shadow']
s=s.replace('call path=late','no call path=no_line').replace(' into_ms=3400 by=segment','').replace('_LATE','').replace('request 240','no line')
r=project(s)
assert r['request'] is None and not r['call'] and r['into_ms'] is None and r['segment_words']==2
assert project(s.replace('no_line','PRIVATE')) is None
q='lamp-voice: a hearing of the name in no line: score 0.85 window_ms 301 quiet=closed_dull (path=no_line)'
assert project(q)['code']=='closed_dull'
rows=list(read([json.dumps(dict(MESSAGE=x,__REALTIME_TIMESTAMP='12345678')) for x in ('PRIVATE',s,q)]))
assert len(rows)==3 and rows[-1]['read']==3 and 'PRIVATE' not in str(rows)
print('PASS late, shadow, no line, quiet negative, excluded text')
assert project("lamp-voice second: request 7: begun 2000 ms after a call lamp-name heard that no line took, the first line with words since: the call's question (LAMP_HEARD_CALL_TAKES_NEXT_LINE)")['delay_ms']==2000
assert not project('lamp-voice second: request 7: its answer is played: PRIVATE')['simple_heard_call']
assert project("""lamp-voice second: request 7: its answer is played: lamp-name heard "Hey Lamp" just before it, with no line of its own: the call's question (LAMP_HEARD_CALL_TAKES_NEXT_LINE)""")['simple_heard_call']
