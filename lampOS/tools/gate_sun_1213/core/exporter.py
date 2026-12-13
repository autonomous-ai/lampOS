"""Strict counts exporter to pinned bars9012.py, scoped by block.

Confirmation and gate messages use observed Rust formatters. Scoped messages,
publisher bindings and complete-cut inventories are LOCAL input contracts that
need a reviewed lamp-side extraction receipt before live use; they are not new
or asserted device APIs. Missing print/cut evidence refuses a scorer result.
"""
import csv
import hashlib
import importlib.util
import json
from pathlib import Path

from contracts import Stop, print_metadata, line_metadata, require
from player import SEALED

SCORER = SEALED / 'reference/quiet/bars9012.py'


def key_of(row):
    return row['clock_id'], row['session_id'], row['request']


def coverage(events, identity, start, end):
    stamps = sorted(e.payload['stamp']['at_us'] for e in events if e.topic == 'voice/timing' and e.key[:2] == identity)
    before = [t for t in stamps if t <= start]
    after = [t for t in stamps if t >= end]
    require(before and after, 'timing coverage does not bracket block')
    points = [before[-1]] + [t for t in stamps if start < t < end] + [after[0]]
    require(all(b-a <= 500_000 for a, b in zip(points, points[1:])), 'timing coverage hole')


def normalized_lines(events, scoped_confirmations, scoped_gates, publisher_bindings, inventory):
    """No speech text is accepted, emitted or used as evidence of playout."""
    cuts, gates, verdicts, parts, terminals, spoken = {}, {}, {}, {}, {}, set()
    for scope in scoped_confirmations:
        require(set(scope) == {'clock_id', 'session_id', 'message'}, 'confirmation scope fields')
        metadata = line_metadata(scope['message'])
        metadata.update(clock_id=scope['clock_id'], session_id=scope['session_id'])
        key = key_of(metadata)
        require(key not in cuts, 'duplicate line confirmation')
        cuts[key] = metadata
    for scope in scoped_gates:
        require(set(scope) == {'clock_id', 'session_id', 'message'}, 'gate scope fields')
        metadata = print_metadata(scope['message'])
        key = (scope['clock_id'], scope['session_id'], metadata['request'])
        require(key not in gates, 'duplicate gate row')
        gates[key] = metadata
    expected = [tuple(x) for x in inventory]
    require(len(expected) == len(set(expected)) and set(expected) == set(cuts), 'incomplete cut inventory')
    require(set(gates) == set(cuts), 'missing/extra print evidence; unknown is not unprinted')
    for event in events:
        p = event.payload
        if event.topic == 'voice/turn':
            binding = publisher_bindings.get(event.publisher)
            require(binding is not None and len(binding) == 2, 'unbound verdict publisher/service')
            key = (*binding, p['request'])
            require(key not in verdicts, 'duplicate verdict')
            verdicts[key] = p['verdict']
        elif event.topic == 'voice/playout':
            parts.setdefault(event.key, []).append((p['start_us'], p['end_us'], p['level']))
        else:
            if p['state'] == 'speaking':
                spoken.add(event.key)
            if p['event'] == 'finished':
                terminals[event.key] = min(terminals.get(event.key, p['stamp']['at_us']),
                                           p['stamp']['at_us'])
            require(p['event'] not in ('cancelled', 'interrupted'), 'interrupted scoring evidence')
    require(set(verdicts) <= set(cuts), 'verdict without cut inventory')
    require(set(parts) <= set(cuts), 'playout without line-start evidence; cannot place orphan')
    result = []
    for key, cut in sorted(cuts.items(), key=lambda kv: kv[1]['start_us']):
        require(key in terminals, 'cut has no terminal evidence')
        last_end = max((end for _, end, _ in parts.get(key, [])), default=None)
        require(last_end is None or terminals[key] >= last_end,
                'finished before committed playout end')
        sound = any(level > 0 for _, _, level in parts.get(key, []))
        require(not sound or key in spoken, 'playout missing speaking evidence')
        require(key not in spoken or key in parts, 'speaking missing playout evidence')
        verdict = verdicts.get(key)
        require(verdict is not None or sound, 'missing verdict is not a held line')
        gate = gates[key]
        outcome = ('orphan' if verdict != 'answered' else 'answered') if sound else 'held'
        result.append(dict(cut, **{k:v for k,v in gate.items() if k != 'request'},
                           outcome=outcome, verdict=verdict or 'absent', speech=sound,
                           playout_end_us=last_end))
    return result


def export_block(out, planned_rows, attempts, events, confirmations, gates, bindings, inventory):
    require(planned_rows and len({r['block'] for r in planned_rows}) == 1, 'one block per export')
    require(all(r.get('kind') in ('O', 'S', 'F') for r in planned_rows), 'unknown trial kind')
    block, build = planned_rows[0]['block'], planned_rows[0]['build']
    planned = {r['trial_key']: r for r in planned_rows}
    require(len(planned) == len(planned_rows), 'duplicate planned trial')
    seen, trial_rows, complete = {}, [], []
    require(attempts, 'no attempted trials')
    identity = (attempts[0]['clock_id'], attempts[0]['session_id'])
    previous_end = -1
    for a in attempts:
        require(a['block'] == block and a['build'] == build and a['trial'] in planned
                and (a['clock_id'], a['session_id']) == identity, 'attempt identity/plan mismatch')
        require(a['kind'] == planned[a['trial']]['kind'] and a['status'] in ('complete', 'unanswered'), 'incomplete trial')
        history = seen.setdefault(a['trial'], [])
        require(a['attempt'] == len(history)+1 <= 2 and (not history or history[0]['status'] == 'unanswered'), 'invalid retry')
        history.append(a)
        require(a['call_start_us'] >= previous_end and a['call_end_us'] > a['call_start_us']
                and a['end_us'] > a['call_end_us'], 'overlapping or invalid trial bounds')
        previous_end = a['end_us']
        if a['status'] == 'complete':
            require(a['call_start_us'] < a['said_end_us'] < a['room_start_us'] < a['room_end_us'] < a['end_us'], 'trial edge order')
            require(0 <= a['room_start_us']-a['said_end_us']-int(planned[a['trial']]['gap'])*1_000_000 <= 100_000,
                    'trial gap mismatch')
            complete.append(a)
        trial_rows.append(dict(build=build, trial=f"{block}:{a['trial']}:{a['attempt']}", kind=a['kind'],
                               call_start=a['call_start_us']/1e6,
                               said_end='-' if a['said_end_us'] is None else a['said_end_us']/1e6,
                               room_start=a.get('room_start_us', 0)/1e6 if a['status']=='complete' else '-',
                               room_end=a.get('room_end_us', 0)/1e6 if a['status']=='complete' else '-'))
    require(set(seen) == set(planned), 'missing planned trials')
    first = [a['trial'] for a in attempts if a['attempt'] == 1]
    require(first == list(planned), 'seed order changed')
    tail = [a['trial'] for a in attempts if a['attempt'] == 2]
    require(tail == [t for t in first if seen[t][0]['status']=='unanswered'], 'missing/reordered tail retry')
    require([a['attempt'] for a in attempts] == [1]*len(first)+[2]*len(tail), 'retry not at tail')
    start, end = attempts[0]['call_start_us'], attempts[-1]['end_us']
    coverage(events, identity, start, end)
    lines = normalized_lines(events, confirmations, gates, bindings, inventory)
    require(all(key_of(x)[:2] == identity and start <= x['start_us'] < end for x in lines), 'line outside block/session')
    require(not (build == 'G' and any(x['gate_reason']=='no_prints' for x in lines)), 'fatal G no_prints diagnostic')
    # Bind EVERY cut, including call lines, void attempts and later chains.
    metadata = []
    for line in lines:
        own = [a for i,a in enumerate(attempts) if a['call_start_us'] <= line['start_us'] < (attempts[i+1]['call_start_us'] if i+1 < len(attempts) else end)]
        require(len(own) == 1, 'line unbound or ambiguous trial')
        a = own[0]
        metadata.append(dict(line, block=block, build=build, trial=a['trial'], attempt=a['attempt'], kind=a['kind']))
    bykey = {key_of(x): x for x in lines}
    for a in complete:
        key = (*identity, a['request'])
        require(key in bykey and bykey[key]['speech'] and bykey[key]['playout_end_us'] == a['said_end_us'],
                'call answer not bound to observed playout end')
        # Re-export must enforce the registered drain independently of the
        # controller or a caller-supplied attempt receipt. Block coverage above
        # brackets this endpoint and rejects heartbeat holes through it.
        last = max([a['room_end_us']] + [x['playout_end_us'] for x in metadata
                   if x['trial'] == a['trial'] and x['attempt'] == a['attempt']
                   and x['playout_end_us'] is not None])
        require(a['end_us'] >= last + 25_000_000, 'incomplete registered quiet drain')
    score_lines = [dict(build=build, t=x['start_us']/1e6, outcome=x['outcome'], printed=x['printed'], cosine=x['cosine']) for x in lines]
    no_cut = [f"{a['trial']}:{a['attempt']}" for a in complete if a['kind']=='F'
              and not any(a['room_start_us'] <= x['start_us'] < a['room_end_us'] + 2_000_000 for x in lines)]
    # Verify frozen scorer against the sealed package manifest before loading it.
    manifest = (SEALED / 'SHA256SUMS').read_text().splitlines()
    expected = [s.split('  ',1)[0] for s in manifest if s.endswith('  reference/quiet/bars9012.py')]
    require(len(expected)==1 and hashlib.sha256(SCORER.read_bytes()).hexdigest()==expected[0], 'scorer pin mismatch')
    spec = importlib.util.spec_from_file_location('pinned_bars9012', SCORER)
    scorer = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(scorer)
    counts = {f'{b}:{k}': v for (b,k),v in scorer.tally(trial_rows, score_lines).items()}
    out = Path(out)
    out.mkdir(exist_ok=False)
    def tsv(name, rows, fields):
        with (out/name).open('x', newline='') as f:
            writer = csv.DictWriter(f, fields, delimiter='\t')
            writer.writeheader()
            writer.writerows(rows)
    tsv('TRIALS.tsv', trial_rows, ['build','trial','kind','call_start','said_end','room_start','room_end'])
    tsv('LINES.tsv', score_lines, ['build','t','outcome','printed','cosine'])
    (out/'BOUND-LINES.json').write_text(json.dumps(metadata, indent=2)+'\n')
    report = dict(block=block, counts=counts, no_cut_F=no_cut, orphan=sum(x['outcome']=='orphan' for x in lines),
                  trial_attempts=len(attempts), unanswered=sum(a['status']=='unanswered' for a in attempts),
                  physical_end_verified=False, evidence='synthetic_or_unreviewed_until_external_receipts')
    (out/'REPORT.json').write_text(json.dumps(report, indent=2)+'\n')
    return report
