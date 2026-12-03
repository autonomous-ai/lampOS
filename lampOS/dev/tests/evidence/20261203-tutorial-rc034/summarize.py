import collections,json,math,sys
from pathlib import Path
r=json.loads(Path(sys.argv[1]).read_text())
body=collections.defaultdict(list)
lights=collections.Counter()
speech=[]
for event in r['events']:
 topic=event['topic'];m=event['metadata']
 if topic=='body/gesture': body[m.get('name','unknown')].append({'phase':event['phase'],'ms':event['elapsed_ms'],**m})
 elif topic=='light/drawn': lights[json.dumps(m,sort_keys=True)]+=1
 else: speech.append(event)
durations=[]
for name,events in body.items():
 start=None
 for e in events:
  if e.get('state')=='began':start=e
  elif e.get('state')=='over' and start is not None:
   durations.append({'name':name,'began_phase':start['phase'],'over_phase':e['phase'],'began_ms':start['ms'],'over_ms':e['ms'],'duration_ms':round(e['ms']-start['ms'],3)})
   start=None
spans={phase:{'samples':s['samples'],'spans_degrees':{name:round(math.degrees(v['max']-v['min']),6) for name,v in s['joints'].items()}} for phase,s in r['joint_summaries'].items()}
result={'bridge_before':r['bridge_before'],'bridge_after':r.get('bridge_after'),'tutorial_head':r['tutorial_head'],'client_version':r['client_version'],'lock_acquired_utc':r['lock_acquired_utc'],'finished_utc':r['finished_utc'],'lock_released':r.get('lock_released',False),'elapsed_s':r['elapsed_s'],'lesson06_preparation':r.get('lesson06_preparation'),'rows':r['rows'],'body_events':dict(body),'body_durations':durations,'joints':spans,'light_states':[{'metadata':json.loads(k),'samples':v} for k,v in lights.items()],'speech_metadata':speech,'observer_errors':r['observer_errors']}
print(json.dumps(result,indent=2))
