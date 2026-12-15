'use strict';
const byId=id=>document.getElementById(id);
let study=null,index=0,choice=null,started=0,priorElapsed=0,busy=false;
const rater=Number(new URLSearchParams(location.search).get('rater'));
const validRater=Number.isInteger(rater)&&rater>=1&&rater<=7;
byId('assignment').textContent=validRater?`Rater ${rater}`:'Open the personal link the organiser gave you.';
byId('begin').disabled=!validRater;
const message=text=>{byId('message').textContent=text;byId('start-message').textContent=text;};
new ResizeObserver(()=>document.documentElement.style.setProperty('--controls-height',`${byId('controls').getBoundingClientRect().height}px`)).observe(byId('controls'));
function show(){
  if(index>=study.items.length){byId('rating').hidden=true;byId('done').hidden=false;document.body.classList.remove('rating');return;}
  const item=study.items[index];
  byId('progress').textContent=`Rater ${study.rater} · ${study.saved.length} of ${study.items.length} saved`;byId('bar').max=study.items.length;byId('bar').value=index;
  byId('prompt').textContent=item.prompt;byId('context').textContent=item.context.join('\n');
  for(const side of ['left','right'])byId(side).textContent=item[side].status==='complete'?item[side].reply:
    `${item[side].reply}${item[side].reply?'\n\n':''}[${item[side].status==='not_run'?'No recorded attempt':item[side].status==='cutoff'?'Reply cut off':'No complete reply'}]`;
  choice=null;byId('known').checked=false;byId('save').disabled=true;byId('save').textContent='Choose a reply first';
  document.querySelectorAll('[data-choice]').forEach(b=>b.setAttribute('aria-pressed','false'));
}
byId('begin').addEventListener('click',async()=>{
  if(busy)return;
  if(!validRater||!byId('human').checked){message('Use your personal link and confirm you are rating these yourself.');return;}
  busy=true;byId('begin').disabled=true;
  try{
    const response=await fetch(`/api/session?rater=${rater}`);const result=await response.json();
    if(!response.ok)throw Error(result.error);
    study=result;const saved=new Set(study.saved.map(v=>v.pair_id));index=study.items.findIndex(p=>!saved.has(p.id));if(index<0)index=study.items.length;
    priorElapsed=Math.max(0,...study.saved.map(v=>v.elapsed_ms));started=performance.now();
    byId('start').hidden=true;byId('intro').hidden=true;document.body.classList.add('rating');byId('rating').hidden=false;message('');show();
  }catch(error){message(error.message);}finally{busy=false;byId('begin').disabled=false;}
});
document.querySelectorAll('[data-choice]').forEach(button=>button.addEventListener('click',()=>{
  if(busy)return;choice=button.dataset.choice;
  document.querySelectorAll('[data-choice]').forEach(b=>b.setAttribute('aria-pressed',String(b===button)));byId('save').disabled=false;byId('save').textContent='Save and next';
}));
byId('save').addEventListener('click',async()=>{
  if(busy||!choice)return;busy=true;byId('save').disabled=true;
  try{
    const response=await fetch('/api/rating',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({packet_sha256:study.packet_sha256,export_sha256:study.export_sha256,rater:study.rater,pair_id:study.items[index].id,choice,identity_known:byId('known').checked,human:true,elapsed_ms:Math.round(priorElapsed+performance.now()-started)})});
    const result=await response.json();if(!response.ok)throw Error(result.error);
    study.saved.push({pair_id:study.items[index].id});
    const saved=new Set(study.saved.map(v=>v.pair_id));
    index=study.items.findIndex(p=>!saved.has(p.id));if(index<0)index=study.items.length;
    message('');show();window.scrollTo({top:0,behavior:'smooth'});
  }catch(error){message(`Not saved: ${error.message}. Your choice is still here.`);byId('save').disabled=false;}finally{busy=false;}
});
setInterval(()=>{if(study&&index<study.items.length)byId('timer').textContent=`${Math.floor((priorElapsed+performance.now()-started)/60000)} min`;},1000);
