import assert from 'node:assert/strict';
import {openSync,writeSync,closeSync,readFileSync} from 'node:fs';
import {setTimeout as sleep} from 'node:timers/promises';
import {guard,recorder,busHash} from './guard.mjs';
import {tracker,watch} from './follow.mjs';
import {events} from './events.mjs';
import {offset,driver} from './player.mjs';
import {fixed} from './eight.mjs';
import {verifyFile,sha} from './clips.mjs';
import {fileURLToPath} from 'node:url';
const probe=readFileSync(new URL('./probe.sh',import.meta.url));
export async function active(tag,env){
 assert(/^[a-f0-9]{16}$/.test(tag));
 const end=Date.parse('2026-12-14T09:45:00+07:00')/1000,now=Math.floor(Date.now()/1000);
 assert(now>=Date.parse('2026-12-14T09:30:00+07:00')/1000&&end-now>170);
 const g=guard(now,end);
 const clip=fixed(env)[0].clip;
 const evidence=[];
 const rec=recorder(g,{LAMP_SSH:env.LAMP_SSH,MIND_BUS:'/var/tmp/lamp-bus-lv',MIND_ROOT:'/run/lampos-bus'});
 const track=tracker();
 const fd=openSync('primer-'+tag+'.jsonl','wx',0o600);
 const save=row=>{const b=Buffer.from(JSON.stringify(row)+'\n');assert(writeSync(fd,b)===b.length)};
 const ev=events(row=>{save(row);evidence.push(row)});
 const receive=track.receive;
 track.receive=(topic,line)=>{if(topic==='voice/heard')ev.receive(topic,line);receive(topic,line)};

 const check=async(mode='check')=>rec.ssh('sudo -n /bin/bash -s -- '+tag+' '+mode,{input:probe,capture:true,timeout:12000});
 const output=async()=>assert.equal((await g.run('/usr/bin/osascript',['-e','get {output volume, output muted} of (get volume settings)'],{capture:true})).toString().trim(),'70, false');
 async function play(clip){
  await check();await output();verifyFile(clip);track.safe();assert(track.idle()&&track.empty()&&g.left()>45000&&!g.uncertain());
  await g.run('/usr/bin/afplay',['-v','1.0',clip.file],{timeout:30000});
 }
 let closing=false,finish,extra=[];
 try{
  await check();await output();

  finish=watch(g,rec,track);
  extra=['name/heard','name/step','voice/turn','voice/playout'].map(topic=>
   rec.tap(topic,line=>ev.receive(topic,line)).then(()=>{if(!closing)g.abort()},()=>{if(!closing)g.abort()}));
  for(let i=0;i<150&&!track.ready();i++)await sleep(100);
  assert(track.ready());track.safe();

  const d=driver(g,track,play,()=>offset(rec.ssh));
  await d.initial();
  for(let attempt=1;attempt<=2;attempt++){
   const a=await d.run(clip);
   assert(!a.skip&&a.waits.gap&&track.resting(1500)&&track.empty()&&!g.uncertain());
   const rows=(await check('read')).toString().trim().split('\n').map(x=>JSON.parse(x));
   assert(rows.some(r=>r.kind==='end'));
   const retry=mayRetry(a,rows,evidence);
   save({attempt,wake:a.wake_start_ms,target:Math.round(Number(a.start)*1000),request:a.heard?.request??null,
    completed:!!a.heard?.completed,waits:a.waits,retry,rows});
   if(!retry||g.left()<165000)break;
  }
 
 }finally{
  closing=true;
  try{if(finish)await finish();await Promise.all(extra);assert(!g.uncertain());save({taps_closed:true})}finally{closeSync(fd)}
 }
}

export function mayRetry(a,rows,events){
 return a.waits.wake==='silent'&&a.waits.target==='silent'&&!a.heard?.completed&&
  !events.some(r=>r.gap||r.positive||r.verdict==='answered')&&
  !rows.some(r=>['marker','chat','play_verdict','eligible_next'].includes(r.kind)||r.call||r.code?.startsWith('call_'));
}
