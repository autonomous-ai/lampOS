#!/usr/bin/env node
// Synthetic inputs only. Existing JS reducers are the reference, never edited.
// --write refreshes the checked-in oracle; default mode verifies it byte-for-byte.
import assert from 'node:assert/strict';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {scanJournal} from '../../../tools/fleet-health/journal_source.mjs';
import {createSetupReducer} from '../../../tools/fleet-health/setup_journal.mjs';
import {createGhostReducer} from '../../../tools/fleet-health/ghost_journal.mjs';

assert.ok(process.argv.length===2 || (process.argv.length===3&&process.argv[2]==='--write'));
const START=Date.parse('2026-11-29T00:00:00Z')*1000;
const window={start_us:START,end_us:START+600_000_000};
const CANARY='SYNTHETIC_PRIVATE_CANARY';
const face=height=>`lamp-eyes: someone at the lamp (face, ${height} of the picture tall)`;
const voice='lamp-eyes: someone at the lamp (voice)';
const nothing='lamp-eyes: someone at the lamp (nothing)';
const row=(offset,message,unit='lamp-eyes',extra={})=>JSON.stringify({
  MESSAGE:message,__REALTIME_TIMESTAMP:String(START+offset),_SYSTEMD_UNIT:`${unit}.service`,
  _HOSTNAME:CANARY,_PID:'9876543210',...extra
})+'\n';
const setup=[
  ['lamp-voice','lamp-voice: onboarding: setup_step step touch outcome done: noted'],
  ['lamp-voice','lamp-voice: onboarding: setup_step step none outcome failed: noted'],
  ['lamp-voice','lamp-voice: onboarding: setup_step step  outcome done: noted'],
  ['lamp-voice',`lamp-voice: onboarding: setup_step step touch outcome skipped: refused (${CANARY})`],
  ['lamp-voice','lamp-voice: onboarding: redo_setup step all outcome none: noted'],
  ['lamp-voice',`lamp-voice: onboarding: redo_setup step touch outcome none: refused (${CANARY})`],
  ['lamp-voice','lamp-voice: onboarding: paused by voice: nothing asked until they carry on'],
  ['lamp-voice','lamp-voice: onboarding: carried on by voice'],
  ['lamp-voice','lamp-voice: onboarding: touch not done (failed): asked again, coached, time 1: every walk step is needed'],
  ['lamp-voice','lamp-voice: onboarding: how_you_sound: nothing said in 10 s: asked again, coached, time 2'],
  ['lamp-eyes','lamp-eyes: required-face Admitted { at_us: 99999999999999999999 }'],
  ['lamp-eyes','lamp-eyes: required-face Stalled { reason: Geometry(Small) }'],
  ['lamp-eyes','lamp-eyes: required-face Failed { reason: Storage }'],
  ['lamp-cloud','lamp-cloud: onboarding.step: where_you_sit handed to the client, walk 1'],
  ['lamp-cloud',`lamp-cloud: onboarding.step: make_skill handed to the client, walk 1, not kept (${CANARY}): tried again after a restart`],
  ['lamp-cloud','lamp-cloud: onboarding.step: touch not handed to the client, not tried again, walk 1'],
  ['lamp-cloud',`lamp-cloud: onboarding.step: try_skill not handed to the client, not tried again, walk 1, not kept (${CANARY}): tried again after a restart`],
  ['lamp-cloud','lamp-cloud: onboarding.done: handed to the client, at 1'],
  ['lamp-cloud','lamp-cloud: onboarding.done: acked by the broker, at 1 kept'],
  ['lamp-cloud',`lamp-cloud: onboarding.done: acked by the broker, at 1 not kept (${CANARY}): said again after a restart`],
];
const refused=detail=>`lamp-voice: onboarding: setup_step step touch outcome skipped: refused (${detail})`;
const noted=setup[0][1];
const cases=[
  {name:'empty',journal:''},
  {name:'setup_all_counters_and_replay',journal:setup.map(([unit,message],i)=>row(i,message,unit)).join('')+row(100,setup[18][1],'lamp-cloud')},
  {name:'presence_half_open_microseconds_duplicates_reversals',journal:[
    row(-1,face('0.21')),row(0,face('0.21')),row(0,face('0.21')),
    row(0,'unrelated'),row(0,face('0.21')),row(0,face('0.22')),
    row(50_000_000,voice),row(100_000_000,nothing),row(160_000_000,voice),
    row(220_000_001,face('1.00')),row(230_000_000,face('0.00')),
    row(220_000_001,face('1.00')),row(220_000_001,face('1.00')),
    row(599_999_999,voice),row(600_000_000,nothing),
  ].join('')},
  {name:'all_103_marker_keys_and_malformed_markers',journal:[
    ...Array.from({length:101},(_,i)=>row(0,face((i/100).toFixed(2)))),
    row(0,voice),row(0,nothing),row(0,voice),
    ...['0.2','1.01','NaN','-0.01'].map(height=>row(1,face(height))),
    row(1,voice+'\n'),row(1,`lamp-eyes: someone at the lamp (${CANARY})`),
    row(2,face('0.21'),'lamp-cloud'),row(3,`ordinary ${CANARY}`),
  ].join('')},
  {name:'quality_across_window_and_unit_fallback',journal:[
    row(-3,'ordinary','lamp-eyes',{_BOOT_ID:'a'.repeat(32)}),
    row(-2,'Suppressed 12 messagesΩ','systemd-journald'),
    row(-1,'Missed 1 kernel messages','systemd-journald',{_BOOT_ID:'b'.repeat(32)}),
    row(5,face('0.21')),row(4,'ordinary','lamp-cloud'),
    row(6,voice,'ignored',{_SYSTEMD_UNIT:null,SYSLOG_IDENTIFIER:'lamp-eyes'}),
    row(7,nothing,'ignored',{_SYSTEMD_UNIT:7,SYSLOG_IDENTIFIER:'lamp-eyes'}),
    row(8,'systemd-journald: Suppressed 4 messages from a unit','systemd-journald'),
    row(9,'Suppressed 0 messages','systemd-journald'),
    row(10,'Suppressed 1 messages_hidden','systemd-journald'),
    row(11,'Missed 3 kernel messages','lamp-eyes'),
    row(12,'ordinary','systemd',{_SYSTEMD_UNIT:'init.scope',SYSLOG_IDENTIFIER:'systemd'}),
    row(13,voice,'lamp-eyes',{_BOOT_ID:null}),
    row(14,voice,'lamp-eyes',{_BOOT_ID:'A'.repeat(32)}),
    row(15,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:START}),
    row(16,voice,'lamp-eyes',{MESSAGE:[voice]}),
    row(17,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:'9999999999999999'}),
    row(600_000_001,'ordinary','lamp-eyes',{_BOOT_ID:'c'.repeat(32)}),
    '{bad json}\n','[]\n',` ${row(0,voice)}`,
  ].join('')},
  {name:'unicode_controls_utf16_and_surrogates',journal:[
    row(0,refused('🙂'.repeat(1024)),'lamp-voice'),
    row(1,refused('🙂'.repeat(1024)+'a'),'lamp-voice'),
    row(2,refused('a'.repeat(2048)),'lamp-voice'),
    row(3,refused('a'.repeat(2049)),'lamp-voice'),
    row(4,refused('a'.repeat(4096)),'lamp-voice'),
    row(5,noted+'\u2028','lamp-voice'),row(6,noted+'\u2029','lamp-voice'),
    row(7,noted+'\u2028\u2029','lamp-voice'),
    ...['\n','\r','\0','\u007f','\u0080','\u009f'].map(control=>row(8,refused(control),'lamp-voice')),
    row(9,refused('\ud800'),'lamp-voice'),row(10,refused('\udfff'),'lamp-voice'),
    row(11,refused('\\ud800'),'lamp-voice'),row(12,refused('é\u2028🙂'),'lamp-voice'),
    row(13,noted+'\n','lamp-voice'),row(14,noted,'lamp-cloud'),
  ].join('')},
  {name:'duplicate_keys_unknown_nested_metadata_and_bom',journal:[
    `\ufeff${row(0,voice)}`,
    `{"MESSAGE":"discarded","MESSAGE":${JSON.stringify(nothing)},"__REALTIME_TIMESTAMP":"${START+1}","_SYSTEMD_UNIT":"lamp-eyes.service","private":${'['.repeat(256)}0${']'.repeat(256)}}\n`,
    row(2,face('0.21')).trimEnd()+'\r\n',
    `{"MESSAGE":${'['.repeat(256)}0${']'.repeat(256)},"__REALTIME_TIMESTAMP":"${START+3}"}\n`,
    '\n','-- No entries --\n','-- Journal begins at synthetic --\n',
    `-- Boot ${'d'.repeat(32)} --\n`,
  ].join('')},
  {name:'calendar_limits_and_fraction_flooring',window:{start_us:946684800000000,end_us:946684800000002},journal:[
    row(0,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:'946684799999999'}),
    row(0,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:'946684800000000'}),
    row(0,nothing,'lamp-eyes',{__REALTIME_TIMESTAMP:'946684800000001'}),
    row(0,face('0.21'),'lamp-eyes',{__REALTIME_TIMESTAMP:String(Date.parse('2000-02-29T23:59:59Z')*1000+999999)}),
    row(0,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:'4102444799999999'}),
    row(0,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:'4102444800000000'}),
  ].join('')},
  {name:'numeric_types_and_json_syntax',journal:[
    ...['1e400','-1e999','1.1e+900','-0','123456789012345678901234567890'].map(number=>
      row(1,voice,'ignored',{_SYSTEMD_UNIT:'NUMERIC_VALUE',SYSLOG_IDENTIFIER:'lamp-eyes'}).replace('"NUMERIC_VALUE"',number)),
    row(2,voice,'ignored',{_SYSTEMD_UNIT:null,SYSLOG_IDENTIFIER:'NUMERIC_VALUE'}).replace('"NUMERIC_VALUE"','1e400'),
    row(3,voice,'lamp-eyes',{MESSAGE:'NUMERIC_VALUE'}).replace('"NUMERIC_VALUE"','1e400'),
    row(4,voice,'lamp-eyes',{private:'NUMERIC_VALUE'}).replace('"NUMERIC_VALUE"','1e400'),
    ...['01','1.','1e','1e++1','0x1','NaN','Infinity'].map(number=>
      row(5,voice,'lamp-eyes',{private:'NUMERIC_VALUE'}).replace('"NUMERIC_VALUE"',number)),
  ].join('')},
  {name:'leap_day_to_march_microseconds',window:{start_us:951868799999999,end_us:951868800000001},journal:[
    row(0,voice,'lamp-eyes',{__REALTIME_TIMESTAMP:'951868799999999'}),
    row(0,nothing,'lamp-eyes',{__REALTIME_TIMESTAMP:'951868800000000'}),
  ].join('')},
  {name:'unterminated_valid_json',journal:row(123456,face('0.21')).trimEnd()},
  {name:'unterminated_cr',journal:'\r'},
  {name:'invalid_utf8',hex:'7b224d455353414745223a2280227d0a',error:'InvalidEncoding'},
];
const directory=fs.mkdtempSync(path.join(os.tmpdir(),'scorecard-parity-'));
try {
  const output={schema:'synthetic-journal-parity/1',sourcePin:'097f4f78ce890ec3b1b69737077e0d110c3ade0a',cases:[]};
  for(const item of cases) {
    const chosen=item.window??window;
    const bytes=item.hex?Buffer.from(item.hex,'hex'):Buffer.from(item.journal);
    const file=path.join(directory,'synthetic.jsonl');fs.writeFileSync(file,bytes);
    const setup=createSetupReducer(),presence=createGhostReducer();
    if(item.error) {
      assert.throws(()=>scanJournal(file,{startUs:chosen.start_us,endUs:chosen.end_us},()=>{}),{message:'encoding'});
      output.cases.push({...item,window:chosen});continue;
    }
    const journal=scanJournal(file,{startUs:chosen.start_us,endUs:chosen.end_us},entry=>{setup.entry(entry);presence.entry(entry);});
    const reduced=presence.finish();
    output.cases.push({...item,window:chosen,expected:{setup:setup.finish().diagnostics,presence:reduced.diagnostics,journal,clusters:reduced.fields.events}});
  }
  const snapshot=new URL('../tests/fixtures/journal-parity.json',import.meta.url);
  const text=JSON.stringify(output,null,2)+'\n';
  if(process.argv[2]==='--write') {fs.mkdirSync(path.dirname(snapshot.pathname),{recursive:true});fs.writeFileSync(snapshot,text);}
  else if(fs.readFileSync(snapshot,'utf8')!==text)throw new Error('Synthetic parity oracle changed; review JS semantics before refreshing.');
  // Large boundaries stay generated, rather than adding giant fixture files.
  const oversized=path.join(directory,'oversized.jsonl');fs.writeFileSync(oversized,'x'.repeat(256*1024+1)+'\n');
  assert.throws(()=>scanJournal(oversized,{startUs:window.start_us,endUs:window.end_us},()=>{}),{message:'limit'});
  console.log(`PASS ${cases.length} synthetic JS journal oracles and the 256 KiB line limit`);
} finally {fs.rmSync(directory,{recursive:true,force:true});}
