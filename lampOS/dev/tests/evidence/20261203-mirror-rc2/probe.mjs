// Read-only real Mirror check. Never saves camera/audio/caption payloads or screenshots.
import { chromium } from '/Users/autonomous/lamp-tools/lamp-sdk/viewer-shots/node_modules/playwright/index.mjs';
import fs from 'node:fs';
import crypto from 'node:crypto';
import { execFileSync } from 'node:child_process';

const base = 'http://127.0.0.1:18765/';
const out = '/tmp/tests-mirror-rc2';
const deadline = Date.parse('2026-12-03T05:20:00+07:00');
if (Date.now() + 180000 > deadline) throw new Error('not enough time before reserved lamp window');
const report = {schema:'lamp-mirror-readonly/1', started_utc:new Date().toISOString(), steps:[], assets:[], errors:[], limits:[]};
const step = (name, status, data={}) => { report.steps.push({name,status,...data}); console.log(name,status); };
const version = async () => (await fetch(base+'version')).json();
report.bridge_before = await version();
if (report.bridge_before.bridge_commit !== '984ca4e500') throw new Error('wrong RC identity');
const browser = await chromium.launch({channel:'chrome',headless:true});
report.browser = browser.version();
report.playwright = JSON.parse(fs.readFileSync('/Users/autonomous/lamp-tools/lamp-sdk/viewer-shots/node_modules/playwright/package.json')).version;
const context = await browser.newContext({viewport:{width:1280,height:900}});
const emergency = setTimeout(() => { void browser.close(); }, Math.min(180000,deadline-Date.now()-1000));
const wire = {bytes:0, frames:0, byTopic:{}, messages:{}, channels:new Map(), subscriptions:new Map(), controls:[], unsafe:0, latest:{}};
const reading=()=>[...new Set(wire.subscriptions.values())].sort();
let page;
try {
  // Fail closed: this page may only subscribe and unsubscribe. No publication or service call.
  await context.addInitScript(() => {
    window.__readonlyDenied=0;
    const send=WebSocket.prototype.send;
    WebSocket.prototype.send=function(value) {
      let allowed=false;
      if(typeof value==='string') { try {allowed=['subscribe','unsubscribe'].includes(JSON.parse(value).op);} catch {} }
      if(!allowed) {window.__readonlyDenied++;throw new Error('read-only probe denied websocket mutation');}
      return send.call(this,value);
    };
  });
  await context.route('**/*', async route => {
    if(route.request().method()!=='GET') return route.abort();
    return route.continue();
  });
  page=await context.newPage();
  page.on('pageerror', e=>report.errors.push({kind:'pageerror',name:e.name}));
  page.on('console', e=> {if(e.type()==='error') report.errors.push({kind:'console-error'});});
  page.on('websocket', socket=>{
    socket.on('framesent',({payload})=>{
      if(typeof payload!=='string') {wire.unsafe++;return;}
      const op=JSON.parse(payload);
      if(op.op==='subscribe') for(const {id,channelId} of op.subscriptions) {
        const topic=wire.channels.get(channelId)||'unknown';wire.subscriptions.set(id,topic);
        wire.controls.push({op:'subscribe',topic});
      } else if(op.op==='unsubscribe') for(const id of op.subscriptionIds) {
        wire.controls.push({op:'unsubscribe',topic:wire.subscriptions.get(id)||'unknown'});wire.subscriptions.delete(id);
      } else wire.unsafe++;
    });
    socket.on('framereceived',({payload})=>{
      const size=typeof payload==='string'?Buffer.byteLength(payload):payload.length;
      wire.bytes+=size;wire.frames++;
      if(typeof payload==='string') {
        const op=JSON.parse(payload);
        if(op.op==='advertise') for(const c of op.channels) wire.channels.set(c.id,c.topic);
        return;
      }
      if(payload[0]!==1 || payload.length<13)return;
      const topic=wire.subscriptions.get(payload.readUInt32LE(1))||'unsubscribed';
      wire.byTopic[topic]=(wire.byTopic[topic]||0)+size;wire.messages[topic]=(wire.messages[topic]||0)+1;
      // Camera and speech payloads are counted only, never decoded or retained here.
      if(['body/limits','body/joint_states','light/drawn','light/state'].includes(topic)) {
        try {wire.latest[topic]=JSON.parse(payload.subarray(13).toString());} catch {}
      }
    });
  });
  const begun=Date.now();
  const response=await page.goto(base,{waitUntil:'load',timeout:20000});
  await page.waitForSelector('#link-state[data-phase="open"]',{timeout:15000});
  const ready=await page.evaluate(()=>window.mirror.ready);
  const header=await page.evaluate(()=>({title:document.title,phase:document.querySelector('#link-state').dataset.phase,
    panels:['#lamp-pane','#camera-pane','#sound-pane','#topics-pane','#publish','#call'].map(s=>!!document.querySelector(s)),
    canvas:{width:document.querySelector('#stage').width,height:document.querySelector('#stage').height},
    counts:document.querySelector('#counts').textContent,listen_on:document.querySelector('#listen').getAttribute('aria-pressed')}));
  step('page loads and model ready',response.status()===200&&ready&&header.panels.every(Boolean)?'PASS':'FAIL',{load_ms:Date.now()-begun,model_ready:ready,...header});
  // Hash static served assets only; never save them. Match committed RC2 dist bytes.
  for(const path of ['index.html','assets/mirror.js','assets/mirror.css','lamp.glb']) {
    const url=path==='index.html'?base:base+path;
    const res=await context.request.get(url);
    const data=await res.body();
    let source;
    try {source=execFileSync('git',['show','984ca4e500:lampOS/dev/mirror/dist/'+path],{maxBuffer:20*1024*1024});}catch{source=null;}
    report.assets.push({path,status:res.status(),bytes:data.length,sha256:crypto.createHash('sha256').update(data).digest('hex'),matches_rc2:source!==null&&source.equals(data)});
  }
  await page.waitForTimeout(3000);
  const initial=reading();
  const expected=['body/joint_states','body/limits','camera/jpeg','light/drawn','light/state','voice/heard','voice/said','voice/state'].sort();
  step('initial subscriptions',JSON.stringify(initial)===JSON.stringify(expected)?'PASS':'FAIL',{reading:initial});
  await page.evaluate(({limits})=>{
    const names=['head_pitch','head_roll','base_yaw','shoulder','elbow'];
    const stand=[1900,2044,2015,2639,2570];
    for(const j of limits?.joints||[]) {const i=names.indexOf(j.name);if((i===3||i===4)&&Number.isFinite(j.stand))stand[i]=j.stand;}
    const a=window.__audit={joint_messages:0,pose_matches:0,max_target_error:0,draw_samples:0,max_draw_error:0,
      drawn_min:Array(5).fill(Infinity),drawn_max:Array(5).fill(-Infinity),
      target_min:Array(5).fill(Infinity),target_max:Array(5).fill(-Infinity),
      light_messages:0,light_matches:0,ring_matches:0,captions:{heard:0,said:0,heard_matches:0,said_matches:0},
      voice_states:0,voice_state_matches:0};
    window.mirror.link.overhear('body/joint_states',m=>{
      const want=names.map((n,i)=>(2048+m.position[m.name.indexOf(n)]*4096/(2*Math.PI)-stand[i])*(i===0?-1:1)*360/4096);
      const said=window.mirror.said();a.joint_messages++;
      const err=Math.max(...want.map((v,i)=>Math.abs(v-said[i])));a.max_target_error=Math.max(a.max_target_error,err);if(err<1e-6)a.pose_matches++;
    });
    const tint={yellow:[1,.8,0],red:[1,0,0],green:[0,1,.12],blue:[0,.22,1],cyan:[0,.9,1],purple:[.62,0,1],orange:[1,.34,0],pink:[1,.22,.42],white:[1,.88,.72],warm:[1,.55,0]};
    window.mirror.link.overhear('light/drawn',m=>{
      a.light_messages++;
      // Ring stage updates on animation frames; compare after two, without retaining any image.
      requestAnimationFrame(()=>requestAnimationFrame(()=>{
        const chip=document.querySelector('#light-chip');
        if(chip.dataset.source==='light/drawn'&&chip.dataset.stale==='false'&&chip.dataset.on===String(m.on)&&chip.querySelector('span').textContent.includes(m.colour))a.light_matches++;
        const share=m.on===false?0:.25+.75*(Math.min(5,Math.max(1,m.level))-1)/4;
        const want=(tint[m.colour]||tint.warm).map(c=>(c*share)**(1/2.2));const actual=window.mirror.ring();
        if(want.every((v,i)=>Math.abs(v-actual[i])<1e-5))a.ring_matches++;
      }));
    });
    for(const kind of ['heard','said'])window.mirror.link.overhear('voice/'+kind,m=>{
      if(typeof m.text!=='string')return;a.captions[kind]++;
      if([...document.querySelectorAll('#captions li.'+kind)].some(li=>li.querySelector('span')?.textContent===m.text))a.captions[kind+'_matches']++;
      // No text is retained in the audit object or returned to Node.
    });
    window.mirror.link.overhear('voice/state',m=>{a.voice_states++;if(document.querySelector('#voice-state').dataset.state===m.state)a.voice_state_matches++;});
    window.__auditTimer=setInterval(()=>{
      const said=window.mirror.said(),drawn=window.mirror.drawn();if(drawn.length!==5)return;a.draw_samples++;
      a.max_draw_error=Math.max(a.max_draw_error,...drawn.map((v,i)=>Math.abs(v-said[i])));
      drawn.forEach((v,i)=>{a.drawn_min[i]=Math.min(a.drawn_min[i],v);a.drawn_max[i]=Math.max(a.drawn_max[i],v);a.target_min[i]=Math.min(a.target_min[i],said[i]);a.target_max[i]=Math.max(a.target_max[i],said[i]);});
    },100);
  },{limits:wire.latest['body/limits']});
  const measure=async label=>{
    const b=wire.bytes,f=wire.frames,topics={...wire.byTopic},counts={...wire.messages},t=performance.now();
    const before=await page.locator('#camera').getAttribute('data-frames');
    await page.waitForTimeout(30000);
    const seconds=(performance.now()-t)/1000;
    const row={seconds,received_bytes:wire.bytes-b,frames:wire.frames-f,kib_per_s:(wire.bytes-b)/seconds/1024,
      by_topic:Object.fromEntries(Object.entries(wire.byTopic).map(([k,v])=>[k,{bytes:v-(topics[k]||0),messages:(wire.messages[k]||0)-(counts[k]||0)}])),reading:reading(),
      camera_frames_before:Number(before||0),camera_frames_after:Number(await page.locator('#camera').getAttribute('data-frames')||0)};
    step(label,'MEASURED',row);
  };
  await measure('camera open traffic');
  await page.locator('#camera-toggle').click();
  await page.waitForFunction(()=>document.querySelector('#camera-toggle').getAttribute('aria-pressed')==='false');
  await page.waitForTimeout(2000);
  step('camera closed unsubscribes',!reading().includes('camera/jpeg')?'PASS':'FAIL',{reading:reading(),frame_visible:await page.locator('#camera-frame').isVisible()});
  await measure('camera closed traffic');
  const row=page.locator('.topic[data-topic="ears/level"]');
  await page.locator('#filter').fill('ears/level');
  const previewBefore=await row.locator('.preview').textContent();
  await row.locator('.topic-head').click();
  await page.waitForFunction(()=>window.mirror.link.reading('ears/level'));
  await page.waitForTimeout(1500);
  const open=reading().includes('ears/level');
  const payloadValid=await row.locator('pre').evaluate(e=>{try{return typeof JSON.parse(e.textContent.split('\n\n')[0])==='object';}catch{return false;}});
  const rate=await row.locator('.rate').textContent();
  await row.locator('.topic-head').click();
  await page.waitForTimeout(500);
  step('row open subscribes and close unsubscribes',open&&!reading().includes('ears/level')&&payloadValid?'PASS':'FAIL',{
    initially_open_to_read:previewBefore==='open to read',open_subscribed:open,json_valid:payloadValid,rate,
    closed_preview:await row.locator('.preview').textContent(),unsubscribed:wire.controls.some(e=>e.op==='unsubscribe'&&e.topic==='ears/level')});
  await page.locator('#filter').fill('body/joint_states');
  const joints=page.locator('.topic[data-topic="body/joint_states"]');
  await joints.locator('.topic-head').click();await page.waitForTimeout(700);
  step('joint topic row opens','PASS',{json_keys:await joints.locator('pre').evaluate(e=>{try{return Object.keys(JSON.parse(e.textContent.split('\n\n')[0]));}catch{return [];}}),rate:await joints.locator('.rate').textContent()});
  await joints.locator('.topic-head').click();await page.locator('#filter').fill('');
  step('closing shared row retains lamp subscription',reading().includes('body/joint_states')?'PASS':'FAIL');
  const audit=await page.evaluate(()=>{clearInterval(window.__auditTimer);return {...window.__audit,denied:window.__readonlyDenied,caption_dom_count:document.querySelectorAll('#captions li').length,
    camera_closed:document.querySelector('#camera-toggle').getAttribute('aria-pressed')==='false',listen_on:document.querySelector('#listen').getAttribute('aria-pressed'),lamp_note:document.querySelector('#lamp-note').textContent};});
  report.audit=audit;
  step('3D targets match joint messages',audit.joint_messages>0&&audit.pose_matches===audit.joint_messages?'PASS':'FAIL',{messages:audit.joint_messages,max_error_degrees:audit.max_target_error});
  step('ring matches light drawn',audit.light_messages>0&&audit.ring_matches===audit.light_messages&&audit.light_matches===audit.light_messages?'PASS':'FAIL',{messages:audit.light_messages,ring_matches:audit.ring_matches,chip_matches:audit.light_matches});
  const captionMessages=audit.captions.heard+audit.captions.said;
  step('live caption rendering',captionMessages?(captionMessages===audit.captions.heard_matches+audit.captions.said_matches?'PASS':'FAIL'):'NOT_OBSERVED',{...audit.captions,dom_count:audit.caption_dom_count,voice_states:audit.voice_states,voice_state_matches:audit.voice_state_matches});
  step('read-only boundary',wire.unsafe===0&&audit.denied===0&&audit.listen_on==='false'?'PASS':'FAIL',{unsafe_frames:wire.unsafe,denied:audit.denied,listen_on:audit.listen_on});
  report.controls=wire.controls;
  report.bridge_after=await version();
  step('bridge identity stable',JSON.stringify(report.bridge_before)===JSON.stringify(report.bridge_after)?'PASS':'FAIL');
}catch(e){report.errors.push({kind:'probe-error',name:e.name,message:String(e.message).replace(/172\.168\.\d+\.\d+/g,"<the lamp's IP>").slice(0,500)});}
finally {
  await context.close();await browser.close();clearTimeout(emergency);
  report.finished_utc=new Date().toISOString();report.browser_closed=true;
  fs.writeFileSync(out+'/receipt.json',JSON.stringify(report,null,2)+'\n');
  console.log('Browser closed; metadata-only receipt written');
}
