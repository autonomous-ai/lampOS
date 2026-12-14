import assert from 'node:assert/strict';
import {openSync,writeSync,closeSync} from 'node:fs';
import {setTimeout as sleep} from 'node:timers/promises';
import {guard,recorder,busHash} from './guard.mjs';
import {tracker,watch} from './follow.mjs';
import {offset} from './player.mjs';
import {verifyFile} from './clips.mjs';
import {fileURLToPath} from 'node:url';
import {reduce,story} from './reduce.mjs';
const A={file:fileURLToPath(new URL('../render/A.wav',import.meta.url)),digest:'f0ec2c63f3a7306fc1dee9982ed97619c0ebb4aea11c028c340a0988cd15db33'};
const B={file:fileURLToPath(new URL('../render/B.wav',import.meta.url)),digest:'2f61767fea35008f49205040b973c8a02be1efc8c6d7d8e98fc80d4e363885e2'};
export async function run(){
 const slot=process.env.P_SLOT;
 assert(/^(10|11):[0-5][0-9]$/.test(slot));
 const start=Date.parse('2026-12-14T'+slot+':00+07:00')+180000,end=start+300000;
 assert(end+120000<=Date.parse('2026-12-14T12:00:00+07:00'));
 const now=Date.now();
 assert(now>=start-60000&&now<start+20000);
 const g=guard(Math.floor(now/1000),end/1000+60);
 const rec=recorder(g,{LAMP_SSH:process.env.LAMP_SSH,MIND_BUS:'/var/tmp/lamp-bus-lv',MIND_ROOT:'/run/lampos-bus'});
 const track=tracker(),last=new Map();
 const fd=openSync('p-only.jsonl','wx',0o600);
 const save=row=>{const b=Buffer.from(JSON.stringify(row)+'\n');assert(writeSync(fd,b)===b.length)};
 let current=0,rows=[],closing=false,finish,extra=[];
 function read(topic,line){
  const split=line.indexOf(' ');assert(split>0);
  const h=JSON.parse(line.slice(0,split)),v=JSON.parse(line.slice(split+1));
  const old=last.get(topic);assert(!old||old.boot===h.boot&&old.seq+1===h.seq);
  last.set(topic,h);
  const row=reduce(topic,h,v);
  if(row&&current){rows.push(row);save({...row,current})}
 }
 const receive=track.receive;
 track.receive=(topic,line)=>{if(['voice/heard','voice/said'].includes(topic))read(topic,line);receive(topic,line)};
 const command='set -eu; test "$(sudo -n cut -f1,2 /run/lampos-test-lock/owner)" = "baseline\tstop10456 1214"; test "$(sha256sum /var/tmp/lamp-bus-lv|cut -c1-64)" = '+busHash+'; systemctl show lamp-voice -p InvocationID --value';
 async function held(){
  const v=(await rec.ssh(command,{capture:true,timeout:7000})).toString().trim();
  assert(/^[0-9a-f]{32}$/.test(v)&&v===process.env.STOP_INV);
 }
 function safe(){assert(!g.uncertain());track.safe()}
 async function wait(ok,until){
  while(Date.now()<until){safe();if(ok())return true;await sleep(10)}
  return false;
 }
 async function play(clip,letter,clock){
  verifyFile(clip);safe();
  assert(Date.now()+3000<end);
  const t=performance.now(),wall=Date.now();
  save({current,letter,wall,mono:t,...clock});
  await g.run('/usr/bin/afplay',['-v','1.0',clip.file],{timeout:5500});
  const done=Date.now();
  assert(Math.abs(done-wall-(performance.now()-t))<100);
  save({current,done,letter});
  return wall+clock.offset_ms;
 }
 try{
  verifyFile(A);verifyFile(B);await held();
  finish=watch(g,rec,track);
  extra=['name/heard','voice/playout'].map(topic=>rec.tap(topic,line=>read(topic,line)).then(()=>{if(!closing)g.abort()},()=>{if(!closing)g.abort()}));
  for(let i=0;i<140&&!track.ready();i++)await sleep(100);
  assert(track.ready());safe();
  await wait(()=>false,start);
  for(let n=1;n<=10&&Date.now()+20000<end;n++){
   const cutoff=Math.min(end,Date.now()+30000);
   await held();
   const volume=(await g.run('/usr/bin/osascript',['-e','get {output volume, output muted} of (get volume settings)'],{capture:true})).toString().trim();
   assert.equal(volume,'70, false');
   const clock=await offset(rec.ssh);
   assert(clock.rtt_ms<=100);
   assert(await wait(()=>track.resting(2000)&&track.empty(),cutoff-18000));
   rows=[];current=n;
   const from=await play(A,'A',clock);
   const ready=await wait(()=>{
    const v=story(rows,from,Math.ceil(clock.rtt_ms/2)+2);
    if(!v)return false;
    const wall=Date.now()+clock.offset_ms;
    return wall>=v.start+2000&&wall<=v.start+2150&&v.through>=wall-100;
   },cutoff-9000);
   if(!ready){save({current,unverified:true});break}
   const v=story(rows,from,Math.ceil(clock.rtt_ms/2)+2);
   save({current,story:v});
   await play(B,'B',clock);
   const min=Date.now()+5500;
   if(!await wait(()=>Date.now()>=min&&track.resting(5000)&&track.empty(),cutoff)){
    save({current,quiet_unconfirmed:true});break;
   }
   await held();
   save({current,closed:true});current=0;
  }
 }finally{
  closing=true;
  try{if(finish)await finish();await Promise.all(extra);assert(!g.uncertain());save({taps_closed:true})}
  finally{closeSync(fd)}
 }
}
