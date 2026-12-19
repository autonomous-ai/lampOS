#!/usr/bin/env python3
"""Offline per-request admission verdicts; retain no utterance content."""
import argparse
from collections import Counter
from decimal import Decimal
import json
from pathlib import Path
import re
import sys
from wake_score import timestamp

# pai-voice on a new-OS lamp; journal exports from before the rename name the same program lamp-voice.
VOICES = ('pai-voice', 'lamp-voice')
PREFIX = r'(?:pai|lamp)-voice(?: (?P<route>second|provider))?: '
HEARD = re.compile(PREFIX + r'request (?P<request>\d+) heard (?P<words>\d+) words(?:, the last \d+ ms after the line ended)?')
VERDICT = re.compile(PREFIX + r'request (?P<request>\d+): its answer is (?P<decision>played|held back): (?P<reason>.+)')
TEXT = re.compile(r'(?P<time>\S+)\s+(?P<host>\S+)\s+(?P<unit>[\w.-]+?)(?:\[(?P<pid>\d+)\])?:\s+(?P<message>.*)')
# Exact producer literals. Never copy an arbitrary journal reason to output.
REASONS = {
 'the lamp began this turn itself': ('answered','simple_owned'),
 'begun within 20 s of the end of the lamp\'s last words (PAI_SIMPLE_CALL)': ('answered','simple_window_20s'),
 'lamp-name heard "Hey Lamp" at its start, or a tap or a computer\'s turn called it': ('answered','simple_called'),
 'begun within 15 s of "Hey Lamp" (PAI_SIMPLE_CALL)': ('answered','simple_call_carry_15s'),
 'not "Hey Lamp", and no conversation going on (PAI_SIMPLE_CALL)': ('held','simple_held'),
 'no words heard in it (PAI_SIMPLE_CALL)': ('held','simple_no_words'),
 'its name was heard close to the lamp': ('answered','name_near'),
 'its name was heard in the room\'s sound': ('answered','name_heard'),
 'the lamp\'s name was heard in the room\'s sound': ('answered','name_heard'),
 'its name was heard plainly in the room\'s sound': ('answered','name_heard'),
 'someone tapped its head to talk to it': ('answered','tap'),
 'a computer opened a turn for it to answer': ('answered','computer'),
 '"Hey Lamp" at the line\'s start': ('answered','text_call'),
 'the text shows it was called': ('answered','text_call'),
 'it follows the lamp\'s name said alone': ('answered','after_bare_call'),
 'its name woke it, and someone spoke before it went back to sleep': ('answered','after_wake'),
 'a conversation with the lamp is going on': ('answered','conversation'),
 'someone is turned to the lamp': ('answered','turned'),
 'someone close to the lamp and turned to it spoke': ('answered','addressed'),
 'the first thing said after the lamp\'s own news': ('answered','after_news'),
 'a question about the lamp\'s own task, reminder or timer': ('answered','own_work'),
 'the session has heard enough to be trusted': ('answered','trusted'),
 'the room is not known to be busy': ('answered','room_not_busy'),
 'a short sound, heard as a short word said to the lamp': ('answered','short_word'),
 'a short sound, said close to the lamp': ('answered','short_sound_near'),
 'a short sound, with someone turned to the lamp': ('answered','short_sound_turned'),
 'nobody spoke to the lamp: no name, nobody turned to it, no conversation with it going on': ('held','not_addressed'),
 'a busy room, and nothing shows it was called or that anyone is turned to the lamp': ('held','busy_uncalled'),
 'a busy room: its name was heard in the sound, and nobody is turned to the lamp': ('held','busy_unturned'),
 'said to someone it calls by name, not to the lamp': ('held','to_another'),
 'window': ('answered','window_unspecified'),
 'call': ('answered','call_unspecified'),
 'heard-call': ('answered','heard_call_unspecified'),
 'other': ('answered','reason_lost'),
 'held': ('held','reason_lost'),
}
SUFFIXES = (
 ", only as the conversation going on, with no tie to the lamp: the model is told it may be people's talk, and its answer keeps no conversation going (PAI_UNTIED_GOING_ON)",
 ", only as the conversation going on, begun over the lamp's answer: the model is not told it may be people's talk",
 ", only as the conversation going on: the model is told so",
)


def reason_of(raw, decision):
    # The literals above name a reason's switch as a new-OS lamp does; an export saved before the rename named it
    # by its old prefix, which reads the same.
    raw = raw.replace('(LAMP_', '(PAI_')
    base = raw
    qualifier = None
    for index, suffix in enumerate(SUFFIXES):
        if raw.endswith(suffix):
            base = raw[:-len(suffix)]
            qualifier = ('untied_conversation','conversation_over_answer','conversation_only')[index]
            break
    match = REASONS.get(base)
    if match is None or match[0] != decision:
        return {'category':'unknown_reason','reason':None,'qualifier':None}
    return {'category':match[1], 'reason':base, 'qualifier':qualifier}


def events(lines):
    for lineno, raw in enumerate(lines,1):
        try:
            if raw.lstrip().startswith('{'):
                item=json.loads(raw)
                if not isinstance(item,dict): raise ValueError()
                if item.get('_SYSTEMD_UNIT') not in {voice + '.service' for voice in VOICES}: continue
                message=item.get('MESSAGE')
                if not isinstance(message,str): raise ValueError()
                stamp=item.get('__REALTIME_TIMESTAMP')
                pid=item.get('_PID');boot=item.get('_BOOT_ID')
                host=None
            else:
                m=TEXT.fullmatch(raw.rstrip('\n'))
                if not m:
                    if re.search(r'(?:pai|lamp)-voice(?: second| provider)?: request \d+(?: heard |: its answer is )',raw):
                        raise ValueError()
                    continue
                if m['unit'] not in VOICES: continue
                message=m['message']; stamp=m['time'];pid=m['pid'];host=m['host']
                boot=host[5:] if host.startswith('boot-') else None
            heard=HEARD.fullmatch(message);verdict=VERDICT.fullmatch(message)
            if not heard and not verdict:
                if re.match(PREFIX+r'request \d+(?: heard |: its answer is )',message): raise ValueError()
                continue
            if not isinstance(pid,str) or not re.fullmatch(r'[1-9]\d*',pid): raise ValueError()
            if boot is not None and (not isinstance(boot,str) or not re.fullmatch(r'[0-9a-f]{32}',boot)):raise ValueError()
            if host is None:
                if not isinstance(stamp,str) or not re.fullmatch(r'\d+',stamp):raise ValueError()
                at=Decimal(stamp)/1_000_000
            else:at=timestamp(stamp)
            m=heard or verdict
            event={'at':str(at),'boot':boot,'pid':pid,'route':m['route'] or 'unspecified','request':int(m['request'])}
            if heard:event.update(kind='heard',words=int(m['words']))
            else:
                decision='answered' if m['decision']=='played' else 'held'
                event.update(kind='verdict',verdict=decision,**reason_of(m['reason'],decision))
            yield event
        except (ValueError,TypeError,OverflowError):
            raise ValueError(f'invalid gate record at line {lineno}; no content retained') from None


def analyze(lines,start=None,end=None,nonempty=False):
    start=timestamp(start) if start is not None else None
    end=timestamp(end) if end is not None else None
    if start is not None and end is not None and start>=end:raise ValueError('invalid time range')
    requests={};duplicates=0;seen=set()
    for event in events(lines):
        signature=json.dumps(event,sort_keys=True)
        if signature in seen:
            duplicates+=1;continue
        seen.add(signature)
        key=(event['boot'],event['pid'],event['route'],event['request'])
        row=requests.setdefault(key,dict(boot=key[0],pid=key[1],route=key[2],request=key[3],heard=[],verdicts=[]))
        if event['kind']=='heard':row['heard'].append({'at':event['at'],'words':event['words']})
        else:row['verdicts'].append({k:event[k] for k in ['at','verdict','category','reason','qualifier']})
    rows=[];excluded=0
    for row in requests.values():
        row['heard'].sort(key=lambda x:Decimal(x['at']));row['verdicts'].sort(key=lambda x:Decimal(x['at']))
        at=Decimal((row['heard'] or row['verdicts'])[0]['at'])
        if (start is not None and at<start) or (end is not None and at>=end):excluded+=1;continue
        words=row['heard'][0]['words'] if len(row['heard'])==1 else None
        if nonempty and (words is None or words==0):excluded+=1;continue
        outcomes={v['verdict'] for v in row['verdicts']}
        row['at']=str(at);row['words']=words
        row['ambiguous_line']=len(row['heard'])>1
        row['identity_scope']='boot_pid_route_request' if row['boot'] is not None else 'pid_route_request_only'
        row['verdict']='mixed' if len(outcomes)>1 else next(iter(outcomes),'unknown')
        categories={v['category'] for v in row['verdicts']}
        row['category']=next(iter(categories)) if len(categories)==1 else ('multiple_reasons' if categories else 'no_verdict')
        row['first_verdict']=row['verdicts'][0] if row['verdicts'] else None
        row['last_verdict']=row['verdicts'][-1] if row['verdicts'] else None
        rows.append(row)
    rows.sort(key=lambda r:(Decimal(r['at']),r['pid'],r['request']))
    return {'schema':'gate-verdicts/1','rows':rows,'summary':{
        'request_rows':len(rows),'with_heard_count':sum(bool(r['heard']) for r in rows),
        'nonempty_unambiguous_rows':sum(r['words'] is not None and r['words']>0 for r in rows),
        'zero_word_rows':sum(r['words']==0 for r in rows),'verdict_only_rows':sum(not r['heard'] for r in rows),
        'ambiguous_line_rows':sum(r['ambiguous_line'] for r in rows),
        'verdicts':dict(sorted(Counter(r['verdict'] for r in rows).items())),
        'categories':dict(sorted(Counter(r['category'] for r in rows).items())),
        'duplicate_records':duplicates,'excluded_rows':excluded},
        'notes':[
         'Answered means the logged admission verdict, not proof of audible completion. No speaker identity or two-person presence is inferred.',
         'Identity joins boot/PID/route/request. Without boot metadata PID reuse across boots cannot be excluded; never concatenate such exports across restarts.',
         'Every verdict is retained. Conflicting held/answered outcomes stay mixed; repeated heard observations stay ambiguous. Missing verdict is unknown, never held.',
         'Only fixed recognized reason strings are emitted. Unknown reasons are redacted; previously collapsed call/window/held exports cannot regain detail.',
         'Time filtering uses first heard-count timestamp, or first verdict if heard is missing, in [start,end). Verdict history for the selected request remains intact.',
         'Duplicate count-only records are collapsed per identity/time/value. No audio, utterance text, or arbitrary journal payload is retained.']}


ROUNDS = {'primary', 'primary_b', 'repeat_1', 'repeat_2', 'other'}
ORIGINS = {'name_detector', 'tap', 'computer', 'owned', 'unknown'}
COARSE = {'unknown_reason', 'reason_lost', 'call_unspecified', 'window_unspecified', 'heard_call_unspecified'}


def safe_row(row, ordinal):
    return {'ordinal':ordinal, 'round':'journal', 'at':row['at'], 'words':row['words'],
        'logged_verdict':row['verdict'], 'ambiguous_line':row['ambiguous_line'],
        'heard_observations':row['heard'],
        'verdict_observations':[{'at':v['at'],'verdict':v['verdict'],'reason_code':v['category'],
                                 'qualifier':v['qualifier']} for v in row['verdicts']],
        'admission_reason':row['category'] if len(row['verdicts'])==1 else None,
        'audible_result':'unknown', 'category':'unresolved',
        'failure':'missing_case_join', 'counterfactual_9214':'unmeasured',
        'direct_veto_9183':False}


def validate_cases(cases):
    if not isinstance(cases,list) or not cases:raise ValueError('cases must be a nonempty array')
    seen_cases=set();seen_attempts=set()
    required={'round','case','attempts','final','audible_result'}
    for case in cases:
        if not isinstance(case,dict) or not required <= case.keys() or case.keys()-required-{'call_origin','not_directed_call_confirmed'}:
            raise ValueError('invalid case fields')
        if not isinstance(case['round'],str) or case['round'] not in ROUNDS or type(case['case']) is not int or case['case']<=0:
            raise ValueError('invalid round or ordinal')
        key=(case['round'],case['case'])
        if key in seen_cases:raise ValueError('duplicate case')
        seen_cases.add(key)
        if case['audible_result'] not in ('answered','silent','unknown'):raise ValueError('invalid audible result')
        if not isinstance(case.get('call_origin','unknown'),str) or case.get('call_origin','unknown') not in ORIGINS:
            raise ValueError('invalid call origin')
        if type(case.get('not_directed_call_confirmed',False)) is not bool:raise ValueError('invalid confirmation')
        attempts=case['attempts']
        if not isinstance(attempts,list) or not attempts:raise ValueError('missing attempts')
        for a in attempts:
            if not isinstance(a,dict) or set(a)!={'boot','pid','route','request'}:raise ValueError('invalid attempt fields')
            if a['boot'] is not None and (not isinstance(a['boot'],str) or not re.fullmatch('[0-9a-f]{32}',a['boot'])):raise ValueError('invalid boot')
            if not isinstance(a['pid'],str) or not re.fullmatch('[1-9][0-9]*',a['pid']):raise ValueError('invalid pid')
            if a['route'] not in ('second','provider','unspecified') or type(a['request']) is not int or a['request']<0:raise ValueError('invalid request')
            key=tuple(a[k] for k in ('boot','pid','route','request'))
            if key in seen_attempts:raise ValueError('attempt reused across cases or within case')
            seen_attempts.add(key)
        final=case['final']
        if final is not None:
            if not isinstance(final,dict) or set(final)!={'attempt','at'} or type(final['attempt']) is not int or not 0<=final['attempt']<len(attempts):raise ValueError('invalid final join')
            timestamp(final['at'])


def score(lines,start=None,end=None,nonempty=False,cases=None):
    if cases is not None and (start is not None or end is not None or nonempty):
        raise ValueError('case mode uses explicit case selection, not time/nonempty filters')
    private=analyze(lines,start,end,nonempty)
    rows=[safe_row(row,i+1) for i,row in enumerate(private['rows'])]
    if cases is not None:
        validate_cases(cases)
        index={tuple(row[k] for k in ('boot','pid','route','request')):row for row in private['rows']}
        rows=[]
        for case in cases:
            attempts=[index.get(tuple(a[k] for k in ('boot','pid','route','request'))) for a in case['attempts']]
            out={'ordinal':case['case'],'round':case['round'],'attempt_count':len(attempts),
                 'attempts':[safe_row(r,i+1) if r is not None else {'ordinal':i+1,'failure':'missing_attempt'} for i,r in enumerate(attempts)],
                 'logged_verdict':'unknown','admission_reason':None,'audible_result':case['audible_result'],
                 'category':'unresolved','failure':None,'counterfactual_9214':'unmeasured','direct_veto_9183':False}
            rows.append(out)
            if any(r is None for r in attempts):out['failure']='missing_attempt';continue
            if len({a['route'] for a in case['attempts']})>1:out['failure']='mixed_routes';continue
            if any(a['boot'] is None for a in case['attempts']):out['failure']='missing_boot_identity';continue
            if len({a['boot'] for a in case['attempts']})>1:out['failure']='mixed_boots';continue
            if any(r['ambiguous_line'] for r in attempts):out['failure']='ambiguous_line';continue
            final=case['final']
            if final is None:out['failure']='missing_final_admission';continue
            chosen=attempts[final['attempt']]
            matches=[v for v in chosen['verdicts'] if Decimal(v['at'])==timestamp(final['at'])]
            if len(matches)!=1:out['failure']='nonunique_final_admission';continue
            v=matches[0];code=v['category'];out['logged_verdict']=v['verdict'];out['admission_reason']=code
            out['at']=v['at'];out['words']=chosen['words']
            if chosen['verdict']=='mixed':out['failure']='contradictory_verdicts';continue
            if any(Decimal(other['at'])>Decimal(v['at']) for other in chosen['verdicts']):
                out['failure']='superseded_admission';continue
            if case['audible_result']=='unknown':out['failure']='missing_audible_evidence';continue
            if v['verdict']=='held':
                out['failure']='held_no_answer' if case['audible_result']=='silent' else 'held_but_audible'
                continue
            if case['audible_result']!='answered':out['failure']='play_without_audible_answer';continue
            if code in COARSE:out['failure']='unrecognized_or_reduced_reason';continue
            if code=='simple_window_20s':out['category']='window_20s'
            elif code=='simple_called' and case.get('call_origin')=='name_detector' and case.get('not_directed_call_confirmed'):
                out['category']='misheard_call'
            elif code in {'simple_owned','simple_called','simple_call_carry_15s'}:out['category']='simple_call_admission'
            else:out['category']='other'
            out['subtype']=code
    summary={'rows':len(rows),'categories':dict(sorted(Counter(r['category'] for r in rows).items())),
             'logged_verdicts':dict(sorted(Counter(r['logged_verdict'] for r in rows).items())),
             'by_round':{},'journal_counts':private['summary']}
    for group in sorted({r['round'] for r in rows}):
        members=[r for r in rows if r['round']==group]
        summary['by_round'][group]={'rows':len(members),'categories':dict(sorted(Counter(r['category'] for r in members).items())),
            'logged_verdicts':dict(sorted(Counter(r['logged_verdict'] for r in members).items()))}
    if cases is not None:
        del summary['categories']
        del summary['logged_verdicts']
    return {'schema':'gate-verdicts/1','mode':'cases' if cases is not None else 'journal',
            'contract':'9154-c7300757204','rows':rows,'summary':summary,'notes':[
        'Logged answered is admission, not proof of audible completion. Case mode requires operator-supplied exact attempt/final-verdict and audible-result joins; time proximity is never a join.',
        'Canonical categories are window_20s, misheard_call, simple_call_admission, other, unresolved. Journal-only categories remain unresolved without case/audible proof.',
        'Misheard_call requires simple_called, name_detector origin and independent not-directed-call confirmation. It is not proof of ASR corruption.',
        'Simple rule precedence is owned > called > no-words Hold > 20s window > 15s carry > Hold. Existing final reasons are read, never reconstructed from an open window or kept boolean.',
        'First/repeat rounds remain separate. Held/rejected attempts are not substituted for the answer-producing decision. Missing, contradictory or mixed-route joins stay unresolved.',
        'Counterfactual 9214 stays unmeasured without separate valid attention evidence. 9183 has no direct admission veto.',
        'Output contains local ordinals, counts, times and closed codes only; no request, process, boot or person IDs, raw reasons or utterances. Input attempt maps stay local.',
        *private['notes'][:1],
        'Without case input, rows are request ordinals, not proven fixture cases. Unknown reasons are redacted; coarse old exports cannot regain the detailed reason.']}


def table(result):
    out=['round/case | time | words | logged verdict | final reason code | category | unresolved reason',
         '--- | --- | --- | --- | --- | --- | ---']
    for r in result['rows']:
        out.append(f"{r['round']}/{r['ordinal']} | {r.get('at','?')} | {r.get('words','?')} | {r['logged_verdict']} | {r['admission_reason'] or '?'} | {r['category']} | {r['failure'] or '-'}")
    out.extend(['',json.dumps(result['summary'],sort_keys=True),'',*result['notes']])
    return '\n'.join(out)+'\n'


def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--journal',type=Path,required=True)
    parser.add_argument('--cases',type=Path,help='local exact fixture/attempt/final/audible receipt map')
    parser.add_argument('--start');parser.add_argument('--end')
    parser.add_argument('--nonempty',action='store_true',help='select only unambiguous positive word-count rows')
    parser.add_argument('--format',choices=('json','table'),default='table')
    args=parser.parse_args(argv)
    try:
        with args.journal.open() as source:
            result=score(source,args.start,args.end,args.nonempty,json.loads(args.cases.read_text()) if args.cases else None)
        print(json.dumps(result,indent=2,allow_nan=False) if args.format=='json' else table(result))
    except (ValueError,OSError):
        print('gate-verdicts: invalid or unreadable input; check journal identity/time format. No report emitted.',file=sys.stderr)
        return 2
    return 0

if __name__=='__main__':raise SystemExit(main())
