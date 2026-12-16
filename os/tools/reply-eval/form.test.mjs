// Minimal DOM adapter exercises form state, not browser layout or rendering.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
function form(items,saved=[]) {
 const nodes=new Map(),listeners=new Map();
 function node(id){if(!nodes.has(id))nodes.set(id,{textContent:'',hidden:false,disabled:false,checked:false,value:0,style:{},getBoundingClientRect:()=>({height:10}),addEventListener:(name,fn)=>listeners.set(id+':'+name,fn),setAttribute(){}});return nodes.get(id);}
 const choices=['left','right','tie','neither'].map(choice=>({...node(choice),dataset:{choice}}));
 const posts=[];
 const sandbox={URLSearchParams,location:{search:'?rater=1'},document:{getElementById:node,documentElement:{style:{setProperty(){}}},body:{classList:{add(){},remove(){}}},querySelectorAll:()=>choices},ResizeObserver:class{observe(){}},performance:{now:()=>1000},setInterval(){},window:{scrollTo(){}},fetch:async(path,options)=>{
  if(path.startsWith('/api/session'))return {ok:true,json:async()=>({rater:1,packet_sha256:'packet',export_sha256:'privacy',items,saved:[...saved]})};
  posts.push(JSON.parse(options.body));return {ok:true,json:async()=>({saved:true})};
 }};
 node('human').checked=true;vm.runInNewContext(readFileSync(new URL('./form.js',import.meta.url),'utf8'),sandbox);
 return {node,posts,click:id=>listeners.get(id+':click')()};
}
const item=id=>({id,prompt:'Synthetic prompt',context:[],left:{status:'complete',reply:'First.'},right:{status:'complete',reply:'Second.'}});
test('zero available pairs finishes without displaying a question or posting a vote',async()=>{
 const f=form([]);await f.click('begin');assert.equal(f.node('done').hidden,false);assert.equal(f.node('rating').hidden,true);assert.equal(f.posts.length,0);
});
test('filtered count resumes and binds its only new vote to the privacy export',async()=>{
 const f=form([item('already'),item('remaining')],[{pair_id:'already',elapsed_ms:50}]);
 await f.click('begin');assert.equal(f.node('progress').textContent,'Rater 1 · 1 of 2 saved');assert.equal(f.node('bar').max,2);
 await f.click('left');await f.click('save');assert.equal(f.posts.length,1);assert.equal(f.posts[0].pair_id,'remaining');assert.equal(f.posts[0].export_sha256,'privacy');assert.equal(f.node('rating').hidden,true);
});
