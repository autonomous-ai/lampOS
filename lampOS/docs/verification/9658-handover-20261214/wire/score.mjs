import {readFileSync} from 'node:fs'
import assert from 'node:assert/strict'
const arms = ['lamp','few','half']
const quant = x => {
  const sorted = x.toSorted((a,b)=>a-b)
  return [0.5,0.9].map(q=>sorted[Math.ceil(x.length*q)-1]??null)
}
function score(raw) {
  const rows = new Map()
  for(const line of raw.split(/\r?\n/)){
    const m = /^wire target=relay size=(lamp|few|half) run=(\d+) (.+)$/.exec(line)
    if(!m) continue
    const [,arm,id,fields]=m
    const key = arm+Number(id)
    assert(!rows.has(key),'duplicate')
    assert(Number(id)>=1 && Number(id)<=10,'run')
    if(fields.startsWith('failed:')){rows.set(key,null);continue}
    const entry={}
    for(const name of ['status','bytes','send_ms','text_ms','call_ms']){
      const parts=fields.split(/ +/).filter(p=>p.startsWith(name+'='))
      assert(parts.length===1,'field')
      const value=parts[0].split('=').slice(1).join('=')
      if(['text_ms','call_ms'].includes(name)&&value==='none')entry[name]=null
      else {assert(/^\d+$/.test(value)&&Number.isSafeInteger(Number(value)),'numeric'); entry[name]=Number(value)}
    }
    rows.set(key,entry.status===200?entry:null)
  }
  assert(rows.size===30,'missing run')
  const result={}
  const valid = x=>x && x.text_ms!=null && x.call_ms==null
  for(const arm of arms){
    const a=Array.from({length:10},(_,i)=>rows.get(arm+(i+1))).filter(Boolean)
    result[arm]={ok:a.length,calls:a.filter(x=>x.call_ms!=null).length,missing_text:a.filter(x=>x.text_ms==null).length,bytes:quant(a.map(x=>x.bytes))}
    if(arm==='lamp')continue
    const pairs=[]
    for(let i=1;i<=10;i++){
      const x=rows.get('lamp'+i), y=rows.get(arm+i)
      if(valid(x)&&valid(y))pairs.push([x,y])
    }
    const stats={n:pairs.length}
    for(const [metric,get] of Object.entries({bytes:x=>x.bytes,text_ms:x=>x.text_ms,send_ms:x=>x.send_ms,send_plus_text_ms:x=>x.send_ms+x.text_ms})){
      stats[metric]={lamp:quant(pairs.map(([x])=>get(x))),candidate:quant(pairs.map(([,y])=>get(y))),delta:quant(pairs.map(([x,y])=>get(y)-get(x)))}
    }
    result[arm].paired=stats
  }
  return result
}
if(process.argv.includes('--test')){
 const raw=arms.flatMap((a,j)=>Array.from({length:10},(_,i)=>'wire target=relay size='+a+' run='+(i+1)+' '+(i===0&&j===0?'failed: withheld':'bytes='+(100-j)+' status=200 send_ms=10 text_ms='+(i===1?'none':100+i-j)+' call_ms='+(i===2?'0':'none')))).join('\n')
 const s=score(raw)
 assert.equal(s.few.calls,1)
 assert.equal(s.few.paired.n,7)
 assert.deepEqual(s.few.paired.text_ms.delta,[-1,-1])
 for(const bad of [raw+'\n'+raw,raw.slice(30),raw.replace('text_ms=none','text_ms=private')])assert.throws(()=>score(bad))
 console.log('ok')
}else{
 try{console.log(JSON.stringify(score(readFileSync(0,'utf8')),null,2))}
 catch{console.error('Incomplete, duplicate or invalid comparison.');process.exitCode=1}
}
