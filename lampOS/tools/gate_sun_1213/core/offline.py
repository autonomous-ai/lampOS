"""Executable local-only rehearsal and file-to-scorer adapter; never plays audio.

python3 -B offline.py rehearse NEW_OUTPUT
python3 -B offline.py export BLOCK_FIXTURE NEW_OUTPUT
All writes are confined to new children of this package. The fixture bundle's
binding/inventory JSON is explicitly authored, not a fabricated device receipt.
"""
import argparse
import csv
import json
from pathlib import Path

from contracts import Decoder, TOPICS, require
from exporter import export_block
from player import Controller, HERE, run_card
from standins import ClipStandin, RecorderStandin, VirtualClock


def new_output(value):
    p=Path(value).resolve()
    require(HERE in p.parents and not p.exists(), 'output must be new inside this package')
    return p


def read_bundle(folder):
    folder=Path(folder)
    evidence=json.loads((folder/'metadata.json').read_text())
    require(evidence['synthetic'] is True, 'this offline CLI accepts authored synthetic bundles only')
    events=[]
    for topic in TOPICS:
        d=Decoder(topic)
        with (folder/(topic.replace('/','_')+'.jsonl')).open() as stream:
            for raw in stream:
                event=d.feed(raw)
                if event:events.append(event)
    events.sort(key=lambda e:e.at_us)
    return evidence,events


def export_bundle(folder,out):
    e,events=read_bundle(folder)
    return export_block(out,e['planned_rows'],e['attempts'],events,e['confirmations'],e['gates'],e['bindings'],e['inventory'])


def rehearse(out):
    out.mkdir()
    clock=VirtualClock()
    runs={}
    def factory(block,rows):
        durations={r['call_clip']:3_000_000 for r in rows}
        durations.update({r['room_clip']:3_000_000 if r['kind']=='F' else 12_000_000 for r in rows})
        source=RecorderStandin(clock,session='synthetic-'+block)
        sink=ClipStandin(source,durations,startup_us=20_000)
        control=Controller(clock,source,sink,durations,20_000_000_000)
        runs[block]=(rows,source,sink,control)
        return control
    run_card(factory)
    reports=[]
    for block,(rows,source,sink,control) in runs.items():
        bundle=out/block
        bundle.mkdir()
        metadata=dict(synthetic=True, planned_rows=rows,attempts=control.ledger,
                      confirmations=source.confirmations,gates=source.gates,
                      bindings={source.publisher['voice/turn']:[source.boot,source.session]},
                      inventory=source.inventory,clips=sink.plays)
        (bundle/'metadata.json').write_text(json.dumps(metadata,indent=2)+'\n')
        for topic,raw in source.raw.items():
            (bundle/(topic.replace('/','_')+'.jsonl')).write_text('\n'.join(raw)+'\n')
        reports.append(export_bundle(bundle,bundle/'score'))
    aggregate={}
    for r in reports:
        for key,values in r['counts'].items():
            old=aggregate.setdefault(key,[0,0,0,0])
            for i,value in enumerate(values):old[i]+=value
    result=dict(synthetic=True, blocks=list(runs),base_trials=168,counts=aggregate,
                virtual_elapsed_us=clock.now()-1_000_000,
                all_gap_errors_us=sorted({a['gap_error_us'] for _,_,_,c in runs.values() for a in c.ledger}))
    (out/'SUMMARY.json').write_text(json.dumps(result,indent=2)+'\n')
    return result


def main():
    p=argparse.ArgumentParser(description=__doc__)
    sub=p.add_subparsers(dest='action',required=True)
    r=sub.add_parser('rehearse');r.add_argument('out')
    e=sub.add_parser('export');e.add_argument('bundle');e.add_argument('out')
    args=p.parse_args()
    out=new_output(args.out)
    result=rehearse(out) if args.action=='rehearse' else export_bundle(args.bundle,out)
    print(json.dumps(result,sort_keys=True))


if __name__=='__main__':
    main()
