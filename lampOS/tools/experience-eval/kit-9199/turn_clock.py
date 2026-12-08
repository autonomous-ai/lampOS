"""Counts-only v1 monotonic timing contract, supplied by First at 16:23 Dec 1."""
import re

UUID = r'[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}'
U64 = (1 << 64)-1
VOICE = re.compile(r'(?:lamp-voice(?: second)?: )?turn-clock v=1 boot=('+UUID+r') pid=(\d+) '
    r'turn=(\d+) attempt=(\d+) loop=(on|off) ask=(\d+|na|none) '
    r'final_ns=(\d+|none) ask_ns=(\d+|na|none) grant_ns=(\d+|na|none) '
    r'request_ns=(\d+|none) first_write_ns=(\d+|none) outcome=(answered|held|ended|failed|cancelled)')
POLICY = re.compile(r'(?:lamp-policy: )?grant-clock v=1 boot=('+UUID+r') pid=(\d+) '
    r'ask=(\d+) turn=(\d+|none) recv_ns=(\d+) sent_ns=(\d+) '
    r'verdict=(grant|hold) by=(rule|jev|fallback)')
VOICE_KEYS=('boot','pid','turn','attempt','loop','ask','final_ns','ask_ns','grant_ns',
            'request_ns','first_write_ns','outcome')
POLICY_KEYS=('boot','pid','ask','turn','recv_ns','sent_ns','verdict','by')
INVALID={'lamp-voice':'turn-clock invalid','lamp-policy':'grant-clock invalid'}


def parse_message(unit,message):
    pattern,keys=(VOICE,VOICE_KEYS) if str(unit)=='lamp-voice' else (POLICY,POLICY_KEYS)
    match=pattern.fullmatch(message)
    if not match:raise ValueError('invalid_clock_grammar')
    row=dict(zip(keys,match.groups()))
    for key in keys:
        if key in ('pid','turn','attempt','ask') or key.endswith('_ns'):
            if row[key].isdigit():
                row[key]=int(row[key])
                if row[key]>U64:raise ValueError('clock_integer_overflow')
            elif row[key]=='none':row[key]=None
    if row['pid']<=0 or ('attempt' in row and row['attempt']<=0):
        raise ValueError('invalid_clock_identity')
    if str(unit)=='lamp-voice':
        ask_fields=[row[k] for k in ('ask','ask_ns','grant_ns')]
        if (row['loop']=='off' and ask_fields!=['na']*3) or (row['loop']=='on' and 'na' in ask_fields):
            raise ValueError('invalid_clock_applicability')
        for start,end in (('final_ns','request_ns'),('request_ns','first_write_ns'),('ask_ns','grant_ns')):
            if type(row[start]) is int and type(row[end]) is int and row[end]<row[start]:
                raise ValueError('clock_end_precedes_start')
        if row['loop']=='on' and row['grant_ns'] is not None and (
                row['ask'] is None or row['ask_ns'] is None):
            raise ValueError('grant_without_ask')
        if row['outcome']=='answered' and row['first_write_ns'] is None:
            raise ValueError('answered_without_audio_clock')
    elif row['sent_ns']<row['recv_ns']:
        raise ValueError('clock_end_precedes_start')
    return row


def header_matches(unit,row):
    return (getattr(unit,'boot',None)==row['boot'].replace('-','') and
            getattr(unit,'pid',None)==str(row['pid']))


def canonical(unit,message):
    name=str(unit)
    if name not in INVALID:return None
    marker='turn-clock' if name=='lamp-voice' else 'grant-clock'
    if not (message.startswith(marker) or re.match(r'^lamp-(?:voice(?: second)?|policy): '+marker,message)):
        return None
    try:
        row=parse_message(unit,message)
        if not header_matches(unit,row):raise ValueError('clock_header_mismatch')
    except (ValueError,TypeError):return INVALID[name]
    # Only a full closed grammar matched. Remove the optional redundant prefix.
    return message[message.index(marker):]


def score(events,scored,expected_loop=None,plays=None):
    import evaluation
    voices={}; policies={}; conflicts=set(); invalid=0; leaks=0
    for _,unit,message in events:
        name=str(unit)
        fixed=canonical(unit,message)
        if fixed is None:continue
        if fixed==INVALID[name]:invalid+=1;continue
        row=parse_message(unit,fixed)
        if name=='lamp-voice':
            key=(row['boot'],row['pid'],row['turn'],row['attempt'])
            if expected_loop and row['loop']!=expected_loop:leaks+=1
            if key in voices and voices[key]!=row:conflicts.add(('voice',key))
            voices[key]=row
        else:
            key=(row['boot'],row['ask'])
            if expected_loop=='off':leaks+=1
            if key in policies and policies[key]!=row:conflicts.add(('policy',key))
            policies[key]=row
    reqs=evaluation.requests(events)
    epochs={pid:i for i,pid in enumerate(dict.fromkeys(k[0] for k in reqs))}
    by_epoch={i:pid for pid,i in epochs.items()}
    boots={}
    for _,unit,msg in events:
        if str(unit)=='lamp-voice' and any(p.fullmatch(msg) for p in (*evaluation.GRAMMAR.values(),*evaluation.STARTS)):
            boots.setdefault(unit.pid,set()).add(unit.boot)
    # Ask IDs alone cannot disambiguate a reset/reused voice process/request.
    asks={}
    for key,row in voices.items():
        if type(row['ask']) is int:
            asks.setdefault((row['boot'],row['ask']),set()).add((row['pid'],row['turn'],row['ask_ns'],row['grant_ns']))
    work=scored.get('lines',[])
    ownership_unknown=0; attempt_gaps=0
    if plays is not None:
        # Every attributable request is a turn, including two requests owned
        # by one played utterance. Do not silently select only its first one.
        work=[]
        for index,play in enumerate(plays):
            if play.get('scene') not in ('A','B','C','E') or not play.get('scored',True):continue
            owned=[r for r in scored.get('ownership',[]) if r.get('owner')==index and r.get('status')=='owned']
            uncertain=sum(r.get('status')=='unknown' and index in r.get('possible',[])
                          for r in scored.get('ownership',[]))
            ownership_unknown+=uncertain
            owned.sort(key=lambda r:reqs.get((by_epoch.get(r['request_epoch']),r['request_id']),{}).get('began') or float('inf'))
            if not owned:owned=[{'request_epoch':None,'request_id':None}]
            for ordinal,owner in enumerate(owned):
                work.append({'scene':play['scene'],'i':play['i'],'role':play.get('role','line'),
                             'turn_index':ordinal,'pairing_reliable':not uncertain,**owner})
    turns=[]; used=set()
    for line in work:
        if line['scene'] not in ('A','B','C','E'):continue
        identity={'scene':line['scene'],'i':line['i'],'role':line.get('role','line'),
                  'turn_index':line.get('turn_index',0),
                  'pairing_reliable':line.get('pairing_reliable',True)}
        pid=by_epoch.get(line.get('request_epoch'))
        possible_boots=boots.get(pid,set())
        candidates=[(key,row) for key,row in voices.items() if str(row['pid'])==pid and row['turn']==line.get('request_id')]
        if len(possible_boots)!=1 or None in possible_boots:
            candidates=[]
        else:
            boot=next(iter(possible_boots))
            candidates=[(key,row) for key,row in candidates if row['boot'].replace('-','')==boot]
        if not candidates:
            turns.append({**identity,'attempt':1,'status':'not_measured','reason':'no_attributable_clock',
                          'final_to_request_ms':None,'ask_to_grant_ms':None})
            continue
        attempts={row['attempt'] for _,row in candidates}
        # Count gaps arithmetically; never allocate up to an untrusted attempt ID.
        attempt_gaps+=max(attempts)-len(attempts)
        for key,row in sorted(candidates):
            used.add(key)
            out={**identity,'attempt':row['attempt'],'loop':row['loop'],'outcome':row['outcome'],
                 'final_to_request_ms':None,'ask_to_grant_ms':None,'policy_service_ms':None,
                 'status':'measured','reason':None}
            if ('voice',key) in conflicts or (expected_loop and row['loop']!=expected_loop):
                out.update(status='not_measured',reason='conflicting_clock_or_arm');turns.append(out);continue
            if row['final_ns'] is not None and row['request_ns'] is not None:
                out['final_to_request_ms']=(row['request_ns']-row['final_ns'])/1_000_000
            else:
                out['final_to_request_status']='not_measured' if row['outcome'] in ('answered','failed','cancelled') else 'not_applicable'
            if row['loop']=='off':
                out['ask_to_grant_status']='not_applicable'
            else:
                pk=(row['boot'],row['ask'])
                policy=policies.get(pk)
                joined=(policy is not None and ('policy',pk) not in conflicts and len(asks.get(pk,set()))==1
                        and policy['turn'] in (None,row['turn']))
                times=type(row['ask_ns']) is int and type(row['grant_ns']) is int
                if joined and times and policy['verdict']=='grant' and (
                        row['ask_ns']<=policy['recv_ns']<=policy['sent_ns']<=row['grant_ns']):
                    out['ask_to_grant_ms']=(row['grant_ns']-row['ask_ns'])/1_000_000
                    out['policy_service_ms']=(policy['sent_ns']-policy['recv_ns'])/1_000_000
                    out['ask_to_grant_status']='measured'
                else:
                    out['ask_to_grant_status']='not_measured'
                    out['policy_join_status']='missing_conflicting_or_incomplete'
            turns.append(out)
    return {'version':'turn-clock/1','expected_loop':expected_loop,'turns':turns,
            'voice_records':len(voices),'policy_records':len(policies),'unattributed_voice_records':len(voices)-len(used),
            'invalid_records':invalid,'conflicting_records':len(conflicts),'arm_leaks':leaks,
            'ownership_unknown':ownership_unknown,'missing_attempts':attempt_gaps,
            'capture_integrity':not (invalid or conflicts or leaks or ownership_unknown or attempt_gaps),
            'complete':bool(turns) and not (invalid or conflicts or leaks or ownership_unknown or attempt_gaps) and all(
                t['status']!='not_measured' and t.get('final_to_request_status')!='not_measured'
                and t.get('ask_to_grant_status')!='not_measured' for t in turns),
            'source':'lamp CLOCK_MONOTONIC nanoseconds; v1 contract'}
