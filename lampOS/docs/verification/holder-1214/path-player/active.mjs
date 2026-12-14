import assert from 'node:assert/strict';
import {openSync,writeSync,closeSync,readFileSync} from 'node:fs';
import {setTimeout as sleep} from 'node:timers/promises';
import {guard,recorder,busHash} from './guard.mjs';
import {tracker,watch} from './follow.mjs';
import {events} from './events.mjs';
import {offset} from './player.mjs';
import {paths} from './paths.mjs';
import {verifyFile,sha} from './clips.mjs';
import {fileURLToPath} from 'node:url';
const holder=fileURLToPath(new URL('../wake-stage-v2/holder.py',import.meta.url));
export async function active([tag,base,kind,deadline,inv],env){
 assert(/^[a-f0-9]{16}$/.test(tag)&&['20485','20508'].includes(base)&&['quiet','late','next-line'].includes(kind));
 assert(/^[0-9]{10}$/.test(deadline)&&/^[a-f0-9]{32}$/.test(inv));
 const end=Number(deadline),now=Math.floor(Date.now()/1000);
 assert(now>=Date.parse('2026-12-14T09:50:00+07:00')/1000&&end<=Date.parse('2026-12-14T10:17:00+07:00')/1000&&end-now>350);
 const g=guard(now,end-145);
 const rec=recorder(g,{LAMP_SSH:env.LAMP_SSH,MIND_BUS:'/var/tmp/lamp-bus-lv',MIND_ROOT:'/run/lampos-bus'});
 const track=tracker();
 const fd=openSync('wake-'+tag+'.jsonl','wx',0o600);
 const save=row=>{const b=Buffer.from(JSON.stringify(row)+'\n');assert(writeSync(fd,b)===b.length)};
 const ev=events(save);
 const receive=track.receive;
 track.receive=(topic,line)=>{if(topic==='voice/heard')ev.receive(topic,line);receive(topic,line)};
 async function held(){
  const code='test "$(sudo -n cut -f1,2 /run/lampos-test-lock/owner)" = "baseline\twake-1214 '+tag+'" && test "$(systemctl show -p InvocationID --value lamp-voice)" = '+inv+' && test "$(sha256sum /var/tmp/lamp-bus-lv | cut -c1-64)" = '+busHash;
  await rec.ssh(code,{timeout:7000});
 }
 async function stable(){
  const out=await g.run('/usr/local/bin/python3.12',['-IB',holder,'check',tag,base,kind,deadline],{capture:true,timeout:18000});
  assert.equal(out.toString().trim(),inv);
 }
 const output=async()=>assert.equal((await g.run('/usr/bin/osascript',['-e','get {output volume, output muted} of (get volume settings)'],{capture:true})).toString().trim(),'70, false');
 async function play(clip){
  verifyFile(clip);track.safe();assert(track.idle()&&track.empty()&&g.left()>45000&&!g.uncertain());
  await g.run('/usr/bin/afplay',['-v',String(clip.gain),clip.file],{timeout:30000});
 }
 let closing=false,finish,extra=[];
 try{
  await stable();await held();await output();
  save({kind,tag,base,inv,deadline});
  finish=watch(g,rec,track);
  extra=[...(kind==='quiet'?['name/quiet']:[]),'name/heard','name/step','voice/turn','voice/playout'].map(topic=>
   rec.tap(topic,line=>ev.receive(topic,line)).then(()=>{if(!closing)g.abort()},()=>{if(!closing)g.abort()}));
  for(let i=0;i<150&&!track.ready();i++)await sleep(100);
  assert(track.ready());track.safe();
  const played=await paths(kind,g,track,play,async()=>{await stable();await held();await output();return offset(rec.ssh)},save);
  assert(!g.uncertain());
  save({cases:played});
 }finally{
  closing=true;
  try{if(finish)await finish();await Promise.all(extra);assert(!g.uncertain());save({taps_closed:true})}finally{closeSync(fd)}
 }
}
