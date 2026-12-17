(function(){const e=document.createElement("link").relList;if(e&&e.supports&&e.supports("modulepreload"))return;for(const s of document.querySelectorAll('link[rel="modulepreload"]'))n(s);new MutationObserver(s=>{for(const a of s)if(a.type==="childList")for(const r of a.addedNodes)r.tagName==="LINK"&&r.rel==="modulepreload"&&n(r)}).observe(document,{childList:!0,subtree:!0});function t(s){const a={};return s.integrity&&(a.integrity=s.integrity),s.referrerPolicy&&(a.referrerPolicy=s.referrerPolicy),s.crossOrigin==="use-credentials"?a.credentials="include":s.crossOrigin==="anonymous"?a.credentials="omit":a.credentials="same-origin",a}function n(s){if(s.ep)return;s.ep=!0;const a=t(s);fetch(s.href,a)}})();const ep="mirror.layout.2",Sc=i=>document.getElementById("fold-"+i),tp=()=>["side","messages"].map(i=>document.getElementById(i)),To=i=>Array.from(i.querySelectorAll(":scope > details"));let Mc=()=>{};function np(){return tp().flatMap((i,e)=>To(i).map(t=>({id:t.id.slice(5),side:e,closed:t.hidden,folded:!t.open})))}function sa(){try{localStorage.setItem(ep,JSON.stringify(np()))}catch{}Mc()}function p0(i){const e=Sc(i);e&&(document.body.classList.remove("clean"),document.getElementById("panels").hidden=!1,document.getElementById("panel-menu").hidePopover(),e.hidden=!1,e.open=!0,sa(),e.scrollIntoView({block:"nearest"}))}function m0(i){const[e,t]=tp(),n=[...To(e),...To(t)],s=document.getElementById("panel-menu"),a=new Map,r=np();function o(c){const h=c.filter(d=>n.includes(Sc(d.id)));for(const[d,u]of r.entries()){if(h.some(v=>v.id===u.id))continue;const f=r.slice(0,d).reverse().find(v=>v.side===u.side&&h.some(m=>m.id===v.id&&m.side===u.side)),g=f?h.findIndex(v=>v.id===f.id)+1:0;h.splice(g,0,u)}for(const d of h){const u=Sc(d.id);(d.side===1?t:e).append(u),u.open=!d.folded,u.hidden=!!d.closed}}try{const c=localStorage.getItem(ep),h=JSON.parse(c??localStorage.getItem("mirror.layout.1")??"[]");o(c?h:h.filter(d=>d.id!=="learn"&&d.id!=="customize"))}catch{}const l=document.createElement("button");l.textContent="Reset layout",l.onclick=()=>{o(r.slice()),document.body.classList.remove("clean"),document.getElementById("panels").hidden=!1,e.scrollTop=t.scrollTop=0,sa(),s.hidePopover()},s.append(l),Mc=()=>{for(const[d,u]of a)u.checked=!d.hidden;const c=!document.getElementById("panels").hidden,h=document.getElementById("inspect");h.setAttribute("aria-expanded",String(c)),h.querySelector("span").textContent=c?"Hide all panes":"Show all panes",i()};for(const c of n){const h=c.querySelector("summary"),d=h.firstChild.textContent.trim(),u=document.createElement("label"),f=document.createElement("input");f.type="checkbox",u.className="pane-switch",u.append(d,f),s.append(u),a.set(c,f),f.onchange=()=>{f.checked?p0(c.id.slice(5)):(c.hidden=!0,sa())},c.ontoggle=sa,h.title="Drag to rearrange · Alt + arrow keys to move",h.onkeydown=g=>{if(!g.altKey||!g.key.startsWith("Arrow"))return;g.preventDefault();const v=c.parentElement;g.key==="ArrowLeft"&&e.append(c),g.key==="ArrowRight"&&t.append(c),g.key==="ArrowUp"&&c.previousElementSibling&&v.insertBefore(c,c.previousElementSibling),g.key==="ArrowDown"&&c.nextElementSibling&&c.nextElementSibling.after(c),h.focus(),sa()},h.onpointerdown=g=>{if(g.button||!g.isPrimary)return;const v=h.getBoundingClientRect(),m=document.createElement("div");m.className="drag-label",m.textContent=d;let p,_;const M=()=>{h.onpointermove=h.onpointerup=h.onpointercancel=null,m.remove(),c.classList.remove("moving"),document.querySelector(".drop-before")?.classList.remove("drop-before"),document.querySelector(".drop-end")?.classList.remove("drop-end")};h.setPointerCapture(g.pointerId),h.onpointercancel=M,h.onpointermove=x=>{!p&&Math.hypot(x.clientX-g.clientX,x.clientY-g.clientY)<6||(c.classList.add("moving"),m.isConnected||document.body.append(m),m.style.cssText=`position:fixed;width:${v.width}px;left:${x.clientX-g.clientX+v.left}px;top:${x.clientY-g.clientY+v.top}px`,_?.classList.remove("drop-before"),p?.classList.remove("drop-end"),p=x.clientX<innerWidth/2?e:t,_=To(p).find(E=>{const T=E.getBoundingClientRect();return!E.hidden&&E!==c&&x.clientY<T.top+T.height/2}),_?_.classList.add("drop-before"):p.classList.add("drop-end"))},h.onpointerup=()=>{if(M(),!p)return;const x=E=>E.preventDefault();h.addEventListener("click",x,{once:!0}),setTimeout(()=>h.removeEventListener("click",x),0),p.insertBefore(c,_??null),sa()}}}Mc()}function g0(i,e,t){let n;i.addEventListener("pointerdown",s=>{n=s.isPrimary&&s.button===0?s:void 0}),i.addEventListener("pointercancel",()=>{n=void 0}),i.addEventListener("pointermove",s=>{n&&Math.hypot(s.clientX-n.clientX,s.clientY-n.clientY)>5&&(n=void 0)}),i.addEventListener("click",s=>{const a=n;if(n=void 0,!a||Math.hypot(s.clientX-a.clientX,s.clientY-a.clientY)>5||e.state.phase!=="open"||e.info?.name!=="simulated lamp-bridge"||![...e.services.values()].some(o=>o.name==="sim/sense"))return;const r=i.getBoundingClientRect();t(2*(s.clientX-r.left)/r.width-1,1-2*(s.clientY-r.top)/r.height)&&e.call("sim/sense",{sense:"touch",value:"pet"}).catch(o=>e.onStatus?.(2,String(o)))})}const b0="foxglove.websocket.v1",Hd=1,_0=3,v0=2,Vd=5e3,x0=1e3,S0=3e4,M0=50,Wd=3e4,y0=3e3,w0="the lamp turned this page down: it takes only its own page, opened at its own address or name and port, and pages on this computer",T0=3e4,E0=new TextDecoder,xl=new TextEncoder,qd=i=>{const e=E0.decode(i);try{return JSON.parse(e)}catch{return e}};class A0{url;info=null;state={phase:"connecting"};channels=new Map;services=new Map;onState=()=>{};onChannels=()=>{};onServices=()=>{};onStatus=()=>{};onMessage=()=>{};onRefused=()=>{};socket=null;wanted=new Map;overheard=new Map;subscriptions=new Map;byTopic=new Map;published=new Map;pending=new Map;nextId=1;retries=0;turnedDown=0;taken=!1;attempt=0;timer=0;now;sent=new Map;refusals=new Map;retryTimer=0;probe;constructor(e,t={}){this.url=e,this.now=t.now??(()=>performance.now()),this.probe=t.probe??R0,t.refused?this.setState({phase:"refused",why:t.refused}):this.open()}subscribe(e,t){let n=this.wanted.get(e);return n||this.wanted.set(e,n=new Set),n.add(t),this.bind(),()=>{const s=this.wanted.get(e);if(!s?.delete(t)||s.size>0)return;this.wanted.delete(e),this.refusals.delete(e)&&this.retryLater();const a=this.byTopic.get(e);a!==void 0&&(this.byTopic.delete(e),this.subscriptions.delete(a),this.send({op:"unsubscribe",subscriptionIds:[a]}))}}overhear(e,t){let n=this.overheard.get(e);return n||this.overheard.set(e,n=new Set),n.add(t),()=>{const s=this.overheard.get(e);s?.delete(t)&&s.size===0&&this.overheard.delete(e)}}reading(e){return(this.wanted.get(e)?.size??0)>0}refusalOf(e){const t=this.refusals.get(e);if(!t)return null;const n=this.now();return t.retriedAt&&n-t.retriedAt>Vd?(this.refusals.delete(e),null):{why:t.why,retryInMs:t.retriedAt?0:Math.max(0,t.retryAt-n)}}channelOf(e){for(const t of this.channels.values())if(t.topic===e)return t}publish(e,t){const n=this.ready();if(!this.info?.capabilities.includes("clientPublish"))throw new Error("this bridge takes no messages (no clientPublish)");let s=this.published.get(e);s===void 0&&(s=this.nextId++,this.published.set(e,s),this.send({op:"advertise",channels:[{id:s,topic:e,encoding:"json",schemaName:this.channelOf(e)?.schemaName||"json"}]}),this.sentOn(e).advertise=this.now()),this.sentOn(e).publish=this.now();const a=xl.encode(JSON.stringify(t)),r=new Uint8Array(5+a.length);r[0]=Hd,new DataView(r.buffer).setUint32(1,s,!0),r.set(a,5),n.send(r)}call(e,t,n=T0){try{const s=this.ready();if(!this.info?.capabilities.includes("services"))throw new Error("this bridge offers no services");const a=[...this.services.values()].find(u=>u.name===e);if(!a)throw new Error(`the bridge has no service "${e}"`);const r=a.request?.encoding||this.info.supportedEncodings?.[0]||"json",o=this.nextId++,l=xl.encode(r),c=xl.encode(JSON.stringify(t)),h=new Uint8Array(13+l.length+c.length),d=new DataView(h.buffer);return h[0]=v0,d.setUint32(1,a.id,!0),d.setUint32(5,o,!0),d.setUint32(9,l.length,!0),h.set(l,13),h.set(c,13+l.length),new Promise((u,f)=>{const g=window.setTimeout(()=>{this.pending.delete(o),f(new Error(`no reply in ${Math.round(n/1e3)} s`))},n);this.pending.set(o,{resolve:u,reject:f,timer:g}),s.send(h)})}catch(s){return Promise.reject(s instanceof Error?s:new Error(String(s)))}}ready(){if(!this.socket||this.state.phase!=="open")throw new Error("not connected to the lamp");return this.socket}setState(e){this.state=e,this.onState(e)}open(){const e=this.attempt+=1;this.setState({phase:"connecting"});let t;try{t=new WebSocket(this.url,[b0])}catch(s){this.lost(s instanceof Error?s.message:String(s));return}t.binaryType="arraybuffer",this.socket=t;let n=!1;t.onopen=()=>{n=!0,this.taken=!0,this.retries=0,this.turnedDown=0,this.setState({phase:"open"})},t.onmessage=s=>{typeof s.data=="string"?this.text(s.data):s.data instanceof ArrayBuffer&&this.binary(s.data)},t.onclose=s=>{if(this.socket!==t)return;const a=s.reason||(s.code===1006?"no answer":`closed (${s.code})`);this.lost(a),!n&&!this.taken&&s.code===1006&&this.look(e)}}look(e){const t=new AbortController;let n=!1;const s=r=>{n||(n=!0,clearTimeout(a),t.abort(),e===this.attempt&&(this.turnedDown=r?this.turnedDown+1:0,this.turnedDown>=2&&this.refuse()))},a=window.setTimeout(()=>s(!1),y0);this.probe(this.url,t.signal).then(s,()=>s(!1))}refuse(){clearTimeout(this.timer),this.setState({phase:"refused",retryInMs:Wd,why:w0}),this.timer=window.setTimeout(()=>this.open(),Wd)}lost(e){this.socket=null,this.info=null,this.channels.clear(),this.services.clear(),this.subscriptions.clear(),this.byTopic.clear(),this.published.clear(),this.sent.clear(),this.refusals.clear(),clearTimeout(this.retryTimer);for(const n of this.pending.values())clearTimeout(n.timer),n.reject(new Error(`the connection was lost (${e})`));this.pending.clear(),this.onChannels(),this.onServices();const t=Math.min(5e3,500*2**this.retries);this.retries=Math.min(this.retries+1,4),this.setState({phase:"closed",retryInMs:t,why:e}),clearTimeout(this.timer),this.timer=window.setTimeout(()=>this.open(),t)}send(e){this.socket?.readyState===WebSocket.OPEN&&this.socket.send(JSON.stringify(e))}bind(){if(this.state.phase!=="open")return;const e=[],t=this.now();for(const n of this.wanted.keys()){if(this.byTopic.has(n))continue;const s=this.refusals.get(n);if(s&&!s.retriedAt&&s.retryAt>t)continue;const a=this.channelOf(n);if(!a)continue;const r=this.nextId++;this.byTopic.set(n,r),this.subscriptions.set(r,{topic:n,channel:a.id,heard:!1}),e.push({id:r,channelId:a.id}),this.sentOn(n).subscribe=t,s&&(s.retriedAt=t)}e.length&&this.send({op:"subscribe",subscriptions:e}),this.retryLater()}sentOn(e){let t=this.sent.get(e);return t||this.sent.set(e,t={}),t}retryLater(){clearTimeout(this.retryTimer),this.retryTimer=0;let e=1/0;for(const[t,n]of this.refusals)!n.retriedAt&&this.wanted.has(t)&&!this.byTopic.has(t)&&this.channelOf(t)&&(e=Math.min(e,n.retryAt));e!==1/0&&(this.retryTimer=window.setTimeout(()=>this.bind(),Math.max(M0,e-this.now())))}answer(e,t){const n=this.now(),s=h=>h!==void 0&&n-h<=Vd;let a=/^channel (\d+)(?:: only json is taken, not .*| is advertised already| was not advertised)$/.exec(t);if(a){const h=Number(a[1]),d=[...this.published].find(([,u])=>u===h)?.[0];d!==void 0&&this.refusePublish(d,t,!0);return}if(a=/^a message on (.+) is not JSON$/.exec(t)){this.published.has(a[1])&&this.refusePublish(a[1],t,!1);return}if(a=/^there is no channel (\d+)$/.exec(t)){const h=Number(a[1]);for(const[d,u]of[...this.subscriptions])u.channel===h&&this.refuseSubscription(d,t);return}if(a=/^subscription (\d+) is in use already$/.exec(t)){this.refuseSubscription(Number(a[1]),t);return}if(/^\d+ subscriptions are held already, the most$/.test(t)){const h=[...this.subscriptions].filter(([,d])=>!d.heard).map(([d])=>d);h.length&&this.send({op:"unsubscribe",subscriptionIds:h});for(const d of h)this.refuseSubscription(d,t);return}let r="";for(const h of new Set([...this.wanted.keys(),...this.published.keys(),...this.sent.keys()]))t.startsWith(`${h}: `)&&h.length>r.length&&(r=h);if(!r)return;const o=this.sent.get(r)??{},l=this.byTopic.get(r),c=l!==void 0&&this.subscriptions.get(l)?.heard===!1;e>=2&&c&&s(o.subscribe)?this.refuseSubscription(l,t):e>=2&&this.published.has(r)&&s(o.advertise)?this.refusePublish(r,t,!0):e>=2&&c?this.refuseSubscription(l,t):e===1&&this.published.has(r)&&s(o.publish)&&this.refusePublish(r,t,!1)}refuseSubscription(e,t){const n=this.subscriptions.get(e);if(!n)return;this.subscriptions.delete(e),this.byTopic.get(n.topic)===e&&this.byTopic.delete(n.topic);const s=(this.refusals.get(n.topic)?.tries??0)+1,a=Math.min(S0,x0*2**(s-1));this.refusals.set(n.topic,{why:t,tries:s,retryAt:this.now()+a,retriedAt:0}),this.retryLater()}refusePublish(e,t,n){const s=this.published.get(e);n&&s!==void 0&&(this.published.delete(e),this.send({op:"unadvertise",channelIds:[s]})),this.onRefused(e,t)}text(e){let t;try{t=JSON.parse(e)}catch{return}switch(t.op){case"serverInfo":this.info={name:String(t.name??""),capabilities:Array.isArray(t.capabilities)?t.capabilities.map(String):[],supportedEncodings:Array.isArray(t.supportedEncodings)?t.supportedEncodings.map(String):void 0,sessionId:typeof t.sessionId=="string"?t.sessionId:void 0},this.onState(this.state);break;case"status":{const n=Number(t.level)||0,s=String(t.message??"");n>=1&&this.answer(n,s),this.onStatus(n,s);break}case"advertise":for(const n of t.channels??[])typeof n?.id=="number"&&typeof n.topic=="string"&&this.channels.set(n.id,n);this.bind(),this.onChannels();break;case"unadvertise":for(const n of t.channelIds??[]){const s=this.channels.get(n)?.topic;this.channels.delete(n);for(const[a,r]of this.subscriptions)r.channel===n&&(this.subscriptions.delete(a),this.byTopic.get(r.topic)===a&&this.byTopic.delete(r.topic));s!==void 0&&!this.channelOf(s)&&this.refusals.delete(s)}this.bind(),this.onChannels();break;case"advertiseServices":for(const n of t.services??[])typeof n?.id=="number"&&typeof n.name=="string"&&this.services.set(n.id,n);this.onServices();break;case"unadvertiseServices":for(const n of t.serviceIds??[])this.services.delete(n);this.onServices();break;case"serviceCallFailure":{const n=this.pending.get(Number(t.callId));if(!n)break;this.pending.delete(Number(t.callId)),clearTimeout(n.timer),n.reject(new Error(String(t.message??"the call failed")));break}}}binary(e){if(e.byteLength<1)return;const t=new DataView(e),n=t.getUint8(0);if(n===Hd&&e.byteLength>=13){const s=this.subscriptions.get(t.getUint32(1,!0));if(!s)return;const a=t.getBigUint64(5,!0);s.heard=!0,this.refusals.delete(s.topic),this.onMessage(s.topic,a);const r=new Uint8Array(e,13),o=qd(r);for(const l of[...this.wanted.get(s.topic)??[],...this.overheard.get(s.topic)??[]])try{l(o,r.byteLength,a)}catch(c){console.error(`[mirror] a reader of ${s.topic} failed`,c)}}else if(n===_0&&e.byteLength>=13){const s=t.getUint32(5,!0),a=t.getUint32(9,!0),r=this.pending.get(s);if(!r||13+a>e.byteLength)return;this.pending.delete(s),clearTimeout(r.timer),r.resolve(qd(new Uint8Array(e,13+a)))}}}function R0(i,e){const t=i.replace(/^ws(s?):\/\//i,"http$1://");return fetch(t,{mode:"no-cors",cache:"no-store",signal:e}).then(()=>!0,()=>!1)}const Nn=30,La=[60,Nn,24,20,15,10],C0=25e4;class Sl{level;top;due=-1/0;pressure=0;healthySince=0;previousDraw=-1/0;smooth=0;constructor(e=Nn){this.level=this.top=Math.max(0,La.indexOf(e))}get interval(){return 1e6/La[this.level]}get fps(){return La[this.level]}next(e,t){const n=e-this.previousDraw;this.previousDraw=e;const s=Math.min(n/2,this.interval*.45);if(e+s<this.due)return;const a=n>C0;!a&&Number.isFinite(n)&&(this.smooth=this.smooth?this.smooth*.8+n*.2:n);const r=t>=2,o=!a&&Number.isFinite(this.due)&&e-this.due>this.interval*.8,l=r||o||!a&&this.smooth>this.interval*1.08;if(this.pressure=l?this.pressure+2:Math.max(0,this.pressure-1),(l||t||this.smooth>1e6/La[Math.max(this.top,this.level-1)]*1.03)&&(this.healthySince=e),this.pressure>=6?(this.level=Math.min(La.length-1,this.level+1),this.pressure=0):this.level>this.top&&e-this.healthySince>=4e6&&(this.level--,this.healthySince=e),r){this.due=e+this.interval;return}const c=Math.abs(e-this.due)<=this.interval/2?this.due:e;return this.due=c+this.interval,{timestamp:Math.round(c),duration:Math.round(this.interval)}}}const P0=65e6,Xd=24e6;class D0{video=[];audio=[];bytes=0;latest=0;expire(e){this.latest=Math.max(this.latest,e);const t=this.latest-P0;for(;;){for(;this.video.length&&(this.video[0].timestamp<t||this.video[0].type!=="key");)this.bytes-=this.video.shift().byteLength;const n=this.video[0]?.timestamp??t;for(;this.audio.length&&(this.audio[0].timestamp<n||!this.video.length&&this.bytes>Xd);)this.bytes-=this.audio.shift().byteLength;if(this.bytes<=Xd||!this.video.length)break;this.bytes-=this.video.shift().byteLength}}pushVideo(e){this.video.push(e),this.bytes+=e.byteLength,this.expire(e.timestamp+(e.duration??0))}pushAudio(e){this.audio.push(e),this.bytes+=e.byteLength,this.expire(e.timestamp+(e.duration??0))}clear(){this.video.length=this.audio.length=this.bytes=this.latest=0}}const pi=48e3;class L0{lanes={mic:new Float32Array(pi*30),speaker:new Float32Array(pi*30)};end={mic:0,speaker:0};cursor=0;append(e,t,n,s){const a=this.lanes[e];if(!n){a.fill(0),this.end[e]=0;return}if(n<3e3||n>384e3||!Number.isFinite(n))return;let r=Math.max(this.end[e],this.cursor,s);const o=Math.min(Math.floor(t.length*pi/n),this.cursor+a.length-r);for(let l=0;l<o;l++)a[r++%a.length]=t[Math.floor(l*n/pi)];this.end[e]=r}take(e){const t=new Float32Array(e),{mic:n,speaker:s}=this.lanes;for(let a=0;a<e;a++){const r=this.cursor++%n.length;t[a]=Math.max(-1,Math.min(1,n[r]+s[r])),n[r]=s[r]=0}return t}}let ip;function Ml(i){ip=i}function yl(i,e,t){ip?.(i,e,t)}const Wt=1280,qt=720,wl=i=>i<=0?0:i>=1?1:i*i*(3-2*i);function I0(i,e){const t=wl(i/.4)*(1-wl((i-3.4)/.5)),n=e>=8?wl((i-(e-2.6))/.4):0;return Math.max(t,n)}function ws(i){return i.total?(i.met===i.total?"✓ ":"")+i.met+"/"+i.total:""}function N0(i,e,t){const n=e.title?e.title+(ws(e)?"  "+ws(e):""):e.room??"";i.save(),i.globalAlpha=t,i.translate(0,(1-t)*10),i.textBaseline="alphabetic",i.font="650 36px system-ui, sans-serif";const s=i.measureText(e.name).width;i.font="500 24px system-ui, sans-serif";const a=e.skin?"  ·  "+e.skin:"",r=i.measureText(a).width,o=i.measureText(n).width,l=Math.min(680,Math.max(s+r,o)+56),c=n?116:76;i.fillStyle="#10151cd6",i.strokeStyle="#ffffff36",i.lineWidth=1.5,i.beginPath(),i.roundRect(36,34,l,c,22),i.fill(),i.stroke(),i.fillStyle="#ffb547",i.fillRect(58,56,4,c-44),i.fillStyle="#fffaf2",i.font="650 36px system-ui, sans-serif",i.fillText(e.name,74,82,l-60),a&&(i.fillStyle="#e5d9c6",i.font="500 24px system-ui, sans-serif",i.fillText(a,74+Math.min(s,l-60),82,Math.max(0,l-60-s))),n&&(i.font="500 24px system-ui, sans-serif",i.fillStyle=e.total&&e.met===e.total?"#9ef0b8":"#ffe2b5",i.fillText(n,74,124,l-60)),i.restore()}function F0(i){i.save(),i.globalAlpha=.88,i.font="600 20px system-ui, sans-serif",i.textAlign="right",i.textBaseline="middle",i.shadowColor="#000b",i.shadowBlur=6,i.fillStyle="#ffffff",i.fillText("PhysicalAI",Wt-30,qt-32);const e=Wt-30-i.measureText("PhysicalAI").width-18;i.shadowBlur=0,i.fillStyle="#ffb547",i.beginPath(),i.arc(e,qt-32,9,0,7),i.fill(),i.fillStyle="#0b0e17",i.beginPath(),i.arc(e,qt-32,4.5,0,7),i.fill(),i.restore()}function U0(i,e){i.save(),i.font="500 30px system-ui, sans-serif",i.textAlign="center",i.textBaseline="middle";const t=Math.min(960,i.measureText(e.text).width+48);i.fillStyle="#111820d0",i.beginPath(),i.roundRect((Wt-t)/2,584,t,62,18),i.fill(),i.fillStyle=e.who==="robot"?"#ffe7bf":"#d4efff",i.fillText(e.text,Wt/2,616,t-40),i.restore()}function O0(i,e,t,n,s){s&&U0(i,s),F0(i);const a=I0(t,n);a>0&&N0(i,e,a)}const jd={wide:[Wt,qt],tall:[qt,Wt]},Cn=qt,aa=Wt,yc=Math.round(Cn*9/16),Kd=Math.round((aa-yc)/2);function k0(i,e,t,n){const s=e.split(/\s+/),a=[];let r="";for(const o of s){const l=r?r+" "+o:o;r&&i.measureText(l).width>t?(a.push(r),r=o):r=l}return r&&a.push(r),a.slice(-3)}let Ki;function B0(i,e,t,n){const s=qt*9/16;Ki||(Ki=document.createElement("canvas"),Ki.width=18,Ki.height=32),Ki.getContext("2d").drawImage(e,(Wt-s)/2,0,s,qt,0,0,Ki.width,Ki.height),i.save(),i.imageSmoothingEnabled=!0,i.imageSmoothingQuality="high",i.drawImage(Ki,0,0,Cn,aa),i.restore(),i.fillStyle="#0b0e17a6",i.fillRect(0,0,Cn,aa),i.drawImage(e,0,Kd,Cn,yc),i.save(),i.textAlign="center",i.textBaseline="alphabetic",i.fillStyle="#fffaf2",i.font="700 56px system-ui, sans-serif",i.fillText(t.name,Cn/2,250,Cn-80),i.font="500 30px system-ui, sans-serif",t.skin&&(i.fillStyle="#e5d9c6",i.fillText(t.skin,Cn/2,300,Cn-80));const a=t.title?t.title+(ws(t)?"  "+ws(t):""):t.room??"";a&&(i.font="600 34px system-ui, sans-serif",i.fillStyle=t.total&&t.met===t.total?"#9ef0b8":"#ffe2b5",i.fillText(a,Cn/2,t.skin?360:312,Cn-80)),n&&(i.font="500 36px system-ui, sans-serif",i.fillStyle=n.who==="robot"?"#ffe7bf":"#d4efff",k0(i,n.text,Cn-100).forEach((l,c)=>i.fillText(l,Cn/2,Kd+yc+90+c*50))),i.font="600 26px system-ui, sans-serif";const r=i.measureText("PhysicalAI").width,o=Cn/2+16;i.globalAlpha=.9,i.fillStyle="#ffffff",i.fillText("PhysicalAI",o,aa-90),i.fillStyle="#ffb547",i.beginPath(),i.arc(o-r/2-22,aa-99,11,0,7),i.fill(),i.fillStyle="#0b0e17",i.beginPath(),i.arc(o-r/2-22,aa-99,5.5,0,7),i.fill(),i.restore()}function z0(i,e,t,n,s,a,r){if(e==="tall"){t&&B0(i,t,n,r);return}t&&i.drawImage(t,0,0,Wt,qt),O0(i,n,s,a,r)}const kr=i=>({codec:i>Nn?"avc1.420028":"avc1.42001f",width:Wt,height:qt,bitrate:i>Nn?4e6:25e5,framerate:i,latencyMode:"realtime",avc:{format:"avc"}}),Yd={codec:"mp4a.40.2",sampleRate:pi,numberOfChannels:1,bitrate:96e3},Ei=()=>Math.round(performance.now()*1e3),G0=6e7,H0=15e5;function V0(i,e,t,n){const s=document.createElement("canvas");s.width=Wt,s.height=qt;const a=s.getContext("2d",{alpha:!1}),r=document.querySelector("#record"),o=document.getElementById("camera-simulated"),l=new D0;let c,h,d,u,f=0,g=0,v=new Sl,m=-1/0,p=0,_=[],M=!1,x=!1,E=!1,T="",b=0,S=0,D=!1,R=Nn,C;const I=[];let O,P,z=0,G=0,B,ne=0;const W=new Map;function j(){const ie=M&&i.state.phase==="open";if(r.disabled=!ie&&P===void 0,P!==void 0){const we=Math.floor((Ei()-P)/1e6);r.textContent="■ Stop "+Math.floor(we/60)+":"+String(we%60).padStart(2,"0"),r.title="Stop recording (R). It stops by itself at 1:00.",r.setAttribute("aria-pressed","true");return}r.textContent="● Record",r.removeAttribute("aria-pressed"),r.title=T||(M?ie?"Record a clip of the room, up to a minute (R)":"Recording starts once the robot is connected":"Recording needs WebCodecs and H.264 on localhost or HTTPS")}const ee=()=>P!==void 0||B!==void 0&&B.end===void 0||!!ne;function de(){++g,C=void 0,Ml();for(const ie of I.splice(0))ie();clearInterval(f),c?.state==="configured"&&c.close(),h?.state==="configured"&&h.close(),c=h=d=u=void 0,l.clear(),_=[],v=new Sl,m=-1/0,queueMicrotask(n)}function Ae(ie){const we=new L0,Me=()=>Math.max(0,Math.round((Ei()-p)*pi/1e6)),Ze=(Ye,pt,lt)=>{ie===g&&e[Ye]&&we.append(Ye,pt,lt,Me())};Ml(Ze);function Ke(Ye,pt){return i.subscribe(pt,lt=>{const{audio:te,pcm_b64:L}=lt??{};if(te?.sample_format!=="S16LE"||!L||!(te.channels>=1&&te.channels<=8))return;let Ee;try{Ee=atob(L)}catch{return}const ze=new Float32Array(Math.floor(Ee.length/(2*te.channels)));for(let Ne=0;Ne<ze.length;Ne++){const se=Ne*2*te.channels;ze[Ne]=((Ee.charCodeAt(se+1)<<24|Ee.charCodeAt(se)<<16)>>16)/32768}Ze(Ye,ze,te.sample_rate)})}if(i.info?.name!=="simulated lamp-bridge"){const Ye=new Map,pt=(lt,te)=>{const L=Ye.get(lt),Ee=e[lt]?te:void 0;L?.topic!==Ee&&(L?.release(),Ye.delete(lt),Ee&&Ye.set(lt,{topic:Ee,release:Ke(lt,Ee)}))};C=()=>{const lt=[...i.channels.values()].filter(te=>te.schemaName?.endsWith("/Audio")).map(te=>te.topic).sort();pt("mic",lt.find(te=>/(^|\/)mic(rophone)?\d*\/audio$/.test(te))),pt("speaker",lt.find(te=>/(^|\/)speaker\d*\/play$/.test(te)))},C(),I.push(()=>{for(const lt of Ye.values())lt.release()})}h=new AudioEncoder({output(Ye,pt){ie===g&&(pt?.decoderConfig&&(u=pt),l.pushAudio(Ye))},error(){ie===g&&(x=!1,clearInterval(f),Ml(),h=u=void 0)}}),h.configure(Yd);const wt=()=>{if(ie!==g||!h||h.state!=="configured")return;const Ye=Me();Ye-we.cursor>pi*30&&(we.cursor=Ye-1024);let pt=6-h.encodeQueueSize;for(;pt-- >0&&we.cursor+1024<=Ye;){const lt=p+Math.round(1e6*we.cursor/pi),te=new AudioData({format:"f32",sampleRate:pi,numberOfFrames:1024,numberOfChannels:1,timestamp:lt,data:we.take(1024)});try{h.encode(te)}finally{te.close()}}};h.ondequeue=wt,f=window.setInterval(wt,40)}function K(){if(c||!M||i.state.phase!=="open"||document.hidden)return!!c;de(),T="";const ie=g;p=Ei(),c=new VideoEncoder({output(Me,Ze){ie===g&&(Ze?.decoderConfig&&(d=Ze),l.pushVideo(Me))},error(Me){ie===g&&(T="Recording stopped: "+Me.message,P=void 0,B=void 0,ne=0,de(),j())}});const we=document.getElementById("stage");R=E&&we?.dataset.quality==="high"&&S>0&&S<18200?60:Nn,v=new Sl(R),c.configure(kr(R)),x&&Ae(ie);for(const[Me,Ze]of[["voice/said","robot"],["voice/heard","person"]])I.push(i.subscribe(Me,Ke=>{const wt=Ke?.text;typeof wt=="string"&&wt.trim()&&_.push({t:Ei(),text:wt.trim(),who:Ze})}));return queueMicrotask(n),!0}async function fe(){const ie=g;if(await Promise.all([c?.flush(),h?.flush()].map(Me=>Me?.catch(()=>{}))),ie!==g)return;const we=Se();return ee()||de(),we}function Se(){if(l.expire(Ei()),!l.video.length||!d)return;const ie=l.video[0].timestamp,we=l.video.at(-1);return{video:l.video.slice(),audio:l.audio.filter(Me=>Me.timestamp>=ie),videoMeta:d,audioMeta:u,span:{start:ie,end:we.timestamp+(we.duration??0)},cues:_.slice(),fps:R}}function Re(){if(P!==void 0){le();return}if(!K()){j();return}P=Ei(),clearInterval(z),z=window.setInterval(j,250),G=window.setTimeout(()=>void le(),G0/1e3),j()}async function le(){if(P===void 0)return;const ie=P;P=void 0,clearInterval(z),clearTimeout(G),j();const we=Ei(),Me=await fe();if(!Me){T="Nothing was recorded: the room had not drawn yet. Try again.",j();return}Me.span.end=Math.max(Me.span.end,we),O?.show(Me,{start:Math.max(Me.span.start,ie),end:Me.span.end})}r.onclick=Re,i.subscribe("sim/scene",ie=>{const we=ie?.moments;if(Array.isArray(we))for(const Me of we)Me?.name&&Me.title&&W.set(Me.name,Me.title)}),i.subscribe("sim/stage",ie=>ft(ie));function Ue(ie,we){Array.isArray(we.goals)&&(ie.total=we.goals.length,ie.met=we.goals.filter(Me=>Me?.status==="met").length)}function ft(ie){if(!ie||typeof ie!="object")return;const we=Ei(),Me=ie.moment?[ie.scene,ie.moment,ie.run].join("/"):"";if(B?.id===Me&&Ue(B,ie),B&&B.end===void 0&&(B.id!==Me||!ie.playing)){const Ze=B;Ze.end=we,clearTimeout(ne),ne=window.setTimeout(async()=>{ne=0;const Ke=await fe();Ke&&Ze.end>Ke.span.start&&O?.offer(Ke,Ze)},H0/1e3)}if(Me&&ie.playing&&B?.id!==Me){const Ze=Math.max(0,Number(ie.elapsed_s)||0)/Math.max(.25,Number(ie.speed)||1),Ke=ie.moment;B={id:Me,title:W.get(Ke)??Ke.replace(/[-_]/g," ").replace(/^./,wt=>wt.toUpperCase()),start:we-Math.round(Ze*1e6),met:0,total:0},Ue(B,ie),K()}}function ke(ie){const we=Ei(),Me=we-b;if(b=we,Me>0&&Me<25e4&&(S=S?S*.9+Me*.1:Me),c?.state!=="configured"||!ie.width||!ie.height)return;const Ze=v.next(we,c.encodeQueueSize);if(!Ze)return;const Ke=Math.max(Wt/ie.width,qt/ie.height),wt=ie.width*Ke,Ye=ie.height*Ke;a.drawImage(ie,(Wt-wt)/2,(qt-Ye)/2,wt,Ye),e.camera&&t.complete&&t.naturalWidth&&t.dataset.stale==="false"&&o?.hidden!==!1&&(a.save(),a.beginPath(),a.roundRect(1024,26,224,168,16),a.clip(),a.drawImage(t,1024,26,224,168),a.restore());const pt=new VideoFrame(s,Ze),lt=Ze.timestamp-m>=1e6;try{c.encode(pt,{keyFrame:lt})}finally{pt.close()}lt&&(m=Ze.timestamp)}function at(){if(c&&(i.state.phase!=="open"||document.hidden)){const ie=P!==void 0;B=void 0,clearTimeout(ne),ne=0,ie?le():de()}j()}document.addEventListener("visibilitychange",at),window.addEventListener("pagehide",()=>{P=void 0,de()});function ot(){if(D||!M||document.hidden||c)return;D=!0;const ie=document.createElement("canvas");ie.width=Wt,ie.height=qt,ie.getContext("2d").fillRect(0,0,Wt,qt);const we=new VideoEncoder({output(){},error(){}});try{we.configure(kr(E?60:Nn));const Me=new VideoFrame(ie,{timestamp:0});try{we.encode(Me,{keyFrame:!0})}finally{Me.close()}we.flush().catch(()=>{}).finally(()=>{we.state!=="closed"&&we.close()})}catch{we.state!=="closed"&&we.close()}}return typeof VideoEncoder<"u"&&Promise.all([VideoEncoder.isConfigSupported(kr(Nn)),VideoEncoder.isConfigSupported(kr(60)).catch(()=>{}),typeof AudioEncoder>"u"?void 0:AudioEncoder.isConfigSupported(Yd).catch(()=>{})]).then(([ie,we,Me])=>{M=!!ie.supported,E=!!we?.supported,x=!!Me?.supported,j(),window.requestIdleCallback?window.requestIdleCallback(ot,{timeout:1500}):window.setTimeout(ot,500)}).catch(()=>j()),j(),{frame:ke,restart:at,channels:()=>C?.(),devices:()=>C?.(),active:()=>c?.state==="configured",recording:()=>P!==void 0,fps:()=>R,connect:ie=>{O=ie}}}const W0=1e6,q0=5e5,X0=15e5,j0=48e5;function K0(i,e){return{start:Math.max(i.start,e.start-q0),end:Math.min(i.end,(e.end??i.end)+X0)}}function Y0(i,e,t,n){const s=Math.min(W0,i.end-i.start);return t==="start"?{start:Math.max(i.start,Math.min(n,e.end-s)),end:e.end}:{start:e.start,end:Math.min(i.end,Math.max(n,e.start+s))}}function J0(i,e){let t=0,n=i.length;for(;t<n;){const a=t+n>>1;i[a].t<=e?t=a+1:n=a}const s=i[t-1];return s&&e-s.t<j0&&s.text?s:void 0}var Fh=(i,e,t)=>{if(!e.has(i))throw TypeError("Cannot "+t)},k=(i,e,t)=>(Fh(i,e,"read from private field"),t?t.call(i):e.get(i)),nt=(i,e,t)=>{if(e.has(i))throw TypeError("Cannot add the same private member more than once");e instanceof WeakSet?e.add(i):e.set(i,t)},tn=(i,e,t,n)=>(Fh(i,e,"write to private field"),e.set(i,t),t),$0=(i,e,t,n)=>({set _(s){tn(i,e,s)},get _(){return k(i,e,n)}}),ut=(i,e,t)=>(Fh(i,e,"access private method"),t),gt=new Uint8Array(8),xi=new DataView(gt.buffer),Vt=i=>[(i%256+256)%256],xt=i=>(xi.setUint16(0,i,!1),[gt[0],gt[1]]),Z0=i=>(xi.setInt16(0,i,!1),[gt[0],gt[1]]),sp=i=>(xi.setUint32(0,i,!1),[gt[1],gt[2],gt[3]]),Te=i=>(xi.setUint32(0,i,!1),[gt[0],gt[1],gt[2],gt[3]]),Q0=i=>(xi.setInt32(0,i,!1),[gt[0],gt[1],gt[2],gt[3]]),Ps=i=>(xi.setUint32(0,Math.floor(i/2**32),!1),xi.setUint32(4,i,!1),[gt[0],gt[1],gt[2],gt[3],gt[4],gt[5],gt[6],gt[7]]),Uh=i=>(xi.setInt16(0,2**8*i,!1),[gt[0],gt[1]]),ci=i=>(xi.setInt32(0,2**16*i,!1),[gt[0],gt[1],gt[2],gt[3]]),Tl=i=>(xi.setInt32(0,2**30*i,!1),[gt[0],gt[1],gt[2],gt[3]]),zn=(i,e=!1)=>{let t=Array(i.length).fill(null).map((n,s)=>i.charCodeAt(s));return e&&t.push(0),t},zo=i=>i&&i[i.length-1],Oh=i=>{let e;for(let t of i)(!e||t.presentationTimestamp>e.presentationTimestamp)&&(e=t);return e},bi=(i,e,t=!0)=>{let n=i*e;return t?Math.round(n):n},ap=i=>{let e=i*(Math.PI/180),t=Math.cos(e),n=Math.sin(e);return[t,n,0,-n,t,0,0,0,1]},rp=ap(0),op=i=>[ci(i[0]),ci(i[1]),Tl(i[2]),ci(i[3]),ci(i[4]),Tl(i[5]),ci(i[6]),ci(i[7]),Tl(i[8])],tr=i=>!i||typeof i!="object"?i:Array.isArray(i)?i.map(tr):Object.fromEntries(Object.entries(i).map(([e,t])=>[e,tr(t)])),_a=i=>i>=0&&i<2**32,Gt=(i,e,t)=>({type:i,contents:e&&new Uint8Array(e.flat(10)),children:t}),Dt=(i,e,t,n,s)=>Gt(i,[Vt(e),sp(t),n??[]],s),eg=i=>{let e=512;return i.fragmented?Gt("ftyp",[zn("iso5"),Te(e),zn("iso5"),zn("iso6"),zn("mp41")]):Gt("ftyp",[zn("isom"),Te(e),zn("isom"),i.holdsAvc?zn("avc1"):[],zn("mp41")])},wc=i=>({type:"mdat",largeSize:i}),tg=i=>({type:"free",size:i}),Eo=(i,e,t=!1)=>Gt("moov",null,[ng(e,i),...i.map(n=>ig(n,e)),t?Ng(i):null]),ng=(i,e)=>{let t=bi(Math.max(0,...e.filter(r=>r.samples.length>0).map(r=>{const o=Oh(r.samples);return o.presentationTimestamp+o.duration})),Ac),n=Math.max(...e.map(r=>r.id))+1,s=!_a(i)||!_a(t),a=s?Ps:Te;return Dt("mvhd",+s,0,[a(i),a(i),Te(Ac),a(t),ci(1),Uh(1),Array(10).fill(0),op(rp),Array(24).fill(0),Te(n)])},ig=(i,e)=>Gt("trak",null,[sg(i,e),ag(i,e)]),sg=(i,e)=>{let t=Oh(i.samples),n=bi(t?t.presentationTimestamp+t.duration:0,Ac),s=!_a(e)||!_a(n),a=s?Ps:Te,r;return i.info.type==="video"?r=typeof i.info.rotation=="number"?ap(i.info.rotation):i.info.rotation:r=rp,Dt("tkhd",+s,3,[a(e),a(e),Te(i.id),Te(0),a(n),Array(8).fill(0),xt(0),xt(0),Uh(i.info.type==="audio"?1:0),xt(0),op(r),ci(i.info.type==="video"?i.info.width:0),ci(i.info.type==="video"?i.info.height:0)])},ag=(i,e)=>Gt("mdia",null,[rg(i,e),og(i.info.type==="video"?"vide":"soun"),lg(i)]),rg=(i,e)=>{let t=Oh(i.samples),n=bi(t?t.presentationTimestamp+t.duration:0,i.timescale),s=!_a(e)||!_a(n),a=s?Ps:Te;return Dt("mdhd",+s,0,[a(e),a(e),Te(i.timescale),a(n),xt(21956),xt(0)])},og=i=>Dt("hdlr",0,0,[zn("mhlr"),zn(i),Te(0),Te(0),Te(0),zn("mp4-muxer-hdlr",!0)]),lg=i=>Gt("minf",null,[i.info.type==="video"?cg():hg(),dg(),pg(i)]),cg=()=>Dt("vmhd",0,1,[xt(0),xt(0),xt(0),xt(0)]),hg=()=>Dt("smhd",0,0,[xt(0),xt(0)]),dg=()=>Gt("dinf",null,[ug()]),ug=()=>Dt("dref",0,0,[Te(1)],[fg()]),fg=()=>Dt("url ",0,1),pg=i=>{const e=i.compositionTimeOffsetTable.length>1||i.compositionTimeOffsetTable.some(t=>t.sampleCompositionTimeOffset!==0);return Gt("stbl",null,[mg(i),Rg(i),Cg(i),Pg(i),Dg(i),Lg(i),e?Ig(i):null])},mg=i=>Dt("stsd",0,0,[Te(1)],[i.info.type==="video"?gg(Wg[i.info.codec],i):Tg(Xg[i.info.codec],i)]),gg=(i,e)=>Gt(i,[Array(6).fill(0),xt(1),xt(0),xt(0),Array(12).fill(0),xt(e.info.width),xt(e.info.height),Te(4718592),Te(4718592),Te(0),xt(1),Array(32).fill(0),xt(24),Z0(65535)],[qg[e.info.codec](e),e.info.decoderConfig.colorSpace?xg(e):null]),bg={bt709:1,bt470bg:5,smpte170m:6},_g={bt709:1,smpte170m:6,"iec61966-2-1":13},vg={rgb:0,bt709:1,bt470bg:5,smpte170m:6},xg=i=>Gt("colr",[zn("nclx"),xt(bg[i.info.decoderConfig.colorSpace.primaries]),xt(_g[i.info.decoderConfig.colorSpace.transfer]),xt(vg[i.info.decoderConfig.colorSpace.matrix]),Vt((i.info.decoderConfig.colorSpace.fullRange?1:0)<<7)]),Sg=i=>i.info.decoderConfig&&Gt("avcC",[...new Uint8Array(i.info.decoderConfig.description)]),Mg=i=>i.info.decoderConfig&&Gt("hvcC",[...new Uint8Array(i.info.decoderConfig.description)]),yg=i=>{if(!i.info.decoderConfig)return null;let e=i.info.decoderConfig;if(!e.colorSpace)throw new Error("'colorSpace' is required in the decoder config for VP9.");let t=e.codec.split("."),n=Number(t[1]),s=Number(t[2]),o=(Number(t[3])<<4)+(0<<1)+Number(e.colorSpace.fullRange);return Dt("vpcC",1,0,[Vt(n),Vt(s),Vt(o),Vt(2),Vt(2),Vt(2),xt(0)])},wg=()=>{let t=(1<<7)+1;return Gt("av1C",[t,0,0,0])},Tg=(i,e)=>Gt(i,[Array(6).fill(0),xt(1),xt(0),xt(0),Te(0),xt(e.info.numberOfChannels),xt(16),xt(0),xt(0),ci(e.info.sampleRate)],[jg[e.info.codec](e)]),Eg=i=>{let e=new Uint8Array(i.info.decoderConfig.description);return Dt("esds",0,0,[Te(58753152),Vt(32+e.byteLength),xt(1),Vt(0),Te(75530368),Vt(18+e.byteLength),Vt(64),Vt(21),sp(0),Te(130071),Te(130071),Te(92307584),Vt(e.byteLength),...e,Te(109084800),Vt(1),Vt(2)])},Ag=i=>{let e=3840,t=0;const n=i.info.decoderConfig?.description;if(n){if(n.byteLength<18)throw new TypeError("Invalid decoder description provided for Opus; must be at least 18 bytes long.");const s=ArrayBuffer.isView(n)?new DataView(n.buffer,n.byteOffset,n.byteLength):new DataView(n);e=s.getUint16(10,!0),t=s.getInt16(14,!0)}return Gt("dOps",[Vt(0),Vt(i.info.numberOfChannels),xt(e),Te(i.info.sampleRate),Uh(t),Vt(0)])},Rg=i=>Dt("stts",0,0,[Te(i.timeToSampleTable.length),i.timeToSampleTable.map(e=>[Te(e.sampleCount),Te(e.sampleDelta)])]),Cg=i=>{if(i.samples.every(t=>t.type==="key"))return null;let e=[...i.samples.entries()].filter(([,t])=>t.type==="key");return Dt("stss",0,0,[Te(e.length),e.map(([t])=>Te(t+1))])},Pg=i=>Dt("stsc",0,0,[Te(i.compactlyCodedChunkTable.length),i.compactlyCodedChunkTable.map(e=>[Te(e.firstChunk),Te(e.samplesPerChunk),Te(1)])]),Dg=i=>Dt("stsz",0,0,[Te(0),Te(i.samples.length),i.samples.map(e=>Te(e.size))]),Lg=i=>i.finalizedChunks.length>0&&zo(i.finalizedChunks).offset>=2**32?Dt("co64",0,0,[Te(i.finalizedChunks.length),i.finalizedChunks.map(e=>Ps(e.offset))]):Dt("stco",0,0,[Te(i.finalizedChunks.length),i.finalizedChunks.map(e=>Te(e.offset))]),Ig=i=>Dt("ctts",0,0,[Te(i.compositionTimeOffsetTable.length),i.compositionTimeOffsetTable.map(e=>[Te(e.sampleCount),Te(e.sampleCompositionTimeOffset)])]),Ng=i=>Gt("mvex",null,i.map(Fg)),Fg=i=>Dt("trex",0,0,[Te(i.id),Te(1),Te(0),Te(0),Te(0)]),Jd=(i,e)=>Gt("moof",null,[Ug(i),...e.map(Og)]),Ug=i=>Dt("mfhd",0,0,[Te(i)]),lp=i=>{let e=0,t=0,n=0,s=0,a=i.type==="delta";return t|=+a,a?e|=1:e|=2,e<<24|t<<16|n<<8|s},Og=i=>Gt("traf",null,[kg(i),Bg(i),zg(i)]),kg=i=>{let e=0;e|=8,e|=16,e|=32,e|=131072;let t=i.currentChunk.samples[1]??i.currentChunk.samples[0],n={duration:t.timescaleUnitsToNextSample,size:t.size,flags:lp(t)};return Dt("tfhd",0,e,[Te(i.id),Te(n.duration),Te(n.size),Te(n.flags)])},Bg=i=>Dt("tfdt",1,0,[Ps(bi(i.currentChunk.startTimestamp,i.timescale))]),zg=i=>{let e=i.currentChunk.samples.map(v=>v.timescaleUnitsToNextSample),t=i.currentChunk.samples.map(v=>v.size),n=i.currentChunk.samples.map(lp),s=i.currentChunk.samples.map(v=>bi(v.presentationTimestamp-v.decodeTimestamp,i.timescale)),a=new Set(e),r=new Set(t),o=new Set(n),l=new Set(s),c=o.size===2&&n[0]!==n[1],h=a.size>1,d=r.size>1,u=!c&&o.size>1,f=l.size>1||[...l].some(v=>v!==0),g=0;return g|=1,g|=4*+c,g|=256*+h,g|=512*+d,g|=1024*+u,g|=2048*+f,Dt("trun",1,g,[Te(i.currentChunk.samples.length),Te(i.currentChunk.offset-i.currentChunk.moofOffset||0),c?Te(n[0]):[],i.currentChunk.samples.map((v,m)=>[h?Te(e[m]):[],d?Te(t[m]):[],u?Te(n[m]):[],f?Q0(s[m]):[]])])},Gg=i=>Gt("mfra",null,[...i.map(Hg),Vg()]),Hg=(i,e)=>Dt("tfra",1,0,[Te(i.id),Te(63),Te(i.finalizedChunks.length),i.finalizedChunks.map(n=>[Ps(bi(n.startTimestamp,i.timescale)),Ps(n.moofOffset),Te(e+1),Te(1),Te(1)])]),Vg=()=>Dt("mfro",0,0,[Te(0)]),Wg={avc:"avc1",hevc:"hvc1",vp9:"vp09",av1:"av01"},qg={avc:Sg,hevc:Mg,vp9:yg,av1:wg},Xg={aac:"mp4a",opus:"Opus"},jg={aac:Eg,opus:Ag},cl=class{},kh=class extends cl{constructor(){super(...arguments),this.buffer=null}},cp=class extends cl{constructor(i){if(super(),this.options=i,typeof i!="object")throw new TypeError("StreamTarget requires an options object to be passed to its constructor.");if(i.onData){if(typeof i.onData!="function")throw new TypeError("options.onData, when provided, must be a function.");if(i.onData.length<2)throw new TypeError("options.onData, when provided, must be a function that takes in at least two arguments (data and position). Ignoring the position argument, which specifies the byte offset at which the data is to be written, can lead to broken outputs.")}if(i.chunked!==void 0&&typeof i.chunked!="boolean")throw new TypeError("options.chunked, when provided, must be a boolean.");if(i.chunkSize!==void 0&&(!Number.isInteger(i.chunkSize)||i.chunkSize<1024))throw new TypeError("options.chunkSize, when provided, must be an integer and not smaller than 1024.")}},Kg=class extends cl{constructor(i,e){if(super(),this.stream=i,this.options=e,!(i instanceof FileSystemWritableFileStream))throw new TypeError("FileSystemWritableFileStreamTarget requires a FileSystemWritableFileStream instance.");if(e!==void 0&&typeof e!="object")throw new TypeError("FileSystemWritableFileStreamTarget's options, when provided, must be an object.");if(e&&e.chunkSize!==void 0&&(!Number.isInteger(e.chunkSize)||e.chunkSize<=0))throw new TypeError("options.chunkSize, when provided, must be a positive integer")}},_s,ra,hp=class{constructor(){this.pos=0,nt(this,_s,new Uint8Array(8)),nt(this,ra,new DataView(k(this,_s).buffer)),this.offsets=new WeakMap}seek(i){this.pos=i}writeU32(i){k(this,ra).setUint32(0,i,!1),this.write(k(this,_s).subarray(0,4))}writeU64(i){k(this,ra).setUint32(0,Math.floor(i/2**32),!1),k(this,ra).setUint32(4,i,!1),this.write(k(this,_s).subarray(0,8))}writeAscii(i){for(let e=0;e<i.length;e++)k(this,ra).setUint8(e%8,i.charCodeAt(e)),e%8===7&&this.write(k(this,_s));i.length%8!==0&&this.write(k(this,_s).subarray(0,i.length%8))}writeBox(i){if(this.offsets.set(i,this.pos),i.contents&&!i.children)this.writeBoxHeader(i,i.size??i.contents.byteLength+8),this.write(i.contents);else{let e=this.pos;if(this.writeBoxHeader(i,0),i.contents&&this.write(i.contents),i.children)for(let s of i.children)s&&this.writeBox(s);let t=this.pos,n=i.size??t-e;this.seek(e),this.writeBoxHeader(i,n),this.seek(t)}}writeBoxHeader(i,e){this.writeU32(i.largeSize?1:e),this.writeAscii(i.type),i.largeSize&&this.writeU64(e)}measureBoxHeader(i){return 8+(i.largeSize?8:0)}patchBox(i){let e=this.pos;this.seek(this.offsets.get(i)),this.writeBox(i),this.seek(e)}measureBox(i){if(i.contents&&!i.children)return this.measureBoxHeader(i)+i.contents.byteLength;{let e=this.measureBoxHeader(i);if(i.contents&&(e+=i.contents.byteLength),i.children)for(let t of i.children)t&&(e+=this.measureBox(t));return e}}};_s=new WeakMap;ra=new WeakMap;var Ao,Ts,pr,Ka,Ro,Tc,Yg=class extends hp{constructor(i){super(),nt(this,Ro),nt(this,Ao,void 0),nt(this,Ts,new ArrayBuffer(2**16)),nt(this,pr,new Uint8Array(k(this,Ts))),nt(this,Ka,0),tn(this,Ao,i)}write(i){ut(this,Ro,Tc).call(this,this.pos+i.byteLength),k(this,pr).set(i,this.pos),this.pos+=i.byteLength,tn(this,Ka,Math.max(k(this,Ka),this.pos))}finalize(){ut(this,Ro,Tc).call(this,this.pos),k(this,Ao).buffer=k(this,Ts).slice(0,Math.max(k(this,Ka),this.pos))}};Ao=new WeakMap;Ts=new WeakMap;pr=new WeakMap;Ka=new WeakMap;Ro=new WeakSet;Tc=function(i){let e=k(this,Ts).byteLength;for(;e<i;)e*=2;if(e===k(this,Ts).byteLength)return;let t=new ArrayBuffer(e),n=new Uint8Array(t);n.set(k(this,pr),0),tn(this,Ts,t),tn(this,pr,n)};var Jg=2**24,$g=2,nr,vs,Ya,Vi,Ln,Go,Ec,Bh,dp,zh,up,ir,Ho,Gh=class extends hp{constructor(i){super(),nt(this,Go),nt(this,Bh),nt(this,zh),nt(this,ir),nt(this,nr,void 0),nt(this,vs,[]),nt(this,Ya,void 0),nt(this,Vi,void 0),nt(this,Ln,[]),tn(this,nr,i),tn(this,Ya,i.options?.chunked??!1),tn(this,Vi,i.options?.chunkSize??Jg)}write(i){k(this,vs).push({data:i.slice(),start:this.pos}),this.pos+=i.byteLength}flush(){if(k(this,vs).length===0)return;let i=[],e=[...k(this,vs)].sort((t,n)=>t.start-n.start);i.push({start:e[0].start,size:e[0].data.byteLength});for(let t=1;t<e.length;t++){let n=i[i.length-1],s=e[t];s.start<=n.start+n.size?n.size=Math.max(n.size,s.start+s.data.byteLength-n.start):i.push({start:s.start,size:s.data.byteLength})}for(let t of i){t.data=new Uint8Array(t.size);for(let n of k(this,vs))t.start<=n.start&&n.start<t.start+t.size&&t.data.set(n.data,n.start-t.start);k(this,Ya)?(ut(this,Go,Ec).call(this,t.data,t.start),ut(this,ir,Ho).call(this)):k(this,nr).options.onData?.(t.data,t.start)}k(this,vs).length=0}finalize(){k(this,Ya)&&ut(this,ir,Ho).call(this,!0)}};nr=new WeakMap;vs=new WeakMap;Ya=new WeakMap;Vi=new WeakMap;Ln=new WeakMap;Go=new WeakSet;Ec=function(i,e){let t=k(this,Ln).findIndex(o=>o.start<=e&&e<o.start+k(this,Vi));t===-1&&(t=ut(this,zh,up).call(this,e));let n=k(this,Ln)[t],s=e-n.start,a=i.subarray(0,Math.min(k(this,Vi)-s,i.byteLength));n.data.set(a,s);let r={start:s,end:s+a.byteLength};if(ut(this,Bh,dp).call(this,n,r),n.written[0].start===0&&n.written[0].end===k(this,Vi)&&(n.shouldFlush=!0),k(this,Ln).length>$g){for(let o=0;o<k(this,Ln).length-1;o++)k(this,Ln)[o].shouldFlush=!0;ut(this,ir,Ho).call(this)}a.byteLength<i.byteLength&&ut(this,Go,Ec).call(this,i.subarray(a.byteLength),e+a.byteLength)};Bh=new WeakSet;dp=function(i,e){let t=0,n=i.written.length-1,s=-1;for(;t<=n;){let a=Math.floor(t+(n-t+1)/2);i.written[a].start<=e.start?(t=a+1,s=a):n=a-1}for(i.written.splice(s+1,0,e),(s===-1||i.written[s].end<e.start)&&s++;s<i.written.length-1&&i.written[s].end>=i.written[s+1].start;)i.written[s].end=Math.max(i.written[s].end,i.written[s+1].end),i.written.splice(s+1,1)};zh=new WeakSet;up=function(i){let t={start:Math.floor(i/k(this,Vi))*k(this,Vi),data:new Uint8Array(k(this,Vi)),written:[],shouldFlush:!1};return k(this,Ln).push(t),k(this,Ln).sort((n,s)=>n.start-s.start),k(this,Ln).indexOf(t)};ir=new WeakSet;Ho=function(i=!1){for(let e=0;e<k(this,Ln).length;e++){let t=k(this,Ln)[e];if(!(!t.shouldFlush&&!i)){for(let n of t.written)k(this,nr).options.onData?.(t.data.subarray(n.start,n.end),t.start+n.start);k(this,Ln).splice(e--,1)}}};var Zg=class extends Gh{constructor(i){super(new cp({onData:(e,t)=>i.stream.write({type:"write",data:e,position:t}),chunked:!0,chunkSize:i.options?.chunkSize}))}},Ac=1e3,Qg=["avc","hevc","vp9","av1"],e1=["aac","opus"],t1=2082844800,n1=["strict","offset","cross-track-offset"],Ge,Xe,Vo,Pn,an,Qt,oa,ha,Hh,xs,Ss,sr,Rc,fp,Cc,pp,Vh,mp,Pc,gp,Wh,bp,Co,Dc,ri,Fi,qh,_p,ar,Wo,qo,Xh,va,Ir,Po,Lc,i1=class{constructor(i){if(nt(this,Rc),nt(this,Cc),nt(this,Vh),nt(this,Pc),nt(this,Wh),nt(this,Co),nt(this,ri),nt(this,qh),nt(this,ar),nt(this,qo),nt(this,va),nt(this,Po),nt(this,Ge,void 0),nt(this,Xe,void 0),nt(this,Vo,void 0),nt(this,Pn,void 0),nt(this,an,null),nt(this,Qt,null),nt(this,oa,Math.floor(Date.now()/1e3)+t1),nt(this,ha,[]),nt(this,Hh,1),nt(this,xs,[]),nt(this,Ss,[]),nt(this,sr,!1),ut(this,Rc,fp).call(this,i),i.video=tr(i.video),i.audio=tr(i.audio),i.fastStart=tr(i.fastStart),this.target=i.target,tn(this,Ge,{firstTimestampBehavior:"strict",...i}),i.target instanceof kh)tn(this,Xe,new Yg(i.target));else if(i.target instanceof cp)tn(this,Xe,new Gh(i.target));else if(i.target instanceof Kg)tn(this,Xe,new Zg(i.target));else throw new Error(`Invalid target: ${i.target}`);ut(this,Pc,gp).call(this),ut(this,Cc,pp).call(this)}addVideoChunk(i,e,t,n){if(!(i instanceof EncodedVideoChunk))throw new TypeError("addVideoChunk's first argument (sample) must be of type EncodedVideoChunk.");if(e&&typeof e!="object")throw new TypeError("addVideoChunk's second argument (meta), when provided, must be an object.");if(t!==void 0&&(!Number.isFinite(t)||t<0))throw new TypeError("addVideoChunk's third argument (timestamp), when provided, must be a non-negative real number.");if(n!==void 0&&!Number.isFinite(n))throw new TypeError("addVideoChunk's fourth argument (compositionTimeOffset), when provided, must be a real number.");let s=new Uint8Array(i.byteLength);i.copyTo(s),this.addVideoChunkRaw(s,i.type,t??i.timestamp,i.duration,e,n)}addVideoChunkRaw(i,e,t,n,s,a){if(!(i instanceof Uint8Array))throw new TypeError("addVideoChunkRaw's first argument (data) must be an instance of Uint8Array.");if(e!=="key"&&e!=="delta")throw new TypeError("addVideoChunkRaw's second argument (type) must be either 'key' or 'delta'.");if(!Number.isFinite(t)||t<0)throw new TypeError("addVideoChunkRaw's third argument (timestamp) must be a non-negative real number.");if(!Number.isFinite(n)||n<0)throw new TypeError("addVideoChunkRaw's fourth argument (duration) must be a non-negative real number.");if(s&&typeof s!="object")throw new TypeError("addVideoChunkRaw's fifth argument (meta), when provided, must be an object.");if(a!==void 0&&!Number.isFinite(a))throw new TypeError("addVideoChunkRaw's sixth argument (compositionTimeOffset), when provided, must be a real number.");if(ut(this,Po,Lc).call(this),!k(this,Ge).video)throw new Error("No video track declared.");if(typeof k(this,Ge).fastStart=="object"&&k(this,an).samples.length===k(this,Ge).fastStart.expectedVideoChunks)throw new Error(`Cannot add more video chunks than specified in 'fastStart' (${k(this,Ge).fastStart.expectedVideoChunks}).`);let r=ut(this,Co,Dc).call(this,k(this,an),i,e,t,n,s,a);if(k(this,Ge).fastStart==="fragmented"&&k(this,Qt)){for(;k(this,Ss).length>0&&k(this,Ss)[0].decodeTimestamp<=r.decodeTimestamp;){let o=k(this,Ss).shift();ut(this,ri,Fi).call(this,k(this,Qt),o)}r.decodeTimestamp<=k(this,Qt).lastDecodeTimestamp?ut(this,ri,Fi).call(this,k(this,an),r):k(this,xs).push(r)}else ut(this,ri,Fi).call(this,k(this,an),r)}addAudioChunk(i,e,t){if(!(i instanceof EncodedAudioChunk))throw new TypeError("addAudioChunk's first argument (sample) must be of type EncodedAudioChunk.");if(e&&typeof e!="object")throw new TypeError("addAudioChunk's second argument (meta), when provided, must be an object.");if(t!==void 0&&(!Number.isFinite(t)||t<0))throw new TypeError("addAudioChunk's third argument (timestamp), when provided, must be a non-negative real number.");let n=new Uint8Array(i.byteLength);i.copyTo(n),this.addAudioChunkRaw(n,i.type,t??i.timestamp,i.duration,e)}addAudioChunkRaw(i,e,t,n,s){if(!(i instanceof Uint8Array))throw new TypeError("addAudioChunkRaw's first argument (data) must be an instance of Uint8Array.");if(e!=="key"&&e!=="delta")throw new TypeError("addAudioChunkRaw's second argument (type) must be either 'key' or 'delta'.");if(!Number.isFinite(t)||t<0)throw new TypeError("addAudioChunkRaw's third argument (timestamp) must be a non-negative real number.");if(!Number.isFinite(n)||n<0)throw new TypeError("addAudioChunkRaw's fourth argument (duration) must be a non-negative real number.");if(s&&typeof s!="object")throw new TypeError("addAudioChunkRaw's fifth argument (meta), when provided, must be an object.");if(ut(this,Po,Lc).call(this),!k(this,Ge).audio)throw new Error("No audio track declared.");if(typeof k(this,Ge).fastStart=="object"&&k(this,Qt).samples.length===k(this,Ge).fastStart.expectedAudioChunks)throw new Error(`Cannot add more audio chunks than specified in 'fastStart' (${k(this,Ge).fastStart.expectedAudioChunks}).`);let a=ut(this,Co,Dc).call(this,k(this,Qt),i,e,t,n,s);if(k(this,Ge).fastStart==="fragmented"&&k(this,an)){for(;k(this,xs).length>0&&k(this,xs)[0].decodeTimestamp<=a.decodeTimestamp;){let r=k(this,xs).shift();ut(this,ri,Fi).call(this,k(this,an),r)}a.decodeTimestamp<=k(this,an).lastDecodeTimestamp?ut(this,ri,Fi).call(this,k(this,Qt),a):k(this,Ss).push(a)}else ut(this,ri,Fi).call(this,k(this,Qt),a)}finalize(){if(k(this,sr))throw new Error("Cannot finalize a muxer more than once.");if(k(this,Ge).fastStart==="fragmented"){for(let e of k(this,xs))ut(this,ri,Fi).call(this,k(this,an),e);for(let e of k(this,Ss))ut(this,ri,Fi).call(this,k(this,Qt),e);ut(this,qo,Xh).call(this,!1)}else k(this,an)&&ut(this,ar,Wo).call(this,k(this,an)),k(this,Qt)&&ut(this,ar,Wo).call(this,k(this,Qt));let i=[k(this,an),k(this,Qt)].filter(Boolean);if(k(this,Ge).fastStart==="in-memory"){let e;for(let n=0;n<2;n++){let s=Eo(i,k(this,oa)),a=k(this,Xe).measureBox(s);e=k(this,Xe).measureBox(k(this,Pn));let r=k(this,Xe).pos+a+e;for(let o of k(this,ha)){o.offset=r;for(let{data:l}of o.samples)r+=l.byteLength,e+=l.byteLength}if(r<2**32)break;e>=2**32&&(k(this,Pn).largeSize=!0)}let t=Eo(i,k(this,oa));k(this,Xe).writeBox(t),k(this,Pn).size=e,k(this,Xe).writeBox(k(this,Pn));for(let n of k(this,ha))for(let s of n.samples)k(this,Xe).write(s.data),s.data=null}else if(k(this,Ge).fastStart==="fragmented"){let e=k(this,Xe).pos,t=Gg(i);k(this,Xe).writeBox(t);let n=k(this,Xe).pos-e;k(this,Xe).seek(k(this,Xe).pos-4),k(this,Xe).writeU32(n)}else{let e=k(this,Xe).offsets.get(k(this,Pn)),t=k(this,Xe).pos-e;k(this,Pn).size=t,k(this,Pn).largeSize=t>=2**32,k(this,Xe).patchBox(k(this,Pn));let n=Eo(i,k(this,oa));if(typeof k(this,Ge).fastStart=="object"){k(this,Xe).seek(k(this,Vo)),k(this,Xe).writeBox(n);let s=e-k(this,Xe).pos;k(this,Xe).writeBox(tg(s))}else k(this,Xe).writeBox(n)}ut(this,va,Ir).call(this),k(this,Xe).finalize(),tn(this,sr,!0)}};Ge=new WeakMap;Xe=new WeakMap;Vo=new WeakMap;Pn=new WeakMap;an=new WeakMap;Qt=new WeakMap;oa=new WeakMap;ha=new WeakMap;Hh=new WeakMap;xs=new WeakMap;Ss=new WeakMap;sr=new WeakMap;Rc=new WeakSet;fp=function(i){if(typeof i!="object")throw new TypeError("The muxer requires an options object to be passed to its constructor.");if(!(i.target instanceof cl))throw new TypeError("The target must be provided and an instance of Target.");if(i.video){if(!Qg.includes(i.video.codec))throw new TypeError(`Unsupported video codec: ${i.video.codec}`);if(!Number.isInteger(i.video.width)||i.video.width<=0)throw new TypeError(`Invalid video width: ${i.video.width}. Must be a positive integer.`);if(!Number.isInteger(i.video.height)||i.video.height<=0)throw new TypeError(`Invalid video height: ${i.video.height}. Must be a positive integer.`);const e=i.video.rotation;if(typeof e=="number"&&![0,90,180,270].includes(e))throw new TypeError(`Invalid video rotation: ${e}. Has to be 0, 90, 180 or 270.`);if(Array.isArray(e)&&(e.length!==9||e.some(t=>typeof t!="number")))throw new TypeError(`Invalid video transformation matrix: ${e.join()}`);if(i.video.frameRate!==void 0&&(!Number.isInteger(i.video.frameRate)||i.video.frameRate<=0))throw new TypeError(`Invalid video frame rate: ${i.video.frameRate}. Must be a positive integer.`)}if(i.audio){if(!e1.includes(i.audio.codec))throw new TypeError(`Unsupported audio codec: ${i.audio.codec}`);if(!Number.isInteger(i.audio.numberOfChannels)||i.audio.numberOfChannels<=0)throw new TypeError(`Invalid number of audio channels: ${i.audio.numberOfChannels}. Must be a positive integer.`);if(!Number.isInteger(i.audio.sampleRate)||i.audio.sampleRate<=0)throw new TypeError(`Invalid audio sample rate: ${i.audio.sampleRate}. Must be a positive integer.`)}if(i.firstTimestampBehavior&&!n1.includes(i.firstTimestampBehavior))throw new TypeError(`Invalid first timestamp behavior: ${i.firstTimestampBehavior}`);if(typeof i.fastStart=="object"){if(i.video){if(i.fastStart.expectedVideoChunks===void 0)throw new TypeError("'fastStart' is an object but is missing property 'expectedVideoChunks'.");if(!Number.isInteger(i.fastStart.expectedVideoChunks)||i.fastStart.expectedVideoChunks<0)throw new TypeError("'expectedVideoChunks' must be a non-negative integer.")}if(i.audio){if(i.fastStart.expectedAudioChunks===void 0)throw new TypeError("'fastStart' is an object but is missing property 'expectedAudioChunks'.");if(!Number.isInteger(i.fastStart.expectedAudioChunks)||i.fastStart.expectedAudioChunks<0)throw new TypeError("'expectedAudioChunks' must be a non-negative integer.")}}else if(![!1,"in-memory","fragmented"].includes(i.fastStart))throw new TypeError("'fastStart' option must be false, 'in-memory', 'fragmented' or an object.");if(i.minFragmentDuration!==void 0&&(!Number.isFinite(i.minFragmentDuration)||i.minFragmentDuration<0))throw new TypeError("'minFragmentDuration' must be a non-negative number.")};Cc=new WeakSet;pp=function(){if(k(this,Xe).writeBox(eg({holdsAvc:k(this,Ge).video?.codec==="avc",fragmented:k(this,Ge).fastStart==="fragmented"})),tn(this,Vo,k(this,Xe).pos),k(this,Ge).fastStart==="in-memory")tn(this,Pn,wc(!1));else if(k(this,Ge).fastStart!=="fragmented"){if(typeof k(this,Ge).fastStart=="object"){let i=ut(this,Vh,mp).call(this);k(this,Xe).seek(k(this,Xe).pos+i)}tn(this,Pn,wc(!0)),k(this,Xe).writeBox(k(this,Pn))}ut(this,va,Ir).call(this)};Vh=new WeakSet;mp=function(){if(typeof k(this,Ge).fastStart!="object")return;let i=0,e=[k(this,Ge).fastStart.expectedVideoChunks,k(this,Ge).fastStart.expectedAudioChunks];for(let t of e)t&&(i+=8*Math.ceil(2/3*t),i+=4*t,i+=12*Math.ceil(2/3*t),i+=4*t,i+=8*t);return i+=4096,i};Pc=new WeakSet;gp=function(){if(k(this,Ge).video&&tn(this,an,{id:1,info:{type:"video",codec:k(this,Ge).video.codec,width:k(this,Ge).video.width,height:k(this,Ge).video.height,rotation:k(this,Ge).video.rotation??0,decoderConfig:null},timescale:k(this,Ge).video.frameRate??57600,samples:[],finalizedChunks:[],currentChunk:null,firstDecodeTimestamp:void 0,lastDecodeTimestamp:-1,timeToSampleTable:[],compositionTimeOffsetTable:[],lastTimescaleUnits:null,lastSample:null,compactlyCodedChunkTable:[]}),k(this,Ge).audio&&(tn(this,Qt,{id:k(this,Ge).video?2:1,info:{type:"audio",codec:k(this,Ge).audio.codec,numberOfChannels:k(this,Ge).audio.numberOfChannels,sampleRate:k(this,Ge).audio.sampleRate,decoderConfig:null},timescale:k(this,Ge).audio.sampleRate,samples:[],finalizedChunks:[],currentChunk:null,firstDecodeTimestamp:void 0,lastDecodeTimestamp:-1,timeToSampleTable:[],compositionTimeOffsetTable:[],lastTimescaleUnits:null,lastSample:null,compactlyCodedChunkTable:[]}),k(this,Ge).audio.codec==="aac")){let i=ut(this,Wh,bp).call(this,2,k(this,Ge).audio.sampleRate,k(this,Ge).audio.numberOfChannels);k(this,Qt).info.decoderConfig={codec:k(this,Ge).audio.codec,description:i,numberOfChannels:k(this,Ge).audio.numberOfChannels,sampleRate:k(this,Ge).audio.sampleRate}}};Wh=new WeakSet;bp=function(i,e,t){let s=[96e3,88200,64e3,48e3,44100,32e3,24e3,22050,16e3,12e3,11025,8e3,7350].indexOf(e),a=t,r="";r+=i.toString(2).padStart(5,"0"),r+=s.toString(2).padStart(4,"0"),s===15&&(r+=e.toString(2).padStart(24,"0")),r+=a.toString(2).padStart(4,"0");let o=Math.ceil(r.length/8)*8;r=r.padEnd(o,"0");let l=new Uint8Array(r.length/8);for(let c=0;c<r.length;c+=8)l[c/8]=parseInt(r.slice(c,c+8),2);return l};Co=new WeakSet;Dc=function(i,e,t,n,s,a,r){let o=n/1e6,l=(n-(r??0))/1e6,c=s/1e6,h=ut(this,qh,_p).call(this,o,l,i);return o=h.presentationTimestamp,l=h.decodeTimestamp,a?.decoderConfig&&(i.info.decoderConfig===null?i.info.decoderConfig=a.decoderConfig:Object.assign(i.info.decoderConfig,a.decoderConfig)),{presentationTimestamp:o,decodeTimestamp:l,duration:c,data:e,size:e.byteLength,type:t,timescaleUnitsToNextSample:bi(c,i.timescale)}};ri=new WeakSet;Fi=function(i,e){k(this,Ge).fastStart!=="fragmented"&&i.samples.push(e);const t=bi(e.presentationTimestamp-e.decodeTimestamp,i.timescale);if(i.lastTimescaleUnits!==null){let s=bi(e.decodeTimestamp,i.timescale,!1),a=Math.round(s-i.lastTimescaleUnits);if(i.lastTimescaleUnits+=a,i.lastSample.timescaleUnitsToNextSample=a,k(this,Ge).fastStart!=="fragmented"){let r=zo(i.timeToSampleTable);r.sampleCount===1?(r.sampleDelta=a,r.sampleCount++):r.sampleDelta===a?r.sampleCount++:(r.sampleCount--,i.timeToSampleTable.push({sampleCount:2,sampleDelta:a}));const o=zo(i.compositionTimeOffsetTable);o.sampleCompositionTimeOffset===t?o.sampleCount++:i.compositionTimeOffsetTable.push({sampleCount:1,sampleCompositionTimeOffset:t})}}else i.lastTimescaleUnits=0,k(this,Ge).fastStart!=="fragmented"&&(i.timeToSampleTable.push({sampleCount:1,sampleDelta:bi(e.duration,i.timescale)}),i.compositionTimeOffsetTable.push({sampleCount:1,sampleCompositionTimeOffset:t}));i.lastSample=e;let n=!1;if(!i.currentChunk)n=!0;else{let s=e.presentationTimestamp-i.currentChunk.startTimestamp;if(k(this,Ge).fastStart==="fragmented"){let a=k(this,an)??k(this,Qt);const r=k(this,Ge).minFragmentDuration??1;i===a&&e.type==="key"&&s>=r&&(n=!0,ut(this,qo,Xh).call(this))}else n=s>=.5}n&&(i.currentChunk&&ut(this,ar,Wo).call(this,i),i.currentChunk={startTimestamp:e.presentationTimestamp,samples:[]}),i.currentChunk.samples.push(e)};qh=new WeakSet;_p=function(i,e,t){const n=k(this,Ge).firstTimestampBehavior==="strict",s=t.lastDecodeTimestamp===-1;if(n&&s&&e!==0)throw new Error(`The first chunk for your media track must have a timestamp of 0 (received DTS=${e}).Non-zero first timestamps are often caused by directly piping frames or audio data from a MediaStreamTrack into the encoder. Their timestamps are typically relative to the age of thedocument, which is probably what you want.

If you want to offset all timestamps of a track such that the first one is zero, set firstTimestampBehavior: 'offset' in the options.
`);if(k(this,Ge).firstTimestampBehavior==="offset"||k(this,Ge).firstTimestampBehavior==="cross-track-offset"){t.firstDecodeTimestamp===void 0&&(t.firstDecodeTimestamp=e);let r;k(this,Ge).firstTimestampBehavior==="offset"?r=t.firstDecodeTimestamp:r=Math.min(k(this,an)?.firstDecodeTimestamp??1/0,k(this,Qt)?.firstDecodeTimestamp??1/0),e-=r,i-=r}if(e<t.lastDecodeTimestamp)throw new Error(`Timestamps must be monotonically increasing (DTS went from ${t.lastDecodeTimestamp*1e6} to ${e*1e6}).`);return t.lastDecodeTimestamp=e,{presentationTimestamp:i,decodeTimestamp:e}};ar=new WeakSet;Wo=function(i){if(k(this,Ge).fastStart==="fragmented")throw new Error("Can't finalize individual chunks if 'fastStart' is set to 'fragmented'.");if(i.currentChunk){if(i.finalizedChunks.push(i.currentChunk),k(this,ha).push(i.currentChunk),(i.compactlyCodedChunkTable.length===0||zo(i.compactlyCodedChunkTable).samplesPerChunk!==i.currentChunk.samples.length)&&i.compactlyCodedChunkTable.push({firstChunk:i.finalizedChunks.length,samplesPerChunk:i.currentChunk.samples.length}),k(this,Ge).fastStart==="in-memory"){i.currentChunk.offset=0;return}i.currentChunk.offset=k(this,Xe).pos;for(let e of i.currentChunk.samples)k(this,Xe).write(e.data),e.data=null;ut(this,va,Ir).call(this)}};qo=new WeakSet;Xh=function(i=!0){if(k(this,Ge).fastStart!=="fragmented")throw new Error("Can't finalize a fragment unless 'fastStart' is set to 'fragmented'.");let e=[k(this,an),k(this,Qt)].filter(o=>o&&o.currentChunk);if(e.length===0)return;let t=$0(this,Hh)._++;if(t===1){let o=Eo(e,k(this,oa),!0);k(this,Xe).writeBox(o)}let n=k(this,Xe).pos,s=Jd(t,e);k(this,Xe).writeBox(s);{let o=wc(!1),l=0;for(let h of e)for(let d of h.currentChunk.samples)l+=d.size;let c=k(this,Xe).measureBox(o)+l;c>=2**32&&(o.largeSize=!0,c=k(this,Xe).measureBox(o)+l),o.size=c,k(this,Xe).writeBox(o)}for(let o of e){o.currentChunk.offset=k(this,Xe).pos,o.currentChunk.moofOffset=n;for(let l of o.currentChunk.samples)k(this,Xe).write(l.data),l.data=null}let a=k(this,Xe).pos;k(this,Xe).seek(k(this,Xe).offsets.get(s));let r=Jd(t,e);k(this,Xe).writeBox(r),k(this,Xe).seek(a);for(let o of e)o.finalizedChunks.push(o.currentChunk),k(this,ha).push(o.currentChunk),o.currentChunk=null;i&&ut(this,va,Ir).call(this)};va=new WeakSet;Ir=function(){k(this,Xe)instanceof Gh&&k(this,Xe).flush()};Po=new WeakSet;Lc=function(){if(k(this,sr))throw new Error("Cannot add new video or audio chunks after the file has been finalized.")};const $d=(i,[e,t])=>({codec:i>Nn?"avc1.420028":"avc1.42001f",width:e,height:t,bitrate:i>Nn?6e6:4e6,framerate:i,avc:{format:"avc"}}),vp=(i=Nn,e=[Wt,qt])=>[{...$d(i,e),latencyMode:"quality",hardwareAcceleration:"prefer-hardware"},{...$d(i,e),latencyMode:"realtime"}];function xp(i,e,t=Nn,[n,s]=[Wt,qt]){return new i1({target:i,fastStart:"in-memory",firstTimestampBehavior:"cross-track-offset",video:{codec:"avc",width:n,height:s,frameRate:t},audio:e?{codec:"aac",numberOfChannels:1,sampleRate:pi}:void 0})}function Sp(i,e,t,n){if(!e.audioMeta)return;let s=!0,a=-1/0;for(const r of e.audio)r.timestamp<t||r.timestamp>=n||r.timestamp<=a||(i.addAudioChunk(r,s?e.audioMeta:void 0,r.timestamp-t),a=r.timestamp,s=!1)}const Mp=(i,e,t)=>!!i.audioMeta&&i.audio.some(n=>n.timestamp>=e&&n.timestamp<t),s1=i=>i.timestamp+(i.duration??0);function Zd(i,e=i.span){let t=0;i.video.forEach((l,c)=>{l.type==="key"&&l.timestamp<=e.start&&(t=c)});const n=i.video.slice(t).filter(l=>l.timestamp<e.end),s=n[0].timestamp,a=s1(n.at(-1)),r=new kh,o=xp(r,Mp(i,s,a),i.fps);return n.forEach((l,c)=>o.addVideoChunk(l,c?void 0:i.videoMeta,l.timestamp-s)),Sp(o,i,s,a),o.finalize(),new Blob([r.buffer],{type:"video/mp4"})}const a1=()=>new DOMException("The clip was replaced","AbortError");async function r1(i,e,t,n,s,a=vp(i.fps)[0]){let r=0,o=-1;if(i.video.forEach((I,O)=>{I.type==="key"&&I.timestamp<=e.start&&(r=O),I.timestamp<e.end&&(o=O)}),o<r)throw new Error("Nothing in this range");const l=i.fps??Nn,c=1e6/l,h=Math.max(1,Math.round((e.end-e.start)/c)),d=[a.width,a.height],u=document.createElement("canvas");[u.width,u.height]=d;const f=u.getContext("2d",{alpha:!1}),g=document.createElement("canvas");g.width=Wt,g.height=qt;const v=g.getContext("2d",{alpha:!1}),m=new kh,p=xp(m,Mp(i,e.start,e.end),l,d);let _,M=0,x=!1;const E=[],T=new VideoEncoder({output:(I,O)=>{_||p.addVideoChunk(I,O)},error:I=>{_??=I}});T.configure(a);const b=new VideoDecoder({output:I=>{_||s.aborted||I.timestamp>=e.end?I.close():E.push(I)},error:I=>{_??=I}}),S=()=>new Promise(I=>{const O=()=>{clearTimeout(P),b.removeEventListener("dequeue",O),T.removeEventListener("dequeue",O),I()},P=setTimeout(O,30);b.addEventListener("dequeue",O),T.addEventListener("dequeue",O)}),D=()=>{if(s.aborted)throw a1();if(_)throw _};async function R(){for(;T.encodeQueueSize>4;)D(),await S();M%4===3&&await new Promise(P=>setTimeout(P)),D();const I=Math.round(M*c);t(f,g,I/1e6);const O=new VideoFrame(u,{timestamp:I,duration:Math.round(c)});try{T.encode(O,{keyFrame:M%(2*l)===0})}finally{O.close()}n(++M/h)}async function C(I){for(;E.length;){const O=E.shift();try{if(x&&O.timestamp>e.start)for(;M<h&&e.start+M*c<O.timestamp;)await R();v.drawImage(O,0,0,Wt,qt),x=!0}finally{O.close()}}if(I&&x)for(;M<h;)await R()}try{b.configure(i.videoMeta.decoderConfig);for(let I=r;I<=o;I++){for(;b.decodeQueueSize>4;)D(),await S(),await C(!1);D(),b.decode(i.video[I]),await C(!1)}if(await b.flush(),await C(!0),await T.flush(),D(),!M)throw new Error("No pictures decoded");return Sp(p,i,e.start,e.end),p.finalize(),new Blob([m.buffer],{type:"video/mp4"})}finally{for(const I of E.splice(0))I.close();b.state!=="closed"&&b.close(),T.state!=="closed"&&T.close()}}const Qd="#LampHackathon",eu=i=>{const e=Math.max(0,Math.round(i/1e6));return Math.floor(e/60)+":"+String(e%60).padStart(2,"0")},tu=i=>i.normalize("NFKD").toLowerCase().replace(/[^a-z0-9]+/g,"-").replace(/^-|-$/g,"").slice(0,40);function o1(i=()=>{}){const e=document.querySelector("#record"),t=document.createElement("dialog");t.id="clip-panel",t.setAttribute("aria-labelledby","clip-title"),t.innerHTML=`<div class="clip-body">
    <header><h2 id="clip-title">Clip</h2><span class="clip-pick"></span>
      <div class="clip-format" role="group" aria-label="Shape">
        <button type="button" data-format="wide" aria-pressed="true" title="Landscape, for X and YouTube">16:9</button>
        <button type="button" data-format="tall" aria-pressed="false" title="Vertical, for phones, Reels and TikTok">9:16</button>
      </div></header>
    <div class="clip-screen"><video playsinline disablepictureinpicture></video><canvas aria-hidden="true"></canvas></div>
    <div class="clip-trim">
      <div class="clip-track">
        <div class="clip-selection"></div><i class="clip-head"></i>
        <button type="button" class="clip-handle" data-edge="start" role="slider" aria-label="Clip start"></button>
        <button type="button" class="clip-handle" data-edge="end" role="slider" aria-label="Clip end"></button>
      </div>
      <span class="clip-length"></span>
    </div>
    <footer><button type="button" class="clip-discard">Discard</button><p class="clip-note" role="status" aria-live="polite"></p>
      <button type="button" class="clip-save">Save</button><button type="button" class="clip-share" autofocus>Share…</button></footer></div>`,document.body.append(t);const n=document.createElement("div");n.id="clip-toast",n.hidden=!0,n.innerHTML='<span></span><button type="button" class="clip-toast-open">🎬 Clip this run?</button><button type="button" aria-label="Dismiss">×</button>',document.body.append(n);const s=(te,L=t)=>L.querySelector(te),a=s("video"),r=s(".clip-screen"),o=s(".clip-screen canvas"),l=o.getContext("2d");let c="wide";function h(te){c=te,r.dataset.format=te,[o.width,o.height]=jd[te];for(const L of t.querySelectorAll("button[data-format]"))L.setAttribute("aria-pressed",String(L.dataset.format===te))}h("wide");for(const te of t.querySelectorAll("button[data-format]"))te.onclick=()=>{h(te.dataset.format),p.textContent="",T&&ne(l,G(),T.span.start+a.currentTime*1e6,a),fe()};const d=s(".clip-track"),u=s(".clip-selection"),f=s(".clip-head"),g={start:s("[data-edge=start]"),end:s("[data-edge=end]")},v=s(".clip-length"),m=s(".clip-pick"),p=s(".clip-note"),_=s(".clip-save"),M=s(".clip-discard");let x=!1;const E=s(".clip-share");let T,b={start:0,end:0},S,D="",R="",C,I=!1,O=!1,P=0,z=0;function G(){const te=document.getElementById("lamp-name")?.textContent?.trim()||"Robot",L=document.body.dataset.skin||document.querySelector("#customize-body .finishes [aria-pressed=true]")?.textContent?.trim()||void 0,Ee=document.querySelector("#room span")?.textContent?.trim()||void 0;return S&&S.start<b.end&&(S.end??1/0)>b.start?{name:te,skin:L,room:Ee,title:S.title,met:S.met,total:S.total}:{name:te,skin:L,room:Ee}}const B=()=>(b.end-b.start)/1e6;function ne(te,L,Ee,ze,Ne=c){const se=Math.max(b.start,Math.min(Ee,b.end));te===l&&te.clearRect(0,0,o.width,o.height),z0(te,Ne,Ne==="wide"&&te===l?void 0:ze,L,(se-b.start)/1e6,B(),J0(T.cues,se))}const W=te=>T?(te-T.span.start)/(T.span.end-T.span.start):0;function j(){if(!T)return;const te=W(b.start)*100,L=W(b.end)*100;u.style.left=te+"%",u.style.width=L-te+"%",g.start.style.left=te+"%",g.end.style.left=L+"%";const Ee=T.span.end-T.span.start;for(const[ze,Ne]of Object.entries(g)){const se=ze==="start"?b.start:b.end;Ne.setAttribute("aria-valuemin","0"),Ne.setAttribute("aria-valuemax",String(Math.round(Ee/1e6))),Ne.setAttribute("aria-valuenow",String(Math.round((se-T.span.start)/1e6))),Ne.setAttribute("aria-valuetext",eu(se-T.span.start))}v.textContent=eu(b.end-b.start)}function ee(){T&&(a.currentTime=(b.start-T.span.start)/1e6)}function de(te,L){if(!T||!t.open)return;const Ee=T.span.start+L.mediaTime*1e6;!O&&(Ee>=b.end-2e4||Ee<b.start-25e4)&&ee(),ne(l,G(),Ee,a),f.style.left=W(Ee)*100+"%",a.requestVideoFrameCallback(de)}a.addEventListener("ended",()=>{ee(),a.play().catch(()=>{})});const Ae=()=>b.start+":"+b.end+":"+c+":"+JSON.stringify(G());function K(){const te=Ae();if(C?.key===te)return C.promise;C?.controller.abort();const L=T,Ee={...b},ze=G(),Ne=c,se=new AbortController,mt={key:te,controller:se,promise:Promise.resolve(new Blob),progress:0},Fe=Pe=>r1(L,Ee,(A,y,H)=>ne(A,ze,Ee.start+H*1e6,y,Ne),A=>{mt.progress=A,I&&C===mt&&(p.textContent="Preparing your clip… "+Math.round(A*100)+"%")},se.signal,Pe);return mt.promise=(async()=>{for(const Pe of vp(L.fps,jd[Ne])){if(se.signal.aborted)break;if(!(await VideoEncoder.isConfigSupported(Pe).catch(()=>{}))?.supported)continue;const A=performance.now();try{const y=await Fe(Pe);return console.debug("Clip rendered",{encoder:Pe.hardwareAcceleration??"any",ms:Math.round(performance.now()-A),seconds:(Ee.end-Ee.start)/1e6}),y}catch(y){if(se.signal.aborted)throw y;console.warn("Clip render failed with",Pe.hardwareAcceleration??"any","encoder",y)}}throw new Error("No encoder rendered the clip")})().catch(Pe=>{if(se.signal.aborted)throw Pe;return console.warn("Clip render failed, saving without the title card",Pe),Zd(L,Ee)}),mt.promise.then(Pe=>{mt.blob=Pe},()=>{}),C=mt,mt.promise}function fe(){clearTimeout(P),P=window.setTimeout(()=>{t.open&&!O&&K().catch(()=>{})},900)}function Se(){const te=G();return[tu(te.name)||"robot",te.title?tu(te.title):"clip",...c==="tall"?["vertical"]:[]].join("-")+".mp4"}function Re(){const te=G();return te.title?`${te.name} · ${te.title} ${ws(te)}, built with PhysicalAI ${Qd}`.replace(/ +,/,","):`${te.name}, built with PhysicalAI ${Qd}`}function le(te){R&&URL.revokeObjectURL(R);const L=R=URL.createObjectURL(te),Ee=document.createElement("a");Ee.href=L,Ee.download=te.name,Ee.click(),window.setTimeout(()=>{R===L&&(URL.revokeObjectURL(L),R="")},6e4)}async function Ue(){I=!C?.blob||C.key!==Ae(),_.disabled=E.disabled=!0,I&&(p.textContent="Preparing your clip…");try{const te=await K();return new File([te],Se(),{type:"video/mp4"})}catch(te){te?.name!=="AbortError"&&(p.textContent="Could not make the clip. Try again.");return}finally{_.disabled=E.disabled=!1}}const ft=()=>navigator.userActivation?.isActive??!I;_.onclick=async()=>{const te=await Ue();te&&(le(te),p.textContent=`Saved ${te.name} to your Downloads.`,ot())},E.onclick=async()=>{const te=await Ue();if(!te)return;const L=Re();if(navigator.canShare?.({files:[te]})){if(!ft()){p.textContent="Your clip is ready. Press Share… again.";return}try{await navigator.share({files:[te],text:L,title:G().title??G().name}),p.textContent="Shared.",ot();return}catch(Ne){if(Ne?.name==="AbortError"){p.textContent="";return}if(Ne?.name==="NotAllowedError"){p.textContent="Your clip is ready. Press Share… again.";return}}}le(te);const Ee=new URL("https://x.com/intent/post");Ee.searchParams.set("text",L),p.textContent=`Saved ${te.name}. Attach the video you just saved to your post. `;const ze=document.createElement("a");ze.href=Ee.href,ze.target="_blank",ze.rel="noopener noreferrer",ze.textContent="Open the post on X",p.append(ze),ft()&&window.open(Ee,"_blank","noopener,noreferrer"),ot()};function ke(te,L){T&&(b=Y0(T.span,b,te,L),j(),p.textContent="",fe())}for(const[te,L]of Object.entries(g))L.onpointerdown=Ee=>{L.setPointerCapture(Ee.pointerId),O=!0,a.pause()},L.onpointermove=Ee=>{if(!O||!T||!L.hasPointerCapture(Ee.pointerId))return;const ze=d.getBoundingClientRect(),Ne=Math.max(0,Math.min(1,(Ee.clientX-ze.left)/ze.width));ke(te,T.span.start+Ne*(T.span.end-T.span.start)),a.currentTime=((te==="start"?b.start:b.end-1e5)-T.span.start)/1e6},L.onpointerup=L.onpointercancel=()=>{O&&(O=!1,ee(),a.play().catch(()=>{}))},L.onkeydown=Ee=>{const ze=Ee.shiftKey?2e6:5e5,Ne=te==="start"?b.start:b.end,se={ArrowLeft:Ne-ze,ArrowDown:Ne-ze,ArrowRight:Ne+ze,ArrowUp:Ne+ze,Home:-1/0,End:1/0}[Ee.key];se!==void 0&&(Ee.preventDefault(),ke(te,se),ee())};function at(te,L,Ee){Ze(),C?.controller.abort(),C=void 0,T=te,b={...L},S=Ee,m.textContent=S?S.title+(ws(G())?" · "+ws(G()):""):"",p.textContent="",x=!1,M.textContent="Discard",D&&URL.revokeObjectURL(D),D=URL.createObjectURL(Zd(te)),a.src=D,t.open||(t.showModal(),i(!0)),j(),ee(),a.requestVideoFrameCallback(de),a.play().catch(()=>(a.muted=!0,a.play())).catch(()=>{}),fe()}t.addEventListener("close",()=>{i(!1),clearTimeout(P),C?.controller.abort(),C=void 0,a.pause(),a.removeAttribute("src"),a.load(),D&&URL.revokeObjectURL(D),D="",!x&&ie&&T===ie.snap&&Ke(),T=void 0,S=void 0,e.focus({preventScroll:!0}),Ye()});function ot(){x=!0,M.textContent="Done"}M.onclick=()=>t.close();let ie,we=!1,Me=0;function Ze(){clearTimeout(z),n.hidden=!0,we=!1}function Ke(){Ze(),clearTimeout(Me),ie=void 0,delete document.body.dataset.runClip,window.dispatchEvent(new CustomEvent("mirror:clip-ready",{detail:{ready:!1}}))}const wt=()=>[...document.querySelectorAll("#moments button")].some(te=>te.offsetParent!==null&&te.textContent?.includes("🎬"));function Ye(){if(!ie||!we||t.open||wt())return;const{met:te,total:L}=ie.run;s("span",n).textContent=L?te===L?`Nice, ${te} of ${L}.`:`${te} of ${L}.`:"",n.hidden=!1,clearTimeout(z),z=window.setTimeout(Ze,2e4)}function pt(){if(!ie)return!1;const{snap:te,run:L}=ie;return at(te,K0(te.span,L),L),!0}s(".clip-toast-open",n).onclick=pt,s("[aria-label=Dismiss]",n).onclick=Ze,window.addEventListener("mirror:clip",te=>{const L=te.detail??{},Ee=Number(L.since),ze=Number(L.until),Ne=ie?.run;!Ne||Ne.end===void 0||Number.isFinite(Ee)&&Ee>Ne.end/1e3+2e3||Number.isFinite(ze)&&ze<Ne.start/1e3-2e3||(te.preventDefault(),pt())});function lt(te,L){ie={snap:te,run:L},we=!0,clearTimeout(Me),Me=window.setTimeout(Ke,5*6e4),document.body.dataset.runClip="ready",window.dispatchEvent(new CustomEvent("mirror:clip-ready",{detail:{ready:!0,title:L.title}})),Ye()}return{show:at,offer:lt}}const l1=200,nu=320,El=16e3,Ic=60,yp=i=>{let e="";for(let t=0;t<i.length;t+=32768)e+=String.fromCharCode(...i.subarray(t,t+32768));return btoa(e)};async function c1(i,e){const t=i.reduce((c,h)=>c+h.length,0);if(!t)return"";const n=new OfflineAudioContext(1,Math.min(Ic*El,Math.ceil(t*El/e)),El),s=n.createBuffer(1,t,e);let a=0;for(const c of i)s.copyToChannel(new Float32Array(c),0,a),a+=c.length;const r=n.createBufferSource();r.buffer=s,r.connect(n.destination),r.start();const o=(await n.startRendering()).getChannelData(0),l=new DataView(new ArrayBuffer(o.length*2));return o.forEach((c,h)=>l.setInt16(h*2,Math.round(Math.max(-1,Math.min(1,c))*32767),!0)),yp(new Uint8Array(l.buffer))}const h1=URL.createObjectURL(new Blob([`
  registerProcessor('mirror-tap', class extends AudioWorkletProcessor {
    process(inputs) { const one = inputs[0][0]; if (one) this.port.postMessage(one.slice()); return true; }
  });`],{type:"text/javascript"}));function d1(i,e,t){const n=m=>[...i.services.values()].some(p=>p.name===m),s=m=>m instanceof Error?m.message:String(m),a={camera:0,mic:0,speaker:0};let r=()=>{};const o=()=>{a.camera+=1,r(),r=()=>{}},l=async()=>{const m=a.camera+=1;let p=null;try{p=await navigator.mediaDevices.getUserMedia({video:{width:640,height:480},audio:!1});const _=p;if(m!==a.camera){_.getTracks().forEach(D=>D.stop());return}r=()=>_.getTracks().forEach(D=>D.stop());const M=document.createElement("video");if(M.muted=!0,M.playsInline=!0,M.srcObject=p,await M.play(),m!==a.camera){p.getTracks().forEach(D=>D.stop());return}const x=document.createElement("canvas");x.width=nu,x.height=Math.round(nu*M.videoHeight/M.videoWidth)||240;const E=x.getContext("2d");let T=!1;const b=window.setInterval(()=>{E.drawImage(M,0,0,x.width,x.height),!(T||i.state.phase!=="open")&&(T=!0,x.toBlob(D=>{(D?.arrayBuffer()??Promise.resolve(null)).then(R=>{if(!R||m!==a.camera||i.state.phase!=="open")return;const C=Date.now();i.publish("camera/jpeg",{timestamp:{sec:Math.floor(C/1e3),nsec:C%1e3*1e6},frame_id:"webcam",data:yp(new Uint8Array(R)),format:"jpeg"})}).finally(()=>{T=!1})},"image/jpeg",.7))},l1),S=p;r=()=>{window.clearInterval(b),S.getTracks().forEach(D=>D.stop()),M.srcObject=null}}catch(_){if(p?.getTracks().forEach(M=>M.stop()),m!==a.camera)return;o(),t(`No camera: ${s(_)}`)}};let c=null;const h=()=>{a.speaker+=1,c&&(window.clearInterval(c.renew),c.unsubscribe(),c.stopLines(),c.context.close(),i.state.phase==="open"&&n("sim/speaker")&&i.call("sim/speaker",{on:!1}).catch(()=>{})),c=null},d=()=>{const m=a.speaker+=1,p=new AudioContext;p.resume().catch(()=>t("Allow sound in this tab to hear the simulator."));let _=null,M=Promise.resolve(),x=0,E=0;const T=R=>{if(E>=5)return;E+=1;const C=x;M=M.then(async()=>{if(C!==x||m!==a.speaker)return;const I=await i.call("sim/speech",{text:R},3e4);if(C!==x||m!==a.speaker)return;const O=Uint8Array.from(atob(I.pcm),B=>B.charCodeAt(0)),P=new DataView(O.buffer),z=p.createBuffer(1,Math.max(1,O.length>>1),I.rate),G=z.getChannelData(0);for(let B=0;B<O.length>>1;B+=1)G[B]=P.getInt16(B*2,!0)/32768;await new Promise(B=>{_=p.createBufferSource(),_.buffer=z,_.connect(p.destination),_.onended=()=>B(),_.start(),yl("speaker",G,I.rate)})}).catch(I=>{m===a.speaker&&t(`Could not speak: ${s(I)}`)}).finally(()=>{E-=1})},b=()=>{x+=1,yl("speaker",new Float32Array,0);try{_?.stop()}catch{}},S=i.subscribe("voice/said",R=>{const C=R;typeof C?.text=="string"&&C.text.trim()&&C.finished!==!1&&T(C.text)}),D=()=>{i.state.phase==="open"&&i.call("sim/speaker",{on:!0}).catch(()=>{})};D(),c={context:p,renew:window.setInterval(D,2e3),stopLines:b,unsubscribe:S}};let u,f;const g=()=>{a.mic+=1,u=void 0,f?.(),f=void 0,e.disabled=!0,e.hidden=!0};e.onclick=async()=>{if(!u||e.disabled)return;const m=a.mic;e.disabled=!0;try{const{parts:p,rate:_}=u(),M=await c1(p,_);if(m!==a.mic)return;if(!M){t("No sound came from the microphone.");return}const x=await i.call("sim/listen",{pcm:M},45e3);m===a.mic&&t(x.heard?"Heard: "+x.heard:"Heard no words.")}catch(p){m===a.mic&&t("Could not hear that: "+s(p))}finally{m===a.mic&&(e.disabled=!1)}};const v=async()=>{const m=a.mic+=1;let p=null,_=null;const M=()=>{p?.getTracks().forEach(x=>x.stop()),_&&_.state!=="closed"&&_.close()};try{if(p=await navigator.mediaDevices.getUserMedia({audio:!0,video:!1}),m!==a.mic){M();return}if(f=M,_=new AudioContext,await _.audioWorklet.addModule(h1),m!==a.mic||(await _.resume(),m!==a.mic))return;let x=[];const E=_.sampleRate;let T=0;const b=new AudioWorkletNode(_,"mirror-tap");b.port.onmessage=S=>{if(m===a.mic&&(yl("mic",S.data,E),x.push(S.data),T+=S.data.length,T>Ic*E)){const D=x.splice(0,Math.max(1,Math.floor(x.length/Ic)));for(const R of D)T-=R.length}},_.createMediaStreamSource(p).connect(b),b.connect(_.destination),f=()=>{b.port.onmessage=null,x=[],M()},u=()=>{const S=x;return x=[],T=0,{parts:S,rate:E}},e.hidden=!1,e.disabled=!1}catch(x){if(m!==a.mic)return;g(),t(`No microphone: ${s(x)}`)}};return{discardMic:g,startMic(){n("sim/listen")&&v()},setCamera(m){m?l():o()},setSpeaker(m){m?n("sim/speech")&&d():h()}}}function Al(i){try{return localStorage.getItem("mirror."+i)!=="closed"}catch{return!0}}const rn={camera:Al("camera"),mic:Al("mic"),speaker:Al("speaker")};let di;function wp(i){di&&(i==="mic"?rn.mic?di.startMic():di.discardMic():i==="camera"?di.setCamera(rn.camera):di.setSpeaker(rn.speaker))}function iu(i){if(di!==i){di?.discardMic(),di?.setCamera(!1),di?.setSpeaker(!1),di=i;for(const e of["camera","mic","speaker"])wp(e)}}function u1(i){for(const e of document.querySelectorAll("#devices [data-device]")){const t=e.dataset.device,n=e.getAttribute("aria-label"),s=()=>{e.setAttribute("aria-pressed",String(rn[t])),e.title=n+(rn[t]?" enabled":" muted")+" in Mirror"};e.onclick=()=>{rn[t]=!rn[t];try{localStorage.setItem("mirror."+t,rn[t]?"open":"closed")}catch{}wp(t),s(),i(t)},s()}}/**
 * @license
 * Copyright 2010-2026 Three.js Authors
 * SPDX-License-Identifier: MIT
 */const jh="187",da={ROTATE:0,DOLLY:1,PAN:2},la={ROTATE:0,PAN:1,DOLLY_PAN:2,DOLLY_ROTATE:3},f1=0,su=1,p1=2,rr=1,m1=2,Ja=3,as=0,yn=1,In=2,_n=0,or=1,mr=2,au=3,ru=4,Tp=5,ui=100,g1=101,b1=102,_1=103,v1=104,$a=200,x1=201,S1=202,M1=203,Ep=204,Ap=205,Nc=206,y1=207,Fc=208,w1=209,T1=210,E1=211,A1=212,R1=213,C1=214,Uc=0,Oc=1,kc=2,gr=3,Bc=4,zc=5,Gc=6,Hc=7,Rp=0,P1=1,D1=2,Wi=0,Cp=1,Pp=2,Dp=3,hl=4,Lp=5,Kh=6,Ip=7,ou="attached",L1="detached",Np=300,xa=301,br=302,Do=303,Rl=304,Si=1e3,Vn=1001,_r=1002,Ut=1003,Fp=1004,Za=1005,Nt=1006,Lo=1007,Qn=1008,Sn=1009,Up=1010,Op=1011,vr=1012,Yh=1013,Mi=1014,Mn=1015,Xt=1016,Jh=1017,$h=1018,Ds=1020,kp=35902,Bp=35899,zp=1021,Gp=1022,Wn=1023,rs=1026,Gi=1027,Zh=1028,Qh=1029,Ls=1030,ed=1031,td=1033,Io=33776,No=33777,Fo=33778,Uo=33779,Vc=35840,Wc=35841,qc=35842,Xc=35843,jc=36196,Kc=37492,Yc=37496,Jc=37488,$c=37489,Xo=37490,Zc=37491,Qc=37808,eh=37809,th=37810,nh=37811,ih=37812,sh=37813,ah=37814,rh=37815,oh=37816,lh=37817,ch=37818,hh=37819,dh=37820,uh=37821,fh=36492,ph=36494,mh=36495,gh=36283,bh=36284,jo=36285,_h=36286,xr=2300,Sr=2301,Cl=2302,lu=2303,cu=2400,hu=2401,du=2402,I1=2500,N1=0,Hp=1,vh=2,F1=3200,Ko=0,U1=1,ss="",zt="srgb",Tn="srgb-linear",Yo="linear",Mt="srgb",Pl=7680,O1=519,k1=512,B1=513,z1=514,Vp=515,G1=516,H1=517,Wp=518,qp=519,Xp=35044,uu="300 es",ei=2e3,Mr=2001;function V1(i){for(let e=i.length-1;e>=0;--e)if(i[e]>=65535)return!0;return!1}function W1(i){return ArrayBuffer.isView(i)&&!(i instanceof DataView)}function yr(i){return document.createElementNS("http://www.w3.org/1999/xhtml",i)}function q1(){const i=yr("canvas");return i.style.display="block",i}const fu={};function Jo(...i){const e="THREE."+i.shift();console.log(e,...i)}function jp(i){const e=i[0];if(typeof e=="string"&&e.startsWith("TSL:")){const t=i[1];t&&t.isStackTrace?i[0]+=" "+t.getLocation():i[1]='Stack trace not available. Enable "THREE.Node.captureStackTrace" to capture stack traces.'}return i}function Oe(...i){i=jp(i);const e="THREE."+i.shift();{const t=i[0];t&&t.isStackTrace?console.warn(t.getError(e)):console.warn(e,...i)}}function qe(...i){i=jp(i);const e="THREE."+i.shift();{const t=i[0];t&&t.isStackTrace?console.error(t.getError(e)):console.error(e,...i)}}function ua(...i){const e=i.join(" ");e in fu||(fu[e]=!0,Oe(...i))}function X1(i,e,t){return new Promise(function(n,s){function a(){switch(i.clientWaitSync(e,i.SYNC_FLUSH_COMMANDS_BIT,0)){case i.WAIT_FAILED:s();break;case i.TIMEOUT_EXPIRED:setTimeout(a,t);break;default:n()}}setTimeout(a,t)})}const j1={[Uc]:Uc,[kc]:Gc,[Bc]:Bc,[gr]:zc,[Oc]:Oc,[Gc]:kc,[Hc]:Hc,[zc]:gr};class cs{addEventListener(e,t){this._listeners===void 0&&(this._listeners={});const n=this._listeners;n[e]===void 0&&(n[e]=[]),n[e].indexOf(t)===-1&&n[e].push(t)}hasEventListener(e,t){const n=this._listeners;return n===void 0?!1:n[e]!==void 0&&n[e].indexOf(t)!==-1}removeEventListener(e,t){const n=this._listeners;if(n===void 0)return;const s=n[e];if(s!==void 0){const a=s.indexOf(t);a!==-1&&s.splice(a,1)}}dispatchEvent(e){const t=this._listeners;if(t===void 0)return;const n=t[e.type];if(n!==void 0){e.target=this;const s=n.slice(0);for(let a=0,r=s.length;a<r;a++)s[a].call(this,e);e.target=null}}}const hn=["00","01","02","03","04","05","06","07","08","09","0a","0b","0c","0d","0e","0f","10","11","12","13","14","15","16","17","18","19","1a","1b","1c","1d","1e","1f","20","21","22","23","24","25","26","27","28","29","2a","2b","2c","2d","2e","2f","30","31","32","33","34","35","36","37","38","39","3a","3b","3c","3d","3e","3f","40","41","42","43","44","45","46","47","48","49","4a","4b","4c","4d","4e","4f","50","51","52","53","54","55","56","57","58","59","5a","5b","5c","5d","5e","5f","60","61","62","63","64","65","66","67","68","69","6a","6b","6c","6d","6e","6f","70","71","72","73","74","75","76","77","78","79","7a","7b","7c","7d","7e","7f","80","81","82","83","84","85","86","87","88","89","8a","8b","8c","8d","8e","8f","90","91","92","93","94","95","96","97","98","99","9a","9b","9c","9d","9e","9f","a0","a1","a2","a3","a4","a5","a6","a7","a8","a9","aa","ab","ac","ad","ae","af","b0","b1","b2","b3","b4","b5","b6","b7","b8","b9","ba","bb","bc","bd","be","bf","c0","c1","c2","c3","c4","c5","c6","c7","c8","c9","ca","cb","cc","cd","ce","cf","d0","d1","d2","d3","d4","d5","d6","d7","d8","d9","da","db","dc","dd","de","df","e0","e1","e2","e3","e4","e5","e6","e7","e8","e9","ea","eb","ec","ed","ee","ef","f0","f1","f2","f3","f4","f5","f6","f7","f8","f9","fa","fb","fc","fd","fe","ff"];let pu=1234567;const lr=Math.PI/180,Sa=180/Math.PI;function yi(){const i=Math.random()*4294967295|0,e=Math.random()*4294967295|0,t=Math.random()*4294967295|0,n=Math.random()*4294967295|0;return(hn[i&255]+hn[i>>8&255]+hn[i>>16&255]+hn[i>>24&255]+"-"+hn[e&255]+hn[e>>8&255]+"-"+hn[e>>16&15|64]+hn[e>>24&255]+"-"+hn[t&63|128]+hn[t>>8&255]+"-"+hn[t>>16&255]+hn[t>>24&255]+hn[n&255]+hn[n>>8&255]+hn[n>>16&255]+hn[n>>24&255]).toLowerCase()}function it(i,e,t){return Math.max(e,Math.min(t,i))}function nd(i,e){return(i%e+e)%e}function K1(i,e,t,n,s){return n+(i-e)*(s-n)/(t-e)}function Y1(i,e,t){return i!==e?(t-i)/(e-i):0}function cr(i,e,t){return(1-t)*i+t*e}function J1(i,e,t,n){return cr(i,e,1-Math.exp(-t*n))}function $1(i,e=1){return e-Math.abs(nd(i,e*2)-e)}function Z1(i,e,t){return i<=e?0:i>=t?1:(i=(i-e)/(t-e),i*i*(3-2*i))}function Q1(i,e,t){return i<=e?0:i>=t?1:(i=(i-e)/(t-e),i*i*i*(i*(i*6-15)+10))}function eb(i,e){return i+Math.floor(Math.random()*(e-i+1))}function tb(i,e){return i+Math.random()*(e-i)}function nb(i){return i*(.5-Math.random())}function ib(i){i!==void 0&&(pu=i);let e=pu+=1831565813;return e=Math.imul(e^e>>>15,e|1),e^=e+Math.imul(e^e>>>7,e|61),((e^e>>>14)>>>0)/4294967296}function sb(i){return i*lr}function ab(i){return i*Sa}function rb(i){return i>0&&Number.isInteger(i)&&2**Math.round(Math.log2(i))===i}function ob(i){return Math.pow(2,Math.ceil(Math.log(i)/Math.LN2))}function Kp(i){return Math.pow(2,Math.floor(Math.log(i)/Math.LN2))}function lb(i,e,t,n,s){const a=Math.cos,r=Math.sin,o=a(t/2),l=r(t/2),c=a((e+n)/2),h=r((e+n)/2),d=a((e-n)/2),u=r((e-n)/2),f=a((n-e)/2),g=r((n-e)/2);switch(s){case"XYX":i.set(o*h,l*d,l*u,o*c);break;case"YZY":i.set(l*u,o*h,l*d,o*c);break;case"ZXZ":i.set(l*d,l*u,o*h,o*c);break;case"XZX":i.set(o*h,l*g,l*f,o*c);break;case"YXY":i.set(l*f,o*h,l*g,o*c);break;case"ZYZ":i.set(l*g,l*f,o*h,o*c);break;default:Oe("MathUtils: .setQuaternionFromProperEuler() encountered an unknown order: "+s)}}function dl(i){switch(i.constructor){case Uint32Array:return 4294967295;case Uint16Array:return 65535;case Uint8Array:case Uint8ClampedArray:return 255;case Int32Array:return 2147483647;case Int16Array:return 32767;case Int8Array:return 127;default:return}}function id(i,e){if(e.constructor===Float32Array)return i;const t=dl(e);if(t===void 0)throw new Error("THREE.MathUtils: Invalid component type.");return Math.max(i/t,-1)}function sd(i,e){if(e.constructor===Float32Array)return i;const t=dl(e);if(t===void 0)throw new Error("THREE.MathUtils: Invalid component type.");return Math.round(i*t)}const wr={DEG2RAD:lr,RAD2DEG:Sa,generateUUID:yi,clamp:it,euclideanModulo:nd,mapLinear:K1,inverseLerp:Y1,lerp:cr,damp:J1,pingpong:$1,smoothstep:Z1,smootherstep:Q1,randInt:eb,randFloat:tb,randFloatSpread:nb,seededRandom:ib,degToRad:sb,radToDeg:ab,isPowerOfTwo:rb,ceilPowerOfTwo:ob,floorPowerOfTwo:Kp,setQuaternionFromProperEuler:lb,normalize:sd,denormalize:id};class ye{static{this.prototype.isVector2=!0}constructor(e=0,t=0){this.x=e,this.y=t}get width(){return this.x}set width(e){this.x=e}get height(){return this.y}set height(e){this.y=e}set(e,t){return this.x=e,this.y=t,this}setScalar(e){return this.x=e,this.y=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;default:throw new Error("THREE.Vector2: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;default:throw new Error("THREE.Vector2: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y)}copy(e){return this.x=e.x,this.y=e.y,this}add(e){return this.x+=e.x,this.y+=e.y,this}addScalar(e){return this.x+=e,this.y+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this}subScalar(e){return this.x-=e,this.y-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this}multiply(e){return this.x*=e.x,this.y*=e.y,this}multiplyScalar(e){return this.x*=e,this.y*=e,this}divide(e){return this.x/=e.x,this.y/=e.y,this}divideScalar(e){return this.multiplyScalar(1/e)}applyMatrix3(e){const t=this.x,n=this.y,s=e.elements;return this.x=s[0]*t+s[3]*n+s[6],this.y=s[1]*t+s[4]*n+s[7],this}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this}clamp(e,t){return this.x=it(this.x,e.x,t.x),this.y=it(this.y,e.y,t.y),this}clampScalar(e,t){return this.x=it(this.x,e,t),this.y=it(this.y,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(it(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this}negate(){return this.x=-this.x,this.y=-this.y,this}dot(e){return this.x*e.x+this.y*e.y}cross(e){return this.x*e.y-this.y*e.x}lengthSq(){return this.x*this.x+this.y*this.y}length(){return Math.sqrt(this.x*this.x+this.y*this.y)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)}normalize(){return this.divideScalar(this.length()||1)}angle(){return Math.atan2(-this.y,-this.x)+Math.PI}angleTo(e){const t=Math.sqrt(this.lengthSq()*e.lengthSq());if(t===0)return Math.PI/2;const n=this.dot(e)/t;return Math.acos(it(n,-1,1))}distanceTo(e){return Math.sqrt(this.distanceToSquared(e))}distanceToSquared(e){const t=this.x-e.x,n=this.y-e.y;return t*t+n*n}manhattanDistanceTo(e){return Math.abs(this.x-e.x)+Math.abs(this.y-e.y)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this}equals(e){return e.x===this.x&&e.y===this.y}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this}rotateAround(e,t){const n=Math.cos(t),s=Math.sin(t),a=this.x-e.x,r=this.y-e.y;return this.x=a*n-r*s+e.x,this.y=a*s+r*n+e.y,this}random(){return this.x=Math.random(),this.y=Math.random(),this}*[Symbol.iterator](){yield this.x,yield this.y}}class Xn{constructor(e=0,t=0,n=0,s=1){this.isQuaternion=!0,this._x=e,this._y=t,this._z=n,this._w=s}static slerpFlat(e,t,n,s,a,r,o){let l=n[s+0],c=n[s+1],h=n[s+2],d=n[s+3],u=a[r+0],f=a[r+1],g=a[r+2],v=a[r+3];if(d!==v||l!==u||c!==f||h!==g){let m=l*u+c*f+h*g+d*v;m<0&&(u=-u,f=-f,g=-g,v=-v,m=-m);let p=1-o;if(m<.9995){const _=Math.acos(m),M=Math.sin(_);p=Math.sin(p*_)/M,o=Math.sin(o*_)/M,l=l*p+u*o,c=c*p+f*o,h=h*p+g*o,d=d*p+v*o}else{l=l*p+u*o,c=c*p+f*o,h=h*p+g*o,d=d*p+v*o;const _=1/Math.sqrt(l*l+c*c+h*h+d*d);l*=_,c*=_,h*=_,d*=_}}e[t]=l,e[t+1]=c,e[t+2]=h,e[t+3]=d}static multiplyQuaternionsFlat(e,t,n,s,a,r){const o=n[s],l=n[s+1],c=n[s+2],h=n[s+3],d=a[r],u=a[r+1],f=a[r+2],g=a[r+3];return e[t]=o*g+h*d+l*f-c*u,e[t+1]=l*g+h*u+c*d-o*f,e[t+2]=c*g+h*f+o*u-l*d,e[t+3]=h*g-o*d-l*u-c*f,e}get x(){return this._x}set x(e){this._x=e,this._onChangeCallback()}get y(){return this._y}set y(e){this._y=e,this._onChangeCallback()}get z(){return this._z}set z(e){this._z=e,this._onChangeCallback()}get w(){return this._w}set w(e){this._w=e,this._onChangeCallback()}set(e,t,n,s){return this._x=e,this._y=t,this._z=n,this._w=s,this._onChangeCallback(),this}clone(){return new this.constructor(this._x,this._y,this._z,this._w)}copy(e){return this._x=e.x,this._y=e.y,this._z=e.z,this._w=e.w,this._onChangeCallback(),this}setFromEuler(e,t=!0){const n=e._x,s=e._y,a=e._z,r=e._order,o=Math.cos,l=Math.sin,c=o(n/2),h=o(s/2),d=o(a/2),u=l(n/2),f=l(s/2),g=l(a/2);switch(r){case"XYZ":this._x=u*h*d+c*f*g,this._y=c*f*d-u*h*g,this._z=c*h*g+u*f*d,this._w=c*h*d-u*f*g;break;case"YXZ":this._x=u*h*d+c*f*g,this._y=c*f*d-u*h*g,this._z=c*h*g-u*f*d,this._w=c*h*d+u*f*g;break;case"ZXY":this._x=u*h*d-c*f*g,this._y=c*f*d+u*h*g,this._z=c*h*g+u*f*d,this._w=c*h*d-u*f*g;break;case"ZYX":this._x=u*h*d-c*f*g,this._y=c*f*d+u*h*g,this._z=c*h*g-u*f*d,this._w=c*h*d+u*f*g;break;case"YZX":this._x=u*h*d+c*f*g,this._y=c*f*d+u*h*g,this._z=c*h*g-u*f*d,this._w=c*h*d-u*f*g;break;case"XZY":this._x=u*h*d-c*f*g,this._y=c*f*d-u*h*g,this._z=c*h*g+u*f*d,this._w=c*h*d+u*f*g;break;default:Oe("Quaternion: .setFromEuler() encountered an unknown order: "+r)}return t===!0&&this._onChangeCallback(),this}setFromAxisAngle(e,t){const n=t/2,s=Math.sin(n);return this._x=e.x*s,this._y=e.y*s,this._z=e.z*s,this._w=Math.cos(n),this._onChangeCallback(),this}setFromRotationMatrix(e){const t=e.elements,n=t[0],s=t[4],a=t[8],r=t[1],o=t[5],l=t[9],c=t[2],h=t[6],d=t[10],u=n+o+d;if(u>0){const f=.5/Math.sqrt(u+1);this._w=.25/f,this._x=(h-l)*f,this._y=(a-c)*f,this._z=(r-s)*f}else if(n>o&&n>d){const f=2*Math.sqrt(1+n-o-d);this._w=(h-l)/f,this._x=.25*f,this._y=(s+r)/f,this._z=(a+c)/f}else if(o>d){const f=2*Math.sqrt(1+o-n-d);this._w=(a-c)/f,this._x=(s+r)/f,this._y=.25*f,this._z=(l+h)/f}else{const f=2*Math.sqrt(1+d-n-o);this._w=(r-s)/f,this._x=(a+c)/f,this._y=(l+h)/f,this._z=.25*f}return this._onChangeCallback(),this}setFromUnitVectors(e,t){let n=e.dot(t)+1;return n<1e-8?(n=0,Math.abs(e.x)>Math.abs(e.z)?(this._x=-e.y,this._y=e.x,this._z=0,this._w=n):(this._x=0,this._y=-e.z,this._z=e.y,this._w=n)):(this._x=e.y*t.z-e.z*t.y,this._y=e.z*t.x-e.x*t.z,this._z=e.x*t.y-e.y*t.x,this._w=n),this.normalize()}angleTo(e){return 2*Math.acos(Math.abs(it(this.dot(e),-1,1)))}rotateTowards(e,t){const n=this.angleTo(e);if(n===0)return this;const s=Math.min(1,t/n);return this.slerp(e,s),this}identity(){return this.set(0,0,0,1)}invert(){return this.conjugate()}conjugate(){return this._x*=-1,this._y*=-1,this._z*=-1,this._onChangeCallback(),this}dot(e){return this._x*e._x+this._y*e._y+this._z*e._z+this._w*e._w}lengthSq(){return this._x*this._x+this._y*this._y+this._z*this._z+this._w*this._w}length(){return Math.sqrt(this._x*this._x+this._y*this._y+this._z*this._z+this._w*this._w)}normalize(){let e=this.length();return e===0?(this._x=0,this._y=0,this._z=0,this._w=1):(e=1/e,this._x=this._x*e,this._y=this._y*e,this._z=this._z*e,this._w=this._w*e),this._onChangeCallback(),this}multiply(e){return this.multiplyQuaternions(this,e)}premultiply(e){return this.multiplyQuaternions(e,this)}multiplyQuaternions(e,t){const n=e._x,s=e._y,a=e._z,r=e._w,o=t._x,l=t._y,c=t._z,h=t._w;return this._x=n*h+r*o+s*c-a*l,this._y=s*h+r*l+a*o-n*c,this._z=a*h+r*c+n*l-s*o,this._w=r*h-n*o-s*l-a*c,this._onChangeCallback(),this}slerp(e,t){let n=e._x,s=e._y,a=e._z,r=e._w,o=this.dot(e);o<0&&(n=-n,s=-s,a=-a,r=-r,o=-o);let l=1-t;if(o<.9995){const c=Math.acos(o),h=Math.sin(c);l=Math.sin(l*c)/h,t=Math.sin(t*c)/h,this._x=this._x*l+n*t,this._y=this._y*l+s*t,this._z=this._z*l+a*t,this._w=this._w*l+r*t,this._onChangeCallback()}else this._x=this._x*l+n*t,this._y=this._y*l+s*t,this._z=this._z*l+a*t,this._w=this._w*l+r*t,this.normalize();return this}slerpQuaternions(e,t,n){return this.copy(e).slerp(t,n)}random(){const e=2*Math.PI*Math.random(),t=2*Math.PI*Math.random(),n=Math.random(),s=Math.sqrt(1-n),a=Math.sqrt(n);return this.set(s*Math.sin(e),s*Math.cos(e),a*Math.sin(t),a*Math.cos(t))}equals(e){return e._x===this._x&&e._y===this._y&&e._z===this._z&&e._w===this._w}fromArray(e,t=0){return this._x=e[t],this._y=e[t+1],this._z=e[t+2],this._w=e[t+3],this._onChangeCallback(),this}toArray(e=[],t=0){return e[t]=this._x,e[t+1]=this._y,e[t+2]=this._z,e[t+3]=this._w,e}fromBufferAttribute(e,t){return this._x=e.getX(t),this._y=e.getY(t),this._z=e.getZ(t),this._w=e.getW(t),this._onChangeCallback(),this}toJSON(){return this.toArray()}_onChange(e){return this._onChangeCallback=e,this}_onChangeCallback(){}*[Symbol.iterator](){yield this._x,yield this._y,yield this._z,yield this._w}}class F{static{this.prototype.isVector3=!0}constructor(e=0,t=0,n=0){this.x=e,this.y=t,this.z=n}set(e,t,n){return n===void 0&&(n=this.z),this.x=e,this.y=t,this.z=n,this}setScalar(e){return this.x=e,this.y=e,this.z=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setZ(e){return this.z=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;case 2:this.z=t;break;default:throw new Error("THREE.Vector3: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;case 2:return this.z;default:throw new Error("THREE.Vector3: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y,this.z)}copy(e){return this.x=e.x,this.y=e.y,this.z=e.z,this}add(e){return this.x+=e.x,this.y+=e.y,this.z+=e.z,this}addScalar(e){return this.x+=e,this.y+=e,this.z+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this.z=e.z+t.z,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this.z+=e.z*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this.z-=e.z,this}subScalar(e){return this.x-=e,this.y-=e,this.z-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this.z=e.z-t.z,this}multiply(e){return this.x*=e.x,this.y*=e.y,this.z*=e.z,this}multiplyScalar(e){return this.x*=e,this.y*=e,this.z*=e,this}multiplyVectors(e,t){return this.x=e.x*t.x,this.y=e.y*t.y,this.z=e.z*t.z,this}applyEuler(e){return this.applyQuaternion(mu.setFromEuler(e))}applyAxisAngle(e,t){return this.applyQuaternion(mu.setFromAxisAngle(e,t))}applyMatrix3(e){const t=this.x,n=this.y,s=this.z,a=e.elements;return this.x=a[0]*t+a[3]*n+a[6]*s,this.y=a[1]*t+a[4]*n+a[7]*s,this.z=a[2]*t+a[5]*n+a[8]*s,this}applyNormalMatrix(e){return this.applyMatrix3(e).normalize()}applyMatrix4(e){const t=this.x,n=this.y,s=this.z,a=e.elements,r=1/(a[3]*t+a[7]*n+a[11]*s+a[15]);return this.x=(a[0]*t+a[4]*n+a[8]*s+a[12])*r,this.y=(a[1]*t+a[5]*n+a[9]*s+a[13])*r,this.z=(a[2]*t+a[6]*n+a[10]*s+a[14])*r,this}applyQuaternion(e){const t=this.x,n=this.y,s=this.z,a=e.x,r=e.y,o=e.z,l=e.w,c=2*(r*s-o*n),h=2*(o*t-a*s),d=2*(a*n-r*t);return this.x=t+l*c+r*d-o*h,this.y=n+l*h+o*c-a*d,this.z=s+l*d+a*h-r*c,this}project(e){return this.applyMatrix4(e.matrixWorldInverse).applyMatrix4(e.projectionMatrix)}unproject(e){return this.applyMatrix4(e.projectionMatrixInverse).applyMatrix4(e.matrixWorld)}transformDirection(e){const t=this.x,n=this.y,s=this.z,a=e.elements;return this.x=a[0]*t+a[4]*n+a[8]*s,this.y=a[1]*t+a[5]*n+a[9]*s,this.z=a[2]*t+a[6]*n+a[10]*s,this.normalize()}divide(e){return this.x/=e.x,this.y/=e.y,this.z/=e.z,this}divideScalar(e){return this.multiplyScalar(1/e)}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this.z=Math.min(this.z,e.z),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this.z=Math.max(this.z,e.z),this}clamp(e,t){return this.x=it(this.x,e.x,t.x),this.y=it(this.y,e.y,t.y),this.z=it(this.z,e.z,t.z),this}clampScalar(e,t){return this.x=it(this.x,e,t),this.y=it(this.y,e,t),this.z=it(this.z,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(it(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this.z=Math.floor(this.z),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this.z=Math.ceil(this.z),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this.z=Math.round(this.z),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this.z=Math.trunc(this.z),this}negate(){return this.x=-this.x,this.y=-this.y,this.z=-this.z,this}dot(e){return this.x*e.x+this.y*e.y+this.z*e.z}lengthSq(){return this.x*this.x+this.y*this.y+this.z*this.z}length(){return Math.sqrt(this.x*this.x+this.y*this.y+this.z*this.z)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)+Math.abs(this.z)}normalize(){return this.divideScalar(this.length()||1)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this.z+=(e.z-this.z)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this.z=e.z+(t.z-e.z)*n,this}cross(e){return this.crossVectors(this,e)}crossVectors(e,t){const n=e.x,s=e.y,a=e.z,r=t.x,o=t.y,l=t.z;return this.x=s*l-a*o,this.y=a*r-n*l,this.z=n*o-s*r,this}projectOnVector(e){const t=e.lengthSq();if(t===0)return this.set(0,0,0);const n=e.dot(this)/t;return this.copy(e).multiplyScalar(n)}projectOnPlane(e){return Dl.copy(this).projectOnVector(e),this.sub(Dl)}reflect(e){return this.sub(Dl.copy(e).multiplyScalar(2*this.dot(e)))}angleTo(e){const t=Math.sqrt(this.lengthSq()*e.lengthSq());if(t===0)return Math.PI/2;const n=this.dot(e)/t;return Math.acos(it(n,-1,1))}distanceTo(e){return Math.sqrt(this.distanceToSquared(e))}distanceToSquared(e){const t=this.x-e.x,n=this.y-e.y,s=this.z-e.z;return t*t+n*n+s*s}manhattanDistanceTo(e){return Math.abs(this.x-e.x)+Math.abs(this.y-e.y)+Math.abs(this.z-e.z)}setFromSpherical(e){return this.setFromSphericalCoords(e.radius,e.phi,e.theta)}setFromSphericalCoords(e,t,n){const s=Math.sin(t)*e;return this.x=s*Math.sin(n),this.y=Math.cos(t)*e,this.z=s*Math.cos(n),this}setFromCylindrical(e){return this.setFromCylindricalCoords(e.radius,e.theta,e.y)}setFromCylindricalCoords(e,t,n){return this.x=e*Math.sin(t),this.y=n,this.z=e*Math.cos(t),this}setFromMatrixPosition(e){const t=e.elements;return this.x=t[12],this.y=t[13],this.z=t[14],this}setFromMatrixScale(e){const t=this.setFromMatrixColumn(e,0).length(),n=this.setFromMatrixColumn(e,1).length(),s=this.setFromMatrixColumn(e,2).length();return this.x=t,this.y=n,this.z=s,this}setFromMatrixColumn(e,t){return this.fromArray(e.elements,t*4)}setFromMatrix3Column(e,t){return this.fromArray(e.elements,t*3)}setFromEuler(e){return this.x=e._x,this.y=e._y,this.z=e._z,this}setFromColor(e){return this.x=e.r,this.y=e.g,this.z=e.b,this}equals(e){return e.x===this.x&&e.y===this.y&&e.z===this.z}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this.z=e[t+2],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e[t+2]=this.z,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this.z=e.getZ(t),this}random(){return this.x=Math.random(),this.y=Math.random(),this.z=Math.random(),this}randomDirection(){const e=Math.random()*Math.PI*2,t=Math.random()*2-1,n=Math.sqrt(1-t*t);return this.x=n*Math.cos(e),this.y=t,this.z=n*Math.sin(e),this}*[Symbol.iterator](){yield this.x,yield this.y,yield this.z}}const Dl=new F,mu=new Xn;class $e{static{this.prototype.isMatrix3=!0}constructor(e,t,n,s,a,r,o,l,c){this.elements=[1,0,0,0,1,0,0,0,1],e!==void 0&&this.set(e,t,n,s,a,r,o,l,c)}set(e,t,n,s,a,r,o,l,c){const h=this.elements;return h[0]=e,h[1]=s,h[2]=o,h[3]=t,h[4]=a,h[5]=l,h[6]=n,h[7]=r,h[8]=c,this}identity(){return this.set(1,0,0,0,1,0,0,0,1),this}copy(e){const t=this.elements,n=e.elements;return t[0]=n[0],t[1]=n[1],t[2]=n[2],t[3]=n[3],t[4]=n[4],t[5]=n[5],t[6]=n[6],t[7]=n[7],t[8]=n[8],this}extractBasis(e,t,n){return e.setFromMatrix3Column(this,0),t.setFromMatrix3Column(this,1),n.setFromMatrix3Column(this,2),this}setFromMatrix4(e){const t=e.elements;return this.set(t[0],t[4],t[8],t[1],t[5],t[9],t[2],t[6],t[10]),this}multiply(e){return this.multiplyMatrices(this,e)}premultiply(e){return this.multiplyMatrices(e,this)}multiplyMatrices(e,t){const n=e.elements,s=t.elements,a=this.elements,r=n[0],o=n[3],l=n[6],c=n[1],h=n[4],d=n[7],u=n[2],f=n[5],g=n[8],v=s[0],m=s[3],p=s[6],_=s[1],M=s[4],x=s[7],E=s[2],T=s[5],b=s[8];return a[0]=r*v+o*_+l*E,a[3]=r*m+o*M+l*T,a[6]=r*p+o*x+l*b,a[1]=c*v+h*_+d*E,a[4]=c*m+h*M+d*T,a[7]=c*p+h*x+d*b,a[2]=u*v+f*_+g*E,a[5]=u*m+f*M+g*T,a[8]=u*p+f*x+g*b,this}multiplyScalar(e){const t=this.elements;return t[0]*=e,t[3]*=e,t[6]*=e,t[1]*=e,t[4]*=e,t[7]*=e,t[2]*=e,t[5]*=e,t[8]*=e,this}determinant(){const e=this.elements,t=e[0],n=e[1],s=e[2],a=e[3],r=e[4],o=e[5],l=e[6],c=e[7],h=e[8];return t*r*h-t*o*c-n*a*h+n*o*l+s*a*c-s*r*l}invert(){const e=this.elements,t=e[0],n=e[1],s=e[2],a=e[3],r=e[4],o=e[5],l=e[6],c=e[7],h=e[8],d=h*r-o*c,u=o*l-h*a,f=c*a-r*l,g=t*d+n*u+s*f;if(g===0)return this.set(0,0,0,0,0,0,0,0,0);const v=1/g;return e[0]=d*v,e[1]=(s*c-h*n)*v,e[2]=(o*n-s*r)*v,e[3]=u*v,e[4]=(h*t-s*l)*v,e[5]=(s*a-o*t)*v,e[6]=f*v,e[7]=(n*l-c*t)*v,e[8]=(r*t-n*a)*v,this}transpose(){let e;const t=this.elements;return e=t[1],t[1]=t[3],t[3]=e,e=t[2],t[2]=t[6],t[6]=e,e=t[5],t[5]=t[7],t[7]=e,this}getNormalMatrix(e){return this.setFromMatrix4(e).invert().transpose()}transposeIntoArray(e){const t=this.elements;return e[0]=t[0],e[1]=t[3],e[2]=t[6],e[3]=t[1],e[4]=t[4],e[5]=t[7],e[6]=t[2],e[7]=t[5],e[8]=t[8],this}setUvTransform(e,t,n,s,a,r,o){const l=Math.cos(a),c=Math.sin(a);return this.set(n*l,n*c,-n*(l*r+c*o)+r+e,-s*c,s*l,-s*(-c*r+l*o)+o+t,0,0,1),this}scale(e,t){return ua("Matrix3: .scale() is deprecated. Use .makeScale() instead."),this.premultiply(Ll.makeScale(e,t)),this}rotate(e){return ua("Matrix3: .rotate() is deprecated. Use .makeRotation() instead."),this.premultiply(Ll.makeRotation(-e)),this}translate(e,t){return ua("Matrix3: .translate() is deprecated. Use .makeTranslation() instead."),this.premultiply(Ll.makeTranslation(e,t)),this}makeTranslation(e,t){return e.isVector2?this.set(1,0,e.x,0,1,e.y,0,0,1):this.set(1,0,e,0,1,t,0,0,1),this}makeRotation(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,-n,0,n,t,0,0,0,1),this}makeScale(e,t){return this.set(e,0,0,0,t,0,0,0,1),this}equals(e){const t=this.elements,n=e.elements;for(let s=0;s<9;s++)if(t[s]!==n[s])return!1;return!0}fromArray(e,t=0){for(let n=0;n<9;n++)this.elements[n]=e[n+t];return this}toArray(e=[],t=0){const n=this.elements;return e[t]=n[0],e[t+1]=n[1],e[t+2]=n[2],e[t+3]=n[3],e[t+4]=n[4],e[t+5]=n[5],e[t+6]=n[6],e[t+7]=n[7],e[t+8]=n[8],e}clone(){return new this.constructor().fromArray(this.elements)}}const Ll=new $e,gu=new $e().set(.4123908,.3575843,.1804808,.212639,.7151687,.0721923,.0193308,.1191948,.9505322),bu=new $e().set(3.2409699,-1.5373832,-.4986108,-.9692436,1.8759675,.0415551,.0556301,-.203977,1.0569715);function cb(){const i={enabled:!0,workingColorSpace:Tn,spaces:{},convert:function(s,a,r){return this.enabled===!1||a===r||!a||!r||(this.spaces[a].transfer===Mt&&(s.r=qi(s.r),s.g=qi(s.g),s.b=qi(s.b)),this.spaces[a].primaries!==this.spaces[r].primaries&&(s.applyMatrix3(this.spaces[a].toXYZ),s.applyMatrix3(this.spaces[r].fromXYZ)),this.spaces[r].transfer===Mt&&(s.r=fa(s.r),s.g=fa(s.g),s.b=fa(s.b))),s},workingToColorSpace:function(s,a){return this.convert(s,this.workingColorSpace,a)},colorSpaceToWorking:function(s,a){return this.convert(s,a,this.workingColorSpace)},getPrimaries:function(s){return this.spaces[s].primaries},getTransfer:function(s){return s===ss?Yo:this.spaces[s].transfer},getToneMappingMode:function(s){return this.spaces[s].outputColorSpaceConfig.toneMappingMode||"standard"},getLuminanceCoefficients:function(s,a=this.workingColorSpace){return s.fromArray(this.spaces[a].luminanceCoefficients)},define:function(s){Object.assign(this.spaces,s)},_getMatrix:function(s,a,r){return s.copy(this.spaces[r].fromXYZ).multiply(this.spaces[a].toXYZ)},_getDrawingBufferColorSpace:function(s){return this.spaces[s].outputColorSpaceConfig.drawingBufferColorSpace},_getUnpackColorSpace:function(s=this.workingColorSpace){return this.spaces[s].workingColorSpaceConfig.unpackColorSpace}},e=[.64,.33,.3,.6,.15,.06],t=[.2126,.7152,.0722],n=[.3127,.329];return i.define({[Tn]:{primaries:e,whitePoint:n,transfer:Yo,toXYZ:gu,fromXYZ:bu,luminanceCoefficients:t,workingColorSpaceConfig:{unpackColorSpace:zt},outputColorSpaceConfig:{drawingBufferColorSpace:zt}},[zt]:{primaries:e,whitePoint:n,transfer:Mt,toXYZ:gu,fromXYZ:bu,luminanceCoefficients:t,outputColorSpaceConfig:{drawingBufferColorSpace:zt}}}),i}const ct=cb();function qi(i){return i<.04045?i*.0773993808:Math.pow(i*.9478672986+.0521327014,2.4)}function fa(i){return i<.0031308?i*12.92:1.055*Math.pow(i,.41666)-.055}let Us;class hb{static getDataURL(e,t="image/png"){if(/^data:/i.test(e.src)||typeof HTMLCanvasElement>"u")return e.src;let n;if(e instanceof HTMLCanvasElement)n=e;else{Us===void 0&&(Us=yr("canvas")),Us.width=e.width,Us.height=e.height;const s=Us.getContext("2d");e instanceof ImageData?s.putImageData(e,0,0):s.drawImage(e,0,0,e.width,e.height),n=Us}return n.toDataURL(t)}static sRGBToLinear(e){if(typeof HTMLImageElement<"u"&&e instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&e instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&e instanceof ImageBitmap){const t=yr("canvas");t.width=e.width,t.height=e.height;const n=t.getContext("2d");n.drawImage(e,0,0,e.width,e.height);const s=n.getImageData(0,0,e.width,e.height),a=s.data;for(let r=0;r<a.length;r++)a[r]=qi(a[r]/255)*255;return n.putImageData(s,0,0),t}else if(e.data){const t=e.data.slice(0);for(let n=0;n<t.length;n++)t instanceof Uint8Array||t instanceof Uint8ClampedArray?t[n]=Math.floor(qi(t[n]/255)*255):t[n]=qi(t[n]);return{data:t,width:e.width,height:e.height}}else return Oe("ImageUtils.sRGBToLinear(): Unsupported image type. No color space conversion applied."),e}}let db=0;class ad{constructor(e=null){this.isTextureSource=!0,Object.defineProperty(this,"id",{value:db++}),this.uuid=yi(),this.data=e,this.dataReady=!0,this.version=0}getSize(e){const t=this.data;return typeof HTMLVideoElement<"u"&&t instanceof HTMLVideoElement?e.set(t.videoWidth,t.videoHeight,0):typeof VideoFrame<"u"&&t instanceof VideoFrame?e.set(t.displayWidth,t.displayHeight,0):t!==null?e.set(t.width||0,t.height||0,t.depth||0):e.set(0,0,0),e}set needsUpdate(e){e===!0&&this.version++}toJSON(e){const t=e===void 0||typeof e=="string";if(!t&&e.images[this.uuid]!==void 0)return e.images[this.uuid];const n={uuid:this.uuid,url:""},s=this.data;if(s!==null){let a;if(Array.isArray(s)){a=[];for(let r=0,o=s.length;r<o;r++)s[r].isDataTexture?a.push(Il(s[r].image)):a.push(Il(s[r]))}else a=Il(s);n.url=a}return t||(e.images[this.uuid]=n),n}}function Il(i){return typeof HTMLImageElement<"u"&&i instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&i instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&i instanceof ImageBitmap?hb.getDataURL(i):i.data?{data:Array.from(i.data),width:i.width,height:i.height,type:i.data.constructor.name}:(Oe("Texture: Unable to serialize Texture."),{})}let ub=0;const Nl=new F;class jt extends cs{constructor(e=jt.DEFAULT_IMAGE,t=jt.DEFAULT_MAPPING,n=Vn,s=Vn,a=Nt,r=Qn,o=Wn,l=Sn,c=jt.DEFAULT_ANISOTROPY,h=ss){super(),this.isTexture=!0,Object.defineProperty(this,"id",{value:ub++}),this.uuid=yi(),this.name="",this.source=new ad(e),this.mipmaps=[],this.mapping=t,this.channel=0,this.wrapS=n,this.wrapT=s,this.magFilter=a,this.minFilter=r,this.anisotropy=c,this.format=o,this.internalFormat=null,this.type=l,this.offset=new ye(0,0),this.repeat=new ye(1,1),this.center=new ye(0,0),this.rotation=0,this.matrixAutoUpdate=!0,this.matrix=new $e,this.generateMipmaps=!0,this.mipmapsAutoUpdate=!0,this.premultiplyAlpha=!1,this.flipY=!0,this.unpackAlignment=4,this.colorSpace=h,this.userData={},this.updateRanges=[],this.version=0,this.onUpdate=null,this.renderTarget=null,this.isRenderTargetTexture=!1,this.isArrayTexture=!!(e&&e.depth&&e.depth>1),this.pmremVersion=0,this.isPMREMTexture=!1,this.normalized=!1}get width(){return this.source.getSize(Nl).x}get height(){return this.source.getSize(Nl).y}get depth(){return this.source.getSize(Nl).z}get image(){return this.source.data}set image(e){this.source.data=e}updateMatrix(){this.matrix.setUvTransform(this.offset.x,this.offset.y,this.repeat.x,this.repeat.y,this.rotation,this.center.x,this.center.y)}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}clone(){return new this.constructor().copy(this)}copy(e){return this.name=e.name,this.source=e.source,this.mipmaps=e.mipmaps.slice(0),this.mapping=e.mapping,this.channel=e.channel,this.wrapS=e.wrapS,this.wrapT=e.wrapT,this.magFilter=e.magFilter,this.minFilter=e.minFilter,this.anisotropy=e.anisotropy,this.format=e.format,this.internalFormat=e.internalFormat,this.type=e.type,this.normalized=e.normalized,this.offset.copy(e.offset),this.repeat.copy(e.repeat),this.center.copy(e.center),this.rotation=e.rotation,this.matrixAutoUpdate=e.matrixAutoUpdate,this.matrix.copy(e.matrix),this.generateMipmaps=e.generateMipmaps,this.mipmapsAutoUpdate=e.mipmapsAutoUpdate,this.premultiplyAlpha=e.premultiplyAlpha,this.flipY=e.flipY,this.unpackAlignment=e.unpackAlignment,this.colorSpace=e.colorSpace,this.renderTarget=e.renderTarget,this.isRenderTargetTexture=e.isRenderTargetTexture,this.isPMREMTexture=e.isPMREMTexture,this.isArrayTexture=e.isArrayTexture,this.userData=JSON.parse(JSON.stringify(e.userData)),this.needsUpdate=!0,this}setValues(e){for(const t in e){const n=e[t];if(n===void 0){Oe(`Texture.setValues(): parameter '${t}' has value of undefined.`);continue}const s=this[t];if(s===void 0){Oe(`Texture.setValues(): property '${t}' does not exist.`);continue}s&&n&&s.isVector2&&n.isVector2||s&&n&&s.isVector3&&n.isVector3||s&&n&&s.isMatrix3&&n.isMatrix3?s.copy(n):this[t]=n}}toJSON(e){const t=e===void 0||typeof e=="string";if(!t&&e.textures[this.uuid]!==void 0)return e.textures[this.uuid];const n={metadata:{version:4.7,type:"Texture",generator:"Texture.toJSON"},uuid:this.uuid,name:this.name,image:this.source.toJSON(e).uuid,mapping:this.mapping,channel:this.channel,repeat:[this.repeat.x,this.repeat.y],offset:[this.offset.x,this.offset.y],center:[this.center.x,this.center.y],rotation:this.rotation,wrap:[this.wrapS,this.wrapT],format:this.format,internalFormat:this.internalFormat,type:this.type,normalized:this.normalized,colorSpace:this.colorSpace,minFilter:this.minFilter,magFilter:this.magFilter,anisotropy:this.anisotropy,flipY:this.flipY,generateMipmaps:this.generateMipmaps,mipmapsAutoUpdate:this.mipmapsAutoUpdate,premultiplyAlpha:this.premultiplyAlpha,unpackAlignment:this.unpackAlignment};return Object.keys(this.userData).length>0&&(n.userData=this.userData),t||(e.textures[this.uuid]=n),n}dispose(){this.dispatchEvent({type:"dispose"})}transformUv(e){if(this.mapping!==Np)return e;if(e.applyMatrix3(this.matrix),e.x<0||e.x>1)switch(this.wrapS){case Si:e.x=e.x-Math.floor(e.x);break;case Vn:e.x=e.x<0?0:1;break;case _r:Math.abs(Math.floor(e.x)%2)===1?e.x=Math.ceil(e.x)-e.x:e.x=e.x-Math.floor(e.x);break}if(e.y<0||e.y>1)switch(this.wrapT){case Si:e.y=e.y-Math.floor(e.y);break;case Vn:e.y=e.y<0?0:1;break;case _r:Math.abs(Math.floor(e.y)%2)===1?e.y=Math.ceil(e.y)-e.y:e.y=e.y-Math.floor(e.y);break}return this.flipY&&(e.y=1-e.y),e}set needsUpdate(e){e===!0&&(this.version++,this.source.needsUpdate=!0)}set needsPMREMUpdate(e){e===!0&&this.pmremVersion++}}jt.DEFAULT_IMAGE=null;jt.DEFAULT_MAPPING=Np;jt.DEFAULT_ANISOTROPY=1;class Ct{static{this.prototype.isVector4=!0}constructor(e=0,t=0,n=0,s=1){this.x=e,this.y=t,this.z=n,this.w=s}get width(){return this.z}set width(e){this.z=e}get height(){return this.w}set height(e){this.w=e}set(e,t,n,s){return this.x=e,this.y=t,this.z=n,this.w=s,this}setScalar(e){return this.x=e,this.y=e,this.z=e,this.w=e,this}setX(e){return this.x=e,this}setY(e){return this.y=e,this}setZ(e){return this.z=e,this}setW(e){return this.w=e,this}setComponent(e,t){switch(e){case 0:this.x=t;break;case 1:this.y=t;break;case 2:this.z=t;break;case 3:this.w=t;break;default:throw new Error("THREE.Vector4: index is out of range: "+e)}return this}getComponent(e){switch(e){case 0:return this.x;case 1:return this.y;case 2:return this.z;case 3:return this.w;default:throw new Error("THREE.Vector4: index is out of range: "+e)}}clone(){return new this.constructor(this.x,this.y,this.z,this.w)}copy(e){return this.x=e.x,this.y=e.y,this.z=e.z,this.w=e.w!==void 0?e.w:1,this}add(e){return this.x+=e.x,this.y+=e.y,this.z+=e.z,this.w+=e.w,this}addScalar(e){return this.x+=e,this.y+=e,this.z+=e,this.w+=e,this}addVectors(e,t){return this.x=e.x+t.x,this.y=e.y+t.y,this.z=e.z+t.z,this.w=e.w+t.w,this}addScaledVector(e,t){return this.x+=e.x*t,this.y+=e.y*t,this.z+=e.z*t,this.w+=e.w*t,this}sub(e){return this.x-=e.x,this.y-=e.y,this.z-=e.z,this.w-=e.w,this}subScalar(e){return this.x-=e,this.y-=e,this.z-=e,this.w-=e,this}subVectors(e,t){return this.x=e.x-t.x,this.y=e.y-t.y,this.z=e.z-t.z,this.w=e.w-t.w,this}multiply(e){return this.x*=e.x,this.y*=e.y,this.z*=e.z,this.w*=e.w,this}multiplyScalar(e){return this.x*=e,this.y*=e,this.z*=e,this.w*=e,this}applyMatrix4(e){const t=this.x,n=this.y,s=this.z,a=this.w,r=e.elements;return this.x=r[0]*t+r[4]*n+r[8]*s+r[12]*a,this.y=r[1]*t+r[5]*n+r[9]*s+r[13]*a,this.z=r[2]*t+r[6]*n+r[10]*s+r[14]*a,this.w=r[3]*t+r[7]*n+r[11]*s+r[15]*a,this}divide(e){return this.x/=e.x,this.y/=e.y,this.z/=e.z,this.w/=e.w,this}divideScalar(e){return this.multiplyScalar(1/e)}setAxisAngleFromQuaternion(e){this.w=2*Math.acos(e.w);const t=Math.sqrt(1-e.w*e.w);return t<1e-4?(this.x=1,this.y=0,this.z=0):(this.x=e.x/t,this.y=e.y/t,this.z=e.z/t),this}setAxisAngleFromRotationMatrix(e){let t,n,s,a;const l=e.elements,c=l[0],h=l[4],d=l[8],u=l[1],f=l[5],g=l[9],v=l[2],m=l[6],p=l[10];if(Math.abs(h-u)<.01&&Math.abs(d-v)<.01&&Math.abs(g-m)<.01){if(Math.abs(h+u)<.1&&Math.abs(d+v)<.1&&Math.abs(g+m)<.1&&Math.abs(c+f+p-3)<.1)return this.set(1,0,0,0),this;t=Math.PI;const M=(c+1)/2,x=(f+1)/2,E=(p+1)/2,T=(h+u)/4,b=(d+v)/4,S=(g+m)/4;return M>x&&M>E?M<.01?(n=0,s=.707106781,a=.707106781):(n=Math.sqrt(M),s=T/n,a=b/n):x>E?x<.01?(n=.707106781,s=0,a=.707106781):(s=Math.sqrt(x),n=T/s,a=S/s):E<.01?(n=.707106781,s=.707106781,a=0):(a=Math.sqrt(E),n=b/a,s=S/a),this.set(n,s,a,t),this}let _=Math.sqrt((m-g)*(m-g)+(d-v)*(d-v)+(u-h)*(u-h));return Math.abs(_)<.001&&(_=1),this.x=(m-g)/_,this.y=(d-v)/_,this.z=(u-h)/_,this.w=Math.acos((c+f+p-1)/2),this}setFromMatrixPosition(e){const t=e.elements;return this.x=t[12],this.y=t[13],this.z=t[14],this.w=t[15],this}min(e){return this.x=Math.min(this.x,e.x),this.y=Math.min(this.y,e.y),this.z=Math.min(this.z,e.z),this.w=Math.min(this.w,e.w),this}max(e){return this.x=Math.max(this.x,e.x),this.y=Math.max(this.y,e.y),this.z=Math.max(this.z,e.z),this.w=Math.max(this.w,e.w),this}clamp(e,t){return this.x=it(this.x,e.x,t.x),this.y=it(this.y,e.y,t.y),this.z=it(this.z,e.z,t.z),this.w=it(this.w,e.w,t.w),this}clampScalar(e,t){return this.x=it(this.x,e,t),this.y=it(this.y,e,t),this.z=it(this.z,e,t),this.w=it(this.w,e,t),this}clampLength(e,t){const n=this.length();return this.divideScalar(n||1).multiplyScalar(it(n,e,t))}floor(){return this.x=Math.floor(this.x),this.y=Math.floor(this.y),this.z=Math.floor(this.z),this.w=Math.floor(this.w),this}ceil(){return this.x=Math.ceil(this.x),this.y=Math.ceil(this.y),this.z=Math.ceil(this.z),this.w=Math.ceil(this.w),this}round(){return this.x=Math.round(this.x),this.y=Math.round(this.y),this.z=Math.round(this.z),this.w=Math.round(this.w),this}roundToZero(){return this.x=Math.trunc(this.x),this.y=Math.trunc(this.y),this.z=Math.trunc(this.z),this.w=Math.trunc(this.w),this}negate(){return this.x=-this.x,this.y=-this.y,this.z=-this.z,this.w=-this.w,this}dot(e){return this.x*e.x+this.y*e.y+this.z*e.z+this.w*e.w}lengthSq(){return this.x*this.x+this.y*this.y+this.z*this.z+this.w*this.w}length(){return Math.sqrt(this.x*this.x+this.y*this.y+this.z*this.z+this.w*this.w)}manhattanLength(){return Math.abs(this.x)+Math.abs(this.y)+Math.abs(this.z)+Math.abs(this.w)}normalize(){return this.divideScalar(this.length()||1)}setLength(e){return this.normalize().multiplyScalar(e)}lerp(e,t){return this.x+=(e.x-this.x)*t,this.y+=(e.y-this.y)*t,this.z+=(e.z-this.z)*t,this.w+=(e.w-this.w)*t,this}lerpVectors(e,t,n){return this.x=e.x+(t.x-e.x)*n,this.y=e.y+(t.y-e.y)*n,this.z=e.z+(t.z-e.z)*n,this.w=e.w+(t.w-e.w)*n,this}equals(e){return e.x===this.x&&e.y===this.y&&e.z===this.z&&e.w===this.w}fromArray(e,t=0){return this.x=e[t],this.y=e[t+1],this.z=e[t+2],this.w=e[t+3],this}toArray(e=[],t=0){return e[t]=this.x,e[t+1]=this.y,e[t+2]=this.z,e[t+3]=this.w,e}fromBufferAttribute(e,t){return this.x=e.getX(t),this.y=e.getY(t),this.z=e.getZ(t),this.w=e.getW(t),this}random(){return this.x=Math.random(),this.y=Math.random(),this.z=Math.random(),this.w=Math.random(),this}*[Symbol.iterator](){yield this.x,yield this.y,yield this.z,yield this.w}}class fb extends cs{constructor(e=1,t=1,n={}){super(),n=Object.assign({generateMipmaps:!1,internalFormat:null,minFilter:Nt,depthBuffer:!0,stencilBuffer:!1,resolveColorBuffer:!0,resolveDepthBuffer:!0,resolveStencilBuffer:!0,storeMultisampledColorBuffer:!0,storeMultisampledDepthBuffer:!0,storeMultisampledStencilBuffer:!0,depthTexture:null,samples:0,count:1,depth:1,multiview:!1,useArrayDepthTexture:!1},n),this.isRenderTarget=!0,this.width=e,this.height=t,this.depth=n.depth,this.scissor=new Ct(0,0,e,t),this.scissorTest=!1,this.viewport=new Ct(0,0,e,t),this.textures=[];const s=n.count;for(let a=0;a<s;a++)this.textures[a]=new jt({width:e,height:t,depth:n.depth}),this.textures[a].isRenderTargetTexture=!0,this.textures[a].renderTarget=this;this._setTextureOptions(n),this.depthBuffer=n.depthBuffer,this.stencilBuffer=n.stencilBuffer,this.resolveColorBuffer=n.resolveColorBuffer,this.resolveDepthBuffer=n.resolveDepthBuffer,this.resolveStencilBuffer=n.resolveStencilBuffer,this.storeMultisampledColorBuffer=n.storeMultisampledColorBuffer,this.storeMultisampledDepthBuffer=n.storeMultisampledDepthBuffer,this.storeMultisampledStencilBuffer=n.storeMultisampledStencilBuffer,this._depthTexture=null,this.depthTexture=n.depthTexture,this.samples=n.samples,this.multiview=n.multiview,this.useArrayDepthTexture=n.useArrayDepthTexture}_setTextureOptions(e={}){const t={minFilter:Nt,generateMipmaps:!1,flipY:!1,internalFormat:null};e.mapping!==void 0&&(t.mapping=e.mapping),e.wrapS!==void 0&&(t.wrapS=e.wrapS),e.wrapT!==void 0&&(t.wrapT=e.wrapT),e.wrapR!==void 0&&(t.wrapR=e.wrapR),e.magFilter!==void 0&&(t.magFilter=e.magFilter),e.minFilter!==void 0&&(t.minFilter=e.minFilter),e.format!==void 0&&(t.format=e.format),e.type!==void 0&&(t.type=e.type),e.anisotropy!==void 0&&(t.anisotropy=e.anisotropy),e.colorSpace!==void 0&&(t.colorSpace=e.colorSpace),e.flipY!==void 0&&(t.flipY=e.flipY),e.generateMipmaps!==void 0&&(t.generateMipmaps=e.generateMipmaps),e.mipmapsAutoUpdate!==void 0&&(t.mipmapsAutoUpdate=e.mipmapsAutoUpdate),e.internalFormat!==void 0&&(t.internalFormat=e.internalFormat);for(let n=0;n<this.textures.length;n++)this.textures[n].setValues(t)}get texture(){return this.textures[0]}set texture(e){this.textures[0]=e}set depthTexture(e){this._depthTexture!==null&&this._depthTexture.renderTarget===this&&(this._depthTexture.renderTarget=null),e!==null&&e.renderTarget===null&&(e.renderTarget=this),this._depthTexture=e}get depthTexture(){return this._depthTexture}setSize(e,t,n=1){if(this.width!==e||this.height!==t||this.depth!==n){this.width=e,this.height=t,this.depth=n;for(let s=0,a=this.textures.length;s<a;s++)this.textures[s].image.width=e,this.textures[s].image.height=t,this.textures[s].image.depth=n,this.textures[s].isData3DTexture!==!0&&(this.textures[s].isArrayTexture=this.textures[s].image.depth>1);this.dispose()}this.viewport.set(0,0,e,t),this.scissor.set(0,0,e,t)}clone(){return new this.constructor().copy(this)}copy(e){this.width=e.width,this.height=e.height,this.depth=e.depth,this.scissor.copy(e.scissor),this.scissorTest=e.scissorTest,this.viewport.copy(e.viewport),this.textures.length=0;for(let t=0,n=e.textures.length;t<n;t++){this.textures[t]=e.textures[t].clone(),this.textures[t].isRenderTargetTexture=!0,this.textures[t].renderTarget=this;const s=Object.assign({},e.textures[t].image);this.textures[t].source=new ad(s)}if(this.depthBuffer=e.depthBuffer,this.stencilBuffer=e.stencilBuffer,this.resolveColorBuffer=e.resolveColorBuffer,this.resolveDepthBuffer=e.resolveDepthBuffer,this.resolveStencilBuffer=e.resolveStencilBuffer,this.storeMultisampledColorBuffer=e.storeMultisampledColorBuffer,this.storeMultisampledDepthBuffer=e.storeMultisampledDepthBuffer,this.storeMultisampledStencilBuffer=e.storeMultisampledStencilBuffer,e.depthTexture!==null)if(e.depthTexture.renderTarget===e){const t=e.depthTexture.clone();t.renderTarget=null,this.depthTexture=t}else this.depthTexture=e.depthTexture;else this.depthTexture=null;return this.samples=e.samples,this.multiview=e.multiview,this.useArrayDepthTexture=e.useArrayDepthTexture,this}dispose(){this.dispatchEvent({type:"dispose"})}}class gn extends fb{constructor(e=1,t=1,n={}){super(e,t,n),this.isWebGLRenderTarget=!0}}class Yp extends jt{constructor(e=null,t=1,n=1,s=1){super(null),this.isDataArrayTexture=!0,this.image={data:e,width:t,height:n,depth:s},this.magFilter=Ut,this.minFilter=Ut,this.wrapR=Vn,this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1,this.layerUpdates=new Set}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}addLayerUpdate(e){this.layerUpdates.add(e)}clearLayerUpdates(){this.layerUpdates.clear()}}class pb extends jt{constructor(e=null,t=1,n=1,s=1){super(null),this.isData3DTexture=!0,this.image={data:e,width:t,height:n,depth:s},this.magFilter=Ut,this.minFilter=Ut,this.wrapR=Vn,this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1}copy(e){return super.copy(e),this.wrapR=e.wrapR,this}}class je{static{this.prototype.isMatrix4=!0}constructor(e,t,n,s,a,r,o,l,c,h,d,u,f,g,v,m){this.elements=[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],e!==void 0&&this.set(e,t,n,s,a,r,o,l,c,h,d,u,f,g,v,m)}set(e,t,n,s,a,r,o,l,c,h,d,u,f,g,v,m){const p=this.elements;return p[0]=e,p[4]=t,p[8]=n,p[12]=s,p[1]=a,p[5]=r,p[9]=o,p[13]=l,p[2]=c,p[6]=h,p[10]=d,p[14]=u,p[3]=f,p[7]=g,p[11]=v,p[15]=m,this}identity(){return this.set(1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1),this}clone(){return new je().fromArray(this.elements)}copy(e){const t=this.elements,n=e.elements;return t[0]=n[0],t[1]=n[1],t[2]=n[2],t[3]=n[3],t[4]=n[4],t[5]=n[5],t[6]=n[6],t[7]=n[7],t[8]=n[8],t[9]=n[9],t[10]=n[10],t[11]=n[11],t[12]=n[12],t[13]=n[13],t[14]=n[14],t[15]=n[15],this}copyPosition(e){const t=this.elements,n=e.elements;return t[12]=n[12],t[13]=n[13],t[14]=n[14],this}setFromMatrix3(e){const t=e.elements;return this.set(t[0],t[3],t[6],0,t[1],t[4],t[7],0,t[2],t[5],t[8],0,0,0,0,1),this}extractBasis(e,t,n){return this.determinantAffine()===0?(e.set(1,0,0),t.set(0,1,0),n.set(0,0,1),this):(e.setFromMatrixColumn(this,0),t.setFromMatrixColumn(this,1),n.setFromMatrixColumn(this,2),this)}makeBasis(e,t,n){return this.set(e.x,t.x,n.x,0,e.y,t.y,n.y,0,e.z,t.z,n.z,0,0,0,0,1),this}extractRotation(e){if(e.determinantAffine()===0)return this.identity();const t=this.elements,n=e.elements,s=1/Os.setFromMatrixColumn(e,0).length(),a=1/Os.setFromMatrixColumn(e,1).length(),r=1/Os.setFromMatrixColumn(e,2).length();return t[0]=n[0]*s,t[1]=n[1]*s,t[2]=n[2]*s,t[3]=0,t[4]=n[4]*a,t[5]=n[5]*a,t[6]=n[6]*a,t[7]=0,t[8]=n[8]*r,t[9]=n[9]*r,t[10]=n[10]*r,t[11]=0,t[12]=0,t[13]=0,t[14]=0,t[15]=1,this}makeRotationFromEuler(e){const t=this.elements,n=e.x,s=e.y,a=e.z,r=Math.cos(n),o=Math.sin(n),l=Math.cos(s),c=Math.sin(s),h=Math.cos(a),d=Math.sin(a);if(e.order==="XYZ"){const u=r*h,f=r*d,g=o*h,v=o*d;t[0]=l*h,t[4]=-l*d,t[8]=c,t[1]=f+g*c,t[5]=u-v*c,t[9]=-o*l,t[2]=v-u*c,t[6]=g+f*c,t[10]=r*l}else if(e.order==="YXZ"){const u=l*h,f=l*d,g=c*h,v=c*d;t[0]=u+v*o,t[4]=g*o-f,t[8]=r*c,t[1]=r*d,t[5]=r*h,t[9]=-o,t[2]=f*o-g,t[6]=v+u*o,t[10]=r*l}else if(e.order==="ZXY"){const u=l*h,f=l*d,g=c*h,v=c*d;t[0]=u-v*o,t[4]=-r*d,t[8]=g+f*o,t[1]=f+g*o,t[5]=r*h,t[9]=v-u*o,t[2]=-r*c,t[6]=o,t[10]=r*l}else if(e.order==="ZYX"){const u=r*h,f=r*d,g=o*h,v=o*d;t[0]=l*h,t[4]=g*c-f,t[8]=u*c+v,t[1]=l*d,t[5]=v*c+u,t[9]=f*c-g,t[2]=-c,t[6]=o*l,t[10]=r*l}else if(e.order==="YZX"){const u=r*l,f=r*c,g=o*l,v=o*c;t[0]=l*h,t[4]=v-u*d,t[8]=g*d+f,t[1]=d,t[5]=r*h,t[9]=-o*h,t[2]=-c*h,t[6]=f*d+g,t[10]=u-v*d}else if(e.order==="XZY"){const u=r*l,f=r*c,g=o*l,v=o*c;t[0]=l*h,t[4]=-d,t[8]=c*h,t[1]=u*d+v,t[5]=r*h,t[9]=f*d-g,t[2]=g*d-f,t[6]=o*h,t[10]=v*d+u}return t[3]=0,t[7]=0,t[11]=0,t[12]=0,t[13]=0,t[14]=0,t[15]=1,this}makeRotationFromQuaternion(e){return this.compose(mb,e,gb)}lookAt(e,t,n){const s=this.elements;return An.subVectors(e,t),An.lengthSq()===0&&(An.z=1),An.normalize(),Yi.crossVectors(n,An),Yi.lengthSq()===0&&(Math.abs(n.z)===1?An.x+=1e-4:An.z+=1e-4,An.normalize(),Yi.crossVectors(n,An)),Yi.normalize(),Br.crossVectors(An,Yi),s[0]=Yi.x,s[4]=Br.x,s[8]=An.x,s[1]=Yi.y,s[5]=Br.y,s[9]=An.y,s[2]=Yi.z,s[6]=Br.z,s[10]=An.z,this}multiply(e){return this.multiplyMatrices(this,e)}premultiply(e){return this.multiplyMatrices(e,this)}multiplyMatrices(e,t){const n=e.elements,s=t.elements,a=this.elements,r=n[0],o=n[4],l=n[8],c=n[12],h=n[1],d=n[5],u=n[9],f=n[13],g=n[2],v=n[6],m=n[10],p=n[14],_=n[3],M=n[7],x=n[11],E=n[15],T=s[0],b=s[4],S=s[8],D=s[12],R=s[1],C=s[5],I=s[9],O=s[13],P=s[2],z=s[6],G=s[10],B=s[14],ne=s[3],W=s[7],j=s[11],ee=s[15];return a[0]=r*T+o*R+l*P+c*ne,a[4]=r*b+o*C+l*z+c*W,a[8]=r*S+o*I+l*G+c*j,a[12]=r*D+o*O+l*B+c*ee,a[1]=h*T+d*R+u*P+f*ne,a[5]=h*b+d*C+u*z+f*W,a[9]=h*S+d*I+u*G+f*j,a[13]=h*D+d*O+u*B+f*ee,a[2]=g*T+v*R+m*P+p*ne,a[6]=g*b+v*C+m*z+p*W,a[10]=g*S+v*I+m*G+p*j,a[14]=g*D+v*O+m*B+p*ee,a[3]=_*T+M*R+x*P+E*ne,a[7]=_*b+M*C+x*z+E*W,a[11]=_*S+M*I+x*G+E*j,a[15]=_*D+M*O+x*B+E*ee,this}multiplyScalar(e){const t=this.elements;return t[0]*=e,t[4]*=e,t[8]*=e,t[12]*=e,t[1]*=e,t[5]*=e,t[9]*=e,t[13]*=e,t[2]*=e,t[6]*=e,t[10]*=e,t[14]*=e,t[3]*=e,t[7]*=e,t[11]*=e,t[15]*=e,this}determinant(){const e=this.elements,t=e[0],n=e[4],s=e[8],a=e[12],r=e[1],o=e[5],l=e[9],c=e[13],h=e[2],d=e[6],u=e[10],f=e[14],g=e[3],v=e[7],m=e[11],p=e[15],_=l*f-c*u,M=o*f-c*d,x=o*u-l*d,E=r*f-c*h,T=r*u-l*h,b=r*d-o*h;return t*(v*_-m*M+p*x)-n*(g*_-m*E+p*T)+s*(g*M-v*E+p*b)-a*(g*x-v*T+m*b)}determinantAffine(){const e=this.elements,t=e[0],n=e[4],s=e[8],a=e[1],r=e[5],o=e[9],l=e[2],c=e[6],h=e[10];return t*(r*h-o*c)-n*(a*h-o*l)+s*(a*c-r*l)}transpose(){const e=this.elements;let t;return t=e[1],e[1]=e[4],e[4]=t,t=e[2],e[2]=e[8],e[8]=t,t=e[6],e[6]=e[9],e[9]=t,t=e[3],e[3]=e[12],e[12]=t,t=e[7],e[7]=e[13],e[13]=t,t=e[11],e[11]=e[14],e[14]=t,this}setPosition(e,t,n){const s=this.elements;return e.isVector3?(s[12]=e.x,s[13]=e.y,s[14]=e.z):(s[12]=e,s[13]=t,s[14]=n),this}invert(){const e=this.elements,t=e[0],n=e[1],s=e[2],a=e[3],r=e[4],o=e[5],l=e[6],c=e[7],h=e[8],d=e[9],u=e[10],f=e[11],g=e[12],v=e[13],m=e[14],p=e[15],_=t*o-n*r,M=t*l-s*r,x=t*c-a*r,E=n*l-s*o,T=n*c-a*o,b=s*c-a*l,S=h*v-d*g,D=h*m-u*g,R=h*p-f*g,C=d*m-u*v,I=d*p-f*v,O=u*p-f*m,P=_*O-M*I+x*C+E*R-T*D+b*S;if(P===0)return this.set(0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0);const z=1/P;return e[0]=(o*O-l*I+c*C)*z,e[1]=(s*I-n*O-a*C)*z,e[2]=(v*b-m*T+p*E)*z,e[3]=(u*T-d*b-f*E)*z,e[4]=(l*R-r*O-c*D)*z,e[5]=(t*O-s*R+a*D)*z,e[6]=(m*x-g*b-p*M)*z,e[7]=(h*b-u*x+f*M)*z,e[8]=(r*I-o*R+c*S)*z,e[9]=(n*R-t*I-a*S)*z,e[10]=(g*T-v*x+p*_)*z,e[11]=(d*x-h*T-f*_)*z,e[12]=(o*D-r*C-l*S)*z,e[13]=(t*C-n*D+s*S)*z,e[14]=(v*M-g*E-m*_)*z,e[15]=(h*E-d*M+u*_)*z,this}scale(e){const t=this.elements,n=e.x,s=e.y,a=e.z;return t[0]*=n,t[4]*=s,t[8]*=a,t[1]*=n,t[5]*=s,t[9]*=a,t[2]*=n,t[6]*=s,t[10]*=a,t[3]*=n,t[7]*=s,t[11]*=a,this}getMaxScaleOnAxis(){const e=this.elements,t=e[0]*e[0]+e[1]*e[1]+e[2]*e[2],n=e[4]*e[4]+e[5]*e[5]+e[6]*e[6],s=e[8]*e[8]+e[9]*e[9]+e[10]*e[10];return Math.sqrt(Math.max(t,n,s))}makeTranslation(e,t,n){return e.isVector3?this.set(1,0,0,e.x,0,1,0,e.y,0,0,1,e.z,0,0,0,1):this.set(1,0,0,e,0,1,0,t,0,0,1,n,0,0,0,1),this}makeRotationX(e){const t=Math.cos(e),n=Math.sin(e);return this.set(1,0,0,0,0,t,-n,0,0,n,t,0,0,0,0,1),this}makeRotationY(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,0,n,0,0,1,0,0,-n,0,t,0,0,0,0,1),this}makeRotationZ(e){const t=Math.cos(e),n=Math.sin(e);return this.set(t,-n,0,0,n,t,0,0,0,0,1,0,0,0,0,1),this}makeRotationAxis(e,t){const n=Math.cos(t),s=Math.sin(t),a=1-n,r=e.x,o=e.y,l=e.z,c=a*r,h=a*o;return this.set(c*r+n,c*o-s*l,c*l+s*o,0,c*o+s*l,h*o+n,h*l-s*r,0,c*l-s*o,h*l+s*r,a*l*l+n,0,0,0,0,1),this}makeScale(e,t,n){return this.set(e,0,0,0,0,t,0,0,0,0,n,0,0,0,0,1),this}makeShear(e,t,n,s,a,r){return this.set(1,n,a,0,e,1,r,0,t,s,1,0,0,0,0,1),this}compose(e,t,n){const s=this.elements,a=t._x,r=t._y,o=t._z,l=t._w,c=a+a,h=r+r,d=o+o,u=a*c,f=a*h,g=a*d,v=r*h,m=r*d,p=o*d,_=l*c,M=l*h,x=l*d,E=n.x,T=n.y,b=n.z;return s[0]=(1-(v+p))*E,s[1]=(f+x)*E,s[2]=(g-M)*E,s[3]=0,s[4]=(f-x)*T,s[5]=(1-(u+p))*T,s[6]=(m+_)*T,s[7]=0,s[8]=(g+M)*b,s[9]=(m-_)*b,s[10]=(1-(u+v))*b,s[11]=0,s[12]=e.x,s[13]=e.y,s[14]=e.z,s[15]=1,this}decompose(e,t,n){const s=this.elements;e.x=s[12],e.y=s[13],e.z=s[14];const a=this.determinantAffine();if(a===0)return n.set(1,1,1),t.identity(),this;let r=Os.set(s[0],s[1],s[2]).length();const o=Os.set(s[4],s[5],s[6]).length(),l=Os.set(s[8],s[9],s[10]).length();a<0&&(r=-r),Yn.copy(this);const c=1/r,h=1/o,d=1/l;return Yn.elements[0]*=c,Yn.elements[1]*=c,Yn.elements[2]*=c,Yn.elements[4]*=h,Yn.elements[5]*=h,Yn.elements[6]*=h,Yn.elements[8]*=d,Yn.elements[9]*=d,Yn.elements[10]*=d,t.setFromRotationMatrix(Yn),n.x=r,n.y=o,n.z=l,this}makePerspective(e,t,n,s,a,r,o=ei,l=!1){const c=this.elements,h=2*a/(t-e),d=2*a/(n-s),u=(t+e)/(t-e),f=(n+s)/(n-s);let g,v;if(l)g=a/(r-a),v=r*a/(r-a);else if(o===ei)g=-(r+a)/(r-a),v=-2*r*a/(r-a);else if(o===Mr)g=-r/(r-a),v=-r*a/(r-a);else throw new Error("THREE.Matrix4.makePerspective(): Invalid coordinate system: "+o);return c[0]=h,c[4]=0,c[8]=u,c[12]=0,c[1]=0,c[5]=d,c[9]=f,c[13]=0,c[2]=0,c[6]=0,c[10]=g,c[14]=v,c[3]=0,c[7]=0,c[11]=-1,c[15]=0,this}makeOrthographic(e,t,n,s,a,r,o=ei,l=!1){const c=this.elements,h=2/(t-e),d=2/(n-s),u=-(t+e)/(t-e),f=-(n+s)/(n-s);let g,v;if(l)g=1/(r-a),v=r/(r-a);else if(o===ei)g=-2/(r-a),v=-(r+a)/(r-a);else if(o===Mr)g=-1/(r-a),v=-a/(r-a);else throw new Error("THREE.Matrix4.makeOrthographic(): Invalid coordinate system: "+o);return c[0]=h,c[4]=0,c[8]=0,c[12]=u,c[1]=0,c[5]=d,c[9]=0,c[13]=f,c[2]=0,c[6]=0,c[10]=g,c[14]=v,c[3]=0,c[7]=0,c[11]=0,c[15]=1,this}equals(e){const t=this.elements,n=e.elements;for(let s=0;s<16;s++)if(t[s]!==n[s])return!1;return!0}fromArray(e,t=0){for(let n=0;n<16;n++)this.elements[n]=e[n+t];return this}toArray(e=[],t=0){const n=this.elements;return e[t]=n[0],e[t+1]=n[1],e[t+2]=n[2],e[t+3]=n[3],e[t+4]=n[4],e[t+5]=n[5],e[t+6]=n[6],e[t+7]=n[7],e[t+8]=n[8],e[t+9]=n[9],e[t+10]=n[10],e[t+11]=n[11],e[t+12]=n[12],e[t+13]=n[13],e[t+14]=n[14],e[t+15]=n[15],e}}const Os=new F,Yn=new je,mb=new F(0,0,0),gb=new F(1,1,1),Yi=new F,Br=new F,An=new F,_u=new je,vu=new Xn;class os{constructor(e=0,t=0,n=0,s=os.DEFAULT_ORDER){this.isEuler=!0,this._x=e,this._y=t,this._z=n,this._order=s}get x(){return this._x}set x(e){this._x=e,this._onChangeCallback()}get y(){return this._y}set y(e){this._y=e,this._onChangeCallback()}get z(){return this._z}set z(e){this._z=e,this._onChangeCallback()}get order(){return this._order}set order(e){this._order=e,this._onChangeCallback()}set(e,t,n,s=this._order){return this._x=e,this._y=t,this._z=n,this._order=s,this._onChangeCallback(),this}clone(){return new this.constructor(this._x,this._y,this._z,this._order)}copy(e){return this._x=e._x,this._y=e._y,this._z=e._z,this._order=e._order,this._onChangeCallback(),this}setFromRotationMatrix(e,t=this._order,n=!0){const s=e.elements,a=s[0],r=s[4],o=s[8],l=s[1],c=s[5],h=s[9],d=s[2],u=s[6],f=s[10];switch(t){case"XYZ":this._y=Math.asin(it(o,-1,1)),Math.abs(o)<.9999999?(this._x=Math.atan2(-h,f),this._z=Math.atan2(-r,a)):(this._x=Math.atan2(u,c),this._z=0);break;case"YXZ":this._x=Math.asin(-it(h,-1,1)),Math.abs(h)<.9999999?(this._y=Math.atan2(o,f),this._z=Math.atan2(l,c)):(this._y=Math.atan2(-d,a),this._z=0);break;case"ZXY":this._x=Math.asin(it(u,-1,1)),Math.abs(u)<.9999999?(this._y=Math.atan2(-d,f),this._z=Math.atan2(-r,c)):(this._y=0,this._z=Math.atan2(l,a));break;case"ZYX":this._y=Math.asin(-it(d,-1,1)),Math.abs(d)<.9999999?(this._x=Math.atan2(u,f),this._z=Math.atan2(l,a)):(this._x=0,this._z=Math.atan2(-r,c));break;case"YZX":this._z=Math.asin(it(l,-1,1)),Math.abs(l)<.9999999?(this._x=Math.atan2(-h,c),this._y=Math.atan2(-d,a)):(this._x=0,this._y=Math.atan2(o,f));break;case"XZY":this._z=Math.asin(-it(r,-1,1)),Math.abs(r)<.9999999?(this._x=Math.atan2(u,c),this._y=Math.atan2(o,a)):(this._x=Math.atan2(-h,f),this._y=0);break;default:Oe("Euler: .setFromRotationMatrix() encountered an unknown order: "+t)}return this._order=t,n===!0&&this._onChangeCallback(),this}setFromQuaternion(e,t,n){return _u.makeRotationFromQuaternion(e),this.setFromRotationMatrix(_u,t,n)}setFromVector3(e,t=this._order){return this.set(e.x,e.y,e.z,t)}reorder(e){return vu.setFromEuler(this),this.setFromQuaternion(vu,e)}equals(e){return e._x===this._x&&e._y===this._y&&e._z===this._z&&e._order===this._order}fromArray(e){return this._x=e[0],this._y=e[1],this._z=e[2],e[3]!==void 0&&(this._order=e[3]),this._onChangeCallback(),this}toArray(e=[],t=0){return e[t]=this._x,e[t+1]=this._y,e[t+2]=this._z,e[t+3]=this._order,e}_onChange(e){return this._onChangeCallback=e,this}_onChangeCallback(){}*[Symbol.iterator](){yield this._x,yield this._y,yield this._z,yield this._order}}os.DEFAULT_ORDER="XYZ";class rd{constructor(){this.mask=1}set(e){this.mask=(1<<e|0)>>>0}enable(e){this.mask|=1<<e|0}enableAll(){this.mask=-1}toggle(e){this.mask^=1<<e|0}disable(e){this.mask&=~(1<<e|0)}disableAll(){this.mask=0}test(e){return(this.mask&e.mask)!==0}isEnabled(e){return(this.mask&(1<<e|0))!==0}}let bb=0;const xu=new F,ks=new Xn,Ai=new je,zr=new F,Ia=new F,_b=new F,vb=new Xn,Su=new F(1,0,0),Mu=new F(0,1,0),yu=new F(0,0,1),wu={type:"added"},xb={type:"removed"},Bs={type:"childadded",child:null},Fl={type:"childremoved",child:null};class At extends cs{constructor(){super(),this.isObject3D=!0,Object.defineProperty(this,"id",{value:bb++}),this.uuid=yi(),this.name="",this.type="Object3D",this.parent=null,this.children=[],this.up=At.DEFAULT_UP.clone();const e=new F,t=new os,n=new Xn,s=new F(1,1,1);function a(){n.setFromEuler(t,!1)}function r(){t.setFromQuaternion(n,void 0,!1)}t._onChange(a),n._onChange(r),Object.defineProperties(this,{position:{configurable:!0,enumerable:!0,value:e},rotation:{configurable:!0,enumerable:!0,value:t},quaternion:{configurable:!0,enumerable:!0,value:n},scale:{configurable:!0,enumerable:!0,value:s},modelViewMatrix:{value:new je},normalMatrix:{value:new $e}}),this.matrix=new je,this.matrixWorld=new je,this.matrixAutoUpdate=At.DEFAULT_MATRIX_AUTO_UPDATE,this.matrixWorldAutoUpdate=At.DEFAULT_MATRIX_WORLD_AUTO_UPDATE,this.matrixWorldNeedsUpdate=!1,this.layers=new rd,this.visible=!0,this.castShadow=!1,this.receiveShadow=!1,this.frustumCulled=!0,this.renderOrder=0,this.animations=[],this.customDepthMaterial=void 0,this.customDistanceMaterial=void 0,this.static=!1,this.userData={},this.pivot=null}onBeforeShadow(){}onAfterShadow(){}onBeforeRender(){}onAfterRender(){}applyMatrix4(e){this.matrixAutoUpdate&&this.updateMatrix(),this.matrix.premultiply(e),this.matrix.decompose(this.position,this.quaternion,this.scale),this.pivot!==null&&this.position.copy(this.pivot).applyMatrix4(this.matrix).sub(this.pivot)}applyQuaternion(e){return this.quaternion.premultiply(e),this}setRotationFromAxisAngle(e,t){this.quaternion.setFromAxisAngle(e,t)}setRotationFromEuler(e){this.quaternion.setFromEuler(e,!0)}setRotationFromMatrix(e){this.quaternion.setFromRotationMatrix(e)}setRotationFromQuaternion(e){this.quaternion.copy(e)}rotateOnAxis(e,t){return ks.setFromAxisAngle(e,t),this.quaternion.multiply(ks),this}rotateOnWorldAxis(e,t){return ks.setFromAxisAngle(e,t),this.quaternion.premultiply(ks),this}rotateX(e){return this.rotateOnAxis(Su,e)}rotateY(e){return this.rotateOnAxis(Mu,e)}rotateZ(e){return this.rotateOnAxis(yu,e)}translateOnAxis(e,t){return xu.copy(e).applyQuaternion(this.quaternion),this.position.add(xu.multiplyScalar(t)),this}translateX(e){return this.translateOnAxis(Su,e)}translateY(e){return this.translateOnAxis(Mu,e)}translateZ(e){return this.translateOnAxis(yu,e)}localToWorld(e){return this.updateWorldMatrix(!0,!1),e.applyMatrix4(this.matrixWorld)}worldToLocal(e){return this.updateWorldMatrix(!0,!1),e.applyMatrix4(Ai.copy(this.matrixWorld).invert())}lookAt(e,t,n){e.isVector3?zr.copy(e):zr.set(e,t,n);const s=this.parent;this.updateWorldMatrix(!0,!1),Ia.setFromMatrixPosition(this.matrixWorld),this.isCamera||this.isLight?Ai.lookAt(Ia,zr,this.up):Ai.lookAt(zr,Ia,this.up),this.quaternion.setFromRotationMatrix(Ai),s&&(Ai.extractRotation(s.matrixWorld),ks.setFromRotationMatrix(Ai),this.quaternion.premultiply(ks.invert()))}add(e){if(arguments.length>1){for(let t=0;t<arguments.length;t++)this.add(arguments[t]);return this}return e===this?(qe("Object3D.add: object can't be added as a child of itself.",e),this):(e&&e.isObject3D?(e.removeFromParent(),e.parent=this,this.children.push(e),e.dispatchEvent(wu),Bs.child=e,this.dispatchEvent(Bs),Bs.child=null):qe("Object3D.add: object not an instance of THREE.Object3D.",e),this)}remove(e){if(arguments.length>1){for(let n=0;n<arguments.length;n++)this.remove(arguments[n]);return this}const t=this.children.indexOf(e);return t!==-1&&(e.parent=null,this.children.splice(t,1),e.dispatchEvent(xb),Fl.child=e,this.dispatchEvent(Fl),Fl.child=null),this}removeFromParent(){const e=this.parent;return e!==null&&e.remove(this),this}clear(){return this.remove(...this.children)}attach(e){return this.updateWorldMatrix(!0,!1),Ai.copy(this.matrixWorld).invert(),e.parent!==null&&(e.parent.updateWorldMatrix(!0,!1),Ai.multiply(e.parent.matrixWorld)),e.applyMatrix4(Ai),e.removeFromParent(),e.parent=this,this.children.push(e),e.updateWorldMatrix(!1,!0),e.dispatchEvent(wu),Bs.child=e,this.dispatchEvent(Bs),Bs.child=null,this}getObjectById(e){return this.getObjectByProperty("id",e)}getObjectByName(e){return this.getObjectByProperty("name",e)}getObjectByProperty(e,t){if(this[e]===t)return this;for(let n=0,s=this.children.length;n<s;n++){const r=this.children[n].getObjectByProperty(e,t);if(r!==void 0)return r}}getObjectsByProperty(e,t,n=[]){this[e]===t&&n.push(this);const s=this.children;for(let a=0,r=s.length;a<r;a++)s[a].getObjectsByProperty(e,t,n);return n}getWorldPosition(e){return this.updateWorldMatrix(!0,!1),e.setFromMatrixPosition(this.matrixWorld)}getWorldQuaternion(e){return this.updateWorldMatrix(!0,!1),this.matrixWorld.decompose(Ia,e,_b),e}getWorldScale(e){return this.updateWorldMatrix(!0,!1),this.matrixWorld.decompose(Ia,vb,e),e}getWorldDirection(e){this.updateWorldMatrix(!0,!1);const t=this.matrixWorld.elements;return e.set(t[8],t[9],t[10]).normalize()}raycast(){}intersectsFrustum(){return!0}traverse(e){e(this);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].traverse(e)}traverseVisible(e){if(this.visible===!1)return;e(this);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].traverseVisible(e)}traverseAncestors(e){const t=this.parent;t!==null&&(e(t),t.traverseAncestors(e))}updateMatrix(){this.matrix.compose(this.position,this.quaternion,this.scale);const e=this.pivot;if(e!==null){const t=e.x,n=e.y,s=e.z,a=this.matrix.elements;a[12]+=t-a[0]*t-a[4]*n-a[8]*s,a[13]+=n-a[1]*t-a[5]*n-a[9]*s,a[14]+=s-a[2]*t-a[6]*n-a[10]*s}this.matrixWorldNeedsUpdate=!0}updateMatrixWorld(e){this.matrixAutoUpdate&&this.updateMatrix(),(this.matrixWorldNeedsUpdate||e)&&(this.matrixWorldAutoUpdate===!0&&(this.parent===null?this.matrixWorld.copy(this.matrix):this.matrixWorld.multiplyMatrices(this.parent.matrixWorld,this.matrix)),this.matrixWorldNeedsUpdate=!1,e=!0);const t=this.children;for(let n=0,s=t.length;n<s;n++)t[n].updateMatrixWorld(e)}updateWorldMatrix(e,t,n=!1){const s=this.parent;if(e===!0&&s!==null&&s.updateWorldMatrix(!0,!1),this.matrixAutoUpdate&&this.updateMatrix(),(this.matrixWorldNeedsUpdate||n)&&(this.matrixWorldAutoUpdate===!0&&(this.parent===null?this.matrixWorld.copy(this.matrix):this.matrixWorld.multiplyMatrices(this.parent.matrixWorld,this.matrix)),this.matrixWorldNeedsUpdate=!1,n=!0),t===!0){const a=this.children;for(let r=0,o=a.length;r<o;r++)a[r].updateWorldMatrix(!1,!0,n)}}toJSON(e){const t=e===void 0||typeof e=="string",n={};t&&(e={geometries:{},materials:{},textures:{},images:{},shapes:{},skeletons:{},animations:{},nodes:{}},n.metadata={version:4.7,type:"Object",generator:"Object3D.toJSON"});const s={};s.uuid=this.uuid,s.type=this.type,s.name=this.name,s.castShadow=this.castShadow,s.receiveShadow=this.receiveShadow,s.visible=this.visible,s.frustumCulled=this.frustumCulled,s.renderOrder=this.renderOrder,s.static=this.static,s.matrixAutoUpdate=this.matrixAutoUpdate,Object.keys(this.userData).length>0&&(s.userData=this.userData),s.layers=this.layers.mask,s.matrix=this.matrix.toArray(),s.up=this.up.toArray(),this.pivot!==null&&(s.pivot=this.pivot.toArray()),this.morphTargetDictionary!==void 0&&(s.morphTargetDictionary=Object.assign({},this.morphTargetDictionary)),this.morphTargetInfluences!==void 0&&(s.morphTargetInfluences=this.morphTargetInfluences.slice()),this.isInstancedMesh&&(s.type="InstancedMesh",s.count=this.count,s.instanceMatrix=this.instanceMatrix.toJSON(),this.instanceColor!==null&&(s.instanceColor=this.instanceColor.toJSON())),this.isBatchedMesh&&(s.type="BatchedMesh",s.perObjectFrustumCulled=this.perObjectFrustumCulled,s.sortObjects=this.sortObjects,s.drawRanges=this._drawRanges,s.reservedRanges=this._reservedRanges,s.geometryInfo=this._geometryInfo.map(o=>({...o,boundingBox:o.boundingBox?o.boundingBox.toJSON():void 0,boundingSphere:o.boundingSphere?o.boundingSphere.toJSON():void 0})),s.instanceInfo=this._instanceInfo.map(o=>({...o})),s.availableInstanceIds=this._availableInstanceIds.slice(),s.availableGeometryIds=this._availableGeometryIds.slice(),s.nextIndexStart=this._nextIndexStart,s.nextVertexStart=this._nextVertexStart,s.geometryCount=this._geometryCount,s.maxInstanceCount=this._maxInstanceCount,s.maxVertexCount=this._maxVertexCount,s.maxIndexCount=this._maxIndexCount,s.geometryInitialized=this._geometryInitialized,s.matricesTexture=this._matricesTexture.toJSON(e),s.indirectTexture=this._indirectTexture.toJSON(e),this._colorsTexture!==null&&(s.colorsTexture=this._colorsTexture.toJSON(e)),this.boundingSphere!==null&&(s.boundingSphere=this.boundingSphere.toJSON()),this.boundingBox!==null&&(s.boundingBox=this.boundingBox.toJSON()));function a(o,l){return o[l.uuid]===void 0&&(o[l.uuid]=l.toJSON(e)),l.uuid}if(this.isScene)this.background&&(this.background.isColor?s.background=this.background.toJSON():this.background.isTexture&&(s.background=this.background.toJSON(e).uuid)),this.environment&&this.environment.isTexture&&this.environment.isRenderTargetTexture!==!0&&(s.environment=this.environment.toJSON(e).uuid);else if(this.isMesh||this.isLine||this.isPoints){s.geometry=a(e.geometries,this.geometry);const o=this.geometry.parameters;if(o!==void 0&&o.shapes!==void 0){const l=o.shapes;if(Array.isArray(l))for(let c=0,h=l.length;c<h;c++){const d=l[c];a(e.shapes,d)}else a(e.shapes,l)}}if(this.isSkinnedMesh&&(s.bindMode=this.bindMode,s.bindMatrix=this.bindMatrix.toArray(),this.skeleton!==void 0&&(a(e.skeletons,this.skeleton),s.skeleton=this.skeleton.uuid)),this.material!==void 0)if(Array.isArray(this.material)){const o=[];for(let l=0,c=this.material.length;l<c;l++)o.push(a(e.materials,this.material[l]));s.material=o}else s.material=a(e.materials,this.material);if(this.children.length>0){s.children=[];for(let o=0;o<this.children.length;o++)s.children.push(this.children[o].toJSON(e).object)}if(this.animations.length>0){s.animations=[];for(let o=0;o<this.animations.length;o++){const l=this.animations[o];s.animations.push(a(e.animations,l))}}if(t){const o=r(e.geometries),l=r(e.materials),c=r(e.textures),h=r(e.images),d=r(e.shapes),u=r(e.skeletons),f=r(e.animations),g=r(e.nodes);o.length>0&&(n.geometries=o),l.length>0&&(n.materials=l),c.length>0&&(n.textures=c),h.length>0&&(n.images=h),d.length>0&&(n.shapes=d),u.length>0&&(n.skeletons=u),f.length>0&&(n.animations=f),g.length>0&&(n.nodes=g)}return n.object=s,n;function r(o){const l=[];for(const c in o){const h=o[c];delete h.metadata,l.push(h)}return l}}clone(e){return new this.constructor().copy(this,e)}copy(e,t=!0){if(this.name=e.name,this.up.copy(e.up),this.position.copy(e.position),this.rotation.order=e.rotation.order,this.quaternion.copy(e.quaternion),this.scale.copy(e.scale),this.pivot=e.pivot!==null?e.pivot.clone():null,this.matrix.copy(e.matrix),this.matrixWorld.copy(e.matrixWorld),this.matrixAutoUpdate=e.matrixAutoUpdate,this.matrixWorldAutoUpdate=e.matrixWorldAutoUpdate,this.matrixWorldNeedsUpdate=e.matrixWorldNeedsUpdate,this.layers.mask=e.layers.mask,this.visible=e.visible,this.castShadow=e.castShadow,this.receiveShadow=e.receiveShadow,this.frustumCulled=e.frustumCulled,this.renderOrder=e.renderOrder,this.static=e.static,this.animations=e.animations.slice(),this.userData=JSON.parse(JSON.stringify(e.userData)),t===!0)for(let n=0;n<e.children.length;n++){const s=e.children[n];this.add(s.clone())}return this}dispose(){this.dispatchEvent({type:"dispose"})}}At.DEFAULT_UP=new F(0,1,0);At.DEFAULT_MATRIX_AUTO_UPDATE=!0;At.DEFAULT_MATRIX_WORLD_AUTO_UPDATE=!0;class mi extends At{constructor(){super(),this.isGroup=!0,this.type="Group"}}const Sb={type:"move"};class Ul{constructor(){this._targetRay=null,this._grip=null,this._hand=null}getHandSpace(){return this._hand===null&&(this._hand=new mi,this._hand.matrixAutoUpdate=!1,this._hand.visible=!1,this._hand.joints={},this._hand.inputState={pinching:!1}),this._hand}getTargetRaySpace(){return this._targetRay===null&&(this._targetRay=new mi,this._targetRay.matrixAutoUpdate=!1,this._targetRay.visible=!1,this._targetRay.hasLinearVelocity=!1,this._targetRay.linearVelocity=new F,this._targetRay.hasAngularVelocity=!1,this._targetRay.angularVelocity=new F),this._targetRay}getGripSpace(){return this._grip===null&&(this._grip=new mi,this._grip.matrixAutoUpdate=!1,this._grip.visible=!1,this._grip.hasLinearVelocity=!1,this._grip.linearVelocity=new F,this._grip.hasAngularVelocity=!1,this._grip.angularVelocity=new F,this._grip.eventsEnabled=!1),this._grip}dispatchEvent(e){return this._targetRay!==null&&this._targetRay.dispatchEvent(e),this._grip!==null&&this._grip.dispatchEvent(e),this._hand!==null&&this._hand.dispatchEvent(e),this}connect(e){if(e&&e.hand){const t=this._hand;if(t)for(const n of e.hand.values())this._getHandJoint(t,n)}return this.dispatchEvent({type:"connected",data:e}),this}disconnect(e){return this.dispatchEvent({type:"disconnected",data:e}),this._targetRay!==null&&(this._targetRay.visible=!1),this._grip!==null&&(this._grip.visible=!1),this._hand!==null&&(this._hand.visible=!1),this}update(e,t,n){let s=null,a=null,r=null;const o=this._targetRay,l=this._grip,c=this._hand;if(e&&t.session.visibilityState!=="visible-blurred"){if(c&&e.hand){r=!0;for(const v of e.hand.values()){const m=t.getJointPose(v,n),p=this._getHandJoint(c,v);m!==null&&(p.matrix.fromArray(m.transform.matrix),p.matrix.decompose(p.position,p.quaternion,p.scale),p.matrixWorldNeedsUpdate=!0,p.jointRadius=m.radius),p.visible=m!==null}const h=c.joints["index-finger-tip"],d=c.joints["thumb-tip"],u=h.position.distanceTo(d.position),f=.02,g=.005;c.inputState.pinching&&u>f+g?(c.inputState.pinching=!1,this.dispatchEvent({type:"pinchend",handedness:e.handedness,target:this})):!c.inputState.pinching&&u<=f-g&&(c.inputState.pinching=!0,this.dispatchEvent({type:"pinchstart",handedness:e.handedness,target:this}))}else l!==null&&e.gripSpace&&(a=t.getPose(e.gripSpace,n),a!==null&&(l.matrix.fromArray(a.transform.matrix),l.matrix.decompose(l.position,l.quaternion,l.scale),l.matrixWorldNeedsUpdate=!0,a.linearVelocity?(l.hasLinearVelocity=!0,l.linearVelocity.copy(a.linearVelocity)):l.hasLinearVelocity=!1,a.angularVelocity?(l.hasAngularVelocity=!0,l.angularVelocity.copy(a.angularVelocity)):l.hasAngularVelocity=!1,l.eventsEnabled&&l.dispatchEvent({type:"gripUpdated",data:e,target:this})));o!==null&&(s=t.getPose(e.targetRaySpace,n),s===null&&a!==null&&(s=a),s!==null&&(o.matrix.fromArray(s.transform.matrix),o.matrix.decompose(o.position,o.quaternion,o.scale),o.matrixWorldNeedsUpdate=!0,s.linearVelocity?(o.hasLinearVelocity=!0,o.linearVelocity.copy(s.linearVelocity)):o.hasLinearVelocity=!1,s.angularVelocity?(o.hasAngularVelocity=!0,o.angularVelocity.copy(s.angularVelocity)):o.hasAngularVelocity=!1,this.dispatchEvent(Sb)))}return o!==null&&(o.visible=s!==null),l!==null&&(l.visible=a!==null),c!==null&&(c.visible=r!==null),this}_getHandJoint(e,t){if(e.joints[t.jointName]===void 0){const n=new mi;n.matrixAutoUpdate=!1,n.visible=!1,e.joints[t.jointName]=n,e.add(n)}return e.joints[t.jointName]}}const Jp={aliceblue:15792383,antiquewhite:16444375,aqua:65535,aquamarine:8388564,azure:15794175,beige:16119260,bisque:16770244,black:0,blanchedalmond:16772045,blue:255,blueviolet:9055202,brown:10824234,burlywood:14596231,cadetblue:6266528,chartreuse:8388352,chocolate:13789470,coral:16744272,cornflowerblue:6591981,cornsilk:16775388,crimson:14423100,cyan:65535,darkblue:139,darkcyan:35723,darkgoldenrod:12092939,darkgray:11119017,darkgreen:25600,darkgrey:11119017,darkkhaki:12433259,darkmagenta:9109643,darkolivegreen:5597999,darkorange:16747520,darkorchid:10040012,darkred:9109504,darksalmon:15308410,darkseagreen:9419919,darkslateblue:4734347,darkslategray:3100495,darkslategrey:3100495,darkturquoise:52945,darkviolet:9699539,deeppink:16716947,deepskyblue:49151,dimgray:6908265,dimgrey:6908265,dodgerblue:2003199,firebrick:11674146,floralwhite:16775920,forestgreen:2263842,fuchsia:16711935,gainsboro:14474460,ghostwhite:16316671,gold:16766720,goldenrod:14329120,gray:8421504,green:32768,greenyellow:11403055,grey:8421504,honeydew:15794160,hotpink:16738740,indianred:13458524,indigo:4915330,ivory:16777200,khaki:15787660,lavender:15132410,lavenderblush:16773365,lawngreen:8190976,lemonchiffon:16775885,lightblue:11393254,lightcoral:15761536,lightcyan:14745599,lightgoldenrodyellow:16448210,lightgray:13882323,lightgreen:9498256,lightgrey:13882323,lightpink:16758465,lightsalmon:16752762,lightseagreen:2142890,lightskyblue:8900346,lightslategray:7833753,lightslategrey:7833753,lightsteelblue:11584734,lightyellow:16777184,lime:65280,limegreen:3329330,linen:16445670,magenta:16711935,maroon:8388608,mediumaquamarine:6737322,mediumblue:205,mediumorchid:12211667,mediumpurple:9662683,mediumseagreen:3978097,mediumslateblue:8087790,mediumspringgreen:64154,mediumturquoise:4772300,mediumvioletred:13047173,midnightblue:1644912,mintcream:16121850,mistyrose:16770273,moccasin:16770229,navajowhite:16768685,navy:128,oldlace:16643558,olive:8421376,olivedrab:7048739,orange:16753920,orangered:16729344,orchid:14315734,palegoldenrod:15657130,palegreen:10025880,paleturquoise:11529966,palevioletred:14381203,papayawhip:16773077,peachpuff:16767673,peru:13468991,pink:16761035,plum:14524637,powderblue:11591910,purple:8388736,rebeccapurple:6697881,red:16711680,rosybrown:12357519,royalblue:4286945,saddlebrown:9127187,salmon:16416882,sandybrown:16032864,seagreen:3050327,seashell:16774638,sienna:10506797,silver:12632256,skyblue:8900331,slateblue:6970061,slategray:7372944,slategrey:7372944,snow:16775930,springgreen:65407,steelblue:4620980,tan:13808780,teal:32896,thistle:14204888,tomato:16737095,turquoise:4251856,violet:15631086,wheat:16113331,white:16777215,whitesmoke:16119285,yellow:16776960,yellowgreen:10145074},Ji={h:0,s:0,l:0},Gr={h:0,s:0,l:0};function Ol(i,e,t){return t<0&&(t+=1),t>1&&(t-=1),t<1/6?i+(e-i)*6*t:t<1/2?e:t<2/3?i+(e-i)*6*(2/3-t):i}class He{constructor(e,t,n){return this.isColor=!0,this.r=1,this.g=1,this.b=1,this.set(e,t,n)}set(e,t,n){if(t===void 0&&n===void 0){const s=e;s&&s.isColor?this.copy(s):typeof s=="number"?this.setHex(s):typeof s=="string"&&this.setStyle(s)}else this.setRGB(e,t,n);return this}setScalar(e){return this.r=e,this.g=e,this.b=e,this}setHex(e,t=zt){return e=Math.floor(e),this.r=(e>>16&255)/255,this.g=(e>>8&255)/255,this.b=(e&255)/255,ct.colorSpaceToWorking(this,t),this}setRGB(e,t,n,s=ct.workingColorSpace){return this.r=e,this.g=t,this.b=n,ct.colorSpaceToWorking(this,s),this}setHSL(e,t,n,s=ct.workingColorSpace){if(e=nd(e,1),t=it(t,0,1),n=it(n,0,1),t===0)this.r=this.g=this.b=n;else{const a=n<=.5?n*(1+t):n+t-n*t,r=2*n-a;this.r=Ol(r,a,e+1/3),this.g=Ol(r,a,e),this.b=Ol(r,a,e-1/3)}return ct.colorSpaceToWorking(this,s),this}setStyle(e,t=zt){function n(a){a!==void 0&&parseFloat(a)<1&&Oe("Color: Alpha component of "+e+" will be ignored.")}let s;if(s=/^(\w+)\(([^\)]*)\)/.exec(e)){let a;const r=s[1],o=s[2];switch(r){case"rgb":case"rgba":if(a=/^\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(a[4]),this.setRGB(Math.min(255,parseInt(a[1],10))/255,Math.min(255,parseInt(a[2],10))/255,Math.min(255,parseInt(a[3],10))/255,t);if(a=/^\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(a[4]),this.setRGB(Math.min(100,parseFloat(a[1]))/100,Math.min(100,parseFloat(a[2]))/100,Math.min(100,parseFloat(a[3]))/100,t);break;case"hsl":case"hsla":if(a=/^\s*([+-]?(?:\d+(?:\.\d+)?|\.\d+))\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*,\s*(\d+(?:\.\d+)?|\.\d+)\%\s*(?:,\s*(\d+(?:\.\d+)?|\.\d+)\s*)?$/.exec(o))return n(a[4]),this.setHSL(parseFloat(a[1])/360,parseFloat(a[2])/100,parseFloat(a[3])/100,t);break;default:Oe("Color: Unknown color model "+e)}}else if(s=/^\#([A-Fa-f\d]+)$/.exec(e)){const a=s[1],r=a.length;if(r===3)return this.setRGB(parseInt(a.charAt(0),16)/15,parseInt(a.charAt(1),16)/15,parseInt(a.charAt(2),16)/15,t);if(r===6)return this.setHex(parseInt(a,16),t);Oe("Color: Invalid hex color "+e)}else if(e&&e.length>0)return this.setColorName(e,t);return this}setColorName(e,t=zt){const n=Jp[e.toLowerCase()];return n!==void 0?this.setHex(n,t):Oe("Color: Unknown color "+e),this}clone(){return new this.constructor(this.r,this.g,this.b)}copy(e){return this.r=e.r,this.g=e.g,this.b=e.b,this}copySRGBToLinear(e){return this.r=qi(e.r),this.g=qi(e.g),this.b=qi(e.b),this}copyLinearToSRGB(e){return this.r=fa(e.r),this.g=fa(e.g),this.b=fa(e.b),this}convertSRGBToLinear(){return this.copySRGBToLinear(this),this}convertLinearToSRGB(){return this.copyLinearToSRGB(this),this}getHex(e=zt){return ct.workingToColorSpace(dn.copy(this),e),Math.round(it(dn.r*255,0,255))*65536+Math.round(it(dn.g*255,0,255))*256+Math.round(it(dn.b*255,0,255))}getHexString(e=zt){return("000000"+this.getHex(e).toString(16)).slice(-6)}getHSL(e,t=ct.workingColorSpace){ct.workingToColorSpace(dn.copy(this),t);const n=dn.r,s=dn.g,a=dn.b,r=Math.max(n,s,a),o=Math.min(n,s,a);let l,c;const h=(o+r)/2;if(o===r)l=0,c=0;else{const d=r-o;switch(c=h<=.5?d/(r+o):d/(2-r-o),r){case n:l=(s-a)/d+(s<a?6:0);break;case s:l=(a-n)/d+2;break;case a:l=(n-s)/d+4;break}l/=6}return e.h=l,e.s=c,e.l=h,e}getRGB(e,t=ct.workingColorSpace){return ct.workingToColorSpace(dn.copy(this),t),e.r=dn.r,e.g=dn.g,e.b=dn.b,e}getStyle(e=zt){ct.workingToColorSpace(dn.copy(this),e);const t=dn.r,n=dn.g,s=dn.b;return e!==zt?`color(${e} ${t.toFixed(3)} ${n.toFixed(3)} ${s.toFixed(3)})`:`rgb(${Math.round(t*255)},${Math.round(n*255)},${Math.round(s*255)})`}offsetHSL(e,t,n){return this.getHSL(Ji),this.setHSL(Ji.h+e,Ji.s+t,Ji.l+n)}add(e){return this.r+=e.r,this.g+=e.g,this.b+=e.b,this}addColors(e,t){return this.r=e.r+t.r,this.g=e.g+t.g,this.b=e.b+t.b,this}addScalar(e){return this.r+=e,this.g+=e,this.b+=e,this}sub(e){return this.r=Math.max(0,this.r-e.r),this.g=Math.max(0,this.g-e.g),this.b=Math.max(0,this.b-e.b),this}multiply(e){return this.r*=e.r,this.g*=e.g,this.b*=e.b,this}multiplyScalar(e){return this.r*=e,this.g*=e,this.b*=e,this}lerp(e,t){return this.r+=(e.r-this.r)*t,this.g+=(e.g-this.g)*t,this.b+=(e.b-this.b)*t,this}lerpColors(e,t,n){return this.r=e.r+(t.r-e.r)*n,this.g=e.g+(t.g-e.g)*n,this.b=e.b+(t.b-e.b)*n,this}lerpHSL(e,t){this.getHSL(Ji),e.getHSL(Gr);const n=cr(Ji.h,Gr.h,t),s=cr(Ji.s,Gr.s,t),a=cr(Ji.l,Gr.l,t);return this.setHSL(n,s,a),this}setFromVector3(e){return this.r=e.x,this.g=e.y,this.b=e.z,this}applyMatrix3(e){const t=this.r,n=this.g,s=this.b,a=e.elements;return this.r=a[0]*t+a[3]*n+a[6]*s,this.g=a[1]*t+a[4]*n+a[7]*s,this.b=a[2]*t+a[5]*n+a[8]*s,this}equals(e){return e.r===this.r&&e.g===this.g&&e.b===this.b}fromArray(e,t=0){return this.r=e[t],this.g=e[t+1],this.b=e[t+2],this}toArray(e=[],t=0){return e[t]=this.r,e[t+1]=this.g,e[t+2]=this.b,e}fromBufferAttribute(e,t){return this.r=e.getX(t),this.g=e.getY(t),this.b=e.getZ(t),this}toJSON(){return this.getHex()}*[Symbol.iterator](){yield this.r,yield this.g,yield this.b}}const dn=new He;He.NAMES=Jp;class od{constructor(e,t=25e-5){this.isFogExp2=!0,this.name="",this.color=new He(e),this.density=t}clone(){return new od(this.color,this.density)}toJSON(){return{type:"FogExp2",name:this.name,color:this.color.getHex(),density:this.density}}}class Mb extends At{constructor(){super(),this.isScene=!0,this.type="Scene",this.background=null,this.environment=null,this.fog=null,this.backgroundBlurriness=0,this.backgroundIntensity=1,this.backgroundRotation=new os,this.environmentIntensity=1,this.environmentRotation=new os,this.overrideMaterial=null,typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}copy(e,t){return super.copy(e,t),this.background=e.background!==null?e.background.clone():null,this.environment=e.environment!==null?e.environment.clone():null,this.fog=e.fog!==null?e.fog.clone():null,this.backgroundBlurriness=e.backgroundBlurriness,this.backgroundIntensity=e.backgroundIntensity,this.backgroundRotation.copy(e.backgroundRotation),this.environmentIntensity=e.environmentIntensity,this.environmentRotation.copy(e.environmentRotation),this.overrideMaterial=e.overrideMaterial!==null?e.overrideMaterial.clone():null,this.matrixAutoUpdate=e.matrixAutoUpdate,this}toJSON(e){const t=super.toJSON(e);return this.fog!==null&&(t.object.fog=this.fog.toJSON()),t.object.backgroundBlurriness=this.backgroundBlurriness,t.object.backgroundIntensity=this.backgroundIntensity,t.object.backgroundRotation=this.backgroundRotation.toArray(),t.object.environmentIntensity=this.environmentIntensity,t.object.environmentRotation=this.environmentRotation.toArray(),t}}const Jn=new F,Ri=new F,kl=new F,Ci=new F,zs=new F,Gs=new F,Tu=new F,Bl=new F,zl=new F,Gl=new F,Hl=new Ct,Vl=new Ct,Wl=new Ct;class Gn{constructor(e=new F,t=new F,n=new F){this.a=e,this.b=t,this.c=n}static getNormal(e,t,n,s){s.subVectors(n,t),Jn.subVectors(e,t),s.cross(Jn);const a=s.lengthSq();return a>0?s.multiplyScalar(1/Math.sqrt(a)):s.set(0,0,0)}static getBarycoord(e,t,n,s,a){Jn.subVectors(s,t),Ri.subVectors(n,t),kl.subVectors(e,t);const r=Jn.dot(Jn),o=Jn.dot(Ri),l=Jn.dot(kl),c=Ri.dot(Ri),h=Ri.dot(kl),d=r*c-o*o;if(d===0)return a.set(0,0,0),null;const u=1/d,f=(c*l-o*h)*u,g=(r*h-o*l)*u;return a.set(1-f-g,g,f)}static containsPoint(e,t,n,s){return this.getBarycoord(e,t,n,s,Ci)===null?!1:Ci.x>=0&&Ci.y>=0&&Ci.x+Ci.y<=1}static getInterpolation(e,t,n,s,a,r,o,l){return this.getBarycoord(e,t,n,s,Ci)===null?(l.x=0,l.y=0,"z"in l&&(l.z=0),"w"in l&&(l.w=0),null):(l.setScalar(0),l.addScaledVector(a,Ci.x),l.addScaledVector(r,Ci.y),l.addScaledVector(o,Ci.z),l)}static getInterpolatedAttribute(e,t,n,s,a,r){return Hl.setScalar(0),Vl.setScalar(0),Wl.setScalar(0),Hl.fromBufferAttribute(e,t),Vl.fromBufferAttribute(e,n),Wl.fromBufferAttribute(e,s),r.setScalar(0),r.addScaledVector(Hl,a.x),r.addScaledVector(Vl,a.y),r.addScaledVector(Wl,a.z),r}static isFrontFacing(e,t,n,s){return Jn.subVectors(n,t),Ri.subVectors(e,t),Jn.cross(Ri).dot(s)<0}set(e,t,n){return this.a.copy(e),this.b.copy(t),this.c.copy(n),this}setFromPointsAndIndices(e,t,n,s){return this.a.copy(e[t]),this.b.copy(e[n]),this.c.copy(e[s]),this}setFromAttributeAndIndices(e,t,n,s){return this.a.fromBufferAttribute(e,t),this.b.fromBufferAttribute(e,n),this.c.fromBufferAttribute(e,s),this}clone(){return new this.constructor().copy(this)}copy(e){return this.a.copy(e.a),this.b.copy(e.b),this.c.copy(e.c),this}getArea(){return Jn.subVectors(this.c,this.b),Ri.subVectors(this.a,this.b),Jn.cross(Ri).length()*.5}getMidpoint(e){return e.addVectors(this.a,this.b).add(this.c).multiplyScalar(1/3)}getNormal(e){return Gn.getNormal(this.a,this.b,this.c,e)}getPlane(e){return e.setFromCoplanarPoints(this.a,this.b,this.c)}getBarycoord(e,t){return Gn.getBarycoord(e,this.a,this.b,this.c,t)}getInterpolation(e,t,n,s,a){return Gn.getInterpolation(e,this.a,this.b,this.c,t,n,s,a)}containsPoint(e){return Gn.containsPoint(e,this.a,this.b,this.c)}isFrontFacing(e){return Gn.isFrontFacing(this.a,this.b,this.c,e)}intersectsBox(e){return e.intersectsTriangle(this)}closestPointToPoint(e,t){const n=this.a,s=this.b,a=this.c;let r,o;zs.subVectors(s,n),Gs.subVectors(a,n),Bl.subVectors(e,n);const l=zs.dot(Bl),c=Gs.dot(Bl);if(l<=0&&c<=0)return t.copy(n);zl.subVectors(e,s);const h=zs.dot(zl),d=Gs.dot(zl);if(h>=0&&d<=h)return t.copy(s);const u=l*d-h*c;if(u<=0&&l>=0&&h<=0&&l-h>0)return r=l/(l-h),t.copy(n).addScaledVector(zs,r);Gl.subVectors(e,a);const f=zs.dot(Gl),g=Gs.dot(Gl);if(g>=0&&f<=g)return t.copy(a);const v=f*c-l*g;if(v<=0&&c>=0&&g<=0)return o=c/(c-g),t.copy(n).addScaledVector(Gs,o);const m=h*g-f*d;if(m<=0&&d-h>=0&&f-g>=0)return Tu.subVectors(a,s),o=(d-h)/(d-h+(f-g)),t.copy(s).addScaledVector(Tu,o);const p=1/(m+v+u);return r=v*p,o=u*p,t.copy(n).addScaledVector(zs,r).addScaledVector(Gs,o)}equals(e){return e.a.equals(this.a)&&e.b.equals(this.b)&&e.c.equals(this.c)}}class jn{constructor(e=new F(1/0,1/0,1/0),t=new F(-1/0,-1/0,-1/0)){this.isBox3=!0,this.min=e,this.max=t}set(e,t){return this.min.copy(e),this.max.copy(t),this}setFromArray(e){this.makeEmpty();for(let t=0,n=e.length;t<n;t+=3)this.expandByPoint($n.fromArray(e,t));return this}setFromBufferAttribute(e){this.makeEmpty();for(let t=0,n=e.count;t<n;t++)this.expandByPoint($n.fromBufferAttribute(e,t));return this}setFromPoints(e){this.makeEmpty();for(let t=0,n=e.length;t<n;t++)this.expandByPoint(e[t]);return this}setFromCenterAndSize(e,t){const n=$n.copy(t).multiplyScalar(.5);return this.min.copy(e).sub(n),this.max.copy(e).add(n),this}setFromObject(e,t=!1){return this.makeEmpty(),this.expandByObject(e,t)}clone(){return new this.constructor().copy(this)}copy(e){return this.min.copy(e.min),this.max.copy(e.max),this}makeEmpty(){return this.min.x=this.min.y=this.min.z=1/0,this.max.x=this.max.y=this.max.z=-1/0,this}isEmpty(){return this.max.x<this.min.x||this.max.y<this.min.y||this.max.z<this.min.z}getCenter(e){return this.isEmpty()?e.set(0,0,0):e.addVectors(this.min,this.max).multiplyScalar(.5)}getSize(e){return this.isEmpty()?e.set(0,0,0):e.subVectors(this.max,this.min)}expandByPoint(e){return this.min.min(e),this.max.max(e),this}expandByVector(e){return this.min.sub(e),this.max.add(e),this}expandByScalar(e){return this.min.addScalar(-e),this.max.addScalar(e),this}expandByObject(e,t=!1){e.updateWorldMatrix(!1,!1);const n=e.geometry;if(n!==void 0){const a=n.getAttribute("position");if(t===!0&&a!==void 0&&e.isInstancedMesh!==!0&&e.isBatchedMesh!==!0)for(let r=0,o=a.count;r<o;r++)e.isMesh===!0?e.getVertexPosition(r,$n):$n.fromBufferAttribute(a,r),$n.applyMatrix4(e.matrixWorld),this.expandByPoint($n);else e.boundingBox!==void 0?(e.boundingBox===null&&e.computeBoundingBox(),Hr.copy(e.boundingBox)):(n.boundingBox===null&&n.computeBoundingBox(),Hr.copy(n.boundingBox)),Hr.applyMatrix4(e.matrixWorld),this.union(Hr)}const s=e.children;for(let a=0,r=s.length;a<r;a++)this.expandByObject(s[a],t);return this}containsPoint(e){return e.x>=this.min.x&&e.x<=this.max.x&&e.y>=this.min.y&&e.y<=this.max.y&&e.z>=this.min.z&&e.z<=this.max.z}containsBox(e){return this.min.x<=e.min.x&&e.max.x<=this.max.x&&this.min.y<=e.min.y&&e.max.y<=this.max.y&&this.min.z<=e.min.z&&e.max.z<=this.max.z}getParameter(e,t){return t.set((e.x-this.min.x)/(this.max.x-this.min.x),(e.y-this.min.y)/(this.max.y-this.min.y),(e.z-this.min.z)/(this.max.z-this.min.z))}intersectsBox(e){return e.max.x>=this.min.x&&e.min.x<=this.max.x&&e.max.y>=this.min.y&&e.min.y<=this.max.y&&e.max.z>=this.min.z&&e.min.z<=this.max.z}intersectsSphere(e){return this.clampPoint(e.center,$n),$n.distanceToSquared(e.center)<=e.radius*e.radius}intersectsPlane(e){let t,n;return e.normal.x>0?(t=e.normal.x*this.min.x,n=e.normal.x*this.max.x):(t=e.normal.x*this.max.x,n=e.normal.x*this.min.x),e.normal.y>0?(t+=e.normal.y*this.min.y,n+=e.normal.y*this.max.y):(t+=e.normal.y*this.max.y,n+=e.normal.y*this.min.y),e.normal.z>0?(t+=e.normal.z*this.min.z,n+=e.normal.z*this.max.z):(t+=e.normal.z*this.max.z,n+=e.normal.z*this.min.z),t<=-e.constant&&n>=-e.constant}intersectsTriangle(e){if(this.isEmpty())return!1;this.getCenter(Na),Vr.subVectors(this.max,Na),Hs.subVectors(e.a,Na),Vs.subVectors(e.b,Na),Ws.subVectors(e.c,Na),$i.subVectors(Vs,Hs),Zi.subVectors(Ws,Vs),fs.subVectors(Hs,Ws);let t=[0,-$i.z,$i.y,0,-Zi.z,Zi.y,0,-fs.z,fs.y,$i.z,0,-$i.x,Zi.z,0,-Zi.x,fs.z,0,-fs.x,-$i.y,$i.x,0,-Zi.y,Zi.x,0,-fs.y,fs.x,0];return!ql(t,Hs,Vs,Ws,Vr)||(t=[1,0,0,0,1,0,0,0,1],!ql(t,Hs,Vs,Ws,Vr))?!1:(Wr.crossVectors($i,Zi),t=[Wr.x,Wr.y,Wr.z],ql(t,Hs,Vs,Ws,Vr))}clampPoint(e,t){return t.copy(e).clamp(this.min,this.max)}distanceToPoint(e){return this.clampPoint(e,$n).distanceTo(e)}getBoundingSphere(e){return this.isEmpty()?e.makeEmpty():(this.getCenter(e.center),e.radius=this.getSize($n).length()*.5),e}intersect(e){return this.min.max(e.min),this.max.min(e.max),this.isEmpty()&&this.makeEmpty(),this}union(e){return this.min.min(e.min),this.max.max(e.max),this}applyMatrix4(e){return this.isEmpty()?this:(Pi[0].set(this.min.x,this.min.y,this.min.z).applyMatrix4(e),Pi[1].set(this.min.x,this.min.y,this.max.z).applyMatrix4(e),Pi[2].set(this.min.x,this.max.y,this.min.z).applyMatrix4(e),Pi[3].set(this.min.x,this.max.y,this.max.z).applyMatrix4(e),Pi[4].set(this.max.x,this.min.y,this.min.z).applyMatrix4(e),Pi[5].set(this.max.x,this.min.y,this.max.z).applyMatrix4(e),Pi[6].set(this.max.x,this.max.y,this.min.z).applyMatrix4(e),Pi[7].set(this.max.x,this.max.y,this.max.z).applyMatrix4(e),this.setFromPoints(Pi),this)}translate(e){return this.min.add(e),this.max.add(e),this}equals(e){return e.min.equals(this.min)&&e.max.equals(this.max)}toJSON(){return{min:this.min.toArray(),max:this.max.toArray()}}fromJSON(e){return this.min.fromArray(e.min),this.max.fromArray(e.max),this}}const Pi=[new F,new F,new F,new F,new F,new F,new F,new F],$n=new F,Hr=new jn,Hs=new F,Vs=new F,Ws=new F,$i=new F,Zi=new F,fs=new F,Na=new F,Vr=new F,Wr=new F,ps=new F;function ql(i,e,t,n,s){for(let a=0,r=i.length-3;a<=r;a+=3){ps.fromArray(i,a);const o=s.x*Math.abs(ps.x)+s.y*Math.abs(ps.y)+s.z*Math.abs(ps.z),l=e.dot(ps),c=t.dot(ps),h=n.dot(ps);if(Math.max(-Math.max(l,c,h),Math.min(l,c,h))>o)return!1}return!0}const Bi=yb();function yb(){const i=new ArrayBuffer(4),e=new Float32Array(i),t=new Uint32Array(i),n=new Uint32Array(512),s=new Uint32Array(512);for(let l=0;l<256;++l){const c=l-127;c<-27?(n[l]=0,n[l|256]=32768,s[l]=24,s[l|256]=24):c<-14?(n[l]=1024>>-c-14,n[l|256]=1024>>-c-14|32768,s[l]=-c-1,s[l|256]=-c-1):c<=15?(n[l]=c+15<<10,n[l|256]=c+15<<10|32768,s[l]=13,s[l|256]=13):c<128?(n[l]=31744,n[l|256]=64512,s[l]=24,s[l|256]=24):(n[l]=31744,n[l|256]=64512,s[l]=13,s[l|256]=13)}const a=new Uint32Array(2048),r=new Uint32Array(64),o=new Uint32Array(64);for(let l=1;l<1024;++l){let c=l<<13,h=0;for(;(c&8388608)===0;)c<<=1,h-=8388608;c&=-8388609,h+=947912704,a[l]=c|h}for(let l=1024;l<2048;++l)a[l]=939524096+(l-1024<<13);for(let l=1;l<31;++l)r[l]=l<<23;r[31]=1199570944,r[32]=2147483648;for(let l=33;l<63;++l)r[l]=2147483648+(l-32<<23);r[63]=3347054592;for(let l=1;l<64;++l)l!==32&&(o[l]=1024);return{floatView:e,uint32View:t,baseTable:n,shiftTable:s,mantissaTable:a,exponentTable:r,offsetTable:o}}function wb(i){Math.abs(i)>65504&&Oe("DataUtils.toHalfFloat(): Value out of range."),i=it(i,-65504,65504),Bi.floatView[0]=i;const e=Bi.uint32View[0],t=e>>23&511;return Bi.baseTable[t]+((e&8388607)>>Bi.shiftTable[t])}function Tb(i){const e=i>>10;return Bi.uint32View[0]=Bi.mantissaTable[Bi.offsetTable[e]+(i&1023)]+Bi.exponentTable[e],Bi.floatView[0]}class qr{static toHalfFloat(e){return wb(e)}static fromHalfFloat(e){return Tb(e)}}const Bt=new F,Xr=new ye;let Eb=0;class wn extends cs{constructor(e,t,n=!1){if(super(),Array.isArray(e))throw new TypeError("THREE.BufferAttribute: array should be a Typed Array.");this.isBufferAttribute=!0,Object.defineProperty(this,"id",{value:Eb++}),this.name="",this.array=e,this.itemSize=t,this.count=e!==void 0?e.length/t:0,this.normalized=n,this.usage=Xp,this.updateRanges=[],this.gpuType=Mn,this.version=0,this._normalizationScale=e!==void 0?dl(e):void 0}onUploadCallback(){}set needsUpdate(e){e===!0&&this.version++}setUsage(e){return this.usage=e,this}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}copy(e){return this.name=e.name,this.array=new e.array.constructor(e.array),this.itemSize=e.itemSize,this.count=e.count,this.normalized=e.normalized,this.usage=e.usage,this.gpuType=e.gpuType,this._normalizationScale=e._normalizationScale,this}copyAt(e,t,n){e*=this.itemSize,n*=t.itemSize;for(let s=0,a=this.itemSize;s<a;s++)this.array[e+s]=t.array[n+s];return this}copyArray(e){return this.array.set(e),this}applyMatrix3(e){if(this.itemSize===2)for(let t=0,n=this.count;t<n;t++)Xr.fromBufferAttribute(this,t),Xr.applyMatrix3(e),this.setXY(t,Xr.x,Xr.y);else if(this.itemSize===3)for(let t=0,n=this.count;t<n;t++)Bt.fromBufferAttribute(this,t),Bt.applyMatrix3(e),this.setXYZ(t,Bt.x,Bt.y,Bt.z);return this}applyMatrix4(e){for(let t=0,n=this.count;t<n;t++)Bt.fromBufferAttribute(this,t),Bt.applyMatrix4(e),this.setXYZ(t,Bt.x,Bt.y,Bt.z);return this}applyNormalMatrix(e){for(let t=0,n=this.count;t<n;t++)Bt.fromBufferAttribute(this,t),Bt.applyNormalMatrix(e),this.setXYZ(t,Bt.x,Bt.y,Bt.z);return this}transformDirection(e){for(let t=0,n=this.count;t<n;t++)Bt.fromBufferAttribute(this,t),Bt.transformDirection(e),this.setXYZ(t,Bt.x,Bt.y,Bt.z);return this}set(e,t=0){return this.array.set(e,t),this}getComponent(e,t){let n=this.array[e*this.itemSize+t];return this.normalized&&(n=this._denormalize(n)),n}setComponent(e,t,n){return this.normalized&&(n=this._normalize(n)),this.array[e*this.itemSize+t]=n,this}getX(e){let t=this.array[e*this.itemSize];return this.normalized&&(t=this._denormalize(t)),t}setX(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize]=t,this}getY(e){let t=this.array[e*this.itemSize+1];return this.normalized&&(t=this._denormalize(t)),t}setY(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+1]=t,this}getZ(e){let t=this.array[e*this.itemSize+2];return this.normalized&&(t=this._denormalize(t)),t}setZ(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+2]=t,this}getW(e){let t=this.array[e*this.itemSize+3];return this.normalized&&(t=this._denormalize(t)),t}setW(e,t){return this.normalized&&(t=this._normalize(t)),this.array[e*this.itemSize+3]=t,this}setXY(e,t,n){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n)),this.array[e+0]=t,this.array[e+1]=n,this}setXYZ(e,t,n,s){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s)),this.array[e+0]=t,this.array[e+1]=n,this.array[e+2]=s,this}setXYZW(e,t,n,s,a){return e*=this.itemSize,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s),a=this._normalize(a)),this.array[e+0]=t,this.array[e+1]=n,this.array[e+2]=s,this.array[e+3]=a,this}onUpload(e){return this.onUploadCallback=e,this}clone(){return new this.constructor(this.array,this.itemSize).copy(this)}toJSON(){const e={itemSize:this.itemSize,type:this.array.constructor.name,array:Array.from(this.array),normalized:this.normalized};return e.name=this.name,e.usage=this.usage,e.gpuType=this.gpuType,e}dispose(){this.dispatchEvent({type:"dispose"})}_denormalize(e){const t=this._normalizationScale;return t!==void 0?Math.max(e/t,-1):id(e,this.array)}_normalize(e){const t=this._normalizationScale;return t!==void 0?Math.round(e*t):sd(e,this.array)}}class $p extends wn{constructor(e,t,n){super(new Uint16Array(e),t,n)}}class Zp extends wn{constructor(e,t,n){super(new Uint32Array(e),t,n)}}class Pt extends wn{constructor(e,t,n){super(new Float32Array(e),t,n)}}const Ab=new jn,Fa=new F,Xl=new F;class wi{constructor(e=new F,t=-1){this.isSphere=!0,this.center=e,this.radius=t}set(e,t){return this.center.copy(e),this.radius=t,this}setFromPoints(e,t){const n=this.center;t!==void 0?n.copy(t):Ab.setFromPoints(e).getCenter(n);let s=0;for(let a=0,r=e.length;a<r;a++)s=Math.max(s,n.distanceToSquared(e[a]));return this.radius=Math.sqrt(s),this}copy(e){return this.center.copy(e.center),this.radius=e.radius,this}isEmpty(){return this.radius<0}makeEmpty(){return this.center.set(0,0,0),this.radius=-1,this}containsPoint(e){return e.distanceToSquared(this.center)<=this.radius*this.radius}distanceToPoint(e){return e.distanceTo(this.center)-this.radius}intersectsSphere(e){const t=this.radius+e.radius;return e.center.distanceToSquared(this.center)<=t*t}intersectsBox(e){return e.intersectsSphere(this)}intersectsPlane(e){return Math.abs(e.distanceToPoint(this.center))<=this.radius}clampPoint(e,t){const n=this.center.distanceToSquared(e);return t.copy(e),n>this.radius*this.radius&&(t.sub(this.center).normalize(),t.multiplyScalar(this.radius).add(this.center)),t}getBoundingBox(e){return this.isEmpty()?(e.makeEmpty(),e):(e.set(this.center,this.center),e.expandByScalar(this.radius),e)}applyMatrix4(e){return this.center.applyMatrix4(e),this.radius=this.radius*e.getMaxScaleOnAxis(),this}translate(e){return this.center.add(e),this}expandByPoint(e){if(this.isEmpty())return this.center.copy(e),this.radius=0,this;Fa.subVectors(e,this.center);const t=Fa.lengthSq();if(t>this.radius*this.radius){const n=Math.sqrt(t),s=(n-this.radius)*.5;this.center.addScaledVector(Fa,s/n),this.radius+=s}return this}union(e){return e.isEmpty()?this:this.isEmpty()?(this.copy(e),this):(this.center.equals(e.center)===!0?this.radius=Math.max(this.radius,e.radius):(Xl.subVectors(e.center,this.center).setLength(e.radius),this.expandByPoint(Fa.copy(e.center).add(Xl)),this.expandByPoint(Fa.copy(e.center).sub(Xl))),this)}equals(e){return e.center.equals(this.center)&&e.radius===this.radius}clone(){return new this.constructor().copy(this)}toJSON(){return{radius:this.radius,center:this.center.toArray()}}fromJSON(e){return this.radius=e.radius,this.center.fromArray(e.center),this}}let Rb=0;const Un=new je,jl=new At,qs=new F,Rn=new jn,Ua=new jn,Zt=new F;class nn extends cs{constructor(){super(),this.isBufferGeometry=!0,Object.defineProperty(this,"id",{value:Rb++}),this.uuid=yi(),this.name="",this.type="BufferGeometry",this.index=null,this.indirect=null,this.indirectOffset=0,this.attributes={},this.morphAttributes={},this.morphTargetsRelative=!1,this.groups=[],this.boundingBox=null,this.boundingSphere=null,this.drawRange={start:0,count:1/0},this.userData={},this._transformed=!1}getIndex(){return this.index}setIndex(e){return Array.isArray(e)?this.index=new(V1(e)?Zp:$p)(e,1):this.index=e,this}setIndirect(e,t=0){return this.indirect=e,this.indirectOffset=t,this}getIndirect(){return this.indirect}getAttribute(e){return this.attributes[e]}setAttribute(e,t){return this.attributes[e]=t,this}deleteAttribute(e){return delete this.attributes[e],this}hasAttribute(e){return this.attributes[e]!==void 0}addGroup(e,t,n=0){this.groups.push({start:e,count:t,materialIndex:n})}clearGroups(){this.groups=[]}setDrawRange(e,t){this.drawRange.start=e,this.drawRange.count=t}applyMatrix4(e){const t=this.attributes.position;t!==void 0&&(t.applyMatrix4(e),t.needsUpdate=!0);const n=this.attributes.normal;if(n!==void 0){const a=new $e().getNormalMatrix(e);n.applyNormalMatrix(a),n.needsUpdate=!0}const s=this.attributes.tangent;return s!==void 0&&(s.transformDirection(e),s.needsUpdate=!0),this.boundingBox!==null&&this.computeBoundingBox(),this.boundingSphere!==null&&this.computeBoundingSphere(),this._transformed=!0,this}applyQuaternion(e){return Un.makeRotationFromQuaternion(e),this.applyMatrix4(Un),this}rotateX(e){return Un.makeRotationX(e),this.applyMatrix4(Un),this}rotateY(e){return Un.makeRotationY(e),this.applyMatrix4(Un),this}rotateZ(e){return Un.makeRotationZ(e),this.applyMatrix4(Un),this}translate(e,t,n){return Un.makeTranslation(e,t,n),this.applyMatrix4(Un),this}scale(e,t,n){return Un.makeScale(e,t,n),this.applyMatrix4(Un),this}lookAt(e){return jl.lookAt(e),jl.updateMatrix(),this.applyMatrix4(jl.matrix),this}center(){return this.computeBoundingBox(),this.boundingBox.getCenter(qs).negate(),this.translate(qs.x,qs.y,qs.z),this}setFromPoints(e){const t=this.getAttribute("position");if(t===void 0){const n=[];for(let s=0,a=e.length;s<a;s++){const r=e[s];n.push(r.x,r.y,r.z||0)}this.setAttribute("position",new Pt(n,3))}else{const n=Math.min(e.length,t.count);for(let s=0;s<n;s++){const a=e[s];t.setXYZ(s,a.x,a.y,a.z||0)}e.length>t.count&&Oe("BufferGeometry: Buffer size too small for points data. Use .dispose() and create a new geometry."),t.needsUpdate=!0}return this}computeBoundingBox(){this.boundingBox===null&&(this.boundingBox=new jn);const e=this.attributes.position,t=this.morphAttributes.position;if(e&&e.isGLBufferAttribute){qe("BufferGeometry.computeBoundingBox(): GLBufferAttribute requires a manual bounding box.",this),this.boundingBox.set(new F(-1/0,-1/0,-1/0),new F(1/0,1/0,1/0));return}if(e!==void 0){if(this.boundingBox.setFromBufferAttribute(e),t)for(let n=0,s=t.length;n<s;n++){const a=t[n];Rn.setFromBufferAttribute(a),this.morphTargetsRelative?(Zt.addVectors(this.boundingBox.min,Rn.min),this.boundingBox.expandByPoint(Zt),Zt.addVectors(this.boundingBox.max,Rn.max),this.boundingBox.expandByPoint(Zt)):(this.boundingBox.expandByPoint(Rn.min),this.boundingBox.expandByPoint(Rn.max))}}else this.boundingBox.makeEmpty();(isNaN(this.boundingBox.min.x)||isNaN(this.boundingBox.min.y)||isNaN(this.boundingBox.min.z))&&qe('BufferGeometry.computeBoundingBox(): Computed min/max have NaN values. The "position" attribute is likely to have NaN values.',this)}computeBoundingSphere(){this.boundingSphere===null&&(this.boundingSphere=new wi);const e=this.attributes.position,t=this.morphAttributes.position;if(e&&e.isGLBufferAttribute){qe("BufferGeometry.computeBoundingSphere(): GLBufferAttribute requires a manual bounding sphere.",this),this.boundingSphere.set(new F,1/0);return}if(e){const n=this.boundingSphere.center;if(Rn.setFromBufferAttribute(e),t)for(let a=0,r=t.length;a<r;a++){const o=t[a];Ua.setFromBufferAttribute(o),this.morphTargetsRelative?(Zt.addVectors(Rn.min,Ua.min),Rn.expandByPoint(Zt),Zt.addVectors(Rn.max,Ua.max),Rn.expandByPoint(Zt)):(Rn.expandByPoint(Ua.min),Rn.expandByPoint(Ua.max))}Rn.getCenter(n);let s=0;for(let a=0,r=e.count;a<r;a++)Zt.fromBufferAttribute(e,a),s=Math.max(s,n.distanceToSquared(Zt));if(t)for(let a=0,r=t.length;a<r;a++){const o=t[a],l=this.morphTargetsRelative;for(let c=0,h=o.count;c<h;c++)Zt.fromBufferAttribute(o,c),l&&(qs.fromBufferAttribute(e,c),Zt.add(qs)),s=Math.max(s,n.distanceToSquared(Zt))}this.boundingSphere.radius=Math.sqrt(s),isNaN(this.boundingSphere.radius)&&qe('BufferGeometry.computeBoundingSphere(): Computed radius is NaN. The "position" attribute is likely to have NaN values.',this)}}computeTangents(){const e=this.index,t=this.attributes;if(e===null||t.position===void 0||t.normal===void 0||t.uv===void 0){qe("BufferGeometry: .computeTangents() failed. Missing required attributes (index, position, normal or uv)");return}const n=t.position,s=t.normal,a=t.uv;let r=this.getAttribute("tangent");(r===void 0||r.count!==n.count)&&(r=new wn(new Float32Array(4*n.count),4),this.setAttribute("tangent",r));const o=[],l=[],c=new Uint8Array(n.count);for(let D=0;D<n.count;D++)o[D]=new F,l[D]=new F;const h=new F,d=new F,u=new F,f=new ye,g=new ye,v=new ye,m=new F,p=new F;function _(D,R,C){c[D]=c[R]=c[C]=1,h.fromBufferAttribute(n,D),d.fromBufferAttribute(n,R),u.fromBufferAttribute(n,C),f.fromBufferAttribute(a,D),g.fromBufferAttribute(a,R),v.fromBufferAttribute(a,C),d.sub(h),u.sub(h),g.sub(f),v.sub(f);const I=1/(g.x*v.y-v.x*g.y);isFinite(I)&&(m.copy(d).multiplyScalar(v.y).addScaledVector(u,-g.y).multiplyScalar(I),p.copy(u).multiplyScalar(g.x).addScaledVector(d,-v.x).multiplyScalar(I),o[D].add(m),o[R].add(m),o[C].add(m),l[D].add(p),l[R].add(p),l[C].add(p))}let M=this.groups;M.length===0&&(M=[{start:0,count:e.count}]);for(let D=0,R=M.length;D<R;++D){const C=M[D],I=C.start,O=C.count;for(let P=I,z=I+O;P<z;P+=3)_(e.getX(P+0),e.getX(P+1),e.getX(P+2))}const x=new F,E=new F,T=new F,b=new F;function S(D){T.fromBufferAttribute(s,D),b.copy(T);const R=o[D];x.copy(R),x.sub(T.multiplyScalar(T.dot(R))).normalize(),E.crossVectors(b,R);const I=E.dot(l[D])<0?-1:1;r.setXYZW(D,x.x,x.y,x.z,I)}for(let D=0,R=n.count;D<R;++D)c[D]&&S(D);this._transformed=!0}computeVertexNormals(){const e=this.index,t=this.getAttribute("position");if(t!==void 0){let n=this.getAttribute("normal");if(n===void 0||n.count!==t.count)n=new wn(new Float32Array(t.count*3),3),this.setAttribute("normal",n);else for(let u=0,f=n.count;u<f;u++)n.setXYZ(u,0,0,0);const s=new F,a=new F,r=new F,o=new F,l=new F,c=new F,h=new F,d=new F;if(e)for(let u=0,f=e.count;u<f;u+=3){const g=e.getX(u+0),v=e.getX(u+1),m=e.getX(u+2);s.fromBufferAttribute(t,g),a.fromBufferAttribute(t,v),r.fromBufferAttribute(t,m),h.subVectors(r,a),d.subVectors(s,a),h.cross(d),o.fromBufferAttribute(n,g),l.fromBufferAttribute(n,v),c.fromBufferAttribute(n,m),o.add(h),l.add(h),c.add(h),n.setXYZ(g,o.x,o.y,o.z),n.setXYZ(v,l.x,l.y,l.z),n.setXYZ(m,c.x,c.y,c.z)}else for(let u=0,f=t.count;u<f;u+=3)s.fromBufferAttribute(t,u+0),a.fromBufferAttribute(t,u+1),r.fromBufferAttribute(t,u+2),h.subVectors(r,a),d.subVectors(s,a),h.cross(d),n.setXYZ(u+0,h.x,h.y,h.z),n.setXYZ(u+1,h.x,h.y,h.z),n.setXYZ(u+2,h.x,h.y,h.z);this.normalizeNormals(),n.needsUpdate=!0}}normalizeNormals(){const e=this.attributes.normal;for(let t=0,n=e.count;t<n;t++)Zt.fromBufferAttribute(e,t),Zt.normalize(),e.setXYZ(t,Zt.x,Zt.y,Zt.z)}toNonIndexed(){function e(o,l){const c=o.array,h=o.itemSize,d=o.normalized,u=new c.constructor(l.length*h);let f=0,g=0;for(let v=0,m=l.length;v<m;v++){o.isInterleavedBufferAttribute?f=l[v]*o.data.stride+o.offset:f=l[v]*h;for(let p=0;p<h;p++)u[g++]=c[f++]}return new wn(u,h,d)}if(this.index===null)return Oe("BufferGeometry.toNonIndexed(): BufferGeometry is already non-indexed."),this;const t=new nn,n=this.index.array,s=this.attributes;for(const o in s){const l=s[o],c=e(l,n);t.setAttribute(o,c)}const a=this.morphAttributes;for(const o in a){const l=[],c=a[o];for(let h=0,d=c.length;h<d;h++){const u=c[h],f=e(u,n);l.push(f)}t.morphAttributes[o]=l}t.morphTargetsRelative=this.morphTargetsRelative;const r=this.groups;for(let o=0,l=r.length;o<l;o++){const c=r[o];t.addGroup(c.start,c.count,c.materialIndex)}return t}toJSON(){const e={metadata:{version:4.7,type:"BufferGeometry",generator:"BufferGeometry.toJSON"}};if(e.uuid=this.uuid,e.type=this.parameters!==void 0&&this._transformed===!0?"BufferGeometry":this.type,e.name=this.name,Object.keys(this.userData).length>0&&(e.userData=this.userData),this.parameters!==void 0&&this._transformed!==!0){const l=this.parameters;for(const c in l)l[c]!==void 0&&(e[c]=l[c]);return e}e.data={attributes:{}};const t=this.index;t!==null&&(e.data.index={type:t.array.constructor.name,array:Array.prototype.slice.call(t.array)});const n=this.attributes;for(const l in n){const c=n[l];e.data.attributes[l]=c.toJSON(e.data)}const s={};let a=!1;for(const l in this.morphAttributes){const c=this.morphAttributes[l],h=[];for(let d=0,u=c.length;d<u;d++){const f=c[d];h.push(f.toJSON(e.data))}h.length>0&&(s[l]=h,a=!0)}a&&(e.data.morphAttributes=s,e.data.morphTargetsRelative=this.morphTargetsRelative);const r=this.groups;r.length>0&&(e.data.groups=JSON.parse(JSON.stringify(r)));const o=this.boundingSphere;return o!==null&&(e.data.boundingSphere=o.toJSON()),e}clone(){return new this.constructor().copy(this)}copy(e){this.index=null,this.attributes={},this.morphAttributes={},this.groups=[],this.boundingBox=null,this.boundingSphere=null;const t={};this.name=e.name;const n=e.index;n!==null&&this.setIndex(n.clone());const s=e.attributes;for(const c in s){const h=s[c];this.setAttribute(c,h.clone(t))}const a=e.morphAttributes;for(const c in a){const h=[],d=a[c];for(let u=0,f=d.length;u<f;u++)h.push(d[u].clone(t));this.morphAttributes[c]=h}this.morphTargetsRelative=e.morphTargetsRelative;const r=e.groups;for(let c=0,h=r.length;c<h;c++){const d=r[c];this.addGroup(d.start,d.count,d.materialIndex)}const o=e.boundingBox;o!==null&&(this.boundingBox=o.clone());const l=e.boundingSphere;return l!==null&&(this.boundingSphere=l.clone()),this.drawRange.start=e.drawRange.start,this.drawRange.count=e.drawRange.count,this.userData=e.userData,this._transformed=e._transformed,this}dispose(){this.dispatchEvent({type:"dispose"})}}class Qp{constructor(e,t){this.isInterleavedBuffer=!0,this.array=e,this.stride=t,this.count=e!==void 0?e.length/t:0,this.usage=Xp,this.updateRanges=[],this.version=0,this.uuid=yi()}onUploadCallback(){}set needsUpdate(e){e===!0&&this.version++}setUsage(e){return this.usage=e,this}addUpdateRange(e,t){this.updateRanges.push({start:e,count:t})}clearUpdateRanges(){this.updateRanges.length=0}copy(e){return this.array=new e.array.constructor(e.array),this.count=e.count,this.stride=e.stride,this.usage=e.usage,this}copyAt(e,t,n){e*=this.stride,n*=t.stride;for(let s=0,a=this.stride;s<a;s++)this.array[e+s]=t.array[n+s];return this}set(e,t=0){return this.array.set(e,t),this}clone(e){e.arrayBuffers===void 0&&(e.arrayBuffers={});const t=Eu(this.array);e.arrayBuffers[t]===void 0&&(e.arrayBuffers[t]=this.array.slice(0).buffer);const n=new this.array.constructor(e.arrayBuffers[t]),s=new this.constructor(n,this.stride);return s.setUsage(this.usage),s}onUpload(e){return this.onUploadCallback=e,this}toJSON(e){e.arrayBuffers===void 0&&(e.arrayBuffers={});const t=Eu(this.array);e.arrayBuffers[t]===void 0&&(e.arrayBuffers[t]=Array.from(new Uint32Array(this.array.slice(0).buffer)));const n={uuid:this.uuid,buffer:t,type:this.array.constructor.name,stride:this.stride};return n.usage=this.usage,n}}function Eu(i){return i.buffer._uuid===void 0&&(i.buffer._uuid=yi()),i.byteOffset===0&&i.byteLength===i.buffer.byteLength?i.buffer._uuid:i.buffer._uuid+":"+i.byteOffset+":"+i.byteLength}const fn=new F;class Tr{constructor(e,t,n,s=!1){this.isInterleavedBufferAttribute=!0,this.name="",this.data=e,this.itemSize=t,this.offset=n,this.normalized=s,this._normalizationScale=e!==void 0?dl(e.array):void 0}get count(){return this.data.count}get array(){return this.data.array}set needsUpdate(e){this.data.needsUpdate=e}applyMatrix4(e){for(let t=0,n=this.data.count;t<n;t++)fn.fromBufferAttribute(this,t),fn.applyMatrix4(e),this.setXYZ(t,fn.x,fn.y,fn.z);return this}applyNormalMatrix(e){for(let t=0,n=this.count;t<n;t++)fn.fromBufferAttribute(this,t),fn.applyNormalMatrix(e),this.setXYZ(t,fn.x,fn.y,fn.z);return this}transformDirection(e){for(let t=0,n=this.count;t<n;t++)fn.fromBufferAttribute(this,t),fn.transformDirection(e),this.setXYZ(t,fn.x,fn.y,fn.z);return this}getComponent(e,t){let n=this.array[e*this.data.stride+this.offset+t];return this.normalized&&(n=this._denormalize(n)),n}setComponent(e,t,n){return this.normalized&&(n=this._normalize(n)),this.data.array[e*this.data.stride+this.offset+t]=n,this}setX(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset]=t,this}setY(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+1]=t,this}setZ(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+2]=t,this}setW(e,t){return this.normalized&&(t=this._normalize(t)),this.data.array[e*this.data.stride+this.offset+3]=t,this}getX(e){let t=this.data.array[e*this.data.stride+this.offset];return this.normalized&&(t=this._denormalize(t)),t}getY(e){let t=this.data.array[e*this.data.stride+this.offset+1];return this.normalized&&(t=this._denormalize(t)),t}getZ(e){let t=this.data.array[e*this.data.stride+this.offset+2];return this.normalized&&(t=this._denormalize(t)),t}getW(e){let t=this.data.array[e*this.data.stride+this.offset+3];return this.normalized&&(t=this._denormalize(t)),t}setXY(e,t,n){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n)),this.data.array[e+0]=t,this.data.array[e+1]=n,this}setXYZ(e,t,n,s){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s)),this.data.array[e+0]=t,this.data.array[e+1]=n,this.data.array[e+2]=s,this}setXYZW(e,t,n,s,a){return e=e*this.data.stride+this.offset,this.normalized&&(t=this._normalize(t),n=this._normalize(n),s=this._normalize(s),a=this._normalize(a)),this.data.array[e+0]=t,this.data.array[e+1]=n,this.data.array[e+2]=s,this.data.array[e+3]=a,this}clone(e){if(e===void 0){Jo("InterleavedBufferAttribute.clone(): Cloning an interleaved buffer attribute will de-interleave buffer data.");const t=[];for(let n=0;n<this.count;n++){const s=n*this.data.stride+this.offset;for(let a=0;a<this.itemSize;a++)t.push(this.data.array[s+a])}return new wn(new this.array.constructor(t),this.itemSize,this.normalized)}else return e.interleavedBuffers===void 0&&(e.interleavedBuffers={}),e.interleavedBuffers[this.data.uuid]===void 0&&(e.interleavedBuffers[this.data.uuid]=this.data.clone(e)),new Tr(e.interleavedBuffers[this.data.uuid],this.itemSize,this.offset,this.normalized)}toJSON(e){if(e===void 0){Jo("InterleavedBufferAttribute.toJSON(): Serializing an interleaved buffer attribute will de-interleave buffer data.");const t=[];for(let n=0;n<this.count;n++){const s=n*this.data.stride+this.offset;for(let a=0;a<this.itemSize;a++)t.push(this.data.array[s+a])}return{itemSize:this.itemSize,type:this.array.constructor.name,array:t,normalized:this.normalized}}else return e.interleavedBuffers===void 0&&(e.interleavedBuffers={}),e.interleavedBuffers[this.data.uuid]===void 0&&(e.interleavedBuffers[this.data.uuid]=this.data.toJSON(e)),{isInterleavedBufferAttribute:!0,itemSize:this.itemSize,data:this.data.uuid,offset:this.offset,normalized:this.normalized}}_denormalize(e){const t=this._normalizationScale;return t!==void 0?Math.max(e/t,-1):id(e,this.data.array)}_normalize(e){const t=this._normalizationScale;return t!==void 0?Math.round(e*t):sd(e,this.data.array)}}const Kl=new F,Cb=new F,Pb=new $e;class ki{constructor(e=new F(1,0,0),t=0){this.isPlane=!0,this.normal=e,this.constant=t}set(e,t){return this.normal.copy(e),this.constant=t,this}setComponents(e,t,n,s){return this.normal.set(e,t,n),this.constant=s,this}setFromNormalAndCoplanarPoint(e,t){return this.normal.copy(e),this.constant=-t.dot(this.normal),this}setFromCoplanarPoints(e,t,n){const s=Kl.subVectors(n,t).cross(Cb.subVectors(e,t)).normalize();return this.setFromNormalAndCoplanarPoint(s,e),this}copy(e){return this.normal.copy(e.normal),this.constant=e.constant,this}normalize(){const e=1/this.normal.length();return this.normal.multiplyScalar(e),this.constant*=e,this}negate(){return this.constant*=-1,this.normal.negate(),this}distanceToPoint(e){return this.normal.dot(e)+this.constant}distanceToSphere(e){return this.distanceToPoint(e.center)-e.radius}projectPoint(e,t){return t.copy(e).addScaledVector(this.normal,-this.distanceToPoint(e))}intersectLine(e,t,n=!0){const s=e.delta(Kl),a=this.normal.dot(s);if(a===0)return this.distanceToPoint(e.start)===0?t.copy(e.start):null;const r=-(e.start.dot(this.normal)+this.constant)/a;return n===!0&&(r<0||r>1)?null:t.copy(e.start).addScaledVector(s,r)}intersectsLine(e){const t=this.distanceToPoint(e.start),n=this.distanceToPoint(e.end);return t<0&&n>0||n<0&&t>0}intersectsBox(e){return e.intersectsPlane(this)}intersectsSphere(e){return e.intersectsPlane(this)}coplanarPoint(e){return e.copy(this.normal).multiplyScalar(-this.constant)}applyMatrix4(e,t){const n=t||Pb.getNormalMatrix(e),s=this.coplanarPoint(Kl).applyMatrix4(e),a=this.normal.applyMatrix3(n).normalize();return this.constant=-s.dot(a),this}translate(e){return this.constant-=e.dot(this.normal),this}equals(e){return e.normal.equals(this.normal)&&e.constant===this.constant}clone(){return new this.constructor().copy(this)}toJSON(){return{normal:this.normal.toArray(),constant:this.constant}}fromJSON(e){return this.normal.fromArray(e.normal),this.constant=e.constant,this}}let Db=0;class qn extends cs{constructor(){super(),this.isMaterial=!0,Object.defineProperty(this,"id",{value:Db++}),this.uuid=yi(),this.name="",this.type="Material",this.blending=or,this.side=as,this.vertexColors=!1,this.opacity=1,this.transparent=!1,this.alphaHash=!1,this.blendSrc=Ep,this.blendDst=Ap,this.blendEquation=ui,this.blendSrcAlpha=null,this.blendDstAlpha=null,this.blendEquationAlpha=null,this.blendColor=new He(0,0,0),this.blendAlpha=0,this.depthFunc=gr,this.depthTest=!0,this.depthWrite=!0,this.stencilWriteMask=255,this.stencilFunc=O1,this.stencilRef=0,this.stencilFuncMask=255,this.stencilFail=Pl,this.stencilZFail=Pl,this.stencilZPass=Pl,this.stencilWrite=!1,this.clippingPlanes=null,this.clipIntersection=!1,this.clipShadows=!1,this.shadowSide=null,this.colorWrite=!0,this.precision=null,this.polygonOffset=!1,this.polygonOffsetFactor=0,this.polygonOffsetUnits=0,this.dithering=!1,this.alphaToCoverage=!1,this.premultipliedAlpha=!1,this.forceSinglePass=!1,this.allowOverride=!0,this.visible=!0,this.toneMapped=!0,this.userData={},this.version=0,this._alphaTest=0}get alphaTest(){return this._alphaTest}set alphaTest(e){this._alphaTest>0!=e>0&&this.version++,this._alphaTest=e}onBeforeRender(){}onBeforeCompile(){}customProgramCacheKey(){return this.onBeforeCompile.toString()}setValues(e){if(e!==void 0)for(const t in e){const n=e[t];if(n===void 0){Oe(`Material: parameter '${t}' has value of undefined.`);continue}const s=this[t];if(s===void 0){Oe(`Material: '${t}' is not a property of THREE.${this.type}.`);continue}s&&s.isColor?s.set(n):s&&s.isVector2&&n&&n.isVector2||s&&s.isEuler&&n&&n.isEuler||s&&s.isVector3&&n&&n.isVector3?s.copy(n):this[t]=n}}toJSON(e){const t=e===void 0||typeof e=="string";t&&(e={textures:{},images:{}});const n={metadata:{version:4.7,type:"Material",generator:"Material.toJSON"}};n.uuid=this.uuid,n.type=this.type,n.blending=this.blending,n.side=this.side,n.shadowSide=this.shadowSide,n.vertexColors=this.vertexColors,n.opacity=this.opacity,n.transparent=this.transparent,n.blendSrc=this.blendSrc,n.blendDst=this.blendDst,n.blendEquation=this.blendEquation,n.blendSrcAlpha=this.blendSrcAlpha,n.blendDstAlpha=this.blendDstAlpha,n.blendEquationAlpha=this.blendEquationAlpha,n.blendColor=this.blendColor.getHex(),n.blendAlpha=this.blendAlpha,n.depthFunc=this.depthFunc,n.depthTest=this.depthTest,n.depthWrite=this.depthWrite,n.colorWrite=this.colorWrite,n.clipIntersection=this.clipIntersection,n.clipShadows=this.clipShadows,n.stencilWriteMask=this.stencilWriteMask,n.stencilFunc=this.stencilFunc,n.stencilRef=this.stencilRef,n.stencilFuncMask=this.stencilFuncMask,n.stencilFail=this.stencilFail,n.stencilZFail=this.stencilZFail,n.stencilZPass=this.stencilZPass,n.stencilWrite=this.stencilWrite,n.polygonOffset=this.polygonOffset,n.polygonOffsetFactor=this.polygonOffsetFactor,n.polygonOffsetUnits=this.polygonOffsetUnits,n.dithering=this.dithering,n.alphaTest=this.alphaTest,n.alphaHash=this.alphaHash,n.alphaToCoverage=this.alphaToCoverage,n.premultipliedAlpha=this.premultipliedAlpha,n.forceSinglePass=this.forceSinglePass,n.allowOverride=this.allowOverride,n.visible=this.visible,n.toneMapped=this.toneMapped,n.name=this.name,this.color&&this.color.isColor&&(n.color=this.color.getHex()),this.roughness!==void 0&&(n.roughness=this.roughness),this.metalness!==void 0&&(n.metalness=this.metalness),this.sheen!==void 0&&(n.sheen=this.sheen),this.sheenColor&&this.sheenColor.isColor&&(n.sheenColor=this.sheenColor.getHex()),this.sheenRoughness!==void 0&&(n.sheenRoughness=this.sheenRoughness),this.emissive&&this.emissive.isColor&&(n.emissive=this.emissive.getHex()),this.emissiveIntensity!==void 0&&(n.emissiveIntensity=this.emissiveIntensity),this.specular&&this.specular.isColor&&(n.specular=this.specular.getHex()),this.specularIntensity!==void 0&&(n.specularIntensity=this.specularIntensity),this.specularColor&&this.specularColor.isColor&&(n.specularColor=this.specularColor.getHex()),this.shininess!==void 0&&(n.shininess=this.shininess),this.clearcoat!==void 0&&(n.clearcoat=this.clearcoat),this.clearcoatRoughness!==void 0&&(n.clearcoatRoughness=this.clearcoatRoughness),this.diffuseRoughness!==void 0&&(n.diffuseRoughness=this.diffuseRoughness),this.diffuseRoughnessMap&&this.diffuseRoughnessMap.isTexture&&(n.diffuseRoughnessMap=this.diffuseRoughnessMap.toJSON(e).uuid),this.clearcoatMap&&this.clearcoatMap.isTexture&&(n.clearcoatMap=this.clearcoatMap.toJSON(e).uuid),this.clearcoatRoughnessMap&&this.clearcoatRoughnessMap.isTexture&&(n.clearcoatRoughnessMap=this.clearcoatRoughnessMap.toJSON(e).uuid),this.clearcoatNormalMap&&this.clearcoatNormalMap.isTexture&&(n.clearcoatNormalMap=this.clearcoatNormalMap.toJSON(e).uuid,n.clearcoatNormalScale=this.clearcoatNormalScale.toArray()),this.sheenColorMap&&this.sheenColorMap.isTexture&&(n.sheenColorMap=this.sheenColorMap.toJSON(e).uuid),this.sheenRoughnessMap&&this.sheenRoughnessMap.isTexture&&(n.sheenRoughnessMap=this.sheenRoughnessMap.toJSON(e).uuid),this.dispersion!==void 0&&(n.dispersion=this.dispersion),this.retroreflectivity!==void 0&&(n.retroreflectivity=this.retroreflectivity),this.iridescence!==void 0&&(n.iridescence=this.iridescence),this.iridescenceIOR!==void 0&&(n.iridescenceIOR=this.iridescenceIOR),this.iridescenceThicknessMinimum!==void 0&&(n.iridescenceThicknessMinimum=this.iridescenceThicknessMinimum),this.iridescenceThicknessMaximum!==void 0&&(n.iridescenceThicknessMaximum=this.iridescenceThicknessMaximum),this.iridescenceMap&&this.iridescenceMap.isTexture&&(n.iridescenceMap=this.iridescenceMap.toJSON(e).uuid),this.iridescenceThicknessMap&&this.iridescenceThicknessMap.isTexture&&(n.iridescenceThicknessMap=this.iridescenceThicknessMap.toJSON(e).uuid),this.anisotropy!==void 0&&(n.anisotropy=this.anisotropy),this.anisotropyRotation!==void 0&&(n.anisotropyRotation=this.anisotropyRotation),this.anisotropyMap&&this.anisotropyMap.isTexture&&(n.anisotropyMap=this.anisotropyMap.toJSON(e).uuid),this.map&&this.map.isTexture&&(n.map=this.map.toJSON(e).uuid),this.matcap&&this.matcap.isTexture&&(n.matcap=this.matcap.toJSON(e).uuid),this.alphaMap&&this.alphaMap.isTexture&&(n.alphaMap=this.alphaMap.toJSON(e).uuid),this.lightMap&&this.lightMap.isTexture&&(n.lightMap=this.lightMap.toJSON(e).uuid,n.lightMapIntensity=this.lightMapIntensity),this.aoMap&&this.aoMap.isTexture&&(n.aoMap=this.aoMap.toJSON(e).uuid,n.aoMapIntensity=this.aoMapIntensity),this.bumpMap&&this.bumpMap.isTexture&&(n.bumpMap=this.bumpMap.toJSON(e).uuid,n.bumpScale=this.bumpScale),this.normalMap&&this.normalMap.isTexture&&(n.normalMap=this.normalMap.toJSON(e).uuid,n.normalMapType=this.normalMapType,n.normalScale=this.normalScale.toArray()),this.displacementMap&&this.displacementMap.isTexture&&(n.displacementMap=this.displacementMap.toJSON(e).uuid,n.displacementScale=this.displacementScale,n.displacementBias=this.displacementBias),this.roughnessMap&&this.roughnessMap.isTexture&&(n.roughnessMap=this.roughnessMap.toJSON(e).uuid),this.metalnessMap&&this.metalnessMap.isTexture&&(n.metalnessMap=this.metalnessMap.toJSON(e).uuid),this.emissiveMap&&this.emissiveMap.isTexture&&(n.emissiveMap=this.emissiveMap.toJSON(e).uuid),this.specularMap&&this.specularMap.isTexture&&(n.specularMap=this.specularMap.toJSON(e).uuid),this.specularIntensityMap&&this.specularIntensityMap.isTexture&&(n.specularIntensityMap=this.specularIntensityMap.toJSON(e).uuid),this.specularColorMap&&this.specularColorMap.isTexture&&(n.specularColorMap=this.specularColorMap.toJSON(e).uuid),this.envMap&&this.envMap.isTexture&&(n.envMap=this.envMap.toJSON(e).uuid,this.combine!==void 0&&(n.combine=this.combine)),this.envMapRotation!==void 0&&(n.envMapRotation=this.envMapRotation.toArray()),this.envMapIntensity!==void 0&&(n.envMapIntensity=this.envMapIntensity),this.reflectivity!==void 0&&(n.reflectivity=this.reflectivity),this.refractionRatio!==void 0&&(n.refractionRatio=this.refractionRatio),this.gradientMap&&this.gradientMap.isTexture&&(n.gradientMap=this.gradientMap.toJSON(e).uuid),this.transmission!==void 0&&(n.transmission=this.transmission),this.transmissionMap&&this.transmissionMap.isTexture&&(n.transmissionMap=this.transmissionMap.toJSON(e).uuid),this.thickness!==void 0&&(n.thickness=this.thickness),this.thicknessMap&&this.thicknessMap.isTexture&&(n.thicknessMap=this.thicknessMap.toJSON(e).uuid),this.attenuationDistance!==void 0&&(n.attenuationDistance=this.attenuationDistance),this.attenuationColor!==void 0&&(n.attenuationColor=this.attenuationColor.getHex()),this.size!==void 0&&(n.size=this.size),this.sizeAttenuation!==void 0&&(n.sizeAttenuation=this.sizeAttenuation),Array.isArray(this.clippingPlanes)&&this.clippingPlanes.length>0&&(n.clippingPlanes=this.clippingPlanes.map(a=>a.toJSON())),this.rotation!==void 0&&(n.rotation=this.rotation),this.depthPacking!==void 0&&(n.depthPacking=this.depthPacking),this.linewidth!==void 0&&(n.linewidth=this.linewidth),this.linecap!==void 0&&(n.linecap=this.linecap),this.linejoin!==void 0&&(n.linejoin=this.linejoin),this.dashSize!==void 0&&(n.dashSize=this.dashSize),this.gapSize!==void 0&&(n.gapSize=this.gapSize),this.scale!==void 0&&(n.scale=this.scale),this.wireframe!==void 0&&(n.wireframe=this.wireframe),this.wireframeLinewidth!==void 0&&(n.wireframeLinewidth=this.wireframeLinewidth),this.wireframeLinecap!==void 0&&(n.wireframeLinecap=this.wireframeLinecap),this.wireframeLinejoin!==void 0&&(n.wireframeLinejoin=this.wireframeLinejoin),this.flatShading!==void 0&&(n.flatShading=this.flatShading),this.fog!==void 0&&(n.fog=this.fog),Object.keys(this.userData).length>0&&(n.userData=this.userData);function s(a){const r=[];for(const o in a){const l=a[o];delete l.metadata,r.push(l)}return r}if(t){const a=s(e.textures),r=s(e.images);a.length>0&&(n.textures=a),r.length>0&&(n.images=r)}return n}fromJSON(e,t){if(e.uuid!==void 0&&(this.uuid=e.uuid),e.name!==void 0&&(this.name=e.name),e.color!==void 0&&this.color!==void 0&&this.color.setHex(e.color),e.roughness!==void 0&&(this.roughness=e.roughness),e.metalness!==void 0&&(this.metalness=e.metalness),e.sheen!==void 0&&(this.sheen=e.sheen),e.sheenColor!==void 0&&(this.sheenColor=new He().setHex(e.sheenColor)),e.sheenRoughness!==void 0&&(this.sheenRoughness=e.sheenRoughness),e.emissive!==void 0&&this.emissive!==void 0&&this.emissive.setHex(e.emissive),e.specular!==void 0&&this.specular!==void 0&&this.specular.setHex(e.specular),e.specularIntensity!==void 0&&(this.specularIntensity=e.specularIntensity),e.specularColor!==void 0&&this.specularColor!==void 0&&this.specularColor.setHex(e.specularColor),e.shininess!==void 0&&(this.shininess=e.shininess),e.clearcoat!==void 0&&(this.clearcoat=e.clearcoat),e.clearcoatRoughness!==void 0&&(this.clearcoatRoughness=e.clearcoatRoughness),e.diffuseRoughness!==void 0&&(this.diffuseRoughness=e.diffuseRoughness),e.dispersion!==void 0&&(this.dispersion=e.dispersion),e.retroreflectivity!==void 0&&(this.retroreflectivity=e.retroreflectivity),e.iridescence!==void 0&&(this.iridescence=e.iridescence),e.iridescenceIOR!==void 0&&(this.iridescenceIOR=e.iridescenceIOR),e.iridescenceThicknessMinimum!==void 0&&(this.iridescenceThicknessMinimum=e.iridescenceThicknessMinimum),e.iridescenceThicknessMaximum!==void 0&&(this.iridescenceThicknessMaximum=e.iridescenceThicknessMaximum),e.iridescenceThicknessRange!==void 0&&(this.iridescenceThicknessMinimum=e.iridescenceThicknessRange[0],this.iridescenceThicknessMaximum=e.iridescenceThicknessRange[1]),e.transmission!==void 0&&(this.transmission=e.transmission),e.thickness!==void 0&&(this.thickness=e.thickness),e.attenuationDistance!==void 0&&(this.attenuationDistance=e.attenuationDistance),e.attenuationColor!==void 0&&this.attenuationColor!==void 0&&this.attenuationColor.setHex(e.attenuationColor),e.anisotropy!==void 0&&(this.anisotropy=e.anisotropy),e.anisotropyRotation!==void 0&&(this.anisotropyRotation=e.anisotropyRotation),e.fog!==void 0&&(this.fog=e.fog),e.flatShading!==void 0&&(this.flatShading=e.flatShading),e.blending!==void 0&&(this.blending=e.blending),e.combine!==void 0&&(this.combine=e.combine),e.side!==void 0&&(this.side=e.side),e.shadowSide!==void 0&&(this.shadowSide=e.shadowSide),e.opacity!==void 0&&(this.opacity=e.opacity),e.transparent!==void 0&&(this.transparent=e.transparent),e.alphaTest!==void 0&&(this.alphaTest=e.alphaTest),e.alphaHash!==void 0&&(this.alphaHash=e.alphaHash),e.depthFunc!==void 0&&(this.depthFunc=e.depthFunc),e.depthTest!==void 0&&(this.depthTest=e.depthTest),e.depthWrite!==void 0&&(this.depthWrite=e.depthWrite),e.colorWrite!==void 0&&(this.colorWrite=e.colorWrite),e.clippingPlanes!==void 0&&(this.clippingPlanes=e.clippingPlanes.map(n=>new ki().fromJSON(n))),e.clipIntersection!==void 0&&(this.clipIntersection=e.clipIntersection),e.clipShadows!==void 0&&(this.clipShadows=e.clipShadows),e.depthPacking!==void 0&&(this.depthPacking=e.depthPacking),e.blendSrc!==void 0&&(this.blendSrc=e.blendSrc),e.blendDst!==void 0&&(this.blendDst=e.blendDst),e.blendEquation!==void 0&&(this.blendEquation=e.blendEquation),e.blendSrcAlpha!==void 0&&(this.blendSrcAlpha=e.blendSrcAlpha),e.blendDstAlpha!==void 0&&(this.blendDstAlpha=e.blendDstAlpha),e.blendEquationAlpha!==void 0&&(this.blendEquationAlpha=e.blendEquationAlpha),e.blendColor!==void 0&&this.blendColor!==void 0&&this.blendColor.setHex(e.blendColor),e.blendAlpha!==void 0&&(this.blendAlpha=e.blendAlpha),e.stencilWriteMask!==void 0&&(this.stencilWriteMask=e.stencilWriteMask),e.stencilFunc!==void 0&&(this.stencilFunc=e.stencilFunc),e.stencilRef!==void 0&&(this.stencilRef=e.stencilRef),e.stencilFuncMask!==void 0&&(this.stencilFuncMask=e.stencilFuncMask),e.stencilFail!==void 0&&(this.stencilFail=e.stencilFail),e.stencilZFail!==void 0&&(this.stencilZFail=e.stencilZFail),e.stencilZPass!==void 0&&(this.stencilZPass=e.stencilZPass),e.stencilWrite!==void 0&&(this.stencilWrite=e.stencilWrite),e.wireframe!==void 0&&(this.wireframe=e.wireframe),e.wireframeLinewidth!==void 0&&(this.wireframeLinewidth=e.wireframeLinewidth),e.wireframeLinecap!==void 0&&(this.wireframeLinecap=e.wireframeLinecap),e.wireframeLinejoin!==void 0&&(this.wireframeLinejoin=e.wireframeLinejoin),e.rotation!==void 0&&(this.rotation=e.rotation),e.linewidth!==void 0&&(this.linewidth=e.linewidth),e.linecap!==void 0&&(this.linecap=e.linecap),e.linejoin!==void 0&&(this.linejoin=e.linejoin),e.dashSize!==void 0&&(this.dashSize=e.dashSize),e.gapSize!==void 0&&(this.gapSize=e.gapSize),e.scale!==void 0&&(this.scale=e.scale),e.polygonOffset!==void 0&&(this.polygonOffset=e.polygonOffset),e.polygonOffsetFactor!==void 0&&(this.polygonOffsetFactor=e.polygonOffsetFactor),e.polygonOffsetUnits!==void 0&&(this.polygonOffsetUnits=e.polygonOffsetUnits),e.dithering!==void 0&&(this.dithering=e.dithering),e.alphaToCoverage!==void 0&&(this.alphaToCoverage=e.alphaToCoverage),e.premultipliedAlpha!==void 0&&(this.premultipliedAlpha=e.premultipliedAlpha),e.forceSinglePass!==void 0&&(this.forceSinglePass=e.forceSinglePass),e.allowOverride!==void 0&&(this.allowOverride=e.allowOverride),e.visible!==void 0&&(this.visible=e.visible),e.toneMapped!==void 0&&(this.toneMapped=e.toneMapped),e.userData!==void 0&&(this.userData=e.userData),e.vertexColors!==void 0&&(typeof e.vertexColors=="number"?this.vertexColors=e.vertexColors>0:this.vertexColors=e.vertexColors),e.size!==void 0&&(this.size=e.size),e.sizeAttenuation!==void 0&&(this.sizeAttenuation=e.sizeAttenuation),e.map!==void 0&&(this.map=t[e.map]||null),e.matcap!==void 0&&(this.matcap=t[e.matcap]||null),e.alphaMap!==void 0&&(this.alphaMap=t[e.alphaMap]||null),e.bumpMap!==void 0&&(this.bumpMap=t[e.bumpMap]||null),e.bumpScale!==void 0&&(this.bumpScale=e.bumpScale),e.normalMap!==void 0&&(this.normalMap=t[e.normalMap]||null),e.normalMapType!==void 0&&(this.normalMapType=e.normalMapType),e.normalScale!==void 0){let n=e.normalScale;Array.isArray(n)===!1&&(n=[n,n]),this.normalScale=new ye().fromArray(n)}return e.displacementMap!==void 0&&(this.displacementMap=t[e.displacementMap]||null),e.displacementScale!==void 0&&(this.displacementScale=e.displacementScale),e.displacementBias!==void 0&&(this.displacementBias=e.displacementBias),e.roughnessMap!==void 0&&(this.roughnessMap=t[e.roughnessMap]||null),e.metalnessMap!==void 0&&(this.metalnessMap=t[e.metalnessMap]||null),e.emissiveMap!==void 0&&(this.emissiveMap=t[e.emissiveMap]||null),e.emissiveIntensity!==void 0&&(this.emissiveIntensity=e.emissiveIntensity),e.specularMap!==void 0&&(this.specularMap=t[e.specularMap]||null),e.specularIntensityMap!==void 0&&(this.specularIntensityMap=t[e.specularIntensityMap]||null),e.specularColorMap!==void 0&&(this.specularColorMap=t[e.specularColorMap]||null),e.envMap!==void 0&&(this.envMap=t[e.envMap]||null),e.envMapRotation!==void 0&&this.envMapRotation.fromArray(e.envMapRotation),e.envMapIntensity!==void 0&&(this.envMapIntensity=e.envMapIntensity),e.reflectivity!==void 0&&(this.reflectivity=e.reflectivity),e.refractionRatio!==void 0&&(this.refractionRatio=e.refractionRatio),e.lightMap!==void 0&&(this.lightMap=t[e.lightMap]||null),e.lightMapIntensity!==void 0&&(this.lightMapIntensity=e.lightMapIntensity),e.aoMap!==void 0&&(this.aoMap=t[e.aoMap]||null),e.aoMapIntensity!==void 0&&(this.aoMapIntensity=e.aoMapIntensity),e.gradientMap!==void 0&&(this.gradientMap=t[e.gradientMap]||null),e.clearcoatMap!==void 0&&(this.clearcoatMap=t[e.clearcoatMap]||null),e.clearcoatRoughnessMap!==void 0&&(this.clearcoatRoughnessMap=t[e.clearcoatRoughnessMap]||null),e.clearcoatNormalMap!==void 0&&(this.clearcoatNormalMap=t[e.clearcoatNormalMap]||null),e.clearcoatNormalScale!==void 0&&(this.clearcoatNormalScale=new ye().fromArray(e.clearcoatNormalScale)),e.diffuseRoughnessMap!==void 0&&(this.diffuseRoughnessMap=t[e.diffuseRoughnessMap]||null),e.iridescenceMap!==void 0&&(this.iridescenceMap=t[e.iridescenceMap]||null),e.iridescenceThicknessMap!==void 0&&(this.iridescenceThicknessMap=t[e.iridescenceThicknessMap]||null),e.transmissionMap!==void 0&&(this.transmissionMap=t[e.transmissionMap]||null),e.thicknessMap!==void 0&&(this.thicknessMap=t[e.thicknessMap]||null),e.anisotropyMap!==void 0&&(this.anisotropyMap=t[e.anisotropyMap]||null),e.sheenColorMap!==void 0&&(this.sheenColorMap=t[e.sheenColorMap]||null),e.sheenRoughnessMap!==void 0&&(this.sheenRoughnessMap=t[e.sheenRoughnessMap]||null),this}clone(){return new this.constructor().copy(this)}copy(e){this.name=e.name,this.blending=e.blending,this.side=e.side,this.vertexColors=e.vertexColors,this.opacity=e.opacity,this.transparent=e.transparent,this.blendSrc=e.blendSrc,this.blendDst=e.blendDst,this.blendEquation=e.blendEquation,this.blendSrcAlpha=e.blendSrcAlpha,this.blendDstAlpha=e.blendDstAlpha,this.blendEquationAlpha=e.blendEquationAlpha,this.blendColor.copy(e.blendColor),this.blendAlpha=e.blendAlpha,this.depthFunc=e.depthFunc,this.depthTest=e.depthTest,this.depthWrite=e.depthWrite,this.stencilWriteMask=e.stencilWriteMask,this.stencilFunc=e.stencilFunc,this.stencilRef=e.stencilRef,this.stencilFuncMask=e.stencilFuncMask,this.stencilFail=e.stencilFail,this.stencilZFail=e.stencilZFail,this.stencilZPass=e.stencilZPass,this.stencilWrite=e.stencilWrite;const t=e.clippingPlanes;let n=null;if(t!==null){const s=t.length;n=new Array(s);for(let a=0;a!==s;++a)n[a]=t[a].clone()}return this.clippingPlanes=n,this.clipIntersection=e.clipIntersection,this.clipShadows=e.clipShadows,this.shadowSide=e.shadowSide,this.colorWrite=e.colorWrite,this.precision=e.precision,this.polygonOffset=e.polygonOffset,this.polygonOffsetFactor=e.polygonOffsetFactor,this.polygonOffsetUnits=e.polygonOffsetUnits,this.dithering=e.dithering,this.alphaTest=e.alphaTest,this.alphaHash=e.alphaHash,this.alphaToCoverage=e.alphaToCoverage,this.premultipliedAlpha=e.premultipliedAlpha,this.forceSinglePass=e.forceSinglePass,this.allowOverride=e.allowOverride,this.visible=e.visible,this.toneMapped=e.toneMapped,this.userData=JSON.parse(JSON.stringify(e.userData)),this}dispose(){this.dispatchEvent({type:"dispose"})}set needsUpdate(e){e===!0&&this.version++}}class em extends qn{constructor(e){super(),this.isSpriteMaterial=!0,this.type="SpriteMaterial",this.color=new He(16777215),this.map=null,this.alphaMap=null,this.rotation=0,this.sizeAttenuation=!0,this.transparent=!0,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.alphaMap=e.alphaMap,this.rotation=e.rotation,this.sizeAttenuation=e.sizeAttenuation,this.fog=e.fog,this}}let Xs;const Oa=new F,js=new F,Ks=new F,Ys=new ye,ka=new ye,tm=new je,jr=new F,Ba=new F,Kr=new F,Au=new ye,Yl=new ye,Ru=new ye;class Lb extends At{constructor(e=new em){if(super(),this.isSprite=!0,this.type="Sprite",Xs===void 0){Xs=new nn;const t=new Float32Array([-.5,-.5,0,0,0,.5,-.5,0,1,0,.5,.5,0,1,1,-.5,.5,0,0,1]),n=new Qp(t,5);Xs.setIndex([0,1,2,0,2,3]),Xs.setAttribute("position",new Tr(n,3,0,!1)),Xs.setAttribute("uv",new Tr(n,2,3,!1))}this.geometry=Xs,this.material=e,this.center=new ye(.5,.5),this.count=1}intersectsFrustum(e){return e.intersectsSprite(this)}raycast(e,t){e.camera===null&&qe('Sprite: "Raycaster.camera" needs to be set in order to raycast against sprites.'),js.setFromMatrixScale(this.matrixWorld),tm.copy(e.camera.matrixWorld),this.modelViewMatrix.multiplyMatrices(e.camera.matrixWorldInverse,this.matrixWorld),Ks.setFromMatrixPosition(this.modelViewMatrix),e.camera.isPerspectiveCamera&&this.material.sizeAttenuation===!1&&js.multiplyScalar(-Ks.z);const n=this.material.rotation;let s,a;n!==0&&(a=Math.cos(n),s=Math.sin(n));const r=this.center;Yr(jr.set(-.5,-.5,0),Ks,r,js,s,a),Yr(Ba.set(.5,-.5,0),Ks,r,js,s,a),Yr(Kr.set(.5,.5,0),Ks,r,js,s,a),Au.set(0,0),Yl.set(1,0),Ru.set(1,1);let o=e.ray.intersectTriangle(jr,Ba,Kr,!1,Oa);if(o===null&&(Yr(Ba.set(-.5,.5,0),Ks,r,js,s,a),Yl.set(0,1),o=e.ray.intersectTriangle(jr,Kr,Ba,!1,Oa),o===null))return;const l=e.ray.origin.distanceTo(Oa);l<e.near||l>e.far||t.push({distance:l,point:Oa.clone(),uv:Gn.getInterpolation(Oa,jr,Ba,Kr,Au,Yl,Ru,new ye),face:null,object:this})}copy(e,t){return super.copy(e,t),e.center!==void 0&&this.center.copy(e.center),this.material=e.material,this}toJSON(e){const t=super.toJSON(e);return t.object.center=this.center.toArray(),t}}function Yr(i,e,t,n,s,a){Ys.subVectors(i,t).addScalar(.5).multiply(n),s!==void 0?(ka.x=a*Ys.x-s*Ys.y,ka.y=s*Ys.x+a*Ys.y):ka.copy(Ys),i.copy(e),i.x+=ka.x,i.y+=ka.y,i.applyMatrix4(tm)}const Di=new F,Jl=new F,Jr=new F,$r=new F;class Ta{constructor(e=new F,t=new F(0,0,-1)){this.origin=e,this.direction=t}set(e,t){return this.origin.copy(e),this.direction.copy(t),this}copy(e){return this.origin.copy(e.origin),this.direction.copy(e.direction),this}at(e,t){return t.copy(this.origin).addScaledVector(this.direction,e)}lookAt(e){return this.direction.copy(e).sub(this.origin).normalize(),this}recast(e){return this.origin.copy(this.at(e,Di)),this}closestPointToPoint(e,t){t.subVectors(e,this.origin);const n=t.dot(this.direction);return n<0?t.copy(this.origin):t.copy(this.origin).addScaledVector(this.direction,n)}distanceToPoint(e){return Math.sqrt(this.distanceSqToPoint(e))}distanceSqToPoint(e){const t=Di.subVectors(e,this.origin).dot(this.direction);return t<0?this.origin.distanceToSquared(e):(Di.copy(this.origin).addScaledVector(this.direction,t),Di.distanceToSquared(e))}distanceSqToSegment(e,t,n,s){Jl.copy(e).add(t).multiplyScalar(.5),Jr.copy(t).sub(e).normalize(),$r.copy(this.origin).sub(Jl);const a=e.distanceTo(t)*.5,r=-this.direction.dot(Jr),o=$r.dot(this.direction),l=-$r.dot(Jr),c=$r.lengthSq(),h=Math.abs(1-r*r);let d,u,f,g;if(h>0)if(d=r*l-o,u=r*o-l,g=a*h,d>=0)if(u>=-g)if(u<=g){const v=1/h;d*=v,u*=v,f=d*(d+r*u+2*o)+u*(r*d+u+2*l)+c}else u=a,d=Math.max(0,-(r*u+o)),f=-d*d+u*(u+2*l)+c;else u=-a,d=Math.max(0,-(r*u+o)),f=-d*d+u*(u+2*l)+c;else u<=-g?(d=Math.max(0,-(-r*a+o)),u=d>0?-a:Math.min(Math.max(-a,-l),a),f=-d*d+u*(u+2*l)+c):u<=g?(d=0,u=Math.min(Math.max(-a,-l),a),f=u*(u+2*l)+c):(d=Math.max(0,-(r*a+o)),u=d>0?a:Math.min(Math.max(-a,-l),a),f=-d*d+u*(u+2*l)+c);else u=r>0?-a:a,d=Math.max(0,-(r*u+o)),f=-d*d+u*(u+2*l)+c;return n&&n.copy(this.origin).addScaledVector(this.direction,d),s&&s.copy(Jl).addScaledVector(Jr,u),f}intersectSphere(e,t){if(e.radius<0)return null;Di.subVectors(e.center,this.origin);const n=Di.dot(this.direction),s=Di.dot(Di)-n*n,a=e.radius*e.radius;if(s>a)return null;const r=Math.sqrt(a-s),o=n-r,l=n+r;return l<0?null:o<0?this.at(l,t):this.at(o,t)}intersectsSphere(e){return e.radius<0?!1:this.distanceSqToPoint(e.center)<=e.radius*e.radius}distanceToPlane(e){const t=e.normal.dot(this.direction);if(t===0)return e.distanceToPoint(this.origin)===0?0:null;const n=-(this.origin.dot(e.normal)+e.constant)/t;return n>=0?n:null}intersectPlane(e,t){const n=this.distanceToPlane(e);return n===null?null:this.at(n,t)}intersectsPlane(e){const t=e.distanceToPoint(this.origin);return t===0||e.normal.dot(this.direction)*t<0}intersectBox(e,t){let n,s,a,r,o,l;const c=1/this.direction.x,h=1/this.direction.y,d=1/this.direction.z,u=this.origin;return c>=0?(n=(e.min.x-u.x)*c,s=(e.max.x-u.x)*c):(n=(e.max.x-u.x)*c,s=(e.min.x-u.x)*c),h>=0?(a=(e.min.y-u.y)*h,r=(e.max.y-u.y)*h):(a=(e.max.y-u.y)*h,r=(e.min.y-u.y)*h),n>r||a>s||((a>n||isNaN(n))&&(n=a),(r<s||isNaN(s))&&(s=r),d>=0?(o=(e.min.z-u.z)*d,l=(e.max.z-u.z)*d):(o=(e.max.z-u.z)*d,l=(e.min.z-u.z)*d),n>l||o>s)||((o>n||n!==n)&&(n=o),(l<s||s!==s)&&(s=l),s<0)?null:this.at(n>=0?n:s,t)}intersectsBox(e){return this.intersectBox(e,Di)!==null}intersectTriangle(e,t,n,s,a){const r=this.origin,o=this.direction,l=o.x,c=o.y,h=o.z,d=e.x-r.x,u=e.y-r.y,f=e.z-r.z,g=t.x-r.x,v=t.y-r.y,m=t.z-r.z,p=n.x-r.x,_=n.y-r.y,M=n.z-r.z,x=Math.abs(l),E=Math.abs(c),T=Math.abs(h);let b,S,D,R,C,I,O,P,z,G,B,ne;if(x>=E&&x>=T?(D=l,I=d,z=g,ne=p,l>=0?(b=c,S=h,R=u,C=f,O=v,P=m,G=_,B=M):(b=h,S=c,R=f,C=u,O=m,P=v,G=M,B=_)):E>=T?(D=c,I=u,z=v,ne=_,c>=0?(b=h,S=l,R=f,C=d,O=m,P=g,G=M,B=p):(b=l,S=h,R=d,C=f,O=g,P=m,G=p,B=M)):(D=h,I=f,z=m,ne=M,h>=0?(b=l,S=c,R=d,C=u,O=g,P=v,G=p,B=_):(b=c,S=l,R=u,C=d,O=v,P=g,G=_,B=p)),D===0)return null;const W=b/D,j=S/D,ee=1/D,de=R-W*I,Ae=C-j*I,K=O-W*z,fe=P-j*z,Se=G-W*ne,Re=B-j*ne,le=Se*fe-Re*K,Ue=de*Re-Ae*Se,ft=K*Ae-fe*de;if(s){if(le<0||Ue<0||ft<0)return null}else if((le<0||Ue<0||ft<0)&&(le>0||Ue>0||ft>0))return null;const ke=le+Ue+ft;if(ke===0)return null;const at=ee*(le*I+Ue*z+ft*ne);return(ke>0?at<0:at>0)?null:this.at(at/ke,a)}applyMatrix4(e){return this.origin.applyMatrix4(e),this.direction.transformDirection(e),this}equals(e){return e.origin.equals(this.origin)&&e.direction.equals(this.direction)}clone(){return new this.constructor().copy(this)}}class gi extends qn{constructor(e){super(),this.isMeshBasicMaterial=!0,this.type="MeshBasicMaterial",this.color=new He(16777215),this.map=null,this.lightMap=null,this.lightMapIntensity=1,this.aoMap=null,this.aoMapIntensity=1,this.specularMap=null,this.alphaMap=null,this.envMap=null,this.envMapRotation=new os,this.combine=Rp,this.reflectivity=1,this.refractionRatio=.98,this.wireframe=!1,this.wireframeLinewidth=1,this.wireframeLinecap="round",this.wireframeLinejoin="round",this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.lightMap=e.lightMap,this.lightMapIntensity=e.lightMapIntensity,this.aoMap=e.aoMap,this.aoMapIntensity=e.aoMapIntensity,this.specularMap=e.specularMap,this.alphaMap=e.alphaMap,this.envMap=e.envMap,this.envMapRotation.copy(e.envMapRotation),this.combine=e.combine,this.reflectivity=e.reflectivity,this.refractionRatio=e.refractionRatio,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.wireframeLinecap=e.wireframeLinecap,this.wireframeLinejoin=e.wireframeLinejoin,this.fog=e.fog,this}}const Cu=new je,ms=new Ta,Zr=new wi,Pu=new F,Qr=new F,eo=new F,to=new F,$l=new F,no=new F,Du=new F,io=new F;class Tt extends At{constructor(e=new nn,t=new gi){super(),this.isMesh=!0,this.type="Mesh",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.count=1,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let a=0,r=s.length;a<r;a++){const o=s[a].name||String(a);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=a}}}}getVertexPosition(e,t){const n=this.geometry,s=n.attributes.position,a=n.morphAttributes.position,r=n.morphTargetsRelative;t.fromBufferAttribute(s,e);const o=this.morphTargetInfluences;if(a&&o){no.set(0,0,0);for(let l=0,c=a.length;l<c;l++){const h=o[l],d=a[l];h!==0&&($l.fromBufferAttribute(d,e),r?no.addScaledVector($l,h):no.addScaledVector($l.sub(t),h))}t.add(no)}return t}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.material,a=this.matrixWorld;s!==void 0&&(n.boundingSphere===null&&n.computeBoundingSphere(),Zr.copy(n.boundingSphere),Zr.applyMatrix4(a),ms.copy(e.ray).recast(e.near),!(Zr.containsPoint(ms.origin)===!1&&(ms.intersectSphere(Zr,Pu)===null||ms.origin.distanceToSquared(Pu)>(e.far-e.near)**2))&&(Cu.copy(a).invert(),ms.copy(e.ray).applyMatrix4(Cu),!(n.boundingBox!==null&&ms.intersectsBox(n.boundingBox)===!1)&&this._computeIntersections(e,t,ms)))}_computeIntersections(e,t,n){let s;const a=this.geometry,r=this.material,o=a.index,l=a.attributes.position,c=a.attributes.uv,h=a.attributes.uv1,d=a.attributes.normal,u=a.groups,f=a.drawRange;if(o!==null)if(Array.isArray(r))for(let g=0,v=u.length;g<v;g++){const m=u[g],p=r[m.materialIndex],_=Math.max(m.start,f.start),M=Math.min(o.count,Math.min(m.start+m.count,f.start+f.count));for(let x=_,E=M;x<E;x+=3){const T=o.getX(x),b=o.getX(x+1),S=o.getX(x+2);s=so(this,p,e,n,c,h,d,T,b,S),s&&(s.faceIndex=Math.floor(x/3),s.face.materialIndex=m.materialIndex,t.push(s))}}else{const g=Math.max(0,f.start),v=Math.min(o.count,f.start+f.count);for(let m=g,p=v;m<p;m+=3){const _=o.getX(m),M=o.getX(m+1),x=o.getX(m+2);s=so(this,r,e,n,c,h,d,_,M,x),s&&(s.faceIndex=Math.floor(m/3),t.push(s))}}else if(l!==void 0)if(Array.isArray(r))for(let g=0,v=u.length;g<v;g++){const m=u[g],p=r[m.materialIndex],_=Math.max(m.start,f.start),M=Math.min(l.count,Math.min(m.start+m.count,f.start+f.count));for(let x=_,E=M;x<E;x+=3){const T=x,b=x+1,S=x+2;s=so(this,p,e,n,c,h,d,T,b,S),s&&(s.faceIndex=Math.floor(x/3),s.face.materialIndex=m.materialIndex,t.push(s))}}else{const g=Math.max(0,f.start),v=Math.min(l.count,f.start+f.count);for(let m=g,p=v;m<p;m+=3){const _=m,M=m+1,x=m+2;s=so(this,r,e,n,c,h,d,_,M,x),s&&(s.faceIndex=Math.floor(m/3),t.push(s))}}}}function Ib(i,e,t,n,s,a,r,o){let l;if(e.side===yn?l=n.intersectTriangle(r,a,s,!0,o):l=n.intersectTriangle(s,a,r,e.side===as,o),l===null)return null;io.copy(o),io.applyMatrix4(i.matrixWorld);const c=t.ray.origin.distanceTo(io);return c<t.near||c>t.far?null:{distance:c,point:io.clone(),object:i}}function so(i,e,t,n,s,a,r,o,l,c){i.getVertexPosition(o,Qr),i.getVertexPosition(l,eo),i.getVertexPosition(c,to);const h=Ib(i,e,t,n,Qr,eo,to,Du);if(h){const d=new F;Gn.getBarycoord(Du,Qr,eo,to,d),s&&(h.uv=Gn.getInterpolatedAttribute(s,o,l,c,d,new ye)),a&&(h.uv1=Gn.getInterpolatedAttribute(a,o,l,c,d,new ye)),r&&(h.normal=Gn.getInterpolatedAttribute(r,o,l,c,d,new F),h.normal.dot(n.direction)>0&&h.normal.multiplyScalar(-1));const u={a:o,b:l,c,normal:new F,materialIndex:0};Gn.getNormal(Qr,eo,to,u.normal),h.face=u,h.barycoord=d}return h}const za=new Ct,Lu=new Ct,Iu=new Ct,Nb=new Ct,Nu=new je,ao=new F,Zl=new wi,Fu=new je,Ql=new Ta;class Fb extends Tt{constructor(e,t){super(e,t),this.isSkinnedMesh=!0,this.type="SkinnedMesh",this.bindMode=ou,this.bindMatrix=new je,this.bindMatrixInverse=new je,this.boundingBox=null,this.boundingSphere=null}computeBoundingBox(){const e=this.geometry;this.boundingBox===null&&(this.boundingBox=new jn),this.boundingBox.makeEmpty();const t=e.getAttribute("position");for(let n=0;n<t.count;n++)this.getVertexPosition(n,ao),this.boundingBox.expandByPoint(ao)}computeBoundingSphere(){const e=this.geometry;this.boundingSphere===null&&(this.boundingSphere=new wi),this.boundingSphere.makeEmpty();const t=e.getAttribute("position");for(let n=0;n<t.count;n++)this.getVertexPosition(n,ao),this.boundingSphere.expandByPoint(ao)}copy(e,t){return super.copy(e,t),this.bindMode=e.bindMode,this.bindMatrix.copy(e.bindMatrix),this.bindMatrixInverse.copy(e.bindMatrixInverse),this.skeleton=e.skeleton,this.boundingBox=e.boundingBox!==null?e.boundingBox.clone():null,this.boundingSphere=e.boundingSphere!==null?e.boundingSphere.clone():null,this}raycast(e,t){const n=this.material,s=this.matrixWorld;n!==void 0&&(this.boundingSphere===null&&this.computeBoundingSphere(),Zl.copy(this.boundingSphere),Zl.applyMatrix4(s),e.ray.intersectsSphere(Zl)!==!1&&(Fu.copy(s).invert(),Ql.copy(e.ray).applyMatrix4(Fu),!(this.boundingBox!==null&&Ql.intersectsBox(this.boundingBox)===!1)&&this._computeIntersections(e,t,Ql)))}getVertexPosition(e,t){return super.getVertexPosition(e,t),this.applyBoneTransform(e,t),t}bind(e,t){this.skeleton=e,t===void 0&&(this.updateMatrixWorld(!0),this.skeleton.calculateInverses(),t=this.matrixWorld),this.bindMatrix.copy(t),this.bindMatrixInverse.copy(t).invert()}pose(){this.skeleton.pose()}normalizeSkinWeights(){const e=new Ct,t=this.geometry.attributes.skinWeight;for(let n=0,s=t.count;n<s;n++){e.fromBufferAttribute(t,n);const a=1/e.manhattanLength();a!==1/0?e.multiplyScalar(a):e.set(1,0,0,0),t.setXYZW(n,e.x,e.y,e.z,e.w)}}updateMatrixWorld(e){super.updateMatrixWorld(e),this.bindMode===ou?this.bindMatrixInverse.copy(this.matrixWorld).invert():this.bindMode===L1?this.bindMatrixInverse.copy(this.bindMatrix).invert():Oe("SkinnedMesh: Unrecognized bindMode: "+this.bindMode)}applyBoneTransform(e,t){const n=this.skeleton,s=this.geometry;Lu.fromBufferAttribute(s.attributes.skinIndex,e),Iu.fromBufferAttribute(s.attributes.skinWeight,e),t.isVector4?(za.copy(t),t.set(0,0,0,0)):(za.set(t.x,t.y,t.z,1),t.set(0,0,0)),za.applyMatrix4(this.bindMatrix);for(let a=0;a<4;a++){const r=Iu.getComponent(a);if(r!==0){const o=Lu.getComponent(a);Nu.multiplyMatrices(n.bones[o].matrixWorld,n.boneInverses[o]),t.addScaledVector(Nb.copy(za).applyMatrix4(Nu),r)}}return t.isVector4&&(t.w=za.w),t.applyMatrix4(this.bindMatrixInverse)}}class nm extends At{constructor(){super(),this.isBone=!0,this.type="Bone"}}class Is extends jt{constructor(e=null,t=1,n=1,s,a,r,o,l,c=Ut,h=Ut,d,u){super(null,r,o,l,c,h,s,a,d,u),this.isDataTexture=!0,this.image={data:e,width:t,height:n},this.generateMipmaps=!1,this.flipY=!1,this.unpackAlignment=1}}const Uu=new je,Ub=new je;class ld{constructor(e=[],t=[]){this.uuid=yi(),this.bones=e.slice(0),this.boneInverses=t,this.boneMatrices=null,this.previousBoneMatrices=null,this.boneTexture=null,this.previousBoneTexture=null,this.init()}init(){const e=this.bones,t=this.boneInverses;if(this.boneMatrices=new Float32Array(e.length*16),t.length===0)this.calculateInverses();else if(e.length!==t.length){Oe("Skeleton: Number of inverse bone matrices does not match amount of bones."),this.boneInverses=[];for(let n=0,s=this.bones.length;n<s;n++)this.boneInverses.push(new je)}}calculateInverses(){this.boneInverses.length=0;for(let e=0,t=this.bones.length;e<t;e++){const n=new je;this.bones[e]&&n.copy(this.bones[e].matrixWorld).invert(),this.boneInverses.push(n)}}pose(){for(let e=0,t=this.bones.length;e<t;e++){const n=this.bones[e];n&&n.matrixWorld.copy(this.boneInverses[e]).invert()}for(let e=0,t=this.bones.length;e<t;e++){const n=this.bones[e];n&&(n.parent&&n.parent.isBone?(n.matrix.copy(n.parent.matrixWorld).invert(),n.matrix.multiply(n.matrixWorld)):n.matrix.copy(n.matrixWorld),n.matrix.decompose(n.position,n.quaternion,n.scale))}}update(){const e=this.bones,t=this.boneInverses,n=this.boneMatrices,s=this.boneTexture;for(let a=0,r=e.length;a<r;a++){const o=e[a]?e[a].matrixWorld:Ub;Uu.multiplyMatrices(o,t[a]),Uu.toArray(n,a*16)}s!==null&&(s.needsUpdate=!0)}clone(){return new ld(this.bones,this.boneInverses)}computeBoneTexture(){let e=Math.sqrt(this.bones.length*4);e=Math.ceil(e/4)*4,e=Math.max(e,4);const t=new Float32Array(e*e*4);t.set(this.boneMatrices);const n=new Is(t,e,e,Wn,Mn);return n.needsUpdate=!0,this.boneMatrices=t,this.boneTexture=n,this}getBoneByName(e){for(let t=0,n=this.bones.length;t<n;t++){const s=this.bones[t];if(s.name===e)return s}}dispose(){this.boneTexture!==null&&(this.boneTexture.dispose(),this.boneTexture=null),this.previousBoneTexture!==null&&(this.previousBoneTexture.dispose(),this.previousBoneTexture=null)}fromJSON(e,t){this.uuid=e.uuid;for(let n=0,s=e.bones.length;n<s;n++){const a=e.bones[n];let r=t[a];r===void 0&&(Oe("Skeleton: No bone found with UUID:",a),r=new nm),this.bones.push(r),this.boneInverses.push(new je().fromArray(e.boneInverses[n]))}return this.init(),this}toJSON(){const e={metadata:{version:4.7,type:"Skeleton",generator:"Skeleton.toJSON"},bones:[],boneInverses:[]};e.uuid=this.uuid;const t=this.bones,n=this.boneInverses;for(let s=0,a=t.length;s<a;s++){const r=t[s];e.bones.push(r.uuid);const o=n[s];e.boneInverses.push(o.toArray())}return e}}class $o extends wn{constructor(e,t,n,s=1){super(e,t,n),this.isInstancedBufferAttribute=!0,this.meshPerAttribute=s}copy(e){return super.copy(e),this.meshPerAttribute=e.meshPerAttribute,this}toJSON(){const e=super.toJSON();return e.meshPerAttribute=this.meshPerAttribute,e.isInstancedBufferAttribute=!0,e}}const Js=new je,Ou=new je,ro=[],ku=new jn,Ob=new je,Ga=new Tt,Ha=new wi;class kb extends Tt{constructor(e,t,n){super(e,t),this.isInstancedMesh=!0,this.instanceMatrix=new $o(new Float32Array(n*16),16),this.instanceColor=null,this.morphTexture=null,this.count=n,this.boundingBox=null,this.boundingSphere=null;for(let s=0;s<n;s++)this.setMatrixAt(s,Ob)}computeBoundingBox(){const e=this.geometry,t=this.count;this.boundingBox===null&&(this.boundingBox=new jn),e.boundingBox===null&&e.computeBoundingBox(),this.boundingBox.makeEmpty();for(let n=0;n<t;n++)this.getMatrixAt(n,Js),ku.copy(e.boundingBox).applyMatrix4(Js),this.boundingBox.union(ku)}computeBoundingSphere(){const e=this.geometry,t=this.count;this.boundingSphere===null&&(this.boundingSphere=new wi),e.boundingSphere===null&&e.computeBoundingSphere(),this.boundingSphere.makeEmpty();for(let n=0;n<t;n++)this.getMatrixAt(n,Js),Ha.copy(e.boundingSphere).applyMatrix4(Js),this.boundingSphere.union(Ha)}copy(e,t){return super.copy(e,t),this.instanceMatrix.copy(e.instanceMatrix),this.morphTexture=e.morphTexture!==null?e.morphTexture.clone():null,this.instanceColor=e.instanceColor!==null?e.instanceColor.clone():null,this.count=e.count,this.boundingBox=e.boundingBox!==null?e.boundingBox.clone():null,this.boundingSphere=e.boundingSphere!==null?e.boundingSphere.clone():null,this}getColorAt(e,t){return this.instanceColor===null?t.setRGB(1,1,1):t.fromArray(this.instanceColor.array,e*3)}getMatrixAt(e,t){return t.fromArray(this.instanceMatrix.array,e*16)}getMorphAt(e,t){const n=t.morphTargetInfluences,s=this.morphTexture.source.data.data,a=n.length+1,r=e*a+1;for(let o=0;o<n.length;o++)n[o]=s[r+o]}raycast(e,t){const n=this.matrixWorld,s=this.count;if(Ga.geometry=this.geometry,Ga.material=this.material,Ga.material!==void 0&&(this.boundingSphere===null&&this.computeBoundingSphere(),Ha.copy(this.boundingSphere),Ha.applyMatrix4(n),e.ray.intersectsSphere(Ha)!==!1))for(let a=0;a<s;a++){this.getMatrixAt(a,Js),Ou.multiplyMatrices(n,Js),Ga.matrixWorld=Ou,Ga.raycast(e,ro);for(let r=0,o=ro.length;r<o;r++){const l=ro[r];l.instanceId=a,l.object=this,t.push(l)}ro.length=0}}setColorAt(e,t){return this.instanceColor===null&&(this.instanceColor=new $o(new Float32Array(this.instanceMatrix.count*3).fill(1),3)),t.toArray(this.instanceColor.array,e*3),this}setMatrixAt(e,t){return t.toArray(this.instanceMatrix.array,e*16),this}setMorphAt(e,t){const n=t.morphTargetInfluences,s=n.length+1;this.morphTexture===null&&(this.morphTexture=new Is(new Float32Array(s*this.count),s,this.count,Zh,Mn));const a=this.morphTexture.source.data.data;let r=0;for(let c=0;c<n.length;c++)r+=n[c];const o=this.geometry.morphTargetsRelative?1:1-r,l=s*e;return a[l]=o,a.set(n,l+1),this}updateMorphTargets(){}dispose(){super.dispose(),this.instanceMatrix.dispose(),this.instanceColor!==null&&this.instanceColor.dispose(),this.morphTexture!==null&&(this.morphTexture.dispose(),this.morphTexture=null)}}const gs=new wi,Bb=new ye(.5,.5),oo=new F;class Er{constructor(e=new ki,t=new ki,n=new ki,s=new ki,a=new ki,r=new ki){this.planes=[e,t,n,s,a,r]}set(e,t,n,s,a,r){const o=this.planes;return o[0].copy(e),o[1].copy(t),o[2].copy(n),o[3].copy(s),o[4].copy(a),o[5].copy(r),this}copy(e){const t=this.planes;for(let n=0;n<6;n++)t[n].copy(e.planes[n]);return this}setFromProjectionMatrix(e,t=ei,n=!1){const s=this.planes,a=e.elements,r=a[0],o=a[1],l=a[2],c=a[3],h=a[4],d=a[5],u=a[6],f=a[7],g=a[8],v=a[9],m=a[10],p=a[11],_=a[12],M=a[13],x=a[14],E=a[15];if(s[0].setComponents(c-r,f-h,p-g,E-_).normalize(),s[1].setComponents(c+r,f+h,p+g,E+_).normalize(),s[2].setComponents(c+o,f+d,p+v,E+M).normalize(),s[3].setComponents(c-o,f-d,p-v,E-M).normalize(),n)s[4].setComponents(l,u,m,x).normalize(),s[5].setComponents(c-l,f-u,p-m,E-x).normalize();else if(s[4].setComponents(c-l,f-u,p-m,E-x).normalize(),t===ei)s[5].setComponents(c+l,f+u,p+m,E+x).normalize();else if(t===Mr)s[5].setComponents(l,u,m,x).normalize();else throw new Error("THREE.Frustum.setFromProjectionMatrix(): Invalid coordinate system: "+t);return this}intersectsObject(e){if(e.boundingSphere!==void 0)e.boundingSphere===null&&e.computeBoundingSphere(),gs.copy(e.boundingSphere).applyMatrix4(e.matrixWorld);else{const t=e.geometry;t.boundingSphere===null&&t.computeBoundingSphere(),gs.copy(t.boundingSphere).applyMatrix4(e.matrixWorld)}return this.intersectsSphere(gs)}intersectsSprite(e){gs.center.set(0,0,0);const t=Bb.distanceTo(e.center);return gs.radius=.7071067811865476+t,gs.applyMatrix4(e.matrixWorld),this.intersectsSphere(gs)}intersectsSphere(e){const t=this.planes,n=e.center,s=-e.radius;for(let a=0;a<6;a++)if(t[a].distanceToPoint(n)<s)return!1;return!0}intersectsBox(e){const t=this.planes;for(let n=0;n<6;n++){const s=t[n];if(oo.x=s.normal.x>0?e.max.x:e.min.x,oo.y=s.normal.y>0?e.max.y:e.min.y,oo.z=s.normal.z>0?e.max.z:e.min.z,s.distanceToPoint(oo)<0)return!1}return!0}containsPoint(e){const t=this.planes;for(let n=0;n<6;n++)if(t[n].distanceToPoint(e)<0)return!1;return!0}clone(){return new this.constructor().copy(this)}}const Bu=new je;class cd{constructor(){this.coordinateSystem=ei,this._frustums=[],this._count=0}setFromArrayCamera(e){const t=e.cameras,n=this._frustums;for(let s=0;s<t.length;s++){const a=t[s];Bu.multiplyMatrices(a.projectionMatrix,a.matrixWorldInverse),n[s]===void 0&&(n[s]=new Er),n[s].setFromProjectionMatrix(Bu,a.coordinateSystem,a.reversedDepth)}return this._count=t.length,this}getFrustum(e){return this._frustums[e]}intersectsObject(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsObject(e))return!0;return!1}intersectsSprite(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsSprite(e))return!0;return!1}intersectsSphere(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsSphere(e))return!0;return!1}intersectsBox(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].intersectsBox(e))return!0;return!1}containsPoint(e){const t=this._frustums;for(let n=0;n<this._count;n++)if(t[n].containsPoint(e))return!0;return!1}copy(e){this.coordinateSystem=e.coordinateSystem;const t=this._frustums,n=e._frustums;for(let s=0;s<e._count;s++)t[s]===void 0&&(t[s]=new Er),t[s].copy(n[s]);return this._count=e._count,this}clone(){return new cd().copy(this)}}class im extends qn{constructor(e){super(),this.isLineBasicMaterial=!0,this.type="LineBasicMaterial",this.color=new He(16777215),this.map=null,this.linewidth=1,this.linecap="round",this.linejoin="round",this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.linewidth=e.linewidth,this.linecap=e.linecap,this.linejoin=e.linejoin,this.fog=e.fog,this}}const Zo=new F,Qo=new F,zu=new je,Va=new Ta,lo=new wi,ec=new F,Gu=new F;class hd extends At{constructor(e=new nn,t=new im){super(),this.isLine=!0,this.type="Line",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}computeLineDistances(){const e=this.geometry;if(e.index===null){const t=e.attributes.position,n=[0];for(let s=1,a=t.count;s<a;s++)Zo.fromBufferAttribute(t,s-1),Qo.fromBufferAttribute(t,s),n[s]=n[s-1],n[s]+=Zo.distanceTo(Qo);e.setAttribute("lineDistance",new Pt(n,1))}else Oe("Line.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.");return this}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.matrixWorld,a=e.params.Line.threshold,r=n.drawRange;if(n.boundingSphere===null&&n.computeBoundingSphere(),lo.copy(n.boundingSphere),lo.applyMatrix4(s),lo.radius+=a,e.ray.intersectsSphere(lo)===!1)return;zu.copy(s).invert(),Va.copy(e.ray).applyMatrix4(zu);const o=a/((this.scale.x+this.scale.y+this.scale.z)/3),l=o*o,c=this.isLineSegments?2:1,h=n.index,u=n.attributes.position;if(h!==null){const f=Math.max(0,r.start),g=Math.min(h.count,r.start+r.count);for(let v=f,m=g-1;v<m;v+=c){const p=h.getX(v),_=h.getX(v+1),M=co(this,e,Va,l,p,_,v);M&&t.push(M)}if(this.isLineLoop){const v=h.getX(g-1),m=h.getX(f),p=co(this,e,Va,l,v,m,g-1);p&&t.push(p)}}else{const f=Math.max(0,r.start),g=Math.min(u.count,r.start+r.count);for(let v=f,m=g-1;v<m;v+=c){const p=co(this,e,Va,l,v,v+1,v);p&&t.push(p)}if(this.isLineLoop){const v=co(this,e,Va,l,g-1,f,g-1);v&&t.push(v)}}}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let a=0,r=s.length;a<r;a++){const o=s[a].name||String(a);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=a}}}}}function co(i,e,t,n,s,a,r){const o=i.geometry.attributes.position;if(Zo.fromBufferAttribute(o,s),Qo.fromBufferAttribute(o,a),t.distanceSqToSegment(Zo,Qo,ec,Gu)>n)return;ec.applyMatrix4(i.matrixWorld);const c=e.ray.origin.distanceTo(ec);if(!(c<e.near||c>e.far))return{distance:c,point:Gu.clone().applyMatrix4(i.matrixWorld),index:r,face:null,faceIndex:null,barycoord:null,object:i}}const Hu=new F,Vu=new F;class zb extends hd{constructor(e,t){super(e,t),this.isLineSegments=!0,this.type="LineSegments"}computeLineDistances(){const e=this.geometry;if(e.index===null){const t=e.attributes.position,n=[];for(let s=0,a=t.count;s<a;s+=2)Hu.fromBufferAttribute(t,s),Vu.fromBufferAttribute(t,s+1),n[s]=s===0?0:n[s-1],n[s+1]=n[s]+Hu.distanceTo(Vu);e.setAttribute("lineDistance",new Pt(n,1))}else Oe("LineSegments.computeLineDistances(): Computation only possible with non-indexed BufferGeometry.");return this}}class Gb extends hd{constructor(e,t){super(e,t),this.isLineLoop=!0,this.type="LineLoop"}}class sm extends qn{constructor(e){super(),this.isPointsMaterial=!0,this.type="PointsMaterial",this.color=new He(16777215),this.map=null,this.alphaMap=null,this.size=1,this.sizeAttenuation=!0,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.color.copy(e.color),this.map=e.map,this.alphaMap=e.alphaMap,this.size=e.size,this.sizeAttenuation=e.sizeAttenuation,this.fog=e.fog,this}}const Wu=new je,xh=new Ta,ho=new wi,uo=new F;class am extends At{constructor(e=new nn,t=new sm){super(),this.isPoints=!0,this.type="Points",this.geometry=e,this.material=t,this.morphTargetDictionary=void 0,this.morphTargetInfluences=void 0,this.updateMorphTargets()}copy(e,t){return super.copy(e,t),e.morphTargetInfluences!==void 0?this.morphTargetInfluences=e.morphTargetInfluences.slice():this.morphTargetInfluences=void 0,e.morphTargetDictionary!==void 0?this.morphTargetDictionary=Object.assign({},e.morphTargetDictionary):this.morphTargetDictionary=void 0,this.material=Array.isArray(e.material)?e.material.slice():e.material,this.geometry=e.geometry,this}intersectsFrustum(e){return e.intersectsObject(this)}raycast(e,t){const n=this.geometry,s=this.matrixWorld,a=e.params.Points.threshold,r=n.drawRange;if(n.boundingSphere===null&&n.computeBoundingSphere(),ho.copy(n.boundingSphere),ho.applyMatrix4(s),ho.radius+=a,e.ray.intersectsSphere(ho)===!1)return;Wu.copy(s).invert(),xh.copy(e.ray).applyMatrix4(Wu);const o=a/((this.scale.x+this.scale.y+this.scale.z)/3),l=o*o,c=n.index,d=n.attributes.position;if(c!==null){const u=Math.max(0,r.start),f=Math.min(c.count,r.start+r.count);for(let g=u,v=f;g<v;g++){const m=c.getX(g);uo.fromBufferAttribute(d,m),qu(uo,m,l,s,e,t,this)}}else{const u=Math.max(0,r.start),f=Math.min(d.count,r.start+r.count);for(let g=u,v=f;g<v;g++)uo.fromBufferAttribute(d,g),qu(uo,g,l,s,e,t,this)}}updateMorphTargets(){const t=this.geometry.morphAttributes,n=Object.keys(t);if(n.length>0){const s=t[n[0]];if(s!==void 0){this.morphTargetInfluences=[],this.morphTargetDictionary={};for(let a=0,r=s.length;a<r;a++){const o=s[a].name||String(a);this.morphTargetInfluences.push(0),this.morphTargetDictionary[o]=a}}}}}function qu(i,e,t,n,s,a,r){const o=xh.distanceSqToPoint(i);if(o<t){const l=new F;xh.closestPointToPoint(i,l),l.applyMatrix4(n);const c=s.ray.origin.distanceTo(l);if(c<s.near||c>s.far)return;a.push({distance:c,distanceToRay:Math.sqrt(o),point:l,index:e,face:null,faceIndex:null,barycoord:null,object:r})}}class rm extends jt{constructor(e=[],t=xa,n,s,a,r,o,l,c,h){super(e,t,n,s,a,r,o,l,c,h),this.isCubeTexture=!0,this.flipY=!1}get images(){return this.image}set images(e){this.image=e}}class Nr extends jt{constructor(e,t,n,s,a,r,o,l,c){super(e,t,n,s,a,r,o,l,c),this.isCanvasTexture=!0,this.needsUpdate=!0}}class Ns extends jt{constructor(e,t,n=Mi,s,a,r,o=Ut,l=Ut,c,h=rs,d=1){if(h!==rs&&h!==Gi)throw new Error("THREE.DepthTexture: format must be either THREE.DepthFormat or THREE.DepthStencilFormat");const u={width:e,height:t,depth:d};super(u,s,a,r,o,l,h,n,c),this.isDepthTexture=!0,this.flipY=!1,this.generateMipmaps=!1,this.compareFunction=null}copy(e){return super.copy(e),this.source=new ad(Object.assign({},e.image)),this.compareFunction=e.compareFunction,this}toJSON(e){const t=super.toJSON(e);return t.compareFunction=this.compareFunction,t}}class om extends Ns{constructor(e,t=Mi,n=xa,s,a,r=Ut,o=Ut,l,c=rs){const h={width:e,height:e,depth:1},d=[h,h,h,h,h,h];super(e,e,t,n,s,a,r,o,l,c),this.image=d,this.isCubeDepthTexture=!0,this.isCubeTexture=!0}get images(){return this.image}set images(e){this.image=e}}class lm extends jt{constructor(e=null){super(),this.sourceTexture=e,this.isExternalTexture=!0}copy(e){return super.copy(e),this.sourceTexture=e.sourceTexture,this}}class ti extends nn{constructor(e=1,t=1,n=1,s=1,a=1,r=1){super(),this.type="BoxGeometry",this.parameters={width:e,height:t,depth:n,widthSegments:s,heightSegments:a,depthSegments:r};const o=this;s=Math.floor(s),a=Math.floor(a),r=Math.floor(r);const l=[],c=[],h=[],d=[];let u=0,f=0;g("z","y","x",-1,-1,n,t,e,r,a,0),g("z","y","x",1,-1,n,t,-e,r,a,1),g("x","z","y",1,1,e,n,t,s,r,2),g("x","z","y",1,-1,e,n,-t,s,r,3),g("x","y","z",1,-1,e,t,n,s,a,4),g("x","y","z",-1,-1,e,t,-n,s,a,5),this.setIndex(l),this.setAttribute("position",new Pt(c,3)),this.setAttribute("normal",new Pt(h,3)),this.setAttribute("uv",new Pt(d,2));function g(v,m,p,_,M,x,E,T,b,S,D){const R=x/b,C=E/S,I=x/2,O=E/2,P=T/2,z=b+1,G=S+1;let B=0,ne=0;const W=new F;for(let j=0;j<G;j++){const ee=j*C-O;for(let de=0;de<z;de++){const Ae=de*R-I;W[v]=Ae*_,W[m]=ee*M,W[p]=P,c.push(W.x,W.y,W.z),W[v]=0,W[m]=0,W[p]=T>0?1:-1,h.push(W.x,W.y,W.z),d.push(de/b),d.push(1-j/S),B+=1}}for(let j=0;j<S;j++)for(let ee=0;ee<b;ee++){const de=u+ee+z*j,Ae=u+ee+z*(j+1),K=u+(ee+1)+z*(j+1),fe=u+(ee+1)+z*j;l.push(de,Ae,fe),l.push(Ae,K,fe),ne+=6}o.addGroup(f,ne,D),f+=ne,u+=B}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new ti(e.width,e.height,e.depth,e.widthSegments,e.heightSegments,e.depthSegments)}}class Ar extends nn{constructor(e=1,t=32,n=0,s=Math.PI*2){super(),this.type="CircleGeometry",this.parameters={radius:e,segments:t,thetaStart:n,thetaLength:s},t=Math.max(3,t);const a=[],r=[],o=[],l=[],c=new F,h=new ye;r.push(0,0,0),o.push(0,0,1),l.push(.5,.5);for(let d=0,u=3;d<=t;d++,u+=3){const f=n+d/t*s;c.x=e*Math.cos(f),c.y=e*Math.sin(f),r.push(c.x,c.y,c.z),o.push(0,0,1),h.x=(r[u]/e+1)/2,h.y=(r[u+1]/e+1)/2,l.push(h.x,h.y)}for(let d=1;d<=t;d++)a.push(d,d+1,0);this.setIndex(a),this.setAttribute("position",new Pt(r,3)),this.setAttribute("normal",new Pt(o,3)),this.setAttribute("uv",new Pt(l,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new Ar(e.radius,e.segments,e.thetaStart,e.thetaLength)}}class dd extends nn{constructor(e=1,t=1,n=1,s=32,a=1,r=!1,o=0,l=Math.PI*2){super(),this.type="CylinderGeometry",this.parameters={radiusTop:e,radiusBottom:t,height:n,radialSegments:s,heightSegments:a,openEnded:r,thetaStart:o,thetaLength:l};const c=this;s=Math.floor(s),a=Math.floor(a);const h=[],d=[],u=[],f=[];let g=0;const v=[],m=n/2;let p=0;_(),r===!1&&(e>0&&M(!0),t>0&&M(!1)),this.setIndex(h),this.setAttribute("position",new Pt(d,3)),this.setAttribute("normal",new Pt(u,3)),this.setAttribute("uv",new Pt(f,2));function _(){const x=new F,E=new F;let T=0;const b=(t-e)/n;for(let S=0;S<=a;S++){const D=[],R=S/a,C=R*(t-e)+e;for(let I=0;I<=s;I++){const O=I/s,P=O*l+o,z=Math.sin(P),G=Math.cos(P);E.x=C*z,E.y=-R*n+m,E.z=C*G,d.push(E.x,E.y,E.z),x.set(z,b,G).normalize(),u.push(x.x,x.y,x.z),f.push(O,1-R),D.push(g++)}v.push(D)}for(let S=0;S<s;S++)for(let D=0;D<a;D++){const R=v[D][S],C=v[D+1][S],I=v[D+1][S+1],O=v[D][S+1];(e>0||D!==0)&&(h.push(R,C,O),T+=3),(t>0||D!==a-1)&&(h.push(C,I,O),T+=3)}c.addGroup(p,T,0),p+=T}function M(x){const E=g,T=new ye,b=new F;let S=0;const D=x===!0?e:t,R=x===!0?1:-1;for(let I=1;I<=s;I++)d.push(0,m*R,0),u.push(0,R,0),f.push(.5,.5),g++;const C=g;for(let I=0;I<=s;I++){const P=I/s*l+o,z=Math.cos(P),G=Math.sin(P);b.x=D*G,b.y=m*R,b.z=D*z,d.push(b.x,b.y,b.z),u.push(0,R,0),T.x=z*.5+.5,T.y=G*.5*R+.5,f.push(T.x,T.y),g++}for(let I=0;I<s;I++){const O=E+I,P=C+I;x===!0?h.push(P,P+1,O):h.push(P+1,P,O),S+=3}c.addGroup(p,S,x===!0?1:2),p+=S}}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new dd(e.radiusTop,e.radiusBottom,e.height,e.radialSegments,e.heightSegments,e.openEnded,e.thetaStart,e.thetaLength)}}class _i extends nn{constructor(e=1,t=1,n=1,s=1){super(),this.type="PlaneGeometry",this.parameters={width:e,height:t,widthSegments:n,heightSegments:s};const a=e/2,r=t/2,o=Math.floor(n),l=Math.floor(s),c=o+1,h=l+1,d=e/o,u=t/l,f=[],g=[],v=[],m=[];for(let p=0;p<h;p++){const _=p*u-r;for(let M=0;M<c;M++){const x=M*d-a;g.push(x,-_,0),v.push(0,0,1),m.push(M/o),m.push(1-p/l)}}for(let p=0;p<l;p++)for(let _=0;_<o;_++){const M=_+c*p,x=_+c*(p+1),E=_+1+c*(p+1),T=_+1+c*p;f.push(M,x,T),f.push(x,E,T)}this.setIndex(f),this.setAttribute("position",new Pt(g,3)),this.setAttribute("normal",new Pt(v,3)),this.setAttribute("uv",new Pt(m,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new _i(e.width,e.height,e.widthSegments,e.heightSegments)}}class ul extends nn{constructor(e=.5,t=1,n=32,s=1,a=0,r=Math.PI*2){super(),this.type="RingGeometry",this.parameters={innerRadius:e,outerRadius:t,thetaSegments:n,phiSegments:s,thetaStart:a,thetaLength:r},n=Math.max(3,n),s=Math.max(1,s);const o=[],l=[],c=[],h=[];let d=e;const u=(t-e)/s,f=new F,g=new ye;for(let v=0;v<=s;v++){for(let m=0;m<=n;m++){const p=a+m/n*r;f.x=d*Math.cos(p),f.y=d*Math.sin(p),l.push(f.x,f.y,f.z),c.push(0,0,1),g.x=(f.x/t+1)/2,g.y=(f.y/t+1)/2,h.push(g.x,g.y)}d+=u}for(let v=0;v<s;v++){const m=v*(n+1);for(let p=0;p<n;p++){const _=p+m,M=_,x=_+n+1,E=_+n+2,T=_+1;o.push(M,x,T),o.push(x,E,T)}}this.setIndex(o),this.setAttribute("position",new Pt(l,3)),this.setAttribute("normal",new Pt(c,3)),this.setAttribute("uv",new Pt(h,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new ul(e.innerRadius,e.outerRadius,e.thetaSegments,e.phiSegments,e.thetaStart,e.thetaLength)}}class ud extends nn{constructor(e=1,t=.4,n=12,s=48,a=Math.PI*2,r=0,o=Math.PI*2){super(),this.type="TorusGeometry",this.parameters={radius:e,tube:t,radialSegments:n,tubularSegments:s,arc:a,thetaStart:r,thetaLength:o},n=Math.floor(n),s=Math.floor(s);const l=[],c=[],h=[],d=[],u=new F,f=new F,g=new F;for(let v=0;v<=n;v++){const m=r+v/n*o;for(let p=0;p<=s;p++){const _=p/s*a;f.x=(e+t*Math.cos(m))*Math.cos(_),f.y=(e+t*Math.cos(m))*Math.sin(_),f.z=t*Math.sin(m),c.push(f.x,f.y,f.z),u.x=e*Math.cos(_),u.y=e*Math.sin(_),g.subVectors(f,u).normalize(),h.push(g.x,g.y,g.z),d.push(p/s),d.push(v/n)}}for(let v=1;v<=n;v++)for(let m=1;m<=s;m++){const p=(s+1)*v+m-1,_=(s+1)*(v-1)+m-1,M=(s+1)*(v-1)+m,x=(s+1)*v+m;l.push(p,_,x),l.push(_,M,x)}this.setIndex(l),this.setAttribute("position",new Pt(c,3)),this.setAttribute("normal",new Pt(h,3)),this.setAttribute("uv",new Pt(d,2))}copy(e){return super.copy(e),this.parameters=Object.assign({},e.parameters),this}static fromJSON(e){return new ud(e.radius,e.tube,e.radialSegments,e.tubularSegments,e.arc,e.thetaStart,e.thetaLength)}}function Ma(i){const e={};for(const t in i){e[t]={};for(const n in i[t]){const s=i[t][n];if(Xu(s))s.isRenderTargetTexture?(Oe("UniformsUtils: Textures of render targets cannot be cloned via cloneUniforms() or mergeUniforms()."),e[t][n]=null):e[t][n]=s.clone();else if(Array.isArray(s))if(Xu(s[0])){const a=[];for(let r=0,o=s.length;r<o;r++)a[r]=s[r].clone();e[t][n]=a}else e[t][n]=s.slice();else e[t][n]=s}}return e}function pn(i){const e={};for(let t=0;t<i.length;t++){const n=Ma(i[t]);for(const s in n)e[s]=n[s]}return e}function Xu(i){return i&&(i.isColor||i.isMatrix3||i.isMatrix4||i.isVector2||i.isVector3||i.isVector4||i.isTexture||i.isQuaternion)}function Hb(i){const e=[];for(let t=0;t<i.length;t++)e.push(i[t].clone());return e}function cm(i){const e=i.getRenderTarget();return e===null?i.outputColorSpace:e.isXRRenderTarget===!0?e.texture.colorSpace:ct.workingColorSpace}const zi={clone:Ma,merge:pn};var Vb=`void main() {
	gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
}`,Wb=`void main() {
	gl_FragColor = vec4( 1.0, 0.0, 0.0, 1.0 );
}`;class Ft extends qn{constructor(e){super(),this.isShaderMaterial=!0,this.type="ShaderMaterial",this.defines={},this.uniforms={},this.uniformsGroups=[],this.vertexShader=Vb,this.fragmentShader=Wb,this.linewidth=1,this.wireframe=!1,this.wireframeLinewidth=1,this.fog=!1,this.lights=!1,this.clipping=!1,this.forceSinglePass=!0,this.extensions={clipCullDistance:!1,multiDraw:!1},this.defaultAttributeValues={color:[1,1,1],uv:[0,0],uv1:[0,0]},this.index0AttributeName=void 0,this.uniformsNeedUpdate=!1,this.glslVersion=null,e!==void 0&&this.setValues(e)}copy(e){return super.copy(e),this.fragmentShader=e.fragmentShader,this.vertexShader=e.vertexShader,this.uniforms=Ma(e.uniforms),this.uniformsGroups=Hb(e.uniformsGroups),this.defines=Object.assign({},e.defines),this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.fog=e.fog,this.lights=e.lights,this.clipping=e.clipping,this.extensions=Object.assign({},e.extensions),this.glslVersion=e.glslVersion,this.defaultAttributeValues=Object.assign({},e.defaultAttributeValues),this.index0AttributeName=e.index0AttributeName,this.uniformsNeedUpdate=e.uniformsNeedUpdate,this}toJSON(e){const t=super.toJSON(e);t.glslVersion=this.glslVersion,t.uniforms={};for(const s in this.uniforms){const r=this.uniforms[s].value;r&&r.isTexture?t.uniforms[s]={type:"t",value:r.toJSON(e).uuid}:r&&r.isColor?t.uniforms[s]={type:"c",value:r.getHex()}:r&&r.isVector2?t.uniforms[s]={type:"v2",value:r.toArray()}:r&&r.isVector3?t.uniforms[s]={type:"v3",value:r.toArray()}:r&&r.isVector4?t.uniforms[s]={type:"v4",value:r.toArray()}:r&&r.isMatrix3?t.uniforms[s]={type:"m3",value:r.toArray()}:r&&r.isMatrix4?t.uniforms[s]={type:"m4",value:r.toArray()}:t.uniforms[s]={value:r}}Object.keys(this.defines).length>0&&(t.defines=this.defines),t.vertexShader=this.vertexShader,t.fragmentShader=this.fragmentShader,t.lights=this.lights,t.clipping=this.clipping;const n={};for(const s in this.extensions)this.extensions[s]===!0&&(n[s]=!0);return Object.keys(n).length>0&&(t.extensions=n),t}fromJSON(e,t){if(super.fromJSON(e,t),e.uniforms!==void 0)for(const n in e.uniforms){const s=e.uniforms[n];switch(this.uniforms[n]={},s.type){case"t":this.uniforms[n].value=t[s.value]||null;break;case"c":this.uniforms[n].value=new He().setHex(s.value);break;case"v2":this.uniforms[n].value=new ye().fromArray(s.value);break;case"v3":this.uniforms[n].value=new F().fromArray(s.value);break;case"v4":this.uniforms[n].value=new Ct().fromArray(s.value);break;case"m3":this.uniforms[n].value=new $e().fromArray(s.value);break;case"m4":this.uniforms[n].value=new je().fromArray(s.value);break;default:this.uniforms[n].value=s.value}}if(e.defines!==void 0&&(this.defines=e.defines),e.vertexShader!==void 0&&(this.vertexShader=e.vertexShader),e.fragmentShader!==void 0&&(this.fragmentShader=e.fragmentShader),e.glslVersion!==void 0&&(this.glslVersion=e.glslVersion),e.extensions!==void 0)for(const n in e.extensions)this.extensions[n]=e.extensions[n];return e.lights!==void 0&&(this.lights=e.lights),e.clipping!==void 0&&(this.clipping=e.clipping),this}}class qb extends Ft{constructor(e){super(e),this.isRawShaderMaterial=!0,this.type="RawShaderMaterial"}}class kn extends qn{constructor(e){super(),this.isMeshStandardMaterial=!0,this.type="MeshStandardMaterial",this.defines={STANDARD:""},this.color=new He(16777215),this.roughness=1,this.metalness=0,this.map=null,this.lightMap=null,this.lightMapIntensity=1,this.aoMap=null,this.aoMapIntensity=1,this.emissive=new He(0),this.emissiveIntensity=1,this.emissiveMap=null,this.bumpMap=null,this.bumpScale=1,this.normalMap=null,this.normalMapType=Ko,this.normalScale=new ye(1,1),this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.roughnessMap=null,this.metalnessMap=null,this.alphaMap=null,this.envMap=null,this.envMapRotation=new os,this.envMapIntensity=1,this.wireframe=!1,this.wireframeLinewidth=1,this.wireframeLinecap="round",this.wireframeLinejoin="round",this.flatShading=!1,this.fog=!0,this.setValues(e)}copy(e){return super.copy(e),this.defines={STANDARD:""},this.color.copy(e.color),this.roughness=e.roughness,this.metalness=e.metalness,this.map=e.map,this.lightMap=e.lightMap,this.lightMapIntensity=e.lightMapIntensity,this.aoMap=e.aoMap,this.aoMapIntensity=e.aoMapIntensity,this.emissive.copy(e.emissive),this.emissiveMap=e.emissiveMap,this.emissiveIntensity=e.emissiveIntensity,this.bumpMap=e.bumpMap,this.bumpScale=e.bumpScale,this.normalMap=e.normalMap,this.normalMapType=e.normalMapType,this.normalScale.copy(e.normalScale),this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.roughnessMap=e.roughnessMap,this.metalnessMap=e.metalnessMap,this.alphaMap=e.alphaMap,this.envMap=e.envMap,this.envMapRotation.copy(e.envMapRotation),this.envMapIntensity=e.envMapIntensity,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.wireframeLinecap=e.wireframeLinecap,this.wireframeLinejoin=e.wireframeLinejoin,this.flatShading=e.flatShading,this.fog=e.fog,this}}class En extends kn{constructor(e){super(),this.isMeshPhysicalMaterial=!0,this.defines={STANDARD:"",PHYSICAL:""},this.type="MeshPhysicalMaterial",this.anisotropyRotation=0,this.anisotropyMap=null,this.clearcoatMap=null,this.clearcoatRoughness=0,this.clearcoatRoughnessMap=null,this.clearcoatNormalScale=new ye(1,1),this.clearcoatNormalMap=null,this.diffuseRoughnessMap=null,this.ior=1.5,Object.defineProperty(this,"reflectivity",{get:function(){return it(2.5*(this.ior-1)/(this.ior+1),0,1)},set:function(t){this.ior=(1+.4*t)/(1-.4*t)}}),this.iridescenceMap=null,this.iridescenceIOR=1.3,this.iridescenceThicknessMinimum=100,this.iridescenceThicknessMaximum=400,this.iridescenceThicknessMap=null,this.sheenColor=new He(0),this.sheenColorMap=null,this.sheenRoughness=1,this.sheenRoughnessMap=null,this.transmissionMap=null,this.thickness=0,this.thicknessMap=null,this.attenuationDistance=1/0,this.attenuationColor=new He(1,1,1),this.specularIntensity=1,this.specularIntensityMap=null,this.specularColor=new He(1,1,1),this.specularColorMap=null,this._anisotropy=0,this._clearcoat=0,this._diffuseRoughness=0,this._dispersion=0,this._iridescence=0,this._retroreflectivity=0,this._sheen=0,this._transmission=0,this.setValues(e)}get anisotropy(){return this._anisotropy}set anisotropy(e){this._anisotropy>0!=e>0&&this.version++,this._anisotropy=e}get clearcoat(){return this._clearcoat}set clearcoat(e){this._clearcoat>0!=e>0&&this.version++,this._clearcoat=e}get diffuseRoughness(){return this._diffuseRoughness}set diffuseRoughness(e){this._diffuseRoughness>0!=e>0&&this.version++,this._diffuseRoughness=e}get iridescence(){return this._iridescence}set iridescence(e){this._iridescence>0!=e>0&&this.version++,this._iridescence=e}get dispersion(){return this._dispersion}set dispersion(e){this._dispersion>0!=e>0&&this.version++,this._dispersion=e}get retroreflectivity(){return this._retroreflectivity}set retroreflectivity(e){this._retroreflectivity>0!=e>0&&this.version++,this._retroreflectivity=e}get sheen(){return this._sheen}set sheen(e){this._sheen>0!=e>0&&this.version++,this._sheen=e}get transmission(){return this._transmission}set transmission(e){this._transmission>0!=e>0&&this.version++,this._transmission=e}get iridescenceThicknessRange(){return ua('MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".'),[this.iridescenceThicknessMinimum,this.iridescenceThicknessMaximum]}set iridescenceThicknessRange(e){ua('MeshPhysicalMaterial: The "iridescenceThicknessRange" property has been replaced by "iridescenceThicknessMinimum" and "iridescenceThicknessMaximum".'),this.iridescenceThicknessMinimum=e[0],this.iridescenceThicknessMaximum=e[1]}copy(e){return super.copy(e),this.defines={STANDARD:"",PHYSICAL:""},this.anisotropy=e.anisotropy,this.anisotropyRotation=e.anisotropyRotation,this.anisotropyMap=e.anisotropyMap,this.clearcoat=e.clearcoat,this.clearcoatMap=e.clearcoatMap,this.clearcoatRoughness=e.clearcoatRoughness,this.clearcoatRoughnessMap=e.clearcoatRoughnessMap,this.clearcoatNormalMap=e.clearcoatNormalMap,this.clearcoatNormalScale.copy(e.clearcoatNormalScale),this.diffuseRoughness=e.diffuseRoughness,this.diffuseRoughnessMap=e.diffuseRoughnessMap,this.dispersion=e.dispersion,this.ior=e.ior,this.iridescence=e.iridescence,this.iridescenceMap=e.iridescenceMap,this.iridescenceIOR=e.iridescenceIOR,this.iridescenceThicknessMinimum=e.iridescenceThicknessMinimum,this.iridescenceThicknessMaximum=e.iridescenceThicknessMaximum,this.iridescenceThicknessMap=e.iridescenceThicknessMap,this.retroreflectivity=e.retroreflectivity,this.sheen=e.sheen,this.sheenColor.copy(e.sheenColor),this.sheenColorMap=e.sheenColorMap,this.sheenRoughness=e.sheenRoughness,this.sheenRoughnessMap=e.sheenRoughnessMap,this.transmission=e.transmission,this.transmissionMap=e.transmissionMap,this.thickness=e.thickness,this.thicknessMap=e.thicknessMap,this.attenuationDistance=e.attenuationDistance,this.attenuationColor.copy(e.attenuationColor),this.specularIntensity=e.specularIntensity,this.specularIntensityMap=e.specularIntensityMap,this.specularColor.copy(e.specularColor),this.specularColorMap=e.specularColorMap,this}}class Xb extends qn{constructor(e){super(),this.isMeshNormalMaterial=!0,this.type="MeshNormalMaterial",this.bumpMap=null,this.bumpScale=1,this.normalMap=null,this.normalMapType=Ko,this.normalScale=new ye(1,1),this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.wireframe=!1,this.wireframeLinewidth=1,this.flatShading=!1,this.setValues(e)}copy(e){return super.copy(e),this.bumpMap=e.bumpMap,this.bumpScale=e.bumpScale,this.normalMap=e.normalMap,this.normalMapType=e.normalMapType,this.normalScale.copy(e.normalScale),this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this.flatShading=e.flatShading,this}}class jb extends qn{constructor(e){super(),this.isMeshDepthMaterial=!0,this.type="MeshDepthMaterial",this.depthPacking=F1,this.map=null,this.alphaMap=null,this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.wireframe=!1,this.wireframeLinewidth=1,this.setValues(e)}copy(e){return super.copy(e),this.depthPacking=e.depthPacking,this.map=e.map,this.alphaMap=e.alphaMap,this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this.wireframe=e.wireframe,this.wireframeLinewidth=e.wireframeLinewidth,this}}class Kb extends qn{constructor(e){super(),this.isMeshDistanceMaterial=!0,this.type="MeshDistanceMaterial",this.map=null,this.alphaMap=null,this.displacementMap=null,this.displacementScale=1,this.displacementBias=0,this.setValues(e)}copy(e){return super.copy(e),this.map=e.map,this.alphaMap=e.alphaMap,this.displacementMap=e.displacementMap,this.displacementScale=e.displacementScale,this.displacementBias=e.displacementBias,this}}function is(i,e){return!i||i.constructor===e?i:typeof e.BYTES_PER_ELEMENT=="number"?new e(i):Array.prototype.slice.call(i)}function Qa(i){return i!==void 0&&i.inTangents!==void 0&&i.outTangents!==void 0}function Yb(i){function e(s,a){return i[s]-i[a]}const t=i.length,n=new Array(t);for(let s=0;s!==t;++s)n[s]=s;return n.sort(e),n}function ju(i,e,t){const n=i.length,s=new i.constructor(n);for(let a=0,r=0;r!==n;++a){const o=t[a]*e;for(let l=0;l!==e;++l)s[r++]=i[o+l]}return s}function Jb(i,e,t,n){let s=1,a=i[0];for(;a!==void 0&&a[n]===void 0;)a=i[s++];if(a===void 0)return;let r=a[n];if(r!==void 0)if(Array.isArray(r))do r=a[n],r!==void 0&&(e.push(a.time),t.push(...r)),a=i[s++];while(a!==void 0);else if(r.toArray!==void 0)do r=a[n],r!==void 0&&(e.push(a.time),r.toArray(t,t.length)),a=i[s++];while(a!==void 0);else do r=a[n],r!==void 0&&(e.push(a.time),t.push(r)),a=i[s++];while(a!==void 0)}class Ea{constructor(e,t,n,s){this.parameterPositions=e,this._cachedIndex=0,this.resultBuffer=s!==void 0?s:new t.constructor(n),this.sampleValues=t,this.valueSize=n,this.settings=null,this.DefaultSettings_={}}evaluate(e){const t=this.parameterPositions;let n=this._cachedIndex,s=t[n],a=t[n-1];n:{e:{let r;t:{i:if(!(e<s)){for(let o=n+2;;){if(s===void 0){if(e<a)break i;return n=t.length,this._cachedIndex=n,this.copySampleValue_(n-1)}if(n===o)break;if(a=s,s=t[++n],e<s)break e}r=t.length;break t}if(!(e>=a)){const o=t[1];e<o&&(n=2,a=o);for(let l=n-2;;){if(a===void 0)return this._cachedIndex=0,this.copySampleValue_(0);if(n===l)break;if(s=a,a=t[--n-1],e>=a)break e}r=n,n=0;break t}break n}for(;n<r;){const o=n+r>>>1;e<t[o]?r=o:n=o+1}if(s=t[n],a=t[n-1],a===void 0)return this._cachedIndex=0,this.copySampleValue_(0);if(s===void 0)return n=t.length,this._cachedIndex=n,this.copySampleValue_(n-1)}this._cachedIndex=n,this.intervalChanged_(n,a,s)}return this.interpolate_(n,a,e,s)}getSettings_(){return this.settings||this.DefaultSettings_}copySampleValue_(e){const t=this.resultBuffer,n=this.sampleValues,s=this.valueSize,a=e*s;for(let r=0;r!==s;++r)t[r]=n[a+r];return t}interpolate_(){throw new Error("THREE.Interpolant: Call to abstract method.")}intervalChanged_(){}}class $b extends Ea{constructor(e,t,n,s){super(e,t,n,s),this._weightPrev=-0,this._offsetPrev=-0,this._weightNext=-0,this._offsetNext=-0,this.DefaultSettings_={endingStart:cu,endingEnd:cu}}intervalChanged_(e,t,n){const s=this.parameterPositions;let a=e-2,r=e+1,o=s[a],l=s[r];if(o===void 0)switch(this.getSettings_().endingStart){case hu:a=e,o=2*t-n;break;case du:a=s.length-2,o=t+s[a]-s[a+1];break;default:a=e,o=n}if(l===void 0)switch(this.getSettings_().endingEnd){case hu:r=e,l=2*n-t;break;case du:r=1,l=n+s[1]-s[0];break;default:r=e-1,l=t}const c=(n-t)*.5,h=this.valueSize;this._weightPrev=c/(t-o),this._weightNext=c/(l-n),this._offsetPrev=a*h,this._offsetNext=r*h}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=this._offsetPrev,d=this._offsetNext,u=this._weightPrev,f=this._weightNext,g=(n-t)/(s-t),v=g*g,m=v*g,p=-u*m+2*u*v-u*g,_=(1+u)*m+(-1.5-2*u)*v+(-.5+u)*g+1,M=(-1-f)*m+(1.5+f)*v+.5*g,x=f*m-f*v;for(let E=0;E!==o;++E)a[E]=p*r[h+E]+_*r[c+E]+M*r[l+E]+x*r[d+E];return a}}class Zb extends Ea{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=(n-t)/(s-t),d=1-h;for(let u=0;u!==o;++u)a[u]=r[c+u]*d+r[l+u]*h;return a}}class Qb extends Ea{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e){return this.copySampleValue_(e-1)}}class e_ extends Ea{interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=e*o,c=l-o,h=this.inTangents,d=this.outTangents;if(!h||!d){const g=(n-t)/(s-t),v=1-g;for(let m=0;m!==o;++m)a[m]=r[c+m]*v+r[l+m]*g;return a}const u=o*2,f=e-1;for(let g=0;g!==o;++g){const v=r[c+g],m=r[l+g],p=f*u+g*2,_=d[p],M=d[p+1],x=e*u+g*2,E=h[x],T=h[x+1],b=n_(n,t,_,E,s);a[g]=hm(b,v,M,T,m)}return a}}function hm(i,e,t,n,s){const a=1-i;return a*a*a*e+3*a*a*i*t+3*a*i*i*n+i*i*i*s}function t_(i,e,t,n,s){const a=1-i;return 3*a*a*(t-e)+6*a*i*(n-t)+3*i*i*(s-n)}function n_(i,e,t,n,s){let a=(i-e)/(s-e);for(let r=0;r<8;r++){const o=hm(a,e,t,n,s)-i;if(Math.abs(o)<1e-10)break;const l=t_(a,e,t,n,s);if(Math.abs(l)<1e-10)break;a=Math.max(0,Math.min(1,a-o/l))}return a}class ii{constructor(e,t,n,s){if(e===void 0)throw new Error("THREE.KeyframeTrack: track name is undefined");if(t===void 0||t.length===0)throw new Error("THREE.KeyframeTrack: no keyframes in track named "+e);this.name=e,this.times=is(t,this.TimeBufferType),this.values=is(n,this.ValueBufferType),this.setInterpolation(s||this.DefaultInterpolation)}static toJSON(e){const t=e.constructor;let n;if(t.toJSON!==this.toJSON)n=t.toJSON(e);else{n={name:e.name,times:is(e.times,Array),values:is(e.values,Array)};const s=e.getInterpolation();s!==e.DefaultInterpolation&&(n.interpolation=s),Qa(e.settings)&&(n.settings={inTangents:is(e.settings.inTangents,Array),outTangents:is(e.settings.outTangents,Array)})}return n.type=e.ValueTypeName,n}InterpolantFactoryMethodDiscrete(e){return new Qb(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodLinear(e){return new Zb(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodSmooth(e){return new $b(this.times,this.values,this.getValueSize(),e)}InterpolantFactoryMethodBezier(e){const t=new e_(this.times,this.values,this.getValueSize(),e);return this.settings&&(t.inTangents=this.settings.inTangents,t.outTangents=this.settings.outTangents),t}setInterpolation(e){let t;switch(e){case xr:t=this.InterpolantFactoryMethodDiscrete;break;case Sr:t=this.InterpolantFactoryMethodLinear;break;case Cl:t=this.InterpolantFactoryMethodSmooth;break;case lu:t=this.InterpolantFactoryMethodBezier;break}if(t===void 0){const n="unsupported interpolation for "+this.ValueTypeName+" keyframe track named "+this.name;if(this.createInterpolant===void 0)if(e!==this.DefaultInterpolation)this.setInterpolation(this.DefaultInterpolation);else throw new Error(n);return Oe("KeyframeTrack:",n),this}return this.createInterpolant=t,this}getInterpolation(){switch(this.createInterpolant){case this.InterpolantFactoryMethodDiscrete:return xr;case this.InterpolantFactoryMethodLinear:return Sr;case this.InterpolantFactoryMethodSmooth:return Cl;case this.InterpolantFactoryMethodBezier:return lu}}getValueSize(){return this.values.length/this.times.length}shift(e){if(e!==0){const t=this.times;for(let n=0,s=t.length;n!==s;++n)t[n]+=e;Qa(this.settings)&&(Ku(this.settings.inTangents,e),Ku(this.settings.outTangents,e))}return this}scale(e){if(e!==1){const t=this.times;for(let n=0,s=t.length;n!==s;++n)t[n]*=e;Qa(this.settings)&&(Yu(this.settings.inTangents,e),Yu(this.settings.outTangents,e))}return this}trim(e,t){const n=this.times,s=n.length;let a=0,r=s-1;for(;a!==s&&n[a]<e;)++a;for(;r!==-1&&n[r]>t;)--r;if(++r,a!==0||r!==s){a>=r&&(r=Math.max(r,1),a=r-1);const o=this.getValueSize();this.times=n.slice(a,r),this.values=this.values.slice(a*o,r*o)}return this}validate(){let e=!0;const t=this.getValueSize();t-Math.floor(t)!==0&&(qe("KeyframeTrack: Invalid value size in track.",this),e=!1);const n=this.times,s=this.values,a=n.length;a===0&&(qe("KeyframeTrack: Track is empty.",this),e=!1);let r=null;for(let o=0;o!==a;o++){const l=n[o];if(typeof l=="number"&&isNaN(l)){qe("KeyframeTrack: Time is not a valid number.",this,o,l),e=!1;break}if(r!==null&&r>l){qe("KeyframeTrack: Out of order keys.",this,o,l,r),e=!1;break}r=l}if(s!==void 0&&W1(s))for(let o=0,l=s.length;o!==l;++o){const c=s[o];if(isNaN(c)){qe("KeyframeTrack: Value is not a valid number.",this,o,c),e=!1;break}}return e}optimize(){const e=this.times.slice(),t=this.values.slice(),n=this.getValueSize(),s=this.getInterpolation()===Cl,a=e.length-1;let r=1;for(let o=1;o<a;++o){let l=!1;const c=e[o],h=e[o+1];if(c!==h&&(o!==1||c!==e[0]))if(s)l=!0;else{const d=o*n,u=d-n,f=d+n;for(let g=0;g!==n;++g){const v=t[d+g];if(v!==t[u+g]||v!==t[f+g]){l=!0;break}}}if(l){if(o!==r){e[r]=e[o];const d=o*n,u=r*n;for(let f=0;f!==n;++f)t[u+f]=t[d+f]}++r}}if(a>0){e[r]=e[a];for(let o=a*n,l=r*n,c=0;c!==n;++c)t[l+c]=t[o+c];++r}return r!==e.length?(this.times=e.slice(0,r),this.values=t.slice(0,r*n)):(this.times=e,this.values=t),this}clone(){const e=this.times.slice(),t=this.values.slice(),n=this.constructor,s=new n(this.name,e,t);return s.createInterpolant=this.createInterpolant,Qa(this.settings)&&(s.settings={inTangents:this.settings.inTangents.slice(),outTangents:this.settings.outTangents.slice()}),s}}function Ku(i,e){for(let t=0,n=i.length;t!==n;t+=2)i[t]+=e}function Yu(i,e){for(let t=0,n=i.length;t!==n;t+=2)i[t]*=e}ii.prototype.ValueTypeName="";ii.prototype.TimeBufferType=Float32Array;ii.prototype.ValueBufferType=Float32Array;ii.prototype.DefaultInterpolation=Sr;class Aa extends ii{constructor(e,t,n){super(e,t,n)}}Aa.prototype.ValueTypeName="bool";Aa.prototype.ValueBufferType=Array;Aa.prototype.DefaultInterpolation=xr;Aa.prototype.InterpolantFactoryMethodLinear=void 0;Aa.prototype.InterpolantFactoryMethodSmooth=void 0;class dm extends ii{constructor(e,t,n,s){super(e,t,n,s)}}dm.prototype.ValueTypeName="color";class Rr extends ii{constructor(e,t,n,s){super(e,t,n,s)}}Rr.prototype.ValueTypeName="number";class i_ extends Ea{constructor(e,t,n,s){super(e,t,n,s)}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=(n-t)/(s-t);let c=e*o;for(let h=c+o;c!==h;c+=4)Xn.slerpFlat(a,0,r,c-o,r,c,l);return a}}class Cr extends ii{constructor(e,t,n,s){super(e,t,n,s)}InterpolantFactoryMethodLinear(e){return new i_(this.times,this.values,this.getValueSize(),e)}}Cr.prototype.ValueTypeName="quaternion";Cr.prototype.InterpolantFactoryMethodSmooth=void 0;class Ra extends ii{constructor(e,t,n){super(e,t,n)}}Ra.prototype.ValueTypeName="string";Ra.prototype.ValueBufferType=Array;Ra.prototype.DefaultInterpolation=xr;Ra.prototype.InterpolantFactoryMethodLinear=void 0;Ra.prototype.InterpolantFactoryMethodSmooth=void 0;class el extends ii{constructor(e,t,n,s){super(e,t,n,s)}}el.prototype.ValueTypeName="vector";class s_{constructor(e="",t=-1,n=[],s=I1){this.name=e,this.tracks=n,this.duration=t,this.blendMode=s,this.uuid=yi(),this.userData={},this.duration<0&&this.resetDuration()}static parse(e){const t=[],n=e.tracks,s=1/(e.fps||1);for(let r=0,o=n.length;r!==o;++r)t.push(r_(n[r]).scale(s));const a=new this(e.name,e.duration,t,e.blendMode);return a.uuid=e.uuid,a.userData=JSON.parse(e.userData||"{}"),a}static toJSON(e){const t=[],n=e.tracks,s={name:e.name,duration:e.duration,tracks:t,uuid:e.uuid,blendMode:e.blendMode,userData:JSON.stringify(e.userData)};for(let a=0,r=n.length;a!==r;++a)t.push(ii.toJSON(n[a]));return s}static CreateFromMorphTargetSequence(e,t,n,s){const a=t.length,r=[];for(let o=0;o<a;o++){let l=[],c=[];l.push((o+a-1)%a,o,(o+1)%a),c.push(0,1,0);const h=Yb(l);l=ju(l,1,h),c=ju(c,1,h),!s&&l[0]===0&&(l.push(a),c.push(c[0])),r.push(new Rr(".morphTargetInfluences["+t[o].name+"]",l,c).scale(1/n))}return new this(e,-1,r)}static findByName(e,t){let n=e;if(!Array.isArray(e)){const s=e;n=s.geometry&&s.geometry.animations||s.animations}for(let s=0;s<n.length;s++)if(n[s].name===t)return n[s];return null}static CreateClipsFromMorphTargetSequences(e,t,n){const s={},a=/^([\w-]*?)([\d]+)$/;for(let o=0,l=e.length;o<l;o++){const c=e[o],h=c.name.match(a);if(h&&h.length>1){const d=h[1];let u=s[d];u||(s[d]=u=[]),u.push(c)}}const r=[];for(const o in s)r.push(this.CreateFromMorphTargetSequence(o,s[o],t,n));return r}resetDuration(){const e=this.tracks;let t=0;for(let n=0,s=e.length;n!==s;++n){const a=this.tracks[n];t=Math.max(t,a.times[a.times.length-1])}return this.duration=t,this}trim(){for(let e=0;e<this.tracks.length;e++)this.tracks[e].trim(0,this.duration);return this}validate(){let e=!0;for(let t=0;t<this.tracks.length;t++)e=e&&this.tracks[t].validate();return e}optimize(){for(let e=0;e<this.tracks.length;e++)this.tracks[e].optimize();return this}clone(){const e=[];for(let n=0;n<this.tracks.length;n++)e.push(this.tracks[n].clone());const t=new this.constructor(this.name,this.duration,e,this.blendMode);return t.userData=JSON.parse(JSON.stringify(this.userData)),t}toJSON(){return this.constructor.toJSON(this)}}function a_(i){switch(i.toLowerCase()){case"scalar":case"double":case"float":case"number":case"integer":return Rr;case"vector":case"vector2":case"vector3":case"vector4":return el;case"color":return dm;case"quaternion":return Cr;case"bool":case"boolean":return Aa;case"string":return Ra}throw new Error("THREE.KeyframeTrack: Unsupported typeName: "+i)}function r_(i){if(i.type===void 0)throw new Error("THREE.KeyframeTrack: track type undefined, can not parse");const e=a_(i.type);if(i.times===void 0){const n=[],s=[];Jb(i.keys,n,s,"value"),i.times=n,i.values=s}let t;return e.parse!==void 0?t=e.parse(i):t=new e(i.name,i.times,i.values,i.interpolation),Qa(i.settings)&&(t.settings={inTangents:is(i.settings.inTangents,Float32Array),outTangents:is(i.settings.outTangents,Float32Array)}),t}const Hi={enabled:!1,files:{},add:function(i,e){this.enabled!==!1&&(Ju(i)||(this.files[i]=e))},get:function(i){if(this.enabled!==!1&&!Ju(i))return this.files[i]},remove:function(i){delete this.files[i]},clear:function(){this.files={}}};function Ju(i){try{const e=i.slice(i.indexOf(":")+1);return new URL(e).protocol==="blob:"}catch{return!1}}class o_{constructor(e,t,n){const s=this;let a=!1,r=0,o=0,l;const c=[];this.onStart=void 0,this.onLoad=e,this.onProgress=t,this.onError=n,this._abortController=null,this.itemStart=function(h){o++,a===!1&&s.onStart!==void 0&&s.onStart(h,r,o),a=!0},this.itemEnd=function(h){r++,s.onProgress!==void 0&&s.onProgress(h,r,o),r===o&&(a=!1,s.onLoad!==void 0&&s.onLoad())},this.itemError=function(h){s.onError!==void 0&&s.onError(h)},this.resolveURL=function(h){return h=h.normalize("NFC"),l?l(h):h},this.setURLModifier=function(h){return l=h,this},this.addHandler=function(h,d){return c.push(h,d),this},this.removeHandler=function(h){const d=c.indexOf(h);return d!==-1&&c.splice(d,2),this},this.getHandler=function(h){for(let d=0,u=c.length;d<u;d+=2){const f=c[d],g=c[d+1];if(f.global&&(f.lastIndex=0),f.test(h))return g}return null},this.abort=function(){return this.abortController.abort(),this._abortController=null,this}}get abortController(){return this._abortController||(this._abortController=new AbortController),this._abortController}}const l_=new o_;class Fs{constructor(e){this.manager=e!==void 0?e:l_,this.crossOrigin="anonymous",this.withCredentials=!1,this.path="",this.resourcePath="",this.requestHeader={},this.priority="auto",this.cache="default",typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}load(){}loadAsync(e,t){const n=this;return new Promise(function(s,a){n.load(e,s,t,a)})}parse(){}setCrossOrigin(e){return this.crossOrigin=e,this}setWithCredentials(e){return this.withCredentials=e,this}setPath(e){return this.path=e,this}setResourcePath(e){return this.resourcePath=e,this}setRequestHeader(e){return this.requestHeader=e,this}setPriority(e){return this.priority=e,this}setCache(e){return this.cache=e,this}abort(){return this}}Fs.DEFAULT_MATERIAL_NAME="__DEFAULT";const Li={};class c_ extends Error{constructor(e,t){super(e),this.response=t}}class fd extends Fs{constructor(e){super(e),this.mimeType="",this.responseType="",this._abortController=new AbortController}load(e,t,n,s){e===void 0&&(e=""),this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const a=Hi.get(`file:${e}`);if(a!==void 0){this.manager.itemStart(e),setTimeout(()=>{t&&t(a),this.manager.itemEnd(e)},0);return}if(Li[e]!==void 0){Li[e].push({onLoad:t,onProgress:n,onError:s});return}Li[e]=[],Li[e].push({onLoad:t,onProgress:n,onError:s});const r=new Request(e,{headers:new Headers(this.requestHeader),credentials:this.withCredentials?"include":"same-origin",priority:this.priority,cache:this.cache,signal:typeof AbortSignal.any=="function"?AbortSignal.any([this._abortController.signal,this.manager.abortController.signal]):this._abortController.signal}),o=this.mimeType,l=this.responseType;fetch(r).then(c=>{if(c.status===200||c.status===0){if(c.status===0&&Oe("FileLoader: HTTP Status 0 received."),typeof ReadableStream>"u"||c.body===void 0||c.body.getReader===void 0)return c;const h=Li[e],d=c.body.getReader(),u=c.headers.get("X-File-Size")||c.headers.get("Content-Length"),f=u?parseInt(u):0,g=f!==0;let v=0;const m=new ReadableStream({start(p){_();function _(){d.read().then(({done:M,value:x})=>{if(M)p.close();else{v+=x.byteLength;const E=new ProgressEvent("progress",{lengthComputable:g,loaded:v,total:f});for(let T=0,b=h.length;T<b;T++){const S=h[T];S.onProgress&&S.onProgress(E)}p.enqueue(x),_()}},M=>{p.error(M)})}}});return new Response(m)}else throw new c_(`fetch for "${c.url}" responded with ${c.status}: ${c.statusText}`,c)}).then(c=>{switch(l){case"arraybuffer":return c.arrayBuffer();case"blob":return c.blob();case"document":return c.text().then(h=>new DOMParser().parseFromString(h,o));case"json":return c.json();default:if(o==="")return c.text();{const d=/charset="?([^;"\s]*)"?/i.exec(o),u=d&&d[1]?d[1].toLowerCase():void 0,f=new TextDecoder(u);return c.arrayBuffer().then(g=>f.decode(g))}}}).then(c=>{Hi.add(`file:${e}`,c);const h=Li[e];delete Li[e];for(let d=0,u=h.length;d<u;d++){const f=h[d];f.onLoad&&f.onLoad(c)}}).catch(c=>{const h=Li[e];if(h===void 0)throw this.manager.itemError(e),c;delete Li[e];for(let d=0,u=h.length;d<u;d++){const f=h[d];f.onError&&f.onError(c)}this.manager.itemError(e)}).finally(()=>{this.manager.itemEnd(e)}),this.manager.itemStart(e)}setResponseType(e){return this.responseType=e,this}setMimeType(e){return this.mimeType=e,this}abort(){return this._abortController.abort(),this._abortController=new AbortController,this}}const $s=new WeakMap;class h_ extends Fs{constructor(e){super(e)}load(e,t,n,s){this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const a=this,r=Hi.get(`image:${e}`);if(r!==void 0){if(r.complete===!0)a.manager.itemStart(e),setTimeout(function(){t&&t(r),a.manager.itemEnd(e)},0);else{let d=$s.get(r);d===void 0&&(d=[],$s.set(r,d)),d.push({onLoad:t,onError:s})}return r}const o=yr("img");function l(){h(),t&&t(this);const d=$s.get(this)||[];for(let u=0;u<d.length;u++){const f=d[u];f.onLoad&&f.onLoad(this)}$s.delete(this),a.manager.itemEnd(e)}function c(d){h(),s&&s(d),Hi.remove(`image:${e}`);const u=$s.get(this)||[];for(let f=0;f<u.length;f++){const g=u[f];g.onError&&g.onError(d)}$s.delete(this),a.manager.itemError(e),a.manager.itemEnd(e)}function h(){o.removeEventListener("load",l,!1),o.removeEventListener("error",c,!1)}return o.addEventListener("load",l,!1),o.addEventListener("error",c,!1),e.slice(0,5)!=="data:"&&this.crossOrigin!==void 0&&(o.crossOrigin=this.crossOrigin),Hi.add(`image:${e}`,o),a.manager.itemStart(e),o.fetchPriority=this.priority,o.src=e,o}}class d_ extends Fs{constructor(e){super(e)}load(e,t,n,s){const a=this,r=new Is,o=new fd(this.manager);return o.setPriority(this.priority),o.setCache(this.cache),o.setResponseType("arraybuffer"),o.setRequestHeader(this.requestHeader),o.setPath(this.path),o.setWithCredentials(a.withCredentials),o.load(e,function(l){let c;try{c=a.parse(l)}catch(h){s!==void 0?s(h):qe(h);return}a._applyTexData(r,c),t&&t(r,c)},n,s),r}createDataTexture(e){const t=new Is;return this._applyTexData(t,this.parse(e)),t}_applyTexData(e,t){t.image!==void 0?e.image=t.image:t.data!==void 0&&(e.image.width=t.width,e.image.height=t.height,e.image.data=t.data),e.wrapS=t.wrapS!==void 0?t.wrapS:Vn,e.wrapT=t.wrapT!==void 0?t.wrapT:Vn,e.magFilter=t.magFilter!==void 0?t.magFilter:Nt,e.minFilter=t.minFilter!==void 0?t.minFilter:Nt,e.anisotropy=t.anisotropy!==void 0?t.anisotropy:1,t.colorSpace!==void 0&&(e.colorSpace=t.colorSpace),t.flipY!==void 0&&(e.flipY=t.flipY),t.format!==void 0&&(e.format=t.format),t.type!==void 0&&(e.type=t.type),t.mipmaps!==void 0&&(e.mipmaps=t.mipmaps,e.minFilter=Qn),t.mipmapCount===1&&(e.minFilter=Nt),t.generateMipmaps!==void 0&&(e.generateMipmaps=t.generateMipmaps),e.needsUpdate=!0}}class u_ extends Fs{constructor(e){super(e)}load(e,t,n,s){const a=new jt,r=new h_(this.manager);return r.setPriority(this.priority),r.setCache(this.cache),r.setCrossOrigin(this.crossOrigin),r.setPath(this.path),r.load(e,function(o){a.image=o,a.needsUpdate=!0,t!==void 0&&t(a)},n,s),a}}class fl extends At{static registerNode(e){this.prototype._lightNode=e}constructor(e,t=1){super(),this.isLight=!0,this.type="Light",this.color=new He(e),this.intensity=t}copy(e,t){return super.copy(e,t),this.color.copy(e.color),this.intensity=e.intensity,this}toJSON(e){const t=super.toJSON(e);return t.object.color=this.color.getHex(),t.object.intensity=this.intensity,t}}class um extends fl{constructor(e,t,n){super(e,n),this.isHemisphereLight=!0,this.type="HemisphereLight",this.position.copy(At.DEFAULT_UP),this.updateMatrix(),this.groundColor=new He(t)}copy(e,t){return super.copy(e,t),this.groundColor.copy(e.groundColor),this}toJSON(e){const t=super.toJSON(e);return t.object.groundColor=this.groundColor.getHex(),t}}const tc=new je,$u=new F,Zu=new F;class pd{constructor(e){this.camera=e,this.intensity=1,this.bias=0,this.biasNode=null,this.normalBias=0,this.radius=1,this.blurSamples=8,this.mapSize=new ye(512,512),this.mapType=Sn,this.map=null,this.mapPass=null,this.matrix=new je,this.autoUpdate=!0,this.needsUpdate=!1,this._frustum=new Er,this._frameExtents=new ye(1,1),this._viewportCount=1,this._viewports=[new Ct(0,0,1,1)]}getViewportCount(){return this._viewportCount}getCamera(){return this.camera}getFrustum(){return this._frustum}updateMatrices(e){const t=this.camera;$u.setFromMatrixPosition(e.matrixWorld),t.position.copy($u),Zu.setFromMatrixPosition(e.target.matrixWorld),t.lookAt(Zu),t.updateMatrixWorld(),this._updateMatrix(t,this.matrix,this._frustum)}_updateMatrix(e,t,n,s){tc.multiplyMatrices(e.projectionMatrix,e.matrixWorldInverse),n.setFromProjectionMatrix(tc,e.coordinateSystem,e.reversedDepth);const a=this._frameExtents,r=s?s.z/a.x:1,o=s?s.w/a.y:1,l=s?s.x/a.x:0,c=s?s.y/a.y:0;e.coordinateSystem===Mr||e.reversedDepth?t.set(.5*r,0,0,.5*r+l,0,.5*o,0,.5*o+c,0,0,1,0,0,0,0,1):t.set(.5*r,0,0,.5*r+l,0,.5*o,0,.5*o+c,0,0,.5,.5,0,0,0,1),t.multiply(tc)}getViewport(e){return this._viewports[e]}getFrameExtents(){return this._frameExtents}dispose(){this.map&&this.map.dispose(),this.mapPass&&this.mapPass.dispose()}copy(e){return this.camera=e.camera.clone(),this.intensity=e.intensity,this.bias=e.bias,this.radius=e.radius,this.autoUpdate=e.autoUpdate,this.needsUpdate=e.needsUpdate,this.normalBias=e.normalBias,this.blurSamples=e.blurSamples,this.mapSize.copy(e.mapSize),this.mapType=e.mapType,this.biasNode=e.biasNode,this}clone(){return new this.constructor().copy(this)}toJSON(){const e={};return e.intensity=this.intensity,e.bias=this.bias,e.normalBias=this.normalBias,e.radius=this.radius,e.blurSamples=this.blurSamples,e.mapSize=this.mapSize.toArray(),e.mapType=this.mapType,e.camera=this.camera.toJSON(!1).object,delete e.camera.matrix,e}}const fo=new F,po=new Xn,si=new F;class fm extends At{constructor(){super(),this.isCamera=!0,this.type="Camera",this.matrixWorldInverse=new je,this.projectionMatrix=new je,this.projectionMatrixInverse=new je,this.coordinateSystem=ei,this._reversedDepth=!1}get reversedDepth(){return this._reversedDepth}copy(e,t){return super.copy(e,t),this.matrixWorldInverse.copy(e.matrixWorldInverse),this.projectionMatrix.copy(e.projectionMatrix),this.projectionMatrixInverse.copy(e.projectionMatrixInverse),this.coordinateSystem=e.coordinateSystem,this}getWorldDirection(e){return super.getWorldDirection(e).negate()}updateMatrixWorld(e){super.updateMatrixWorld(e),this.matrixWorld.decompose(fo,po,si),si.x===1&&si.y===1&&si.z===1?this.matrixWorldInverse.copy(this.matrixWorld).invert():this.matrixWorldInverse.compose(fo,po,si.set(1,1,1)).invert()}updateWorldMatrix(e,t,n=!1){super.updateWorldMatrix(e,t,n),this.matrixWorld.decompose(fo,po,si),si.x===1&&si.y===1&&si.z===1?this.matrixWorldInverse.copy(this.matrixWorld).invert():this.matrixWorldInverse.compose(fo,po,si.set(1,1,1)).invert()}clone(){return new this.constructor().copy(this)}}const Qi=new F,Qu=new ye,ef=new ye;class xn extends fm{constructor(e=50,t=1,n=.1,s=2e3){super(),this.isPerspectiveCamera=!0,this.type="PerspectiveCamera",this.fov=e,this.zoom=1,this.near=n,this.far=s,this.focus=10,this.aspect=t,this.view=null,this.filmGauge=35,this.filmOffset=0,this.updateProjectionMatrix()}copy(e,t){return super.copy(e,t),this.fov=e.fov,this.zoom=e.zoom,this.near=e.near,this.far=e.far,this.focus=e.focus,this.aspect=e.aspect,this.view=e.view===null?null:Object.assign({},e.view),this.filmGauge=e.filmGauge,this.filmOffset=e.filmOffset,this}setFocalLength(e){const t=.5*this.getFilmHeight()/e;this.fov=Sa*2*Math.atan(t),this.updateProjectionMatrix()}getFocalLength(){const e=Math.tan(lr*.5*this.fov);return .5*this.getFilmHeight()/e}getEffectiveFOV(){return Sa*2*Math.atan(Math.tan(lr*.5*this.fov)/this.zoom)}getFilmWidth(){return this.filmGauge*Math.min(this.aspect,1)}getFilmHeight(){return this.filmGauge/Math.max(this.aspect,1)}getViewBounds(e,t,n){Qi.set(-1,-1,.5).applyMatrix4(this.projectionMatrixInverse),t.set(Qi.x,Qi.y).multiplyScalar(-e/Qi.z),Qi.set(1,1,.5).applyMatrix4(this.projectionMatrixInverse),n.set(Qi.x,Qi.y).multiplyScalar(-e/Qi.z)}getViewSize(e,t){return this.getViewBounds(e,Qu,ef),t.subVectors(ef,Qu)}setViewOffset(e,t,n,s,a,r){this.aspect=e/t,this.view===null&&(this.view={enabled:!0,fullWidth:1,fullHeight:1,offsetX:0,offsetY:0,width:1,height:1}),this.view.enabled=!0,this.view.fullWidth=e,this.view.fullHeight=t,this.view.offsetX=n,this.view.offsetY=s,this.view.width=a,this.view.height=r,this.updateProjectionMatrix()}clearViewOffset(){this.view!==null&&(this.view.enabled=!1),this.updateProjectionMatrix()}updateProjectionMatrix(){const e=this.near;let t=e*Math.tan(lr*.5*this.fov)/this.zoom,n=2*t,s=this.aspect*n,a=-.5*s;const r=this.view;if(this.view!==null&&this.view.enabled){const l=r.fullWidth,c=r.fullHeight;a+=r.offsetX*s/l,t-=r.offsetY*n/c,s*=r.width/l,n*=r.height/c}const o=this.filmOffset;o!==0&&(a+=e*o/this.getFilmWidth()),this.projectionMatrix.makePerspective(a,a+s,t,t-n,e,this.far,this.coordinateSystem,this.reversedDepth),this.projectionMatrixInverse.copy(this.projectionMatrix).invert()}toJSON(e){const t=super.toJSON(e);return t.object.fov=this.fov,t.object.zoom=this.zoom,t.object.near=this.near,t.object.far=this.far,t.object.focus=this.focus,t.object.aspect=this.aspect,this.view!==null&&(t.object.view=Object.assign({},this.view)),t.object.filmGauge=this.filmGauge,t.object.filmOffset=this.filmOffset,t}}class f_ extends pd{constructor(){super(new xn(50,1,.5,500)),this.isSpotLightShadow=!0,this.focus=1,this.aspect=1}updateMatrices(e){const t=this.camera,n=Sa*2*e.angle*this.focus,s=this.mapSize.width/this.mapSize.height*this.aspect,a=e.distance||t.far;(n!==t.fov||s!==t.aspect||a!==t.far)&&(t.fov=n,t.aspect=s,t.far=a,t.updateProjectionMatrix()),super.updateMatrices(e)}copy(e){return super.copy(e),this.focus=e.focus,this.aspect=e.aspect,this}toJSON(){const e=super.toJSON();return e.focus=this.focus,e.aspect=this.aspect,e}}class md extends fl{constructor(e,t,n=0,s=Math.PI/3,a=0,r=2){super(e,t),this.isSpotLight=!0,this.type="SpotLight",this.position.copy(At.DEFAULT_UP),this.updateMatrix(),this.target=new At,this.distance=n,this.angle=s,this.penumbra=a,this.decay=r,this.map=null,this.shadow=new f_}get power(){return this.intensity*Math.PI}set power(e){this.intensity=e/Math.PI}dispose(){super.dispose(),this.shadow.dispose()}copy(e,t){return super.copy(e,t),this.distance=e.distance,this.angle=e.angle,this.penumbra=e.penumbra,this.decay=e.decay,this.target=e.target.clone(),this.map=e.map,this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.distance=this.distance,t.object.angle=this.angle,t.object.decay=this.decay,t.object.penumbra=this.penumbra,t.object.target=this.target.uuid,this.map&&this.map.isTexture&&(t.object.map=this.map.toJSON(e).uuid),t.object.shadow=this.shadow.toJSON(),t}}class p_ extends pd{constructor(){super(new xn(90,1,.5,500)),this.isPointLightShadow=!0}}class pm extends fl{constructor(e,t,n=0,s=2){super(e,t),this.isPointLight=!0,this.type="PointLight",this.distance=n,this.decay=s,this.shadow=new p_}get power(){return this.intensity*4*Math.PI}set power(e){this.intensity=e/(4*Math.PI)}dispose(){super.dispose(),this.shadow.dispose()}copy(e,t){return super.copy(e,t),this.distance=e.distance,this.decay=e.decay,this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.distance=this.distance,t.object.decay=this.decay,t.object.shadow=this.shadow.toJSON(),t}}class pl extends fm{constructor(e=-1,t=1,n=1,s=-1,a=.1,r=2e3){super(),this.isOrthographicCamera=!0,this.type="OrthographicCamera",this.zoom=1,this.view=null,this.left=e,this.right=t,this.top=n,this.bottom=s,this.near=a,this.far=r,this.updateProjectionMatrix()}copy(e,t){return super.copy(e,t),this.left=e.left,this.right=e.right,this.top=e.top,this.bottom=e.bottom,this.near=e.near,this.far=e.far,this.zoom=e.zoom,this.view=e.view===null?null:Object.assign({},e.view),this}setViewOffset(e,t,n,s,a,r){this.view===null&&(this.view={enabled:!0,fullWidth:1,fullHeight:1,offsetX:0,offsetY:0,width:1,height:1}),this.view.enabled=!0,this.view.fullWidth=e,this.view.fullHeight=t,this.view.offsetX=n,this.view.offsetY=s,this.view.width=a,this.view.height=r,this.updateProjectionMatrix()}clearViewOffset(){this.view!==null&&(this.view.enabled=!1),this.updateProjectionMatrix()}updateProjectionMatrix(){const e=(this.right-this.left)/(2*this.zoom),t=(this.top-this.bottom)/(2*this.zoom),n=(this.right+this.left)/2,s=(this.top+this.bottom)/2;let a=n-e,r=n+e,o=s+t,l=s-t;if(this.view!==null&&this.view.enabled){const c=(this.right-this.left)/this.view.fullWidth/this.zoom,h=(this.top-this.bottom)/this.view.fullHeight/this.zoom;a+=c*this.view.offsetX,r=a+c*this.view.width,o-=h*this.view.offsetY,l=o-h*this.view.height}this.projectionMatrix.makeOrthographic(a,r,o,l,this.near,this.far,this.coordinateSystem,this.reversedDepth),this.projectionMatrixInverse.copy(this.projectionMatrix).invert()}toJSON(e){const t=super.toJSON(e);return t.object.zoom=this.zoom,t.object.left=this.left,t.object.right=this.right,t.object.top=this.top,t.object.bottom=this.bottom,t.object.near=this.near,t.object.far=this.far,this.view!==null&&(t.object.view=Object.assign({},this.view)),t}}class m_ extends pd{constructor(){super(new pl(-5,5,5,-5,.5,500)),this.isDirectionalLightShadow=!0}}class Sh extends fl{constructor(e,t){super(e,t),this.isDirectionalLight=!0,this.type="DirectionalLight",this.position.copy(At.DEFAULT_UP),this.updateMatrix(),this.target=new At,this.shadow=new m_}dispose(){super.dispose(),this.shadow.dispose()}copy(e){return super.copy(e),this.target=e.target.clone(),this.shadow=e.shadow.clone(),this}toJSON(e){const t=super.toJSON(e);return t.object.shadow=this.shadow.toJSON(),t.object.target=this.target.uuid,t}}class hr{static extractUrlBase(e){const t=e.lastIndexOf("/");return t===-1?"./":e.slice(0,t+1)}static resolveURL(e,t){return typeof e!="string"||e===""?"":(/^https?:\/\//i.test(t)&&/^\//.test(e)&&(t=t.replace(/(^https?:\/\/[^\/]+).*/i,"$1")),/^(https?:)?\/\//i.test(e)||/^data:.*,.*$/i.test(e)||/^blob:.*$/i.test(e)?e:t+e)}}const nc=new WeakMap;class g_ extends Fs{constructor(e){super(e),this.isImageBitmapLoader=!0,typeof createImageBitmap>"u"&&Oe("ImageBitmapLoader: createImageBitmap() not supported."),typeof fetch>"u"&&Oe("ImageBitmapLoader: fetch() not supported."),this.options={premultiplyAlpha:"none"},this._abortController=new AbortController}setOptions(e){return this.options=e,this}load(e,t,n,s){e===void 0&&(e=""),this.path!==void 0&&(e=this.path+e),e=this.manager.resolveURL(e);const a=this,r=Hi.get(`image-bitmap:${e}`);if(r!==void 0){if(a.manager.itemStart(e),r.then){r.then(c=>{nc.has(r)===!0?(s&&s(nc.get(r)),a.manager.itemError(e),a.manager.itemEnd(e)):(t&&t(c),a.manager.itemEnd(e))});return}setTimeout(function(){t&&t(r),a.manager.itemEnd(e)},0);return}const o={};o.credentials=this.withCredentials||this.crossOrigin!=="anonymous"?"include":"same-origin",o.headers=this.requestHeader,o.priority=this.priority,o.cache=this.cache,o.signal=typeof AbortSignal.any=="function"?AbortSignal.any([this._abortController.signal,this.manager.abortController.signal]):this._abortController.signal;const l=fetch(e,o).then(function(c){return c.blob()}).then(function(c){return createImageBitmap(c,Object.assign({},a.options,{colorSpaceConversion:"none"}))}).then(function(c){return Hi.add(`image-bitmap:${e}`,c),t&&t(c),a.manager.itemEnd(e),c}).catch(function(c){s&&s(c),nc.set(l,c),Hi.remove(`image-bitmap:${e}`),a.manager.itemError(e),a.manager.itemEnd(e)});Hi.add(`image-bitmap:${e}`,l),a.manager.itemStart(e)}abort(){return this._abortController.abort(),this._abortController=new AbortController,this}}const Zs=-90,Qs=1;class Mh extends At{constructor(e,t,n){super(),this.type="CubeCamera",this.renderTarget=n,this.coordinateSystem=null,this.activeMipmapLevel=0;const s=new xn(Zs,Qs,e,t);s.layers=this.layers,this.add(s);const a=new xn(Zs,Qs,e,t);a.layers=this.layers,this.add(a);const r=new xn(Zs,Qs,e,t);r.layers=this.layers,this.add(r);const o=new xn(Zs,Qs,e,t);o.layers=this.layers,this.add(o);const l=new xn(Zs,Qs,e,t);l.layers=this.layers,this.add(l);const c=new xn(Zs,Qs,e,t);c.layers=this.layers,this.add(c)}updateCoordinateSystem(){const e=this.coordinateSystem,t=this.children.concat(),[n,s,a,r,o,l]=t;for(const c of t)this.remove(c);if(e===ei)n.up.set(0,1,0),n.lookAt(1,0,0),s.up.set(0,1,0),s.lookAt(-1,0,0),a.up.set(0,0,-1),a.lookAt(0,1,0),r.up.set(0,0,1),r.lookAt(0,-1,0),o.up.set(0,1,0),o.lookAt(0,0,1),l.up.set(0,1,0),l.lookAt(0,0,-1);else if(e===Mr)n.up.set(0,-1,0),n.lookAt(-1,0,0),s.up.set(0,-1,0),s.lookAt(1,0,0),a.up.set(0,0,1),a.lookAt(0,1,0),r.up.set(0,0,-1),r.lookAt(0,-1,0),o.up.set(0,-1,0),o.lookAt(0,0,1),l.up.set(0,-1,0),l.lookAt(0,0,-1);else throw new Error("THREE.CubeCamera.updateCoordinateSystem(): Invalid coordinate system: "+e);for(const c of t)this.add(c),c.updateMatrixWorld()}update(e,t){this.parent===null&&this.updateMatrixWorld();const{renderTarget:n,activeMipmapLevel:s}=this;this.coordinateSystem!==e.coordinateSystem&&(this.coordinateSystem=e.coordinateSystem,this.updateCoordinateSystem());const[a,r,o,l,c,h]=this.children,d=e.getRenderTarget(),u=e.getActiveCubeFace(),f=e.getActiveMipmapLevel(),g=e.xr.enabled;e.xr.enabled=!1;const v=n.texture.mipmapsAutoUpdate;n.texture.mipmapsAutoUpdate=!1;let m=!1;e.isWebGLRenderer===!0?m=e.state.buffers.depth.getReversed():m=e.reversedDepthBuffer,e.setRenderTarget(n,0,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,a),e.setRenderTarget(n,1,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,r),e.setRenderTarget(n,2,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,o),e.setRenderTarget(n,3,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,l),e.setRenderTarget(n,4,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,c),n.texture.mipmapsAutoUpdate=v,e.setRenderTarget(n,5,s),m&&e.autoClear===!1&&e.clearDepth(),e.render(t,h),e.setRenderTarget(d,u,f),e.xr.enabled=g,n.texture.needsPMREMUpdate=!0}}class b_ extends xn{constructor(e=[]){super(),this.isArrayCamera=!0,this.isMultiViewCamera=!1,this.cameras=e,this.perCameraFrustumCulled=!1}}const gd="\\[\\]\\.:\\/",__=new RegExp("["+gd+"]","g"),bd="[^"+gd+"]",v_="[^"+gd.replace("\\.","")+"]",x_=/((?:WC+[\/:])*)/.source.replace("WC",bd),S_=/(WCOD+)?/.source.replace("WCOD",v_),M_=/(?:\.(WC+)(?:\[(.+)\])?)?/.source.replace("WC",bd),y_=/\.(WC+)(?:\[(.+)\])?/.source.replace("WC",bd),w_=new RegExp("^"+x_+S_+M_+y_+"$"),T_=["material","materials","bones","map"];class E_{constructor(e,t,n){const s=n||yt.parseTrackName(t);this._targetGroup=e,this._bindings=e.subscribe_(t,s)}getValue(e,t){this.bind();const n=this._targetGroup.nCachedObjects_,s=this._bindings[n];s!==void 0&&s.getValue(e,t)}setValue(e,t){const n=this._bindings;for(let s=this._targetGroup.nCachedObjects_,a=n.length;s!==a;++s)n[s].setValue(e,t)}bind(){const e=this._bindings;for(let t=this._targetGroup.nCachedObjects_,n=e.length;t!==n;++t)e[t].bind()}unbind(){const e=this._bindings;for(let t=this._targetGroup.nCachedObjects_,n=e.length;t!==n;++t)e[t].unbind()}}class yt{constructor(e,t,n){this.path=t,this.parsedPath=n||yt.parseTrackName(t),this.node=yt.findNode(e,this.parsedPath.nodeName),this.rootNode=e,this.getValue=this._getValue_unbound,this.setValue=this._setValue_unbound}static create(e,t,n){return e&&e.isAnimationObjectGroup?new yt.Composite(e,t,n):new yt(e,t,n)}static sanitizeNodeName(e){return e.replace(/\s/g,"_").replace(__,"")}static parseTrackName(e){const t=w_.exec(e);if(t===null)throw new Error("THREE.PropertyBinding: Cannot parse trackName: "+e);const n={nodeName:t[2],objectName:t[3],objectIndex:t[4],propertyName:t[5],propertyIndex:t[6]},s=n.nodeName&&n.nodeName.lastIndexOf(".");if(s!==void 0&&s!==-1){const a=n.nodeName.substring(s+1);T_.indexOf(a)!==-1&&(n.nodeName=n.nodeName.substring(0,s),n.objectName=a)}if(n.propertyName===null||n.propertyName.length===0)throw new Error("THREE.PropertyBinding: can not parse propertyName from trackName: "+e);return n}static findNode(e,t){if(t===void 0||t===""||t==="."||t===-1||t===e.name||t===e.uuid)return e;if(e.skeleton){const n=e.skeleton.getBoneByName(t);if(n!==void 0)return n}if(e.children){const n=function(a){for(let r=0;r<a.length;r++){const o=a[r];if(o.name===t||o.uuid===t)return o;const l=n(o.children);if(l)return l}return null},s=n(e.children);if(s)return s}return null}_getValue_unavailable(){}_setValue_unavailable(){}_getValue_direct(e,t){e[t]=this.targetObject[this.propertyName]}_getValue_array(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)e[t++]=n[s]}_getValue_arrayElement(e,t){e[t]=this.resolvedProperty[this.propertyIndex]}_getValue_toArray(e,t){this.resolvedProperty.toArray(e,t)}_setValue_direct(e,t){this.targetObject[this.propertyName]=e[t]}_setValue_direct_setNeedsUpdate(e,t){this.targetObject[this.propertyName]=e[t],this.targetObject.needsUpdate=!0}_setValue_direct_setMatrixWorldNeedsUpdate(e,t){this.targetObject[this.propertyName]=e[t],this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_array(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)n[s]=e[t++]}_setValue_array_setNeedsUpdate(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)n[s]=e[t++];this.targetObject.needsUpdate=!0}_setValue_array_setMatrixWorldNeedsUpdate(e,t){const n=this.resolvedProperty;for(let s=0,a=n.length;s!==a;++s)n[s]=e[t++];this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_arrayElement(e,t){this.resolvedProperty[this.propertyIndex]=e[t]}_setValue_arrayElement_setNeedsUpdate(e,t){this.resolvedProperty[this.propertyIndex]=e[t],this.targetObject.needsUpdate=!0}_setValue_arrayElement_setMatrixWorldNeedsUpdate(e,t){this.resolvedProperty[this.propertyIndex]=e[t],this.targetObject.matrixWorldNeedsUpdate=!0}_setValue_fromArray(e,t){this.resolvedProperty.fromArray(e,t)}_setValue_fromArray_setNeedsUpdate(e,t){this.resolvedProperty.fromArray(e,t),this.targetObject.needsUpdate=!0}_setValue_fromArray_setMatrixWorldNeedsUpdate(e,t){this.resolvedProperty.fromArray(e,t),this.targetObject.matrixWorldNeedsUpdate=!0}_getValue_unbound(e,t){this.bind(),this.getValue(e,t)}_setValue_unbound(e,t){this.bind(),this.setValue(e,t)}bind(){let e=this.node;const t=this.parsedPath,n=t.objectName,s=t.propertyName;let a=t.propertyIndex;if(e||(e=yt.findNode(this.rootNode,t.nodeName),this.node=e),this.getValue=this._getValue_unavailable,this.setValue=this._setValue_unavailable,!e){Oe("PropertyBinding: No target node found for track: "+this.path+".");return}if(n){let c=t.objectIndex;switch(n){case"materials":if(!e.material){qe("PropertyBinding: Can not bind to material as node does not have a material.",this);return}if(!e.material.materials){qe("PropertyBinding: Can not bind to material.materials as node.material does not have a materials array.",this);return}e=e.material.materials;break;case"bones":if(!e.skeleton){qe("PropertyBinding: Can not bind to bones as node does not have a skeleton.",this);return}e=e.skeleton.bones;for(let h=0;h<e.length;h++)if(e[h].name===c){c=h;break}break;case"map":if("map"in e){e=e.map;break}if(!e.material){qe("PropertyBinding: Can not bind to material as node does not have a material.",this);return}if(!e.material.map){qe("PropertyBinding: Can not bind to material.map as node.material does not have a map.",this);return}e=e.material.map;break;default:if(e[n]===void 0){qe("PropertyBinding: Can not bind to objectName of node undefined.",this);return}e=e[n]}if(c!==void 0){if(e[c]===void 0){qe("PropertyBinding: Trying to bind to objectIndex of objectName, but is undefined.",this,e);return}e=e[c]}}const r=e[s];if(r===void 0){const c=t.nodeName;qe("PropertyBinding: Trying to update property for track: "+c+"."+s+" but it wasn't found.",e);return}let o=this.Versioning.None;this.targetObject=e,e.isMaterial===!0?o=this.Versioning.NeedsUpdate:e.isObject3D===!0&&(o=this.Versioning.MatrixWorldNeedsUpdate);let l=this.BindingType.Direct;if(a!==void 0){if(s==="morphTargetInfluences"){if(!e.geometry){qe("PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.",this);return}if(!e.geometry.morphAttributes){qe("PropertyBinding: Can not bind to morphTargetInfluences because node does not have a geometry.morphAttributes.",this);return}e.morphTargetDictionary[a]!==void 0&&(a=e.morphTargetDictionary[a])}l=this.BindingType.ArrayElement,this.resolvedProperty=r,this.propertyIndex=a}else r.fromArray!==void 0&&r.toArray!==void 0?(l=this.BindingType.HasFromToArray,this.resolvedProperty=r):Array.isArray(r)?(l=this.BindingType.EntireArray,this.resolvedProperty=r):this.propertyName=s;this.getValue=this.GetterByBindingType[l],this.setValue=this.SetterByBindingTypeAndVersioning[l][o]}unbind(){this.node=null,this.getValue=this._getValue_unbound,this.setValue=this._setValue_unbound}}yt.Composite=E_;yt.prototype.BindingType={Direct:0,EntireArray:1,ArrayElement:2,HasFromToArray:3};yt.prototype.Versioning={None:0,NeedsUpdate:1,MatrixWorldNeedsUpdate:2};yt.prototype.GetterByBindingType=[yt.prototype._getValue_direct,yt.prototype._getValue_array,yt.prototype._getValue_arrayElement,yt.prototype._getValue_toArray];yt.prototype.SetterByBindingTypeAndVersioning=[[yt.prototype._setValue_direct,yt.prototype._setValue_direct_setNeedsUpdate,yt.prototype._setValue_direct_setMatrixWorldNeedsUpdate],[yt.prototype._setValue_array,yt.prototype._setValue_array_setNeedsUpdate,yt.prototype._setValue_array_setMatrixWorldNeedsUpdate],[yt.prototype._setValue_arrayElement,yt.prototype._setValue_arrayElement_setNeedsUpdate,yt.prototype._setValue_arrayElement_setMatrixWorldNeedsUpdate],[yt.prototype._setValue_fromArray,yt.prototype._setValue_fromArray_setNeedsUpdate,yt.prototype._setValue_fromArray_setMatrixWorldNeedsUpdate]];const tf=new je;class A_{constructor(e,t,n=0,s=1/0){this.ray=new Ta(e,t),this.near=n,this.far=s,this.camera=null,this.layers=new rd,this.params={Mesh:{},Line:{threshold:1},LOD:{},Points:{threshold:1},Sprite:{}}}set(e,t){this.ray.set(e,t)}setFromCamera(e,t){t.isPerspectiveCamera?(this.ray.origin.setFromMatrixPosition(t.matrixWorld),this.ray.direction.set(e.x,e.y,.5).unproject(t).sub(this.ray.origin).normalize(),this.camera=t):t.isOrthographicCamera?(this.ray.origin.set(e.x,e.y,t.projectionMatrix.elements[14]).unproject(t),this.ray.direction.set(0,0,-1).transformDirection(t.matrixWorld),this.camera=t):qe("Raycaster: Unsupported camera type: "+t.type)}setFromXRController(e){return tf.identity().extractRotation(e.matrixWorld),this.ray.origin.setFromMatrixPosition(e.matrixWorld),this.ray.direction.set(0,0,-1).applyMatrix4(tf),this}intersectObject(e,t=!0,n=[]){return yh(e,this,n,t),n.sort(nf),n}intersectObjects(e,t=!0,n=[]){for(let s=0,a=e.length;s<a;s++)yh(e[s],this,n,t);return n.sort(nf),n}}function nf(i,e){return i.distance-e.distance}function yh(i,e,t,n){let s=!0;if(i.layers.test(e.layers)&&i.raycast(e,t)===!1&&(s=!1),s===!0&&n===!0){const a=i.children;for(let r=0,o=a.length;r<o;r++)yh(a[r],e,t,!0)}}class sf{constructor(e=1,t=0,n=0){this.radius=e,this.phi=t,this.theta=n}set(e,t,n){return this.radius=e,this.phi=t,this.theta=n,this}copy(e){return this.radius=e.radius,this.phi=e.phi,this.theta=e.theta,this}makeSafe(){return this.phi=it(this.phi,1e-6,Math.PI-1e-6),this}setFromVector3(e){return this.setFromCartesianCoords(e.x,e.y,e.z)}setFromCartesianCoords(e,t,n){return this.radius=Math.sqrt(e*e+t*t+n*n),this.radius===0?(this.theta=0,this.phi=0):(this.theta=Math.atan2(e,n),this.phi=Math.acos(it(t/this.radius,-1,1))),this}clone(){return new this.constructor().copy(this)}}class R_ extends cs{constructor(e,t=null){super(),this.object=e,this.domElement=t,this.enabled=!0,this.state=-1,this.keys={},this.mouseButtons={LEFT:null,MIDDLE:null,RIGHT:null},this.touches={ONE:null,TWO:null}}connect(e){this.domElement!==null&&this.disconnect(),this.domElement=e}disconnect(){}dispose(){}update(){}}function af(i,e,t,n){const s=C_(n);switch(t){case zp:return i*e;case Zh:return i*e/s.components*s.byteLength;case Qh:return i*e/s.components*s.byteLength;case Ls:return i*e*2/s.components*s.byteLength;case ed:return i*e*2/s.components*s.byteLength;case Gp:return i*e*3/s.components*s.byteLength;case Wn:return i*e*4/s.components*s.byteLength;case td:return i*e*4/s.components*s.byteLength;case Io:case No:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*8;case Fo:case Uo:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case Wc:case Xc:return Math.max(i,16)*Math.max(e,8)/4;case Vc:case qc:return Math.max(i,8)*Math.max(e,8)/2;case jc:case Kc:case Jc:case $c:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*8;case Yc:case Xo:case Zc:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case Qc:return Math.floor((i+3)/4)*Math.floor((e+3)/4)*16;case eh:return Math.floor((i+4)/5)*Math.floor((e+3)/4)*16;case th:return Math.floor((i+4)/5)*Math.floor((e+4)/5)*16;case nh:return Math.floor((i+5)/6)*Math.floor((e+4)/5)*16;case ih:return Math.floor((i+5)/6)*Math.floor((e+5)/6)*16;case sh:return Math.floor((i+7)/8)*Math.floor((e+4)/5)*16;case ah:return Math.floor((i+7)/8)*Math.floor((e+5)/6)*16;case rh:return Math.floor((i+7)/8)*Math.floor((e+7)/8)*16;case oh:return Math.floor((i+9)/10)*Math.floor((e+4)/5)*16;case lh:return Math.floor((i+9)/10)*Math.floor((e+5)/6)*16;case ch:return Math.floor((i+9)/10)*Math.floor((e+7)/8)*16;case hh:return Math.floor((i+9)/10)*Math.floor((e+9)/10)*16;case dh:return Math.floor((i+11)/12)*Math.floor((e+9)/10)*16;case uh:return Math.floor((i+11)/12)*Math.floor((e+11)/12)*16;case fh:case ph:case mh:return Math.ceil(i/4)*Math.ceil(e/4)*16;case gh:case bh:return Math.ceil(i/4)*Math.ceil(e/4)*8;case jo:case _h:return Math.ceil(i/4)*Math.ceil(e/4)*16}throw new Error(`Unable to determine texture byte length for ${t} format.`)}function C_(i){switch(i){case Sn:case Up:return{byteLength:1,components:1};case vr:case Op:case Xt:return{byteLength:2,components:1};case Jh:case $h:return{byteLength:2,components:4};case Mi:case Yh:case Mn:return{byteLength:4,components:1};case kp:case Bp:return{byteLength:4,components:3}}throw new Error(`THREE.TextureUtils: Unknown texture type ${i}.`)}typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("register",{detail:{revision:jh}}));typeof window<"u"&&(window.__THREE__?Oe("WARNING: Multiple instances of Three.js being imported."):window.__THREE__=jh);/**
 * @license
 * Copyright 2010-2026 Three.js Authors
 * SPDX-License-Identifier: MIT
 */function mm(){let i=null,e=!1,t=null,n=null;function s(a,r){n=i.requestAnimationFrame(s),t(a,r)}return{start:function(){e!==!0&&t!==null&&i!==null&&(n=i.requestAnimationFrame(s),e=!0)},stop:function(){i!==null&&i.cancelAnimationFrame(n),e=!1},setAnimationLoop:function(a){t=a},setContext:function(a){i=a}}}function P_(i){const e=new WeakMap;function t(o,l){const c=o.array,h=o.usage,d=c.byteLength,u=i.createBuffer();i.bindBuffer(l,u),i.bufferData(l,c,h),o.onUploadCallback();let f;if(c instanceof Float32Array)f=i.FLOAT;else if(typeof Float16Array<"u"&&c instanceof Float16Array)f=i.HALF_FLOAT;else if(c instanceof Uint16Array)o.isFloat16BufferAttribute?f=i.HALF_FLOAT:f=i.UNSIGNED_SHORT;else if(c instanceof Int16Array)f=i.SHORT;else if(c instanceof Uint32Array)f=i.UNSIGNED_INT;else if(c instanceof Int32Array)f=i.INT;else if(c instanceof Int8Array)f=i.BYTE;else if(c instanceof Uint8Array)f=i.UNSIGNED_BYTE;else if(c instanceof Uint8ClampedArray)f=i.UNSIGNED_BYTE;else throw new Error("THREE.WebGLAttributes: Unsupported buffer data format: "+c);return{buffer:u,type:f,bytesPerElement:c.BYTES_PER_ELEMENT,version:o.version,size:d}}function n(o,l,c){const h=l.array,d=l.updateRanges;if(i.bindBuffer(c,o),d.length===0)i.bufferSubData(c,0,h);else{d.sort((f,g)=>f.start-g.start);let u=0;for(let f=1;f<d.length;f++){const g=d[u],v=d[f];v.start<=g.start+g.count+1?g.count=Math.max(g.count,v.start+v.count-g.start):(++u,d[u]=v)}d.length=u+1;for(let f=0,g=d.length;f<g;f++){const v=d[f];i.bufferSubData(c,v.start*h.BYTES_PER_ELEMENT,h,v.start,v.count)}l.clearUpdateRanges()}l.onUploadCallback()}function s(o){return o.isInterleavedBufferAttribute&&(o=o.data),e.get(o)}function a(o){o.isInterleavedBufferAttribute&&(o=o.data);const l=e.get(o);l&&(i.deleteBuffer(l.buffer),e.delete(o))}function r(o,l){if(o.isInterleavedBufferAttribute&&(o=o.data),o.isGLBufferAttribute){const h=e.get(o);(!h||h.version<o.version)&&e.set(o,{buffer:o.buffer,type:o.type,bytesPerElement:o.elementSize,version:o.version});return}const c=e.get(o);if(c===void 0)e.set(o,t(o,l));else if(c.version<o.version){if(c.size!==o.array.byteLength)throw new Error("THREE.WebGLAttributes: The size of the buffer attribute's array buffer does not match the original size. Resizing buffer attributes is not supported.");n(c.buffer,o,l),c.version=o.version}}return{get:s,remove:a,update:r}}var D_=`#ifdef USE_ALPHAHASH
	if ( diffuseColor.a < getAlphaHashThreshold( vPosition ) ) discard;
#endif`,L_=`#ifdef USE_ALPHAHASH
	const float ALPHA_HASH_SCALE = 0.05;
	float hash2D( vec2 value ) {
		return fract( 1.0e4 * sin( 17.0 * value.x + 0.1 * value.y ) * ( 0.1 + abs( sin( 13.0 * value.y + value.x ) ) ) );
	}
	float hash3D( vec3 value ) {
		return hash2D( vec2( hash2D( value.xy ), value.z ) );
	}
	float getAlphaHashThreshold( vec3 position ) {
		float maxDeriv = max(
			length( dFdx( position.xyz ) ),
			length( dFdy( position.xyz ) )
		);
		float pixScale = 1.0 / ( ALPHA_HASH_SCALE * maxDeriv );
		vec2 pixScales = vec2(
			exp2( floor( log2( pixScale ) ) ),
			exp2( ceil( log2( pixScale ) ) )
		);
		vec2 alpha = vec2(
			hash3D( floor( pixScales.x * position.xyz ) ),
			hash3D( floor( pixScales.y * position.xyz ) )
		);
		float lerpFactor = fract( log2( pixScale ) );
		float x = ( 1.0 - lerpFactor ) * alpha.x + lerpFactor * alpha.y;
		float a = min( lerpFactor, 1.0 - lerpFactor );
		vec3 cases = vec3(
			x * x / ( 2.0 * a * ( 1.0 - a ) ),
			( x - 0.5 * a ) / ( 1.0 - a ),
			1.0 - ( ( 1.0 - x ) * ( 1.0 - x ) / ( 2.0 * a * ( 1.0 - a ) ) )
		);
		float threshold = ( x < ( 1.0 - a ) )
			? ( ( x < a ) ? cases.x : cases.y )
			: cases.z;
		return clamp( threshold , 1.0e-6, 1.0 );
	}
#endif`,I_=`#ifdef USE_ALPHAMAP
	diffuseColor.a *= texture2D( alphaMap, vAlphaMapUv ).g;
#endif`,N_=`#ifdef USE_ALPHAMAP
	uniform sampler2D alphaMap;
#endif`,F_=`#ifdef USE_ALPHATEST
	#ifdef ALPHA_TO_COVERAGE
	diffuseColor.a = smoothstep( alphaTest, alphaTest + fwidth( diffuseColor.a ), diffuseColor.a );
	if ( diffuseColor.a == 0.0 ) discard;
	#else
	if ( diffuseColor.a < alphaTest ) discard;
	#endif
#endif`,U_=`#ifdef USE_ALPHATEST
	uniform float alphaTest;
#endif`,O_=`#ifdef USE_AOMAP
	float ambientOcclusion = ( texture2D( aoMap, vAoMapUv ).r - 1.0 ) * aoMapIntensity + 1.0;
	reflectedLight.indirectDiffuse *= ambientOcclusion;
	#if defined( USE_CLEARCOAT ) 
		clearcoatSpecularIndirect *= ambientOcclusion;
	#endif
	#if defined( USE_SHEEN ) 
		sheenSpecularIndirect *= ambientOcclusion;
	#endif
	#if defined( USE_ENVMAP ) && defined( STANDARD )
		float dotNV = saturate( dot( geometryNormal, geometryViewDir ) );
		reflectedLight.indirectSpecular *= computeSpecularOcclusion( dotNV, ambientOcclusion, material.roughness );
	#endif
#endif`,k_=`#ifdef USE_AOMAP
	uniform sampler2D aoMap;
	uniform float aoMapIntensity;
#endif`,B_=`#ifdef USE_BATCHING
	#if ! defined( GL_ANGLE_multi_draw )
	#define gl_DrawID _gl_DrawID
	uniform int _gl_DrawID;
	#endif
	uniform highp sampler2D batchingTexture;
	uniform highp usampler2D batchingIdTexture;
	mat4 getBatchingMatrix( const in float i ) {
		int size = textureSize( batchingTexture, 0 ).x;
		int j = int( i ) * 4;
		int x = j % size;
		int y = j / size;
		vec4 v1 = texelFetch( batchingTexture, ivec2( x, y ), 0 );
		vec4 v2 = texelFetch( batchingTexture, ivec2( x + 1, y ), 0 );
		vec4 v3 = texelFetch( batchingTexture, ivec2( x + 2, y ), 0 );
		vec4 v4 = texelFetch( batchingTexture, ivec2( x + 3, y ), 0 );
		return mat4( v1, v2, v3, v4 );
	}
	float getIndirectIndex( const in int i ) {
		int size = textureSize( batchingIdTexture, 0 ).x;
		int x = i % size;
		int y = i / size;
		return float( texelFetch( batchingIdTexture, ivec2( x, y ), 0 ).r );
	}
#endif
#ifdef USE_BATCHING_COLOR
	uniform sampler2D batchingColorTexture;
	vec4 getBatchingColor( const in float i ) {
		int size = textureSize( batchingColorTexture, 0 ).x;
		int j = int( i );
		int x = j % size;
		int y = j / size;
		return texelFetch( batchingColorTexture, ivec2( x, y ), 0 );
	}
#endif`,z_=`#ifdef USE_BATCHING
	mat4 batchingMatrix = getBatchingMatrix( getIndirectIndex( gl_DrawID ) );
#endif`,G_=`vec3 transformed = vec3( position );
#ifdef USE_ALPHAHASH
	vPosition = vec3( position );
#endif`,H_=`vec3 objectNormal = vec3( normal );
#ifdef USE_TANGENT
	vec3 objectTangent = vec3( tangent.xyz );
#endif`,V_=`float G_BlinnPhong_Implicit( ) {
	return 0.25;
}
float D_BlinnPhong( const in float shininess, const in float dotNH ) {
	return RECIPROCAL_PI * ( shininess * 0.5 + 1.0 ) * pow( dotNH, shininess );
}
vec3 BRDF_BlinnPhong( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in vec3 specularColor, const in float shininess ) {
	vec3 halfDir = normalize( lightDir + viewDir );
	float dotNH = saturate( dot( normal, halfDir ) );
	float dotVH = saturate( dot( viewDir, halfDir ) );
	vec3 F = F_Schlick( specularColor, 1.0, dotVH );
	float G = G_BlinnPhong_Implicit( );
	float D = D_BlinnPhong( shininess, dotNH );
	return F * ( G * D );
} // validated`,W_=`#ifdef USE_IRIDESCENCE
	const mat3 XYZ_TO_REC709 = mat3(
		 3.2404542, -0.9692660,  0.0556434,
		-1.5371385,  1.8760108, -0.2040259,
		-0.4985314,  0.0415560,  1.0572252
	);
	vec3 Fresnel0ToIor( vec3 fresnel0 ) {
		vec3 sqrtF0 = sqrt( fresnel0 );
		return ( vec3( 1.0 ) + sqrtF0 ) / ( vec3( 1.0 ) - sqrtF0 );
	}
	vec3 IorToFresnel0( vec3 transmittedIor, float incidentIor ) {
		return pow2( ( transmittedIor - vec3( incidentIor ) ) / ( transmittedIor + vec3( incidentIor ) ) );
	}
	float IorToFresnel0( float transmittedIor, float incidentIor ) {
		return pow2( ( transmittedIor - incidentIor ) / ( transmittedIor + incidentIor ));
	}
	vec3 evalSensitivity( float OPD, vec3 shift ) {
		float phase = 2.0 * PI * OPD * 1.0e-9;
		vec3 val = vec3( 5.4856e-13, 4.4201e-13, 5.2481e-13 );
		vec3 pos = vec3( 1.6810e+06, 1.7953e+06, 2.2084e+06 );
		vec3 var = vec3( 4.3278e+09, 9.3046e+09, 6.6121e+09 );
		vec3 xyz = val * sqrt( 2.0 * PI * var ) * cos( pos * phase + shift ) * exp( - pow2( phase ) * var );
		xyz.x += 9.7470e-14 * sqrt( 2.0 * PI * 4.5282e+09 ) * cos( 2.2399e+06 * phase + shift[ 0 ] ) * exp( - 4.5282e+09 * pow2( phase ) );
		xyz /= 1.0685e-7;
		vec3 rgb = XYZ_TO_REC709 * xyz;
		return rgb;
	}
	vec3 evalIridescence( float outsideIOR, float eta2, float cosTheta1, float thinFilmThickness, vec3 baseF0 ) {
		vec3 I;
		float iridescenceIOR = mix( outsideIOR, eta2, smoothstep( 0.0, 0.03, thinFilmThickness ) );
		float sinTheta2Sq = pow2( outsideIOR / iridescenceIOR ) * ( 1.0 - pow2( cosTheta1 ) );
		float cosTheta2Sq = 1.0 - sinTheta2Sq;
		if ( cosTheta2Sq < 0.0 ) {
			return vec3( 1.0 );
		}
		float cosTheta2 = sqrt( cosTheta2Sq );
		float R0 = IorToFresnel0( iridescenceIOR, outsideIOR );
		float R12 = F_Schlick( R0, 1.0, cosTheta1 );
		float T121 = 1.0 - R12;
		float phi12 = 0.0;
		if ( iridescenceIOR < outsideIOR ) phi12 = PI;
		float phi21 = PI - phi12;
		vec3 baseIOR = Fresnel0ToIor( clamp( baseF0, 0.0, 0.9999 ) );		vec3 R1 = IorToFresnel0( baseIOR, iridescenceIOR );
		vec3 R23 = F_Schlick( R1, 1.0, cosTheta2 );
		vec3 phi23 = vec3( 0.0 );
		if ( baseIOR[ 0 ] < iridescenceIOR ) phi23[ 0 ] = PI;
		if ( baseIOR[ 1 ] < iridescenceIOR ) phi23[ 1 ] = PI;
		if ( baseIOR[ 2 ] < iridescenceIOR ) phi23[ 2 ] = PI;
		float OPD = 2.0 * iridescenceIOR * thinFilmThickness * cosTheta2;
		vec3 phi = vec3( phi21 ) + phi23;
		vec3 R123 = clamp( R12 * R23, 1e-5, 0.9999 );
		vec3 r123 = sqrt( R123 );
		vec3 Rs = pow2( T121 ) * R23 / ( vec3( 1.0 ) - R123 );
		vec3 C0 = R12 + Rs;
		I = C0;
		vec3 Cm = Rs - T121;
		for ( int m = 1; m <= 2; ++ m ) {
			Cm *= r123;
			vec3 Sm = 2.0 * evalSensitivity( float( m ) * OPD, float( m ) * phi );
			I += Cm * Sm;
		}
		return max( I, vec3( 0.0 ) );
	}
#endif`,q_=`#ifdef USE_BUMPMAP
	uniform sampler2D bumpMap;
	uniform float bumpScale;
	vec2 dHdxy_fwd() {
		vec2 dSTdx = dFdx( vBumpMapUv );
		vec2 dSTdy = dFdy( vBumpMapUv );
		float Hll = bumpScale * texture2D( bumpMap, vBumpMapUv ).x;
		float dBx = bumpScale * texture2D( bumpMap, vBumpMapUv + dSTdx ).x - Hll;
		float dBy = bumpScale * texture2D( bumpMap, vBumpMapUv + dSTdy ).x - Hll;
		return vec2( dBx, dBy );
	}
	vec3 perturbNormalArb( vec3 surf_pos, vec3 surf_norm, vec2 dHdxy, float faceDirection ) {
		vec3 vSigmaX = normalize( dFdx( surf_pos.xyz ) );
		vec3 vSigmaY = normalize( dFdy( surf_pos.xyz ) );
		vec3 vN = surf_norm;
		vec3 R1 = cross( vSigmaY, vN );
		vec3 R2 = cross( vN, vSigmaX );
		float fDet = dot( vSigmaX, R1 ) * faceDirection;
		vec3 vGrad = sign( fDet ) * ( dHdxy.x * R1 + dHdxy.y * R2 );
		return normalize( abs( fDet ) * surf_norm - vGrad );
	}
#endif`,X_=`#if NUM_CLIPPING_PLANES > 0
	vec4 plane;
	#ifdef ALPHA_TO_COVERAGE
		float distanceToPlane, distanceGradient;
		float clipOpacity = 1.0;
		#pragma unroll_loop_start
		for ( int i = 0; i < UNION_CLIPPING_PLANES; i ++ ) {
			plane = clippingPlanes[ i ];
			distanceToPlane = - dot( vClipPosition, plane.xyz ) + plane.w;
			distanceGradient = fwidth( distanceToPlane ) / 2.0;
			clipOpacity *= smoothstep( - distanceGradient, distanceGradient, distanceToPlane );
			if ( clipOpacity == 0.0 ) discard;
		}
		#pragma unroll_loop_end
		#if UNION_CLIPPING_PLANES < NUM_CLIPPING_PLANES
			float unionClipOpacity = 1.0;
			#pragma unroll_loop_start
			for ( int i = UNION_CLIPPING_PLANES; i < NUM_CLIPPING_PLANES; i ++ ) {
				plane = clippingPlanes[ i ];
				distanceToPlane = - dot( vClipPosition, plane.xyz ) + plane.w;
				distanceGradient = fwidth( distanceToPlane ) / 2.0;
				unionClipOpacity *= 1.0 - smoothstep( - distanceGradient, distanceGradient, distanceToPlane );
			}
			#pragma unroll_loop_end
			clipOpacity *= 1.0 - unionClipOpacity;
		#endif
		diffuseColor.a *= clipOpacity;
		if ( diffuseColor.a == 0.0 ) discard;
	#else
		#pragma unroll_loop_start
		for ( int i = 0; i < UNION_CLIPPING_PLANES; i ++ ) {
			plane = clippingPlanes[ i ];
			if ( dot( vClipPosition, plane.xyz ) > plane.w ) discard;
		}
		#pragma unroll_loop_end
		#if UNION_CLIPPING_PLANES < NUM_CLIPPING_PLANES
			bool clipped = true;
			#pragma unroll_loop_start
			for ( int i = UNION_CLIPPING_PLANES; i < NUM_CLIPPING_PLANES; i ++ ) {
				plane = clippingPlanes[ i ];
				clipped = ( dot( vClipPosition, plane.xyz ) > plane.w ) && clipped;
			}
			#pragma unroll_loop_end
			if ( clipped ) discard;
		#endif
	#endif
#endif`,j_=`#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
	uniform vec4 clippingPlanes[ NUM_CLIPPING_PLANES ];
#endif`,K_=`#if NUM_CLIPPING_PLANES > 0
	varying vec3 vClipPosition;
#endif`,Y_=`#if NUM_CLIPPING_PLANES > 0
	vClipPosition = - mvPosition.xyz;
#endif`,J_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA )
	diffuseColor *= vColor;
#endif`,$_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA )
	varying vec4 vColor;
#endif`,Z_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
	varying vec4 vColor;
#endif`,Q_=`#if defined( USE_COLOR ) || defined( USE_COLOR_ALPHA ) || defined( USE_INSTANCING_COLOR ) || defined( USE_BATCHING_COLOR )
	vColor = vec4( 1.0 );
#endif
#ifdef USE_COLOR_ALPHA
	vColor *= color;
#elif defined( USE_COLOR )
	vColor.rgb *= color;
#endif
#ifdef USE_INSTANCING_COLOR
	vColor.rgb *= instanceColor.rgb;
#endif
#ifdef USE_BATCHING_COLOR
	vColor *= getBatchingColor( getIndirectIndex( gl_DrawID ) );
#endif`,ev=`#define PI 3.141592653589793
#define PI2 6.283185307179586
#define PI_HALF 1.5707963267948966
#define RECIPROCAL_PI 0.3183098861837907
#define RECIPROCAL_PI2 0.15915494309189535
#define EPSILON 1e-6
#ifndef saturate
#define saturate( a ) clamp( a, 0.0, 1.0 )
#endif
#define whiteComplement( a ) ( 1.0 - saturate( a ) )
float pow2( const in float x ) { return x*x; }
vec3 pow2( const in vec3 x ) { return x*x; }
float pow3( const in float x ) { return x*x*x; }
float pow4( const in float x ) { float x2 = x*x; return x2*x2; }
float max3( const in vec3 v ) { return max( max( v.x, v.y ), v.z ); }
float average( const in vec3 v ) { return dot( v, vec3( 0.3333333 ) ); }
highp float rand( const in vec2 uv ) {
	const highp float a = 12.9898, b = 78.233, c = 43758.5453;
	highp float dt = dot( uv.xy, vec2( a,b ) ), sn = mod( dt, PI );
	return fract( sin( sn ) * c );
}
#ifdef HIGH_PRECISION
	float precisionSafeLength( vec3 v ) { return length( v ); }
#else
	float precisionSafeLength( vec3 v ) {
		float maxComponent = max3( abs( v ) );
		return length( v / maxComponent ) * maxComponent;
	}
#endif
struct IncidentLight {
	vec3 color;
	vec3 direction;
	bool visible;
};
struct ReflectedLight {
	vec3 directDiffuse;
	vec3 directSpecular;
	vec3 indirectDiffuse;
	vec3 indirectSpecular;
};
#ifdef USE_ALPHAHASH
	varying vec3 vPosition;
#endif
vec3 transformDirection( in vec3 dir, in mat4 matrix ) {
	return normalize( ( matrix * vec4( dir, 0.0 ) ).xyz );
}
#define inverseTransformDirection transformDirectionByInverseViewMatrix
vec3 transformNormalByInverseViewMatrix( in vec3 normal, in mat4 viewMatrix ) {
	return normalize( ( vec4( normal, 0.0 ) * viewMatrix ).xyz );
}
vec3 transformDirectionByInverseViewMatrix( in vec3 dir, in mat4 viewMatrix ) {
	return normalize( ( vec4( dir, 0.0 ) * viewMatrix ).xyz );
}
bool isPerspectiveMatrix( mat4 m ) {
	return m[ 2 ][ 3 ] == - 1.0;
}
vec2 equirectUv( in vec3 dir ) {
	float u = atan( dir.z, dir.x ) * RECIPROCAL_PI2 + 0.5;
	float v = asin( clamp( dir.y, - 1.0, 1.0 ) ) * RECIPROCAL_PI + 0.5;
	return vec2( u, v );
}
vec3 BRDF_Lambert( const in vec3 diffuseColor ) {
	return RECIPROCAL_PI * diffuseColor;
}
vec3 F_Schlick( const in vec3 f0, const in float f90, const in float dotVH ) {
	float fresnel = exp2( ( - 5.55473 * dotVH - 6.98316 ) * dotVH );
	return f0 * ( 1.0 - fresnel ) + ( f90 * fresnel );
}
float F_Schlick( const in float f0, const in float f90, const in float dotVH ) {
	float fresnel = exp2( ( - 5.55473 * dotVH - 6.98316 ) * dotVH );
	return f0 * ( 1.0 - fresnel ) + ( f90 * fresnel );
} // validated`,tv=`vec3 transformedNormal = objectNormal;
#ifdef USE_TANGENT
	vec3 transformedTangent = objectTangent;
#endif
#ifdef USE_BATCHING
	mat3 bm = mat3( batchingMatrix );
	transformedNormal /= vec3( dot( bm[ 0 ], bm[ 0 ] ), dot( bm[ 1 ], bm[ 1 ] ), dot( bm[ 2 ], bm[ 2 ] ) );
	transformedNormal = bm * transformedNormal;
	#ifdef USE_TANGENT
		transformedTangent = bm * transformedTangent;
	#endif
#endif
#ifdef USE_INSTANCING
	mat3 im = mat3( instanceMatrix );
	transformedNormal /= vec3( dot( im[ 0 ], im[ 0 ] ), dot( im[ 1 ], im[ 1 ] ), dot( im[ 2 ], im[ 2 ] ) );
	transformedNormal = im * transformedNormal;
	#ifdef USE_TANGENT
		transformedTangent = im * transformedTangent;
	#endif
#endif
transformedNormal = normalMatrix * transformedNormal;
#ifdef FLIP_SIDED
	transformedNormal = - transformedNormal;
#endif
#ifdef USE_TANGENT
	transformedTangent = ( modelViewMatrix * vec4( transformedTangent, 0.0 ) ).xyz;
#endif`,nv=`#ifdef USE_DISPLACEMENTMAP
	uniform sampler2D displacementMap;
	uniform float displacementScale;
	uniform float displacementBias;
#endif`,iv=`#ifdef USE_DISPLACEMENTMAP
	transformed += normalize( objectNormal ) * ( texture2D( displacementMap, vDisplacementMapUv ).x * displacementScale + displacementBias );
#endif`,sv=`#ifdef USE_EMISSIVEMAP
	vec4 emissiveColor = texture2D( emissiveMap, vEmissiveMapUv );
	#ifdef DECODE_VIDEO_TEXTURE_EMISSIVE
		emissiveColor = sRGBTransferEOTF( emissiveColor );
	#endif
	totalEmissiveRadiance *= emissiveColor.rgb;
#endif`,av=`#ifdef USE_EMISSIVEMAP
	uniform sampler2D emissiveMap;
#endif`,rv="gl_FragColor = linearToOutputTexel( gl_FragColor );",ov=`vec4 LinearTransferOETF( in vec4 value ) {
	return value;
}
vec4 sRGBTransferEOTF( in vec4 value ) {
	return vec4( mix( pow( value.rgb * 0.9478672986 + vec3( 0.0521327014 ), vec3( 2.4 ) ), value.rgb * 0.0773993808, vec3( lessThanEqual( value.rgb, vec3( 0.04045 ) ) ) ), value.a );
}
vec4 sRGBTransferOETF( in vec4 value ) {
	return vec4( mix( pow( value.rgb, vec3( 0.41666 ) ) * 1.055 - vec3( 0.055 ), value.rgb * 12.92, vec3( lessThanEqual( value.rgb, vec3( 0.0031308 ) ) ) ), value.a );
}`,lv=`#ifdef USE_ENVMAP
	#ifdef ENV_WORLDPOS
		vec3 cameraToFrag;
		if ( isOrthographic ) {
			cameraToFrag = normalize( vec3( - viewMatrix[ 0 ][ 2 ], - viewMatrix[ 1 ][ 2 ], - viewMatrix[ 2 ][ 2 ] ) );
		} else {
			cameraToFrag = normalize( vWorldPosition - cameraPosition );
		}
		vec3 worldNormal = transformNormalByInverseViewMatrix( normal, viewMatrix );
		#ifdef ENVMAP_MODE_REFLECTION
			vec3 reflectVec = reflect( cameraToFrag, worldNormal );
		#else
			vec3 reflectVec = refract( cameraToFrag, worldNormal, refractionRatio );
		#endif
	#else
		vec3 reflectVec = vReflect;
	#endif
	#ifdef ENVMAP_TYPE_CUBE
		vec4 envColor = textureCube( envMap, envMapRotation * reflectVec );
		#ifdef ENVMAP_BLENDING_MULTIPLY
			outgoingLight = mix( outgoingLight, outgoingLight * envColor.xyz, specularStrength * reflectivity );
		#elif defined( ENVMAP_BLENDING_MIX )
			outgoingLight = mix( outgoingLight, envColor.xyz, specularStrength * reflectivity );
		#elif defined( ENVMAP_BLENDING_ADD )
			outgoingLight += envColor.xyz * specularStrength * reflectivity;
		#endif
	#endif
#endif`,cv=`#ifdef USE_ENVMAP
	uniform float envMapIntensity;
	uniform mat3 envMapRotation;
	uniform samplerCube envMap;
	#ifdef ENVMAP_TYPE_PMREM
		float roughnessToMip( const in float roughness ) {
			float r = clamp( roughness, 0.0, 1.0 );
			return ENVMAP_MAX_LOD * r * ( 2.0 - r );
		}
	#endif
#endif`,hv=`#ifdef USE_ENVMAP
	uniform float reflectivity;
	#if defined( USE_BUMPMAP ) || defined( USE_NORMALMAP ) || defined( PHONG ) || defined( LAMBERT )
		#define ENV_WORLDPOS
	#endif
	#ifdef ENV_WORLDPOS
		varying vec3 vWorldPosition;
		uniform float refractionRatio;
	#else
		varying vec3 vReflect;
	#endif
#endif`,dv=`#ifdef USE_ENVMAP
	#if defined( USE_BUMPMAP ) || defined( USE_NORMALMAP ) || defined( PHONG ) || defined( LAMBERT )
		#define ENV_WORLDPOS
	#endif
	#ifdef ENV_WORLDPOS
		
		varying vec3 vWorldPosition;
	#else
		varying vec3 vReflect;
		uniform float refractionRatio;
	#endif
#endif`,uv=`#ifdef USE_ENVMAP
	#ifdef ENV_WORLDPOS
		vWorldPosition = worldPosition.xyz;
	#else
		vec3 cameraToVertex;
		if ( isOrthographic ) {
			cameraToVertex = normalize( vec3( - viewMatrix[ 0 ][ 2 ], - viewMatrix[ 1 ][ 2 ], - viewMatrix[ 2 ][ 2 ] ) );
		} else {
			cameraToVertex = normalize( worldPosition.xyz - cameraPosition );
		}
		vec3 worldNormal = transformNormalByInverseViewMatrix( transformedNormal, viewMatrix );
		#ifdef ENVMAP_MODE_REFLECTION
			vReflect = reflect( cameraToVertex, worldNormal );
		#else
			vReflect = refract( cameraToVertex, worldNormal, refractionRatio );
		#endif
	#endif
#endif`,fv=`#ifdef USE_FOG
	vFogDepth = - mvPosition.z;
#endif`,pv=`#ifdef USE_FOG
	varying float vFogDepth;
#endif`,mv=`#ifdef USE_FOG
	#ifdef FOG_EXP2
		float fogFactor = 1.0 - exp( - fogDensity * fogDensity * vFogDepth * vFogDepth );
	#else
		float fogFactor = smoothstep( fogNear, fogFar, vFogDepth );
	#endif
	gl_FragColor.rgb = mix( gl_FragColor.rgb, fogColor, fogFactor );
#endif`,gv=`#ifdef USE_FOG
	uniform vec3 fogColor;
	varying float vFogDepth;
	#ifdef FOG_EXP2
		uniform float fogDensity;
	#else
		uniform float fogNear;
		uniform float fogFar;
	#endif
#endif`,bv=`#ifdef USE_GRADIENTMAP
	uniform sampler2D gradientMap;
#endif
vec3 getGradientIrradiance( vec3 normal, vec3 lightDirection ) {
	float dotNL = dot( normal, lightDirection );
	vec2 coord = vec2( dotNL * 0.5 + 0.5, 0.0 );
	#ifdef USE_GRADIENTMAP
		return vec3( texture2D( gradientMap, coord ).r );
	#else
		vec2 fw = fwidth( coord ) * 0.5;
		return mix( vec3( 0.7 ), vec3( 1.0 ), smoothstep( 0.7 - fw.x, 0.7 + fw.x, coord.x ) );
	#endif
}`,_v=`#ifdef USE_LIGHTMAP
	uniform sampler2D lightMap;
	uniform float lightMapIntensity;
#endif`,vv=`LambertMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularStrength = specularStrength;`,xv=`varying vec3 vViewPosition;
struct LambertMaterial {
	vec3 diffuseColor;
	float specularStrength;
};
void RE_Direct_Lambert( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in LambertMaterial material, inout ReflectedLight reflectedLight ) {
	float dotNL = saturate( dot( geometryNormal, directLight.direction ) );
	vec3 irradiance = dotNL * directLight.color;
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
void RE_IndirectDiffuse_Lambert( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in LambertMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
#define RE_Direct				RE_Direct_Lambert
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Lambert`,Sv=`uniform bool receiveShadow;
uniform vec3 ambientLightColor;
#if defined( USE_LIGHT_PROBES )
	uniform vec3 lightProbe[ 9 ];
#endif
vec3 shGetIrradianceAt( in vec3 normal, in vec3 shCoefficients[ 9 ] ) {
	float x = normal.x, y = normal.y, z = normal.z;
	vec3 result = shCoefficients[ 0 ] * 0.886227;
	result += shCoefficients[ 1 ] * 2.0 * 0.511664 * y;
	result += shCoefficients[ 2 ] * 2.0 * 0.511664 * z;
	result += shCoefficients[ 3 ] * 2.0 * 0.511664 * x;
	result += shCoefficients[ 4 ] * 2.0 * 0.429043 * x * y;
	result += shCoefficients[ 5 ] * 2.0 * 0.429043 * y * z;
	result += shCoefficients[ 6 ] * ( 0.743125 * z * z - 0.247708 );
	result += shCoefficients[ 7 ] * 2.0 * 0.429043 * x * z;
	result += shCoefficients[ 8 ] * 0.429043 * ( x * x - y * y );
	return result;
}
vec3 getLightProbeIrradiance( const in vec3 lightProbe[ 9 ], const in vec3 normal ) {
	vec3 worldNormal = transformNormalByInverseViewMatrix( normal, viewMatrix );
	vec3 irradiance = shGetIrradianceAt( worldNormal, lightProbe );
	return irradiance;
}
vec3 getAmbientLightIrradiance( const in vec3 ambientLightColor ) {
	vec3 irradiance = ambientLightColor;
	return irradiance;
}
float getDistanceAttenuation( const in float lightDistance, const in float cutoffDistance, const in float decayExponent ) {
	float distanceFalloff = 1.0 / max( pow( lightDistance, decayExponent ), 0.01 );
	if ( cutoffDistance > 0.0 ) {
		distanceFalloff *= pow2( saturate( 1.0 - pow4( lightDistance / cutoffDistance ) ) );
	}
	return distanceFalloff;
}
float getSpotAttenuation( const in float coneCosine, const in float penumbraCosine, const in float angleCosine ) {
	return smoothstep( coneCosine, penumbraCosine, angleCosine );
}
#if NUM_SUN_LIGHTS > 0
	struct SunLight {
		vec3 direction;
		vec3 color;
	};
	uniform SunLight sunLights[ NUM_SUN_LIGHTS ];
	void getSunLightInfo( const in SunLight sunLight, out IncidentLight light ) {
		light.color = sunLight.color;
		light.direction = sunLight.direction;
		light.visible = true;
	}
#endif
#if NUM_DIR_LIGHTS > 0
	struct DirectionalLight {
		vec3 direction;
		vec3 color;
	};
	uniform DirectionalLight directionalLights[ NUM_DIR_LIGHTS ];
	void getDirectionalLightInfo( const in DirectionalLight directionalLight, out IncidentLight light ) {
		light.color = directionalLight.color;
		light.direction = directionalLight.direction;
		light.visible = true;
	}
#endif
#if NUM_POINT_LIGHTS > 0
	struct PointLight {
		vec3 position;
		vec3 color;
		float distance;
		float decay;
	};
	uniform PointLight pointLights[ NUM_POINT_LIGHTS ];
	void getPointLightInfo( const in PointLight pointLight, const in vec3 geometryPosition, out IncidentLight light ) {
		vec3 lVector = pointLight.position - geometryPosition;
		light.direction = normalize( lVector );
		float lightDistance = length( lVector );
		light.color = pointLight.color;
		light.color *= getDistanceAttenuation( lightDistance, pointLight.distance, pointLight.decay );
		light.visible = ( light.color != vec3( 0.0 ) );
	}
#endif
#if NUM_SPOT_LIGHTS > 0
	struct SpotLight {
		vec3 position;
		vec3 direction;
		vec3 color;
		float distance;
		float decay;
		float coneCos;
		float penumbraCos;
	};
	uniform SpotLight spotLights[ NUM_SPOT_LIGHTS ];
	void getSpotLightInfo( const in SpotLight spotLight, const in vec3 geometryPosition, out IncidentLight light ) {
		vec3 lVector = spotLight.position - geometryPosition;
		light.direction = normalize( lVector );
		float angleCos = dot( light.direction, spotLight.direction );
		float spotAttenuation = getSpotAttenuation( spotLight.coneCos, spotLight.penumbraCos, angleCos );
		if ( spotAttenuation > 0.0 ) {
			float lightDistance = length( lVector );
			light.color = spotLight.color * spotAttenuation;
			light.color *= getDistanceAttenuation( lightDistance, spotLight.distance, spotLight.decay );
			light.visible = ( light.color != vec3( 0.0 ) );
		} else {
			light.color = vec3( 0.0 );
			light.visible = false;
		}
	}
#endif
#if NUM_RECT_AREA_LIGHTS > 0
	struct RectAreaLight {
		vec3 color;
		vec3 position;
		vec3 halfWidth;
		vec3 halfHeight;
	};
	uniform sampler2D ltc_1;	uniform sampler2D ltc_2;
	uniform RectAreaLight rectAreaLights[ NUM_RECT_AREA_LIGHTS ];
#endif
#if NUM_HEMI_LIGHTS > 0
	struct HemisphereLight {
		vec3 direction;
		vec3 skyColor;
		vec3 groundColor;
	};
	uniform HemisphereLight hemisphereLights[ NUM_HEMI_LIGHTS ];
	vec3 getHemisphereLightIrradiance( const in HemisphereLight hemiLight, const in vec3 normal ) {
		float dotNL = dot( normal, hemiLight.direction );
		float hemiDiffuseWeight = 0.5 * dotNL + 0.5;
		vec3 irradiance = mix( hemiLight.groundColor, hemiLight.skyColor, hemiDiffuseWeight );
		return irradiance;
	}
#endif
#include <lightprobes_pars_fragment>`,Mv=`#ifdef USE_ENVMAP
	vec3 getIBLIrradiance( const in vec3 normal ) {
		#ifdef ENVMAP_TYPE_PMREM
			vec3 worldNormal = transformNormalByInverseViewMatrix( normal, viewMatrix );
			vec4 envMapColor = textureLod( envMap, envMapRotation * worldNormal, ENVMAP_MAX_LOD );
			return PI * envMapColor.rgb * envMapIntensity;
		#else
			return vec3( 0.0 );
		#endif
	}
	vec3 getIBLRadiance( const in vec3 viewDir, const in vec3 normal, const in float roughness ) {
		#ifdef ENVMAP_TYPE_PMREM
			vec3 reflectVec = reflect( - viewDir, normal );
			reflectVec = normalize( mix( reflectVec, normal, pow4( roughness ) ) );
			reflectVec = transformDirectionByInverseViewMatrix( reflectVec, viewMatrix );
			vec4 envMapColor = textureLod( envMap, envMapRotation * reflectVec, roughnessToMip( roughness ) );
			return envMapColor.rgb * envMapIntensity;
		#else
			return vec3( 0.0 );
		#endif
	}
	#ifdef USE_RETROREFLECTION
		vec3 getIBLRetroRadiance( const in vec3 viewDir, const in vec3 normal, const in float roughness ) {
			#ifdef ENVMAP_TYPE_PMREM
				vec3 retroVec = normalize( mix( viewDir, normal, pow4( roughness ) ) );
				retroVec = transformDirectionByInverseViewMatrix( retroVec, viewMatrix );
				vec4 envMapColor = textureLod( envMap, envMapRotation * retroVec, roughnessToMip( roughness ) );
				return envMapColor.rgb * envMapIntensity;
			#else
				return vec3( 0.0 );
			#endif
		}
	#endif
	#ifdef USE_ANISOTROPY
		vec3 getIBLAnisotropyRadiance( const in vec3 viewDir, const in vec3 normal, const in float roughness, const in vec3 bitangent, const in float anisotropy ) {
			#ifdef ENVMAP_TYPE_PMREM
				vec3 bentNormal = cross( bitangent, viewDir );
				bentNormal = normalize( cross( bentNormal, bitangent ) );
				bentNormal = normalize( mix( bentNormal, normal, pow2( pow2( 1.0 - anisotropy * ( 1.0 - roughness ) ) ) ) );
				return getIBLRadiance( viewDir, bentNormal, roughness );
			#else
				return vec3( 0.0 );
			#endif
		}
		#ifdef USE_RETROREFLECTION
			vec3 getIBLAnisotropyRetroRadiance( const in vec3 viewDir, const in vec3 normal, const in float roughness, const in vec3 bitangent, const in float anisotropy ) {
				#ifdef ENVMAP_TYPE_PMREM
					vec3 bentNormal = cross( bitangent, viewDir );
					bentNormal = normalize( cross( bentNormal, bitangent ) );
					bentNormal = normalize( mix( bentNormal, normal, pow2( pow2( 1.0 - anisotropy * ( 1.0 - roughness ) ) ) ) );
					return getIBLRetroRadiance( viewDir, bentNormal, roughness );
				#else
					return vec3( 0.0 );
				#endif
			}
		#endif
	#endif
#endif`,yv=`ToonMaterial material;
material.diffuseColor = diffuseColor.rgb;`,wv=`varying vec3 vViewPosition;
struct ToonMaterial {
	vec3 diffuseColor;
};
void RE_Direct_Toon( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in ToonMaterial material, inout ReflectedLight reflectedLight ) {
	vec3 irradiance = getGradientIrradiance( geometryNormal, directLight.direction ) * directLight.color;
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
void RE_IndirectDiffuse_Toon( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in ToonMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
#define RE_Direct				RE_Direct_Toon
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Toon`,Tv=`BlinnPhongMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.specularColor = specular;
material.specularShininess = shininess;
material.specularStrength = specularStrength;`,Ev=`varying vec3 vViewPosition;
struct BlinnPhongMaterial {
	vec3 diffuseColor;
	vec3 specularColor;
	float specularShininess;
	float specularStrength;
};
void RE_Direct_BlinnPhong( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in BlinnPhongMaterial material, inout ReflectedLight reflectedLight ) {
	float dotNL = saturate( dot( geometryNormal, directLight.direction ) );
	vec3 irradiance = dotNL * directLight.color;
	reflectedLight.directDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
	reflectedLight.directSpecular += irradiance * BRDF_BlinnPhong( directLight.direction, geometryViewDir, geometryNormal, material.specularColor, material.specularShininess ) * material.specularStrength;
}
void RE_IndirectDiffuse_BlinnPhong( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in BlinnPhongMaterial material, inout ReflectedLight reflectedLight ) {
	reflectedLight.indirectDiffuse += irradiance * BRDF_Lambert( material.diffuseColor );
}
#define RE_Direct				RE_Direct_BlinnPhong
#define RE_IndirectDiffuse		RE_IndirectDiffuse_BlinnPhong`,Av=`PhysicalMaterial material;
material.diffuseColor = diffuseColor.rgb;
material.diffuseContribution = diffuseColor.rgb * ( 1.0 - metalnessFactor );
material.metalness = metalnessFactor;
vec3 dxy = max( abs( dFdx( nonPerturbedNormal ) ), abs( dFdy( nonPerturbedNormal ) ) );
float geometryRoughness = max( max( dxy.x, dxy.y ), dxy.z );
material.roughness = max( roughnessFactor, 0.045 );
material.roughness += geometryRoughness;
material.roughness = min( material.roughness, 1.0 );
#ifdef USE_DIFFUSE_ROUGHNESS
	float diffuseRoughnessFactor = diffuseRoughness;
	#ifdef USE_DIFFUSE_ROUGHNESSMAP
		diffuseRoughnessFactor *= texture2D( diffuseRoughnessMap, vDiffuseRoughnessMapUv ).r;
	#endif
	material.diffuseRoughness = saturate( diffuseRoughnessFactor );
#endif
#ifdef IOR
	material.ior = ior;
	#ifdef USE_SPECULAR
		float specularIntensityFactor = specularIntensity;
		vec3 specularColorFactor = specularColor;
		#ifdef USE_SPECULAR_COLORMAP
			specularColorFactor *= texture2D( specularColorMap, vSpecularColorMapUv ).rgb;
		#endif
		#ifdef USE_SPECULAR_INTENSITYMAP
			specularIntensityFactor *= texture2D( specularIntensityMap, vSpecularIntensityMapUv ).a;
		#endif
		material.specularF90 = mix( specularIntensityFactor, 1.0, metalnessFactor );
	#else
		float specularIntensityFactor = 1.0;
		vec3 specularColorFactor = vec3( 1.0 );
		material.specularF90 = 1.0;
	#endif
	material.specularColor = min( pow2( ( material.ior - 1.0 ) / ( material.ior + 1.0 ) ) * specularColorFactor, vec3( 1.0 ) ) * specularIntensityFactor;
	material.specularColorBlended = mix( material.specularColor, diffuseColor.rgb, metalnessFactor );
#else
	material.specularColor = vec3( 0.04 );
	material.specularColorBlended = mix( material.specularColor, diffuseColor.rgb, metalnessFactor );
	material.specularF90 = 1.0;
#endif
#ifdef USE_CLEARCOAT
	material.clearcoat = clearcoat;
	material.clearcoatRoughness = clearcoatRoughness;
	material.clearcoatF0 = vec3( 0.04 );
	material.clearcoatF90 = 1.0;
	#ifdef USE_CLEARCOATMAP
		material.clearcoat *= texture2D( clearcoatMap, vClearcoatMapUv ).x;
	#endif
	#ifdef USE_CLEARCOAT_ROUGHNESSMAP
		material.clearcoatRoughness *= texture2D( clearcoatRoughnessMap, vClearcoatRoughnessMapUv ).y;
	#endif
	material.clearcoat = saturate( material.clearcoat );	material.clearcoatRoughness = max( material.clearcoatRoughness, 0.045 );
	material.clearcoatRoughness += geometryRoughness;
	material.clearcoatRoughness = min( material.clearcoatRoughness, 1.0 );
#endif
#ifdef USE_DISPERSION
	material.dispersion = dispersion;
#endif
#ifdef USE_RETROREFLECTION
	material.retroreflectivity = retroreflectivity;
#endif
#ifdef USE_IRIDESCENCE
	material.iridescence = iridescence;
	material.iridescenceIOR = iridescenceIOR;
	#ifdef USE_IRIDESCENCEMAP
		material.iridescence *= texture2D( iridescenceMap, vIridescenceMapUv ).r;
	#endif
	#ifdef USE_IRIDESCENCE_THICKNESSMAP
		material.iridescenceThickness = (iridescenceThicknessMaximum - iridescenceThicknessMinimum) * texture2D( iridescenceThicknessMap, vIridescenceThicknessMapUv ).g + iridescenceThicknessMinimum;
	#else
		material.iridescenceThickness = iridescenceThicknessMaximum;
	#endif
#endif
#ifdef USE_SHEEN
	material.sheenColor = sheenColor;
	#ifdef USE_SHEEN_COLORMAP
		material.sheenColor *= texture2D( sheenColorMap, vSheenColorMapUv ).rgb;
	#endif
	material.sheenRoughness = clamp( sheenRoughness, 0.0001, 1.0 );
	#ifdef USE_SHEEN_ROUGHNESSMAP
		material.sheenRoughness *= texture2D( sheenRoughnessMap, vSheenRoughnessMapUv ).a;
	#endif
#endif
#ifdef USE_ANISOTROPY
	#ifdef USE_ANISOTROPYMAP
		mat2 anisotropyMat = mat2( anisotropyVector.x, anisotropyVector.y, - anisotropyVector.y, anisotropyVector.x );
		vec3 anisotropyPolar = texture2D( anisotropyMap, vAnisotropyMapUv ).rgb;
		vec2 anisotropyV = anisotropyMat * normalize( 2.0 * anisotropyPolar.rg - vec2( 1.0 ) ) * anisotropyPolar.b;
	#else
		vec2 anisotropyV = anisotropyVector;
	#endif
	material.anisotropy = length( anisotropyV );
	if( material.anisotropy == 0.0 ) {
		anisotropyV = vec2( 1.0, 0.0 );
	} else {
		anisotropyV /= material.anisotropy;
		material.anisotropy = saturate( material.anisotropy );
	}
	material.alphaT = mix( pow2( material.roughness ), 1.0, pow2( material.anisotropy ) );
	material.anisotropyT = tbn[ 0 ] * anisotropyV.x + tbn[ 1 ] * anisotropyV.y;
	material.anisotropyB = tbn[ 1 ] * anisotropyV.x - tbn[ 0 ] * anisotropyV.y;
#endif`,Rv=`uniform sampler2D dfgLUT;
struct PhysicalMaterial {
	vec3 diffuseColor;
	vec3 diffuseContribution;
	vec3 specularColor;
	vec3 specularColorBlended;
	float roughness;
	float metalness;
	float specularF90;
	float dispersion;
	vec2 dfg;
	vec3 multiScatteringCompensation;
	#ifdef USE_DIFFUSE_ROUGHNESS
		float diffuseRoughness;
	#endif
	#ifdef USE_RETROREFLECTION
		float retroreflectivity;
	#endif
	#ifdef USE_CLEARCOAT
		float clearcoat;
		float clearcoatRoughness;
		vec3 clearcoatF0;
		float clearcoatF90;
	#endif
	#ifdef USE_IRIDESCENCE
		float iridescence;
		float iridescenceIOR;
		float iridescenceThickness;
		vec3 iridescenceFresnel;
		vec3 iridescenceF0Dielectric;
		vec3 iridescenceF0Metallic;
	#endif
	#ifdef USE_SHEEN
		vec3 sheenColor;
		float sheenRoughness;
	#endif
	#ifdef IOR
		float ior;
	#endif
	#ifdef USE_TRANSMISSION
		float transmission;
		float transmissionAlpha;
		float thickness;
		float attenuationDistance;
		vec3 attenuationColor;
	#endif
	#ifdef USE_ANISOTROPY
		float anisotropy;
		float alphaT;
		vec3 anisotropyT;
		vec3 anisotropyB;
	#endif
};
vec3 clearcoatSpecularDirect = vec3( 0.0 );
vec3 clearcoatSpecularIndirect = vec3( 0.0 );
vec3 sheenSpecularDirect = vec3( 0.0 );
vec3 sheenSpecularIndirect = vec3(0.0 );
vec3 Schlick_to_F0( const in vec3 f, const in float f90, const in float dotVH ) {
    float x = clamp( 1.0 - dotVH, 0.0, 1.0 );
    float x2 = x * x;
    float x5 = clamp( x * x2 * x2, 0.0, 0.9999 );
    return ( f - vec3( f90 ) * x5 ) / ( 1.0 - x5 );
}
#ifdef USE_DIFFUSE_ROUGHNESS
	const float EON_EPSILON = 1e-7;
	float FON_DirectionalAlbedo( const in float mu, const in float roughness, const in float A ) {
		float muComp = 1.0 - mu;
		float gOverPi = muComp * ( 0.0571085289 + muComp * ( 0.491881867 + muComp * ( - 0.332181442 + muComp * 0.0714429953 ) ) );
		return A * ( 1.0 + roughness * gOverPi );
	}
	vec3 BRDF_EON( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in vec3 diffuseColor, const in float roughness ) {
		vec3 rho = saturate( diffuseColor );
		if ( roughness <= EON_EPSILON ) return BRDF_Lambert( rho );
		float dotNL = saturate( dot( normal, lightDir ) );
		float dotNV = saturate( dot( normal, viewDir ) );
		float s = dot( lightDir, viewDir ) - dotNL * dotNV;
		float sOverT = ( s > 0.0 ) ? s / max( max( dotNL, dotNV ), EON_EPSILON ) : s;
		float A = 1.0 / ( 1.0 + ( 0.5 - 2.0 / ( 3.0 * PI ) ) * roughness );
		vec3 singleScatter = rho * RECIPROCAL_PI * A * ( 1.0 + roughness * sOverT );
		float averageAlbedo = A * ( 1.0 + ( 2.0 / 3.0 - 28.0 / ( 15.0 * PI ) ) * roughness );
		float albedoV = FON_DirectionalAlbedo( dotNV, roughness, A );
		float albedoL = FON_DirectionalAlbedo( dotNL, roughness, A );
		vec3 rhoMultiScatter = rho * rho * averageAlbedo / max( vec3( EON_EPSILON ), vec3( 1.0 ) - rho * ( 1.0 - averageAlbedo ) );
		vec3 multiScatter = rhoMultiScatter * RECIPROCAL_PI
			* max( EON_EPSILON, 1.0 - albedoV )
			* max( EON_EPSILON, 1.0 - albedoL )
			/ max( EON_EPSILON, 1.0 - averageAlbedo );
		return singleScatter + multiScatter;
	}
	vec3 EON_DirectionalAlbedo( const in vec3 diffuseColor, const in float roughness, const in float dotNV ) {
		vec3 rho = saturate( diffuseColor );
		if ( roughness <= EON_EPSILON ) return rho;
		float A = 1.0 / ( 1.0 + ( 0.5 - 2.0 / ( 3.0 * PI ) ) * roughness );
		float directionalAlbedo = FON_DirectionalAlbedo( dotNV, roughness, A );
		float averageAlbedo = A * ( 1.0 + ( 2.0 / 3.0 - 28.0 / ( 15.0 * PI ) ) * roughness );
		vec3 rhoMultiScatter = rho * rho * averageAlbedo / max( vec3( EON_EPSILON ), vec3( 1.0 ) - rho * ( 1.0 - averageAlbedo ) );
		return rho * directionalAlbedo + rhoMultiScatter * ( 1.0 - directionalAlbedo );
	}
#endif
float V_GGX_SmithCorrelated( const in float alpha, const in float dotNL, const in float dotNV ) {
	float a2 = pow2( alpha );
	float gv = dotNL * sqrt( a2 + ( 1.0 - a2 ) * pow2( dotNV ) );
	float gl = dotNV * sqrt( a2 + ( 1.0 - a2 ) * pow2( dotNL ) );
	return 0.5 / max( gv + gl, EPSILON );
}
float D_GGX( const in float alpha, const in float dotNH ) {
	float a2 = pow2( alpha );
	float denom = pow2( dotNH ) * ( a2 - 1.0 ) + 1.0;
	return RECIPROCAL_PI * a2 / pow2( denom );
}
#ifdef USE_ANISOTROPY
	float V_GGX_SmithCorrelated_Anisotropic( const in float alphaT, const in float alphaB, const in float dotTV, const in float dotBV, const in float dotTL, const in float dotBL, const in float dotNV, const in float dotNL ) {
		float gv = dotNL * length( vec3( alphaT * dotTV, alphaB * dotBV, dotNV ) );
		float gl = dotNV * length( vec3( alphaT * dotTL, alphaB * dotBL, dotNL ) );
		return 0.5 / max( gv + gl, EPSILON );
	}
	float D_GGX_Anisotropic( const in float alphaT, const in float alphaB, const in float dotNH, const in float dotTH, const in float dotBH ) {
		float a2 = alphaT * alphaB;
		highp vec3 v = vec3( alphaB * dotTH, alphaT * dotBH, a2 * dotNH );
		highp float v2 = dot( v, v );
		float w2 = a2 / v2;
		return RECIPROCAL_PI * a2 * pow2 ( w2 );
	}
#endif
#ifdef USE_CLEARCOAT
	vec3 BRDF_GGX_Clearcoat( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in PhysicalMaterial material) {
		vec3 f0 = material.clearcoatF0;
		float f90 = material.clearcoatF90;
		float roughness = max( material.clearcoatRoughness, 0.045 );
		float alpha = pow2( roughness );
		vec3 halfDir = normalize( lightDir + viewDir );
		float dotNL = saturate( dot( normal, lightDir ) );
		float dotNV = saturate( dot( normal, viewDir ) );
		float dotNH = saturate( dot( normal, halfDir ) );
		float dotVH = saturate( dot( viewDir, halfDir ) );
		vec3 F = F_Schlick( f0, f90, dotVH );
		float V = V_GGX_SmithCorrelated( alpha, dotNL, dotNV );
		float D = D_GGX( alpha, dotNH );
		return F * ( V * D );
	}
#endif
vec3 BRDF_GGX( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, const in PhysicalMaterial material ) {
	vec3 f0 = material.specularColorBlended;
	float f90 = material.specularF90;
	float roughness = max( material.roughness, 0.045 );
	float alpha = pow2( roughness );
	vec3 halfDir = normalize( lightDir + viewDir );
	float dotNL = saturate( dot( normal, lightDir ) );
	float dotNV = saturate( dot( normal, viewDir ) );
	float dotNH = saturate( dot( normal, halfDir ) );
	float dotVH = saturate( dot( viewDir, halfDir ) );
	vec3 F = F_Schlick( f0, f90, dotVH );
	#ifdef USE_IRIDESCENCE
		F = mix( F, material.iridescenceFresnel, material.iridescence );
	#endif
	#ifdef USE_ANISOTROPY
		float dotTL = dot( material.anisotropyT, lightDir );
		float dotTV = dot( material.anisotropyT, viewDir );
		float dotTH = dot( material.anisotropyT, halfDir );
		float dotBL = dot( material.anisotropyB, lightDir );
		float dotBV = dot( material.anisotropyB, viewDir );
		float dotBH = dot( material.anisotropyB, halfDir );
		float alphaT = max( material.alphaT, alpha );
		float V = V_GGX_SmithCorrelated_Anisotropic( alphaT, alpha, dotTV, dotBV, dotTL, dotBL, dotNV, dotNL );
		float D = D_GGX_Anisotropic( alphaT, alpha, dotNH, dotTH, dotBH );
	#else
		float V = V_GGX_SmithCorrelated( alpha, dotNL, dotNV );
		float D = D_GGX( alpha, dotNH );
	#endif
	return F * ( V * D );
}
vec2 LTC_Uv( const in vec3 N, const in vec3 V, const in float roughness ) {
	const float LUT_SIZE = 64.0;
	const float LUT_SCALE = ( LUT_SIZE - 1.0 ) / LUT_SIZE;
	const float LUT_BIAS = 0.5 / LUT_SIZE;
	float dotNV = saturate( dot( N, V ) );
	vec2 uv = vec2( roughness, sqrt( 1.0 - dotNV ) );
	uv = uv * LUT_SCALE + LUT_BIAS;
	return uv;
}
float LTC_ClippedSphereFormFactor( const in vec3 f ) {
	float l = length( f );
	return max( ( l * l + f.z ) / ( l + 1.0 ), 0.0 );
}
vec3 LTC_EdgeVectorFormFactor( const in vec3 v1, const in vec3 v2 ) {
	float x = dot( v1, v2 );
	float y = abs( x );
	float a = 0.8543985 + ( 0.4965155 + 0.0145206 * y ) * y;
	float b = 3.4175940 + ( 4.1616724 + y ) * y;
	float v = a / b;
	float theta_sintheta = ( x > 0.0 ) ? v : 0.5 * inversesqrt( max( 1.0 - x * x, 1e-7 ) ) - v;
	return cross( v1, v2 ) * theta_sintheta;
}
vec3 LTC_Evaluate( const in vec3 N, const in vec3 V, const in vec3 P, const in mat3 mInv, const in vec3 rectCoords[ 4 ] ) {
	vec3 v1 = rectCoords[ 1 ] - rectCoords[ 0 ];
	vec3 v2 = rectCoords[ 3 ] - rectCoords[ 0 ];
	vec3 lightNormal = cross( v1, v2 );
	if( dot( lightNormal, P - rectCoords[ 0 ] ) < 0.0 ) return vec3( 0.0 );
	vec3 T1, T2;
	T1 = normalize( V - N * dot( V, N ) );
	T2 = - cross( N, T1 );
	mat3 mat = mInv * transpose( mat3( T1, T2, N ) );
	vec3 coords[ 4 ];
	coords[ 0 ] = mat * ( rectCoords[ 0 ] - P );
	coords[ 1 ] = mat * ( rectCoords[ 1 ] - P );
	coords[ 2 ] = mat * ( rectCoords[ 2 ] - P );
	coords[ 3 ] = mat * ( rectCoords[ 3 ] - P );
	coords[ 0 ] = normalize( coords[ 0 ] );
	coords[ 1 ] = normalize( coords[ 1 ] );
	coords[ 2 ] = normalize( coords[ 2 ] );
	coords[ 3 ] = normalize( coords[ 3 ] );
	vec3 vectorFormFactor = vec3( 0.0 );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 0 ], coords[ 1 ] );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 1 ], coords[ 2 ] );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 2 ], coords[ 3 ] );
	vectorFormFactor += LTC_EdgeVectorFormFactor( coords[ 3 ], coords[ 0 ] );
	float result = LTC_ClippedSphereFormFactor( vectorFormFactor );
	return vec3( result );
}
#if defined( USE_SHEEN )
float D_Charlie( float roughness, float dotNH ) {
	float alpha = pow2( roughness );
	float invAlpha = 1.0 / alpha;
	float cos2h = dotNH * dotNH;
	float sin2h = max( 1.0 - cos2h, 0.0078125 );
	return ( 2.0 + invAlpha ) * pow( sin2h, invAlpha * 0.5 ) / ( 2.0 * PI );
}
float V_Neubelt( float dotNV, float dotNL ) {
	return saturate( 1.0 / ( 4.0 * ( dotNL + dotNV - dotNL * dotNV ) ) );
}
vec3 BRDF_Sheen( const in vec3 lightDir, const in vec3 viewDir, const in vec3 normal, vec3 sheenColor, const in float sheenRoughness ) {
	vec3 halfDir = normalize( lightDir + viewDir );
	float dotNL = saturate( dot( normal, lightDir ) );
	float dotNV = saturate( dot( normal, viewDir ) );
	float dotNH = saturate( dot( normal, halfDir ) );
	float D = D_Charlie( sheenRoughness, dotNH );
	float V = V_Neubelt( dotNV, dotNL );
	return sheenColor * ( D * V );
}
#endif
float IBLSheenBRDF( const in vec3 normal, const in vec3 viewDir, const in float roughness ) {
	float dotNV = saturate( dot( normal, viewDir ) );
	float r2 = roughness * roughness;
	float rInv = 1.0 / ( roughness + 0.1 );
	float a = -1.9362 + 1.0678 * roughness + 0.4573 * r2 - 0.8469 * rInv;
	float b = -0.6014 + 0.5538 * roughness - 0.4670 * r2 - 0.1255 * rInv;
	float DG = exp( a * dotNV + b );
	return saturate( DG );
}
vec3 EnvironmentBRDF( const in vec3 normal, const in vec3 viewDir, const in vec3 specularColor, const in float specularF90, const in float roughness ) {
	float dotNV = saturate( dot( normal, viewDir ) );
	vec2 fab = texture2D( dfgLUT, vec2( roughness, dotNV ) ).rg;
	return specularColor * fab.x + specularF90 * fab.y;
}
#ifdef USE_IRIDESCENCE
void computeMultiscatteringIridescence( const in vec2 fab, const in vec3 specularColor, const in float specularF90, const in float iridescence, const in vec3 iridescenceF0, inout vec3 singleScatter, inout vec3 multiScatter ) {
#else
void computeMultiscattering( const in vec2 fab, const in vec3 specularColor, const in float specularF90, inout vec3 singleScatter, inout vec3 multiScatter ) {
#endif
	#ifdef USE_IRIDESCENCE
		vec3 Fr = mix( specularColor, iridescenceF0, iridescence );
	#else
		vec3 Fr = specularColor;
	#endif
	vec3 FssEss = Fr * fab.x + specularF90 * fab.y;
	float Ess = fab.x + fab.y;
	float Ems = 1.0 - Ess;
	vec3 Favg = Fr + ( 1.0 - Fr ) * 0.047619;	vec3 Fms = FssEss * Favg / ( 1.0 - Ems * Favg );
	singleScatter += FssEss;
	multiScatter += Fms * Ems;
}
#if NUM_RECT_AREA_LIGHTS > 0
	void RE_Direct_RectArea_Physical( const in RectAreaLight rectAreaLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight ) {
		vec3 normal = geometryNormal;
		vec3 viewDir = geometryViewDir;
		vec3 position = geometryPosition;
		vec3 lightPos = rectAreaLight.position;
		vec3 halfWidth = rectAreaLight.halfWidth;
		vec3 halfHeight = rectAreaLight.halfHeight;
		vec3 lightColor = rectAreaLight.color;
		float roughness = material.roughness;
		vec3 rectCoords[ 4 ];
		rectCoords[ 0 ] = lightPos + halfWidth - halfHeight;		rectCoords[ 1 ] = lightPos - halfWidth - halfHeight;
		rectCoords[ 2 ] = lightPos - halfWidth + halfHeight;
		rectCoords[ 3 ] = lightPos + halfWidth + halfHeight;
		vec2 uv = LTC_Uv( normal, viewDir, roughness );
		vec4 t1 = texture2D( ltc_1, uv );
		vec4 t2 = texture2D( ltc_2, uv );
		mat3 mInv = mat3(
			vec3( t1.x, 0, t1.y ),
			vec3(    0, 1,    0 ),
			vec3( t1.z, 0, t1.w )
		);
		vec3 fresnel = ( material.specularColorBlended * t2.x + ( material.specularF90 - material.specularColorBlended ) * t2.y );
		reflectedLight.directSpecular += lightColor * fresnel * LTC_Evaluate( normal, viewDir, position, mInv, rectCoords );
		reflectedLight.directDiffuse += lightColor * material.diffuseContribution * LTC_Evaluate( normal, viewDir, position, mat3( 1.0 ), rectCoords );
		#ifdef USE_CLEARCOAT
			vec3 Ncc = geometryClearcoatNormal;
			vec2 uvClearcoat = LTC_Uv( Ncc, viewDir, material.clearcoatRoughness );
			vec4 t1Clearcoat = texture2D( ltc_1, uvClearcoat );
			vec4 t2Clearcoat = texture2D( ltc_2, uvClearcoat );
			mat3 mInvClearcoat = mat3(
				vec3( t1Clearcoat.x, 0, t1Clearcoat.y ),
				vec3(             0, 1,             0 ),
				vec3( t1Clearcoat.z, 0, t1Clearcoat.w )
			);
			vec3 fresnelClearcoat = material.clearcoatF0 * t2Clearcoat.x + ( material.clearcoatF90 - material.clearcoatF0 ) * t2Clearcoat.y;
			clearcoatSpecularDirect += lightColor * fresnelClearcoat * LTC_Evaluate( Ncc, viewDir, position, mInvClearcoat, rectCoords );
		#endif
	}
#endif
void RE_Direct_Physical( const in IncidentLight directLight, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight ) {
	float dotNL = saturate( dot( geometryNormal, directLight.direction ) );
	vec3 irradiance = dotNL * directLight.color;
	#ifdef USE_CLEARCOAT
		float dotNLcc = saturate( dot( geometryClearcoatNormal, directLight.direction ) );
		vec3 ccIrradiance = dotNLcc * directLight.color;
		clearcoatSpecularDirect += ccIrradiance * BRDF_GGX_Clearcoat( directLight.direction, geometryViewDir, geometryClearcoatNormal, material );
	#endif
	#ifdef USE_SHEEN
 
 		sheenSpecularDirect += irradiance * BRDF_Sheen( directLight.direction, geometryViewDir, geometryNormal, material.sheenColor, material.sheenRoughness );
 
 		float sheenAlbedoV = IBLSheenBRDF( geometryNormal, geometryViewDir, material.sheenRoughness );
 		float sheenAlbedoL = IBLSheenBRDF( geometryNormal, directLight.direction, material.sheenRoughness );
 
 		float sheenEnergyComp = 1.0 - max3( material.sheenColor ) * max( sheenAlbedoV, sheenAlbedoL );
 
 		irradiance *= sheenEnergyComp;
 
 	#endif
	vec3 specularBRDF = BRDF_GGX( directLight.direction, geometryViewDir, geometryNormal, material );
	#ifdef USE_RETROREFLECTION
		vec3 retroViewDir = reflect( - geometryViewDir, geometryNormal );
		vec3 retroSpecularBRDF = BRDF_GGX( directLight.direction, retroViewDir, geometryNormal, material );
		specularBRDF = mix( specularBRDF, retroSpecularBRDF, saturate( material.retroreflectivity ) );
	#endif
	reflectedLight.directSpecular += irradiance * specularBRDF * material.multiScatteringCompensation;
	vec3 halfDir = normalize( directLight.direction + geometryViewDir );
	float dotVH = saturate( dot( geometryViewDir, halfDir ) );
	vec3 F = F_Schlick( material.specularColor, material.specularF90, dotVH );
	#ifdef USE_RETROREFLECTION
		vec3 retroHalfDir = normalize( directLight.direction + retroViewDir );
		float dotRetroVH = saturate( dot( retroViewDir, retroHalfDir ) );
		vec3 retroF = F_Schlick( material.specularColor, material.specularF90, dotRetroVH );
		F = mix( F, retroF, saturate( material.retroreflectivity ) );
	#endif
	#ifdef USE_DIFFUSE_ROUGHNESS
		vec3 diffuseBRDF = BRDF_EON( directLight.direction, geometryViewDir, geometryNormal, material.diffuseColor, material.diffuseRoughness ) * ( 1.0 - material.metalness );
	#else
		vec3 diffuseBRDF = BRDF_Lambert( material.diffuseContribution );
	#endif
	reflectedLight.directDiffuse += irradiance * diffuseBRDF * ( 1.0 - F );
}
void RE_IndirectDiffuse_Physical( const in vec3 irradiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight ) {
	vec3 singleScattering = vec3( 0.0 );
	vec3 multiScattering = vec3( 0.0 );
	#ifdef USE_IRIDESCENCE
		computeMultiscatteringIridescence( material.dfg, material.specularColor, material.specularF90, material.iridescence, material.iridescenceF0Dielectric, singleScattering, multiScattering );
	#else
		computeMultiscattering( material.dfg, material.specularColor, material.specularF90, singleScattering, multiScattering );
	#endif
	#ifdef USE_DIFFUSE_ROUGHNESS
		float dotNV = saturate( dot( geometryNormal, geometryViewDir ) );
		vec3 diffuseAlbedo = EON_DirectionalAlbedo( material.diffuseColor, material.diffuseRoughness, dotNV ) * ( 1.0 - material.metalness );
		vec3 diffuse = irradiance * RECIPROCAL_PI * diffuseAlbedo * ( 1.0 - singleScattering - multiScattering );
	#else
		vec3 diffuse = irradiance * BRDF_Lambert( material.diffuseContribution ) * ( 1.0 - singleScattering - multiScattering );
	#endif
	#ifdef USE_SHEEN
		float sheenAlbedo = IBLSheenBRDF( geometryNormal, geometryViewDir, material.sheenRoughness );
		sheenSpecularIndirect += irradiance * material.sheenColor * sheenAlbedo * RECIPROCAL_PI;
		float sheenEnergyComp = 1.0 - max3( material.sheenColor ) * sheenAlbedo;
		diffuse *= sheenEnergyComp;
	#endif
	reflectedLight.indirectDiffuse += diffuse;
}
void RE_IndirectSpecular_Physical( const in vec3 radiance, const in vec3 irradiance, const in vec3 clearcoatRadiance, const in vec3 geometryPosition, const in vec3 geometryNormal, const in vec3 geometryViewDir, const in vec3 geometryClearcoatNormal, const in PhysicalMaterial material, inout ReflectedLight reflectedLight) {
	#ifdef USE_CLEARCOAT
		clearcoatSpecularIndirect += clearcoatRadiance * EnvironmentBRDF( geometryClearcoatNormal, geometryViewDir, material.clearcoatF0, material.clearcoatF90, material.clearcoatRoughness );
	#endif
	#ifdef USE_SHEEN
		sheenSpecularIndirect += irradiance * material.sheenColor * IBLSheenBRDF( geometryNormal, geometryViewDir, material.sheenRoughness ) * RECIPROCAL_PI;
 	#endif
	vec3 singleScatteringDielectric = vec3( 0.0 );
	vec3 multiScatteringDielectric = vec3( 0.0 );
	vec3 singleScatteringMetallic = vec3( 0.0 );
	vec3 multiScatteringMetallic = vec3( 0.0 );
	#ifdef USE_IRIDESCENCE
		computeMultiscatteringIridescence( material.dfg, material.specularColor, material.specularF90, material.iridescence, material.iridescenceF0Dielectric, singleScatteringDielectric, multiScatteringDielectric );
		computeMultiscatteringIridescence( material.dfg, material.diffuseColor, material.specularF90, material.iridescence, material.iridescenceF0Metallic, singleScatteringMetallic, multiScatteringMetallic );
	#else
		computeMultiscattering( material.dfg, material.specularColor, material.specularF90, singleScatteringDielectric, multiScatteringDielectric );
		computeMultiscattering( material.dfg, material.diffuseColor, material.specularF90, singleScatteringMetallic, multiScatteringMetallic );
	#endif
	vec3 singleScattering = mix( singleScatteringDielectric, singleScatteringMetallic, material.metalness );
	vec3 multiScattering = mix( multiScatteringDielectric, multiScatteringMetallic, material.metalness );
	vec3 totalScatteringDielectric = singleScatteringDielectric + multiScatteringDielectric;
	#ifdef USE_DIFFUSE_ROUGHNESS
		float dotNV = saturate( dot( geometryNormal, geometryViewDir ) );
		vec3 diffuse = EON_DirectionalAlbedo( material.diffuseColor, material.diffuseRoughness, dotNV ) * ( 1.0 - material.metalness ) * ( 1.0 - totalScatteringDielectric );
	#else
		vec3 diffuse = material.diffuseContribution * ( 1.0 - totalScatteringDielectric );
	#endif
	vec3 cosineWeightedIrradiance = irradiance * RECIPROCAL_PI;
	vec3 indirectSpecular = radiance * singleScattering;
	indirectSpecular += multiScattering * cosineWeightedIrradiance;
	vec3 indirectDiffuse = diffuse * cosineWeightedIrradiance;
	#ifdef USE_SHEEN
		float sheenAlbedo = IBLSheenBRDF( geometryNormal, geometryViewDir, material.sheenRoughness );
		float sheenEnergyComp = 1.0 - max3( material.sheenColor ) * sheenAlbedo;
		indirectSpecular *= sheenEnergyComp;
		indirectDiffuse *= sheenEnergyComp;
	#endif
	reflectedLight.indirectSpecular += indirectSpecular;
	reflectedLight.indirectDiffuse += indirectDiffuse;
}
#define RE_Direct				RE_Direct_Physical
#define RE_Direct_RectArea		RE_Direct_RectArea_Physical
#define RE_IndirectDiffuse		RE_IndirectDiffuse_Physical
#define RE_IndirectSpecular		RE_IndirectSpecular_Physical
float computeSpecularOcclusion( const in float dotNV, const in float ambientOcclusion, const in float roughness ) {
	return saturate( pow( dotNV + ambientOcclusion, exp2( - 16.0 * roughness - 1.0 ) ) - 1.0 + ambientOcclusion );
}`,Cv=`
vec3 geometryPosition = - vViewPosition;
vec3 geometryNormal = normal;
vec3 geometryViewDir = ( isOrthographic ) ? vec3( 0, 0, 1 ) : normalize( vViewPosition );
vec3 geometryClearcoatNormal = vec3( 0.0 );
#ifdef USE_CLEARCOAT
	geometryClearcoatNormal = clearcoatNormal;
#endif
#ifdef USE_IRIDESCENCE
	float dotNVi = saturate( dot( normal, geometryViewDir ) );
	if ( material.iridescenceThickness == 0.0 ) {
		material.iridescence = 0.0;
	} else {
		material.iridescence = saturate( material.iridescence );
	}
	if ( material.iridescence > 0.0 ) {
		vec3 iridescenceFresnelDielectric = evalIridescence( 1.0, material.iridescenceIOR, dotNVi, material.iridescenceThickness, material.specularColor );
		vec3 iridescenceFresnelMetallic = evalIridescence( 1.0, material.iridescenceIOR, dotNVi, material.iridescenceThickness, material.diffuseColor );
		material.iridescenceFresnel = mix( iridescenceFresnelDielectric, iridescenceFresnelMetallic, material.metalness );
		material.iridescenceF0Dielectric = Schlick_to_F0( iridescenceFresnelDielectric, 1.0, dotNVi );
		material.iridescenceF0Metallic = Schlick_to_F0( iridescenceFresnelMetallic, 1.0, dotNVi );
	}
#endif
#ifdef STANDARD
	float dotNVms = saturate( dot( geometryNormal, geometryViewDir ) );
	material.dfg = texture2D( dfgLUT, vec2( material.roughness, dotNVms ) ).rg;
	#if ( NUM_SUN_LIGHTS > 0 || NUM_DIR_LIGHTS > 0 || NUM_POINT_LIGHTS > 0 || NUM_SPOT_LIGHTS > 0 )
		float EssMs = material.dfg.x + material.dfg.y;
		material.multiScatteringCompensation = 1.0 + material.specularColorBlended * ( 1.0 / EssMs - 1.0 );
	#endif
#endif
IncidentLight directLight;
#if ( NUM_POINT_LIGHTS > 0 ) && defined( RE_Direct )
	PointLight pointLight;
	#if defined( USE_SHADOWMAP ) && NUM_POINT_LIGHT_SHADOWS > 0
	PointLightShadow pointLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_POINT_LIGHTS; i ++ ) {
		pointLight = pointLights[ i ];
		getPointLightInfo( pointLight, geometryPosition, directLight );
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_POINT_LIGHT_SHADOWS ) && ( defined( SHADOWMAP_TYPE_PCF ) || defined( SHADOWMAP_TYPE_BASIC ) )
		pointLightShadow = pointLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getPointShadow( pointShadowMap[ i ], pointLightShadow.shadowMapSize, pointLightShadow.shadowIntensity, pointLightShadow.shadowBias, pointLightShadow.shadowRadius, vPointShadowCoord[ i ], pointLightShadow.shadowCameraNear, pointLightShadow.shadowCameraFar ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_SPOT_LIGHTS > 0 ) && defined( RE_Direct )
	SpotLight spotLight;
	vec4 spotColor;
	vec3 spotLightCoord;
	bool inSpotLightMap;
	#if defined( USE_SHADOWMAP ) && NUM_SPOT_LIGHT_SHADOWS > 0
	SpotLightShadow spotLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SPOT_LIGHTS; i ++ ) {
		spotLight = spotLights[ i ];
		getSpotLightInfo( spotLight, geometryPosition, directLight );
		#if ( UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS )
		#define SPOT_LIGHT_MAP_INDEX UNROLLED_LOOP_INDEX
		#elif ( UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS )
		#define SPOT_LIGHT_MAP_INDEX NUM_SPOT_LIGHT_MAPS
		#else
		#define SPOT_LIGHT_MAP_INDEX ( UNROLLED_LOOP_INDEX - NUM_SPOT_LIGHT_SHADOWS + NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS )
		#endif
		#if ( SPOT_LIGHT_MAP_INDEX < NUM_SPOT_LIGHT_MAPS )
			spotLightCoord = vSpotLightCoord[ i ].xyz / vSpotLightCoord[ i ].w;
			inSpotLightMap = all( lessThan( abs( spotLightCoord * 2. - 1. ), vec3( 1.0 ) ) );
			spotColor = texture2D( spotLightMap[ SPOT_LIGHT_MAP_INDEX ], spotLightCoord.xy );
			directLight.color = inSpotLightMap ? directLight.color * spotColor.rgb : directLight.color;
		#endif
		#undef SPOT_LIGHT_MAP_INDEX
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS )
		spotLightShadow = spotLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getShadow( spotShadowMap[ i ], spotLightShadow.shadowMapSize, spotLightShadow.shadowIntensity, spotLightShadow.shadowBias, spotLightShadow.shadowRadius, vSpotLightCoord[ i ] ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_SUN_LIGHTS > 0 ) && defined( RE_Direct )
	SunLight sunLight;
	#if defined( USE_SHADOWMAP ) && NUM_SUN_LIGHT_SHADOWS > 0
	SunLightShadow sunLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SUN_LIGHTS; i ++ ) {
		sunLight = sunLights[ i ];
		getSunLightInfo( sunLight, directLight );
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_SUN_LIGHT_SHADOWS )
		sunLightShadow = sunLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getSunShadow( sunShadowMap[ i ], sunLightShadow, UNROLLED_LOOP_INDEX ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_DIR_LIGHTS > 0 ) && defined( RE_Direct )
	DirectionalLight directionalLight;
	#if defined( USE_SHADOWMAP ) && NUM_DIR_LIGHT_SHADOWS > 0
	DirectionalLightShadow directionalLightShadow;
	#endif
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_DIR_LIGHTS; i ++ ) {
		directionalLight = directionalLights[ i ];
		getDirectionalLightInfo( directionalLight, directLight );
		#if defined( USE_SHADOWMAP ) && ( UNROLLED_LOOP_INDEX < NUM_DIR_LIGHT_SHADOWS )
		directionalLightShadow = directionalLightShadows[ i ];
		directLight.color *= ( directLight.visible && receiveShadow ) ? getShadow( directionalShadowMap[ i ], directionalLightShadow.shadowMapSize, directionalLightShadow.shadowIntensity, directionalLightShadow.shadowBias, directionalLightShadow.shadowRadius, vDirectionalShadowCoord[ i ] ) : 1.0;
		#endif
		RE_Direct( directLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if ( NUM_RECT_AREA_LIGHTS > 0 ) && defined( RE_Direct_RectArea )
	RectAreaLight rectAreaLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_RECT_AREA_LIGHTS; i ++ ) {
		rectAreaLight = rectAreaLights[ i ];
		RE_Direct_RectArea( rectAreaLight, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
	}
	#pragma unroll_loop_end
#endif
#if defined( RE_IndirectDiffuse )
	vec3 iblIrradiance = vec3( 0.0 );
	vec3 irradiance = getAmbientLightIrradiance( ambientLightColor );
	#if defined( USE_LIGHT_PROBES )
		irradiance += getLightProbeIrradiance( lightProbe, geometryNormal );
	#endif
	#if ( NUM_HEMI_LIGHTS > 0 )
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_HEMI_LIGHTS; i ++ ) {
			irradiance += getHemisphereLightIrradiance( hemisphereLights[ i ], geometryNormal );
		}
		#pragma unroll_loop_end
	#endif
	#if NUM_LIGHT_PROBE_GRIDS > 0
		vec3 probeWorldPos = ( ( vec4( geometryPosition, 1.0 ) - viewMatrix[ 3 ] ) * viewMatrix ).xyz;
		vec3 probeWorldNormal = transformNormalByInverseViewMatrix( geometryNormal, viewMatrix );
		int probeGrid = - 1;
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_LIGHT_PROBE_GRIDS; i ++ ) {
			if ( isInsideLightProbeGrid( probeWorldPos, probeWorldNormal, probesMin[ i ], probesMax[ i ], probesResolution[ i ] ) ) probeGrid = UNROLLED_LOOP_INDEX;
		}
		#pragma unroll_loop_end
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_LIGHT_PROBE_GRIDS; i ++ ) {
			if ( probeGrid == UNROLLED_LOOP_INDEX ) irradiance += getLightProbeGridIrradiance( probesSH[ i ], probesMin[ i ], probesMax[ i ], probesResolution[ i ], probeWorldPos, probeWorldNormal );
		}
		#pragma unroll_loop_end
	#endif
#endif
#if defined( RE_IndirectSpecular )
	vec3 radiance = vec3( 0.0 );
	vec3 clearcoatRadiance = vec3( 0.0 );
#endif`,Pv=`#if defined( RE_IndirectDiffuse )
	#ifdef USE_LIGHTMAP
		vec4 lightMapTexel = texture2D( lightMap, vLightMapUv );
		vec3 lightMapIrradiance = lightMapTexel.rgb * lightMapIntensity;
		irradiance += lightMapIrradiance;
	#endif
	#if defined( USE_ENVMAP ) && defined( ENVMAP_TYPE_PMREM )
		#if defined( STANDARD ) || defined( LAMBERT ) || defined( PHONG )
			iblIrradiance += getIBLIrradiance( geometryNormal );
		#endif
	#endif
#endif
#if defined( USE_ENVMAP ) && defined( RE_IndirectSpecular )
	#ifdef USE_ANISOTROPY
		vec3 iblRadiance = getIBLAnisotropyRadiance( geometryViewDir, geometryNormal, material.roughness, material.anisotropyB, material.anisotropy );
	#else
		vec3 iblRadiance = getIBLRadiance( geometryViewDir, geometryNormal, material.roughness );
	#endif
	#ifdef USE_RETROREFLECTION
		#ifdef USE_ANISOTROPY
			vec3 retroIBLRadiance = getIBLAnisotropyRetroRadiance( geometryViewDir, geometryNormal, material.roughness, material.anisotropyB, material.anisotropy );
		#else
			vec3 retroIBLRadiance = getIBLRetroRadiance( geometryViewDir, geometryNormal, material.roughness );
		#endif
		iblRadiance = mix( iblRadiance, retroIBLRadiance, saturate( material.retroreflectivity ) );
	#endif
	radiance += iblRadiance;
	#ifdef USE_CLEARCOAT
		clearcoatRadiance += getIBLRadiance( geometryViewDir, geometryClearcoatNormal, material.clearcoatRoughness );
	#endif
#endif`,Dv=`#if defined( RE_IndirectDiffuse )
	#if defined( LAMBERT ) || defined( PHONG )
		irradiance += iblIrradiance;
	#endif
	RE_IndirectDiffuse( irradiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif
#if defined( RE_IndirectSpecular )
	RE_IndirectSpecular( radiance, iblIrradiance, clearcoatRadiance, geometryPosition, geometryNormal, geometryViewDir, geometryClearcoatNormal, material, reflectedLight );
#endif`,Lv=`#if NUM_LIGHT_PROBE_GRIDS > 0
uniform highp sampler3D probesSH[ NUM_LIGHT_PROBE_GRIDS ];
uniform vec3 probesMin[ NUM_LIGHT_PROBE_GRIDS ];
uniform vec3 probesMax[ NUM_LIGHT_PROBE_GRIDS ];
uniform vec3 probesResolution[ NUM_LIGHT_PROBE_GRIDS ];
bool isInsideLightProbeGrid( vec3 worldPos, vec3 worldNormal, vec3 probesMin, vec3 probesMax, vec3 probesResolution ) {
	vec3 spacing = ( probesMax - probesMin ) / probesResolution;
	vec3 samplePos = worldPos + worldNormal * spacing * 0.5;
	vec3 margin = spacing * 0.01;
	return all( greaterThanEqual( samplePos, probesMin - margin ) ) && all( lessThanEqual( samplePos, probesMax + margin ) );
}
vec3 getLightProbeGridIrradiance( highp sampler3D probesSH, vec3 probesMin, vec3 probesMax, vec3 probesResolution, vec3 worldPos, vec3 worldNormal ) {
	vec3 res = probesResolution;
	vec3 gridRange = probesMax - probesMin;
	vec3 probeSpacing = gridRange / res;
	vec3 samplePos = worldPos + worldNormal * probeSpacing * 0.5;
	vec3 uvw = clamp( ( samplePos - probesMin ) / gridRange, 0.5 / res, 1.0 - 0.5 / res );
	float nz          = res.z;
	float paddedSlices = nz + 2.0;
	float atlasDepth  = 7.0 * paddedSlices;
	float uvZBase     = uvw.z * nz + 1.0;
	vec4 s0 = texture( probesSH, vec3( uvw.xy, ( uvZBase                       ) / atlasDepth ) );
	vec4 s1 = texture( probesSH, vec3( uvw.xy, ( uvZBase +       paddedSlices   ) / atlasDepth ) );
	vec4 s2 = texture( probesSH, vec3( uvw.xy, ( uvZBase + 2.0 * paddedSlices   ) / atlasDepth ) );
	vec4 s3 = texture( probesSH, vec3( uvw.xy, ( uvZBase + 3.0 * paddedSlices   ) / atlasDepth ) );
	vec4 s4 = texture( probesSH, vec3( uvw.xy, ( uvZBase + 4.0 * paddedSlices   ) / atlasDepth ) );
	vec4 s5 = texture( probesSH, vec3( uvw.xy, ( uvZBase + 5.0 * paddedSlices   ) / atlasDepth ) );
	vec4 s6 = texture( probesSH, vec3( uvw.xy, ( uvZBase + 6.0 * paddedSlices   ) / atlasDepth ) );
	vec3 c0 = s0.xyz;
	vec3 c1 = vec3( s0.w, s1.xy );
	vec3 c2 = vec3( s1.zw, s2.x );
	vec3 c3 = s2.yzw;
	vec3 c4 = s3.xyz;
	vec3 c5 = vec3( s3.w, s4.xy );
	vec3 c6 = vec3( s4.zw, s5.x );
	vec3 c7 = s5.yzw;
	vec3 c8 = s6.xyz;
	float x = worldNormal.x, y = worldNormal.y, z = worldNormal.z;
	vec3 result = c0 * 0.886227;
	result += c1 * 2.0 * 0.511664 * y;
	result += c2 * 2.0 * 0.511664 * z;
	result += c3 * 2.0 * 0.511664 * x;
	result += c4 * 2.0 * 0.429043 * x * y;
	result += c5 * 2.0 * 0.429043 * y * z;
	result += c6 * ( 0.743125 * z * z - 0.247708 );
	result += c7 * 2.0 * 0.429043 * x * z;
	result += c8 * 0.429043 * ( x * x - y * y );
	return max( result, vec3( 0.0 ) );
}
#endif`,Iv=`#if defined( USE_LOGARITHMIC_DEPTH_BUFFER )
	gl_FragDepth = vIsPerspective == 0.0 ? gl_FragCoord.z : log2( vFragDepth ) * logDepthBufFC * 0.5;
#endif`,Nv=`#if defined( USE_LOGARITHMIC_DEPTH_BUFFER )
	uniform float logDepthBufFC;
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`,Fv=`#ifdef USE_LOGARITHMIC_DEPTH_BUFFER
	varying float vFragDepth;
	varying float vIsPerspective;
#endif`,Uv=`#ifdef USE_LOGARITHMIC_DEPTH_BUFFER
	vFragDepth = 1.0 + gl_Position.w;
	vIsPerspective = float( isPerspectiveMatrix( projectionMatrix ) );
#endif`,Ov=`#ifdef USE_MAP
	vec4 sampledDiffuseColor = texture2D( map, vMapUv );
	#ifdef DECODE_VIDEO_TEXTURE
		sampledDiffuseColor = sRGBTransferEOTF( sampledDiffuseColor );
	#endif
	diffuseColor *= sampledDiffuseColor;
#endif`,kv=`#ifdef USE_MAP
	uniform sampler2D map;
#endif`,Bv=`#if defined( USE_MAP ) || defined( USE_ALPHAMAP )
	#if defined( USE_POINTS_UV )
		vec2 uv = vUv;
	#else
		vec2 uv = ( uvTransform * vec3( gl_PointCoord.x, 1.0 - gl_PointCoord.y, 1 ) ).xy;
	#endif
#endif
#ifdef USE_MAP
	diffuseColor *= texture2D( map, uv );
#endif
#ifdef USE_ALPHAMAP
	diffuseColor.a *= texture2D( alphaMap, uv ).g;
#endif`,zv=`#if defined( USE_POINTS_UV )
	varying vec2 vUv;
#else
	#if defined( USE_MAP ) || defined( USE_ALPHAMAP )
		uniform mat3 uvTransform;
	#endif
#endif
#ifdef USE_MAP
	uniform sampler2D map;
#endif
#ifdef USE_ALPHAMAP
	uniform sampler2D alphaMap;
#endif`,Gv=`float metalnessFactor = metalness;
#ifdef USE_METALNESSMAP
	vec4 texelMetalness = texture2D( metalnessMap, vMetalnessMapUv );
	metalnessFactor *= texelMetalness.b;
#endif`,Hv=`#ifdef USE_METALNESSMAP
	uniform sampler2D metalnessMap;
#endif`,Vv=`#ifdef USE_INSTANCING_MORPH
	float morphTargetInfluences[ MORPHTARGETS_COUNT ];
	float morphTargetBaseInfluence = texelFetch( morphTexture, ivec2( 0, gl_InstanceID ), 0 ).r;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		morphTargetInfluences[i] =  texelFetch( morphTexture, ivec2( i + 1, gl_InstanceID ), 0 ).r;
	}
#endif`,Wv=`#if defined( USE_MORPHCOLORS )
	#if defined( USE_COLOR_ALPHA )
		vColor *= morphTargetBaseInfluence;
	#elif defined( USE_COLOR )
		vColor.rgb *= morphTargetBaseInfluence;
	#endif
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		#if defined( USE_COLOR_ALPHA )
			if ( morphTargetInfluences[ i ] != 0.0 ) vColor += getMorph( gl_VertexID, i, 2 ) * morphTargetInfluences[ i ];
		#elif defined( USE_COLOR )
			if ( morphTargetInfluences[ i ] != 0.0 ) vColor.rgb += getMorph( gl_VertexID, i, 2 ).rgb * morphTargetInfluences[ i ];
		#endif
	}
#endif`,qv=`#ifdef USE_MORPHNORMALS
	objectNormal *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) objectNormal += getMorph( gl_VertexID, i, 1 ).xyz * morphTargetInfluences[ i ];
	}
#endif`,Xv=`#ifdef USE_MORPHTARGETS
	#ifndef USE_INSTANCING_MORPH
		uniform float morphTargetBaseInfluence;
		uniform float morphTargetInfluences[ MORPHTARGETS_COUNT ];
	#endif
	uniform sampler2DArray morphTargetsTexture;
	uniform ivec2 morphTargetsTextureSize;
	vec4 getMorph( const in int vertexIndex, const in int morphTargetIndex, const in int offset ) {
		int texelIndex = vertexIndex * MORPHTARGETS_TEXTURE_STRIDE + offset;
		int y = texelIndex / morphTargetsTextureSize.x;
		int x = texelIndex - y * morphTargetsTextureSize.x;
		ivec3 morphUV = ivec3( x, y, morphTargetIndex );
		return texelFetch( morphTargetsTexture, morphUV, 0 );
	}
#endif`,jv=`#ifdef USE_MORPHTARGETS
	transformed *= morphTargetBaseInfluence;
	for ( int i = 0; i < MORPHTARGETS_COUNT; i ++ ) {
		if ( morphTargetInfluences[ i ] != 0.0 ) transformed += getMorph( gl_VertexID, i, 0 ).xyz * morphTargetInfluences[ i ];
	}
#endif`,Kv=`float faceDirection = gl_FrontFacing ? 1.0 : - 1.0;
#ifdef FLAT_SHADED
	vec3 fdx = dFdx( vViewPosition );
	vec3 fdy = dFdy( vViewPosition );
	vec3 normal = normalize( cross( fdx, fdy ) );
#else
	vec3 normal = normalize( vNormal );
	#ifdef DOUBLE_SIDED
		normal *= faceDirection;
	#endif
#endif
#if defined( USE_NORMALMAP_TANGENTSPACE ) || defined( USE_CLEARCOAT_NORMALMAP ) || defined( USE_ANISOTROPY )
	#ifdef USE_TANGENT
		mat3 tbn = mat3( normalize( vTangent ), normalize( vBitangent ), normal );
	#else
		mat3 tbn = getTangentFrame( - vViewPosition, normal,
		#if defined( USE_NORMALMAP )
			vNormalMapUv
		#elif defined( USE_CLEARCOAT_NORMALMAP )
			vClearcoatNormalMapUv
		#else
			vUv
		#endif
		);
	#endif
	#ifdef DOUBLE_SIDED
		tbn[0] *= faceDirection;
		tbn[1] *= faceDirection;
	#endif
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	#ifdef USE_TANGENT
		mat3 tbn2 = mat3( normalize( vTangent ), normalize( vBitangent ), normal );
	#else
		mat3 tbn2 = getTangentFrame( - vViewPosition, normal, vClearcoatNormalMapUv );
	#endif
	#ifdef DOUBLE_SIDED
		tbn2[0] *= faceDirection;
		tbn2[1] *= faceDirection;
	#endif
#endif
vec3 nonPerturbedNormal = normal;`,Yv=`#ifdef USE_NORMALMAP_OBJECTSPACE
	normal = texture2D( normalMap, vNormalMapUv ).xyz * 2.0 - 1.0;
	#ifdef FLIP_SIDED
		normal = - normal;
	#endif
	#ifdef DOUBLE_SIDED
		normal = normal * faceDirection;
	#endif
	normal = normalize( normalMatrix * normal );
#elif defined( USE_NORMALMAP_TANGENTSPACE )
	vec3 mapN = texture2D( normalMap, vNormalMapUv ).xyz * 2.0 - 1.0;
	#if defined( USE_PACKED_NORMALMAP )
		mapN = vec3( mapN.xy, sqrt( saturate( 1.0 - dot( mapN.xy, mapN.xy ) ) ) );
	#endif
	mapN.xy *= normalScale;
	normal = normalize( tbn * mapN );
#elif defined( USE_BUMPMAP )
	normal = perturbNormalArb( - vViewPosition, normal, dHdxy_fwd(), faceDirection );
#endif`,Jv=`#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`,$v=`#ifndef FLAT_SHADED
	varying vec3 vNormal;
	#ifdef USE_TANGENT
		varying vec3 vTangent;
		varying vec3 vBitangent;
	#endif
#endif`,Zv=`#ifndef FLAT_SHADED
	vNormal = normalize( transformedNormal );
	#ifdef USE_TANGENT
		vTangent = normalize( transformedTangent );
		vBitangent = normalize( cross( vNormal, vTangent ) * tangent.w );
		#ifdef FLIP_SIDED
			vBitangent = - vBitangent;
		#endif
	#endif
#endif`,Qv=`#ifdef USE_NORMALMAP
	uniform sampler2D normalMap;
	uniform vec2 normalScale;
#endif
#ifdef USE_NORMALMAP_OBJECTSPACE
	uniform mat3 normalMatrix;
#endif
#if ! defined ( USE_TANGENT ) && ( defined ( USE_NORMALMAP_TANGENTSPACE ) || defined ( USE_CLEARCOAT_NORMALMAP ) || defined( USE_ANISOTROPY ) )
	mat3 getTangentFrame( vec3 eye_pos, vec3 surf_norm, vec2 uv ) {
		vec3 q0 = dFdx( eye_pos.xyz );
		vec3 q1 = dFdy( eye_pos.xyz );
		vec2 st0 = dFdx( uv.st );
		vec2 st1 = dFdy( uv.st );
		vec3 N = surf_norm;
		vec3 q1perp = cross( q1, N );
		vec3 q0perp = cross( N, q0 );
		vec3 T = q1perp * st0.x + q0perp * st1.x;
		vec3 B = q1perp * st0.y + q0perp * st1.y;
		float det = max( dot( T, T ), dot( B, B ) );
		float scale = ( det == 0.0 ) ? 0.0 : inversesqrt( det );
		return mat3( T * scale, B * scale, N );
	}
#endif`,ex=`#ifdef USE_CLEARCOAT
	vec3 clearcoatNormal = nonPerturbedNormal;
#endif`,tx=`#ifdef USE_CLEARCOAT_NORMALMAP
	vec3 clearcoatMapN = texture2D( clearcoatNormalMap, vClearcoatNormalMapUv ).xyz * 2.0 - 1.0;
	clearcoatMapN.xy *= clearcoatNormalScale;
	clearcoatNormal = normalize( tbn2 * clearcoatMapN );
#endif`,nx=`#ifdef USE_CLEARCOATMAP
	uniform sampler2D clearcoatMap;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	uniform sampler2D clearcoatNormalMap;
	uniform vec2 clearcoatNormalScale;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	uniform sampler2D clearcoatRoughnessMap;
#endif`,ix=`#ifdef USE_IRIDESCENCEMAP
	uniform sampler2D iridescenceMap;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	uniform sampler2D iridescenceThicknessMap;
#endif`,sx=`#ifdef OPAQUE
diffuseColor.a = 1.0;
#endif
#ifdef USE_TRANSMISSION
diffuseColor.a *= material.transmissionAlpha;
#endif
gl_FragColor = vec4( outgoingLight, diffuseColor.a );`,ax=`vec3 packNormalToRGB( const in vec3 normal ) {
	return normalize( normal ) * 0.5 + 0.5;
}
vec3 unpackRGBToNormal( const in vec3 rgb ) {
	return 2.0 * rgb.xyz - 1.0;
}
const float PackUpscale = 256. / 255.;const float UnpackDownscale = 255. / 256.;const float ShiftRight8 = 1. / 256.;
const float Inv255 = 1. / 255.;
const vec4 PackFactors = vec4( 1.0, 256.0, 256.0 * 256.0, 256.0 * 256.0 * 256.0 );
const vec2 UnpackFactors2 = vec2( UnpackDownscale, 1.0 / PackFactors.g );
const vec3 UnpackFactors3 = vec3( UnpackDownscale / PackFactors.rg, 1.0 / PackFactors.b );
const vec4 UnpackFactors4 = vec4( UnpackDownscale / PackFactors.rgb, 1.0 / PackFactors.a );
vec4 packDepthToRGBA( const in float v ) {
	if( v <= 0.0 )
		return vec4( 0., 0., 0., 0. );
	if( v >= 1.0 )
		return vec4( 1., 1., 1., 1. );
	float vuf;
	float af = modf( v * PackFactors.a, vuf );
	float bf = modf( vuf * ShiftRight8, vuf );
	float gf = modf( vuf * ShiftRight8, vuf );
	return vec4( vuf * Inv255, gf * PackUpscale, bf * PackUpscale, af );
}
vec3 packDepthToRGB( const in float v ) {
	if( v <= 0.0 )
		return vec3( 0., 0., 0. );
	if( v >= 1.0 )
		return vec3( 1., 1., 1. );
	float vuf;
	float bf = modf( v * PackFactors.b, vuf );
	float gf = modf( vuf * ShiftRight8, vuf );
	return vec3( vuf * Inv255, gf * PackUpscale, bf );
}
vec2 packDepthToRG( const in float v ) {
	if( v <= 0.0 )
		return vec2( 0., 0. );
	if( v >= 1.0 )
		return vec2( 1., 1. );
	float vuf;
	float gf = modf( v * 256., vuf );
	return vec2( vuf * Inv255, gf );
}
float unpackRGBAToDepth( const in vec4 v ) {
	return dot( v, UnpackFactors4 );
}
float unpackRGBToDepth( const in vec3 v ) {
	return dot( v, UnpackFactors3 );
}
float unpackRGToDepth( const in vec2 v ) {
	return v.r * UnpackFactors2.r + v.g * UnpackFactors2.g;
}
vec4 pack2HalfToRGBA( const in vec2 v ) {
	vec4 r = vec4( v.x, fract( v.x * 255.0 ), v.y, fract( v.y * 255.0 ) );
	return vec4( r.x - r.y / 255.0, r.y, r.z - r.w / 255.0, r.w );
}
vec2 unpackRGBATo2Half( const in vec4 v ) {
	return vec2( v.x + ( v.y / 255.0 ), v.z + ( v.w / 255.0 ) );
}
float viewZToOrthographicDepth( const in float viewZ, const in float near, const in float far ) {
	return ( viewZ + near ) / ( near - far );
}
float orthographicDepthToViewZ( const in float depth, const in float near, const in float far ) {
	#ifdef USE_REVERSED_DEPTH_BUFFER
	
		return depth * ( far - near ) - far;
	#else
		return depth * ( near - far ) - near;
	#endif
}
float viewZToPerspectiveDepth( const in float viewZ, const in float near, const in float far ) {
	return ( ( near + viewZ ) * far ) / ( ( far - near ) * viewZ );
}
float perspectiveDepthToViewZ( const in float depth, const in float near, const in float far ) {
	
	#ifdef USE_REVERSED_DEPTH_BUFFER
		return ( near * far ) / ( ( near - far ) * depth - near );
	#else
		return ( near * far ) / ( ( far - near ) * depth - far );
	#endif
}`,rx=`#ifdef PREMULTIPLIED_ALPHA
	gl_FragColor.rgb *= gl_FragColor.a;
#endif`,ox=`vec4 mvPosition = vec4( transformed, 1.0 );
#ifdef USE_BATCHING
	mvPosition = batchingMatrix * mvPosition;
#endif
#ifdef USE_INSTANCING
	mvPosition = instanceMatrix * mvPosition;
#endif
mvPosition = modelViewMatrix * mvPosition;
gl_Position = projectionMatrix * mvPosition;`,lx=`#ifdef DITHERING
	gl_FragColor.rgb = dithering( gl_FragColor.rgb );
#endif`,cx=`#ifdef DITHERING
	vec3 dithering( vec3 color ) {
		float grid_position = rand( gl_FragCoord.xy );
		vec3 dither_shift_RGB = vec3( 0.25 / 255.0, -0.25 / 255.0, 0.25 / 255.0 );
		dither_shift_RGB = mix( 2.0 * dither_shift_RGB, -2.0 * dither_shift_RGB, grid_position );
		return color + dither_shift_RGB;
	}
#endif`,hx=`float roughnessFactor = roughness;
#ifdef USE_ROUGHNESSMAP
	vec4 texelRoughness = texture2D( roughnessMap, vRoughnessMapUv );
	roughnessFactor *= texelRoughness.g;
#endif`,dx=`#ifdef USE_ROUGHNESSMAP
	uniform sampler2D roughnessMap;
#endif`,ux=`#if NUM_SPOT_LIGHT_COORDS > 0
	varying vec4 vSpotLightCoord[ NUM_SPOT_LIGHT_COORDS ];
#endif
#if NUM_SPOT_LIGHT_MAPS > 0
	uniform sampler2D spotLightMap[ NUM_SPOT_LIGHT_MAPS ];
#endif
#ifdef USE_SHADOWMAP
	#if NUM_SUN_LIGHT_SHADOWS > 0
		#define SUN_LIGHT_CASCADES 2
		#if defined( SHADOWMAP_TYPE_PCF )
			uniform sampler2DShadow sunShadowMap[ NUM_SUN_LIGHT_SHADOWS ];
		#else
			uniform sampler2D sunShadowMap[ NUM_SUN_LIGHT_SHADOWS ];
		#endif
		uniform mat4 sunShadowMatrix[ NUM_SUN_LIGHT_SHADOWS * SUN_LIGHT_CASCADES ];
		uniform vec4 sunShadowCascade[ NUM_SUN_LIGHT_SHADOWS * SUN_LIGHT_CASCADES ];
		varying vec4 vSunShadowWorldPosition;
		varying vec3 vSunShadowWorldNormal;
		struct SunLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform SunLightShadow sunLightShadows[ NUM_SUN_LIGHT_SHADOWS ];
	#endif
	#if NUM_DIR_LIGHT_SHADOWS > 0
		#if defined( SHADOWMAP_TYPE_PCF )
			uniform sampler2DShadow directionalShadowMap[ NUM_DIR_LIGHT_SHADOWS ];
		#else
			uniform sampler2D directionalShadowMap[ NUM_DIR_LIGHT_SHADOWS ];
		#endif
		varying vec4 vDirectionalShadowCoord[ NUM_DIR_LIGHT_SHADOWS ];
		struct DirectionalLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform DirectionalLightShadow directionalLightShadows[ NUM_DIR_LIGHT_SHADOWS ];
	#endif
	#if NUM_SPOT_LIGHT_SHADOWS > 0
		#if defined( SHADOWMAP_TYPE_PCF )
			uniform sampler2DShadow spotShadowMap[ NUM_SPOT_LIGHT_SHADOWS ];
		#else
			uniform sampler2D spotShadowMap[ NUM_SPOT_LIGHT_SHADOWS ];
		#endif
		struct SpotLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform SpotLightShadow spotLightShadows[ NUM_SPOT_LIGHT_SHADOWS ];
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
		#if defined( SHADOWMAP_TYPE_PCF )
			uniform samplerCubeShadow pointShadowMap[ NUM_POINT_LIGHT_SHADOWS ];
		#elif defined( SHADOWMAP_TYPE_BASIC )
			uniform samplerCube pointShadowMap[ NUM_POINT_LIGHT_SHADOWS ];
		#endif
		varying vec4 vPointShadowCoord[ NUM_POINT_LIGHT_SHADOWS ];
		struct PointLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
			float shadowCameraNear;
			float shadowCameraFar;
		};
		uniform PointLightShadow pointLightShadows[ NUM_POINT_LIGHT_SHADOWS ];
	#endif
	#if defined( SHADOWMAP_TYPE_PCF )
		float interleavedGradientNoise( vec2 position ) {
			return fract( 52.9829189 * fract( dot( position, vec2( 0.06711056, 0.00583715 ) ) ) );
		}
		vec2 vogelDiskSample( int sampleIndex, int samplesCount, float phi ) {
			const float goldenAngle = 2.399963229728653;
			float r = sqrt( ( float( sampleIndex ) + 0.5 ) / float( samplesCount ) );
			float theta = float( sampleIndex ) * goldenAngle + phi;
			return vec2( cos( theta ), sin( theta ) ) * r;
		}
	#endif
	#if defined( SHADOWMAP_TYPE_PCF )
		float getShadow( sampler2DShadow shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord ) {
			float shadow = 1.0;
			shadowCoord.xyz /= shadowCoord.w;
			#ifdef USE_REVERSED_DEPTH_BUFFER
				shadowCoord.z -= shadowBias;
			#else
				shadowCoord.z += shadowBias;
			#endif
			bool inFrustum = shadowCoord.x >= 0.0 && shadowCoord.x <= 1.0 && shadowCoord.y >= 0.0 && shadowCoord.y <= 1.0;
			bool frustumTest = inFrustum && shadowCoord.z <= 1.0;
			if ( frustumTest ) {
				vec2 texelSize = vec2( 1.0 ) / shadowMapSize;
				vec2 radius = shadowRadius * texelSize;
				float phi = interleavedGradientNoise( gl_FragCoord.xy ) * PI2;
				shadow = (
					texture( shadowMap, vec3( shadowCoord.xy + vogelDiskSample( 0, 5, phi ) * radius, shadowCoord.z ) ) +
					texture( shadowMap, vec3( shadowCoord.xy + vogelDiskSample( 1, 5, phi ) * radius, shadowCoord.z ) ) +
					texture( shadowMap, vec3( shadowCoord.xy + vogelDiskSample( 2, 5, phi ) * radius, shadowCoord.z ) ) +
					texture( shadowMap, vec3( shadowCoord.xy + vogelDiskSample( 3, 5, phi ) * radius, shadowCoord.z ) ) +
					texture( shadowMap, vec3( shadowCoord.xy + vogelDiskSample( 4, 5, phi ) * radius, shadowCoord.z ) )
				) * 0.2;
			}
			return mix( 1.0, shadow, shadowIntensity );
		}
	#elif defined( SHADOWMAP_TYPE_VSM )
		float getShadow( sampler2D shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord ) {
			float shadow = 1.0;
			shadowCoord.xyz /= shadowCoord.w;
			#ifdef USE_REVERSED_DEPTH_BUFFER
				shadowCoord.z -= shadowBias;
			#else
				shadowCoord.z += shadowBias;
			#endif
			bool inFrustum = shadowCoord.x >= 0.0 && shadowCoord.x <= 1.0 && shadowCoord.y >= 0.0 && shadowCoord.y <= 1.0;
			bool frustumTest = inFrustum && shadowCoord.z <= 1.0;
			if ( frustumTest ) {
				vec2 distribution = texture2D( shadowMap, shadowCoord.xy ).rg;
				float mean = distribution.x;
				float variance = distribution.y * distribution.y;
				#ifdef USE_REVERSED_DEPTH_BUFFER
					float hard_shadow = step( mean, shadowCoord.z );
				#else
					float hard_shadow = step( shadowCoord.z, mean );
				#endif
				
				if ( hard_shadow == 1.0 ) {
					shadow = 1.0;
				} else {
					variance = max( variance, 0.0000001 );
					float d = shadowCoord.z - mean;
					float p_max = variance / ( variance + d * d );
					p_max = clamp( ( p_max - 0.3 ) / 0.65, 0.0, 1.0 );
					shadow = max( hard_shadow, p_max );
				}
			}
			return mix( 1.0, shadow, shadowIntensity );
		}
	#else
		float getShadow( sampler2D shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord ) {
			float shadow = 1.0;
			shadowCoord.xyz /= shadowCoord.w;
			#ifdef USE_REVERSED_DEPTH_BUFFER
				shadowCoord.z -= shadowBias;
			#else
				shadowCoord.z += shadowBias;
			#endif
			bool inFrustum = shadowCoord.x >= 0.0 && shadowCoord.x <= 1.0 && shadowCoord.y >= 0.0 && shadowCoord.y <= 1.0;
			bool frustumTest = inFrustum && shadowCoord.z <= 1.0;
			if ( frustumTest ) {
				float depth = texture2D( shadowMap, shadowCoord.xy ).r;
				#ifdef USE_REVERSED_DEPTH_BUFFER
					shadow = step( depth, shadowCoord.z );
				#else
					shadow = step( shadowCoord.z, depth );
				#endif
			}
			return mix( 1.0, shadow, shadowIntensity );
		}
	#endif
	#if NUM_SUN_LIGHT_SHADOWS > 0
		float getSunShadow(
			#if defined( SHADOWMAP_TYPE_PCF )
				sampler2DShadow shadowMap,
			#else
				sampler2D shadowMap,
			#endif
			SunLightShadow sunLightShadow,
			int shadowIndex
		) {
			vec4 shadowWorldPosition = vec4( vSunShadowWorldPosition.xyz + vSunShadowWorldNormal * sunLightShadow.shadowNormalBias, 1.0 );
			float viewDepth = vSunShadowWorldPosition.w;
			int cascadeOffset = shadowIndex * SUN_LIGHT_CASCADES;
			float shadow = 1.0;
			for ( int i = SUN_LIGHT_CASCADES - 1; i >= 0; i -- ) {
				vec4 cascade = sunShadowCascade[ cascadeOffset + i ];
				if ( viewDepth >= cascade.x && viewDepth < cascade.y ) {
					float cascadeShadow = getShadow(
						shadowMap,
						sunLightShadow.shadowMapSize,
						sunLightShadow.shadowIntensity,
						sunLightShadow.shadowBias,
						sunLightShadow.shadowRadius,
						sunShadowMatrix[ cascadeOffset + i ] * shadowWorldPosition
					);
					shadow = mix( cascadeShadow, shadow, smoothstep( cascade.z, cascade.y, viewDepth ) );
				}
			}
			return shadow;
		}
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
	#if defined( SHADOWMAP_TYPE_PCF )
	float getPointShadow( samplerCubeShadow shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord, float shadowCameraNear, float shadowCameraFar ) {
		float shadow = 1.0;
		vec3 lightToPosition = shadowCoord.xyz;
		vec3 bd3D = normalize( lightToPosition );
		vec3 absVec = abs( lightToPosition );
		float viewSpaceZ = max( max( absVec.x, absVec.y ), absVec.z );
		if ( viewSpaceZ - shadowCameraFar <= 0.0 && viewSpaceZ - shadowCameraNear >= 0.0 ) {
			float lightDistance = length( lightToPosition );
			float depthRange = shadowCameraFar - shadowCameraNear;
			#ifdef USE_REVERSED_DEPTH_BUFFER
				float depthA = - shadowCameraNear / depthRange - shadowBias;
				float depthB = shadowCameraNear * shadowCameraFar / ( depthRange * lightDistance );
			#else
				float depthA = shadowCameraFar / depthRange + shadowBias;
				float depthB = - shadowCameraNear * shadowCameraFar / ( depthRange * lightDistance );
			#endif
			float texelSize = shadowRadius / shadowMapSize.x;
			vec3 absDir = abs( bd3D );
			vec3 tangent = absDir.x > absDir.z ? vec3( 0.0, 1.0, 0.0 ) : vec3( 1.0, 0.0, 0.0 );
			tangent = normalize( cross( bd3D, tangent ) );
			vec3 bitangent = cross( bd3D, tangent );
			float phi = interleavedGradientNoise( gl_FragCoord.xy ) * PI2;
			shadow = 0.0;
			for ( int i = 0; i < 5; i ++ ) {
				vec2 offset = vogelDiskSample( i, 5, phi );
				vec3 direction = bd3D + ( tangent * offset.x + bitangent * offset.y ) * texelSize;
				vec3 absDirection = abs( direction );
				float dp = depthA + depthB / max( max( absDirection.x, absDirection.y ), absDirection.z );
				shadow += texture( shadowMap, vec4( direction, dp ) );
			}
			shadow *= 0.2;
		}
		return mix( 1.0, shadow, shadowIntensity );
	}
	#elif defined( SHADOWMAP_TYPE_BASIC )
	float getPointShadow( samplerCube shadowMap, vec2 shadowMapSize, float shadowIntensity, float shadowBias, float shadowRadius, vec4 shadowCoord, float shadowCameraNear, float shadowCameraFar ) {
		float shadow = 1.0;
		vec3 lightToPosition = shadowCoord.xyz;
		vec3 absVec = abs( lightToPosition );
		float viewSpaceZ = max( max( absVec.x, absVec.y ), absVec.z );
		if ( viewSpaceZ - shadowCameraFar <= 0.0 && viewSpaceZ - shadowCameraNear >= 0.0 ) {
			float dp = ( shadowCameraFar * ( viewSpaceZ - shadowCameraNear ) ) / ( viewSpaceZ * ( shadowCameraFar - shadowCameraNear ) );
			dp += shadowBias;
			vec3 bd3D = normalize( lightToPosition );
			float depth = textureCube( shadowMap, bd3D ).r;
			#ifdef USE_REVERSED_DEPTH_BUFFER
				depth = 1.0 - depth;
			#endif
			shadow = step( dp, depth );
		}
		return mix( 1.0, shadow, shadowIntensity );
	}
	#endif
	#endif
#endif`,fx=`#if NUM_SPOT_LIGHT_COORDS > 0
	uniform mat4 spotLightMatrix[ NUM_SPOT_LIGHT_COORDS ];
	varying vec4 vSpotLightCoord[ NUM_SPOT_LIGHT_COORDS ];
#endif
#ifdef USE_SHADOWMAP
	#if NUM_SUN_LIGHT_SHADOWS > 0
		varying vec4 vSunShadowWorldPosition;
		varying vec3 vSunShadowWorldNormal;
	#endif
	#if NUM_DIR_LIGHT_SHADOWS > 0
		uniform mat4 directionalShadowMatrix[ NUM_DIR_LIGHT_SHADOWS ];
		varying vec4 vDirectionalShadowCoord[ NUM_DIR_LIGHT_SHADOWS ];
		struct DirectionalLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform DirectionalLightShadow directionalLightShadows[ NUM_DIR_LIGHT_SHADOWS ];
	#endif
	#if NUM_SPOT_LIGHT_SHADOWS > 0
		struct SpotLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
		};
		uniform SpotLightShadow spotLightShadows[ NUM_SPOT_LIGHT_SHADOWS ];
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
		uniform mat4 pointShadowMatrix[ NUM_POINT_LIGHT_SHADOWS ];
		varying vec4 vPointShadowCoord[ NUM_POINT_LIGHT_SHADOWS ];
		struct PointLightShadow {
			float shadowIntensity;
			float shadowBias;
			float shadowNormalBias;
			float shadowRadius;
			vec2 shadowMapSize;
			float shadowCameraNear;
			float shadowCameraFar;
		};
		uniform PointLightShadow pointLightShadows[ NUM_POINT_LIGHT_SHADOWS ];
	#endif
#endif`,px=`#if ( defined( USE_SHADOWMAP ) && ( NUM_DIR_LIGHT_SHADOWS > 0 || NUM_SUN_LIGHT_SHADOWS > 0 || NUM_POINT_LIGHT_SHADOWS > 0 ) ) || ( NUM_SPOT_LIGHT_COORDS > 0 )
	#ifdef HAS_NORMAL
		vec3 shadowWorldNormal = transformNormalByInverseViewMatrix( transformedNormal, viewMatrix );
	#else
		vec3 shadowWorldNormal = vec3( 0.0 );
	#endif
	vec4 shadowWorldPosition;
#endif
#if defined( USE_SHADOWMAP )
	#if NUM_SUN_LIGHT_SHADOWS > 0
		vSunShadowWorldPosition = vec4( worldPosition.xyz, - mvPosition.z );
		vSunShadowWorldNormal = shadowWorldNormal;
	#endif
	#if NUM_DIR_LIGHT_SHADOWS > 0
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_DIR_LIGHT_SHADOWS; i ++ ) {
			shadowWorldPosition = worldPosition + vec4( shadowWorldNormal * directionalLightShadows[ i ].shadowNormalBias, 0 );
			vDirectionalShadowCoord[ i ] = directionalShadowMatrix[ i ] * shadowWorldPosition;
		}
		#pragma unroll_loop_end
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0
		#pragma unroll_loop_start
		for ( int i = 0; i < NUM_POINT_LIGHT_SHADOWS; i ++ ) {
			shadowWorldPosition = worldPosition + vec4( shadowWorldNormal * pointLightShadows[ i ].shadowNormalBias, 0 );
			vPointShadowCoord[ i ] = pointShadowMatrix[ i ] * shadowWorldPosition;
		}
		#pragma unroll_loop_end
	#endif
#endif
#if NUM_SPOT_LIGHT_COORDS > 0
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SPOT_LIGHT_COORDS; i ++ ) {
		shadowWorldPosition = worldPosition;
		#if ( defined( USE_SHADOWMAP ) && UNROLLED_LOOP_INDEX < NUM_SPOT_LIGHT_SHADOWS )
			shadowWorldPosition.xyz += shadowWorldNormal * spotLightShadows[ i ].shadowNormalBias;
		#endif
		vSpotLightCoord[ i ] = spotLightMatrix[ i ] * shadowWorldPosition;
	}
	#pragma unroll_loop_end
#endif`,mx=`float getShadowMask() {
	float shadow = 1.0;
	#ifdef USE_SHADOWMAP
	#if NUM_SUN_LIGHT_SHADOWS > 0
	SunLightShadow sunLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SUN_LIGHT_SHADOWS; i ++ ) {
		sunLight = sunLightShadows[ i ];
		shadow *= receiveShadow ? getSunShadow( sunShadowMap[ i ], sunLight, UNROLLED_LOOP_INDEX ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#if NUM_DIR_LIGHT_SHADOWS > 0
	DirectionalLightShadow directionalLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_DIR_LIGHT_SHADOWS; i ++ ) {
		directionalLight = directionalLightShadows[ i ];
		shadow *= receiveShadow ? getShadow( directionalShadowMap[ i ], directionalLight.shadowMapSize, directionalLight.shadowIntensity, directionalLight.shadowBias, directionalLight.shadowRadius, vDirectionalShadowCoord[ i ] ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#if NUM_SPOT_LIGHT_SHADOWS > 0
	SpotLightShadow spotLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_SPOT_LIGHT_SHADOWS; i ++ ) {
		spotLight = spotLightShadows[ i ];
		shadow *= receiveShadow ? getShadow( spotShadowMap[ i ], spotLight.shadowMapSize, spotLight.shadowIntensity, spotLight.shadowBias, spotLight.shadowRadius, vSpotLightCoord[ i ] ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#if NUM_POINT_LIGHT_SHADOWS > 0 && ( defined( SHADOWMAP_TYPE_PCF ) || defined( SHADOWMAP_TYPE_BASIC ) )
	PointLightShadow pointLight;
	#pragma unroll_loop_start
	for ( int i = 0; i < NUM_POINT_LIGHT_SHADOWS; i ++ ) {
		pointLight = pointLightShadows[ i ];
		shadow *= receiveShadow ? getPointShadow( pointShadowMap[ i ], pointLight.shadowMapSize, pointLight.shadowIntensity, pointLight.shadowBias, pointLight.shadowRadius, vPointShadowCoord[ i ], pointLight.shadowCameraNear, pointLight.shadowCameraFar ) : 1.0;
	}
	#pragma unroll_loop_end
	#endif
	#endif
	return shadow;
}`,gx=`#ifdef USE_SKINNING
	mat4 boneMatX = getBoneMatrix( skinIndex.x );
	mat4 boneMatY = getBoneMatrix( skinIndex.y );
	mat4 boneMatZ = getBoneMatrix( skinIndex.z );
	mat4 boneMatW = getBoneMatrix( skinIndex.w );
#endif`,bx=`#ifdef USE_SKINNING
	uniform mat4 bindMatrix;
	uniform mat4 bindMatrixInverse;
	uniform highp sampler2D boneTexture;
	mat4 getBoneMatrix( const in float i ) {
		int size = textureSize( boneTexture, 0 ).x;
		int j = int( i ) * 4;
		int x = j % size;
		int y = j / size;
		vec4 v1 = texelFetch( boneTexture, ivec2( x, y ), 0 );
		vec4 v2 = texelFetch( boneTexture, ivec2( x + 1, y ), 0 );
		vec4 v3 = texelFetch( boneTexture, ivec2( x + 2, y ), 0 );
		vec4 v4 = texelFetch( boneTexture, ivec2( x + 3, y ), 0 );
		return mat4( v1, v2, v3, v4 );
	}
#endif`,_x=`#ifdef USE_SKINNING
	vec4 skinVertex = bindMatrix * vec4( transformed, 1.0 );
	vec4 skinned = vec4( 0.0 );
	skinned += boneMatX * skinVertex * skinWeight.x;
	skinned += boneMatY * skinVertex * skinWeight.y;
	skinned += boneMatZ * skinVertex * skinWeight.z;
	skinned += boneMatW * skinVertex * skinWeight.w;
	transformed = ( bindMatrixInverse * skinned ).xyz;
#endif`,vx=`#ifdef USE_SKINNING
	mat4 skinMatrix = mat4( 0.0 );
	skinMatrix += skinWeight.x * boneMatX;
	skinMatrix += skinWeight.y * boneMatY;
	skinMatrix += skinWeight.z * boneMatZ;
	skinMatrix += skinWeight.w * boneMatW;
	skinMatrix = bindMatrixInverse * skinMatrix * bindMatrix;
	objectNormal = vec4( skinMatrix * vec4( objectNormal, 0.0 ) ).xyz;
	#ifdef USE_TANGENT
		objectTangent = vec4( skinMatrix * vec4( objectTangent, 0.0 ) ).xyz;
	#endif
#endif`,xx=`float specularStrength;
#ifdef USE_SPECULARMAP
	vec4 texelSpecular = texture2D( specularMap, vSpecularMapUv );
	specularStrength = texelSpecular.r;
#else
	specularStrength = 1.0;
#endif`,Sx=`#ifdef USE_SPECULARMAP
	uniform sampler2D specularMap;
#endif`,Mx=`#if defined( TONE_MAPPING )
	gl_FragColor.rgb = toneMapping( gl_FragColor.rgb );
#endif`,yx=`#ifndef saturate
#define saturate( a ) clamp( a, 0.0, 1.0 )
#endif
uniform float toneMappingExposure;
vec3 LinearToneMapping( vec3 color ) {
	return saturate( toneMappingExposure * color );
}
vec3 ReinhardToneMapping( vec3 color ) {
	color *= toneMappingExposure;
	return saturate( color / ( vec3( 1.0 ) + color ) );
}
vec3 CineonToneMapping( vec3 color ) {
	color *= toneMappingExposure;
	color = max( vec3( 0.0 ), color - 0.004 );
	return pow( ( color * ( 6.2 * color + 0.5 ) ) / ( color * ( 6.2 * color + 1.7 ) + 0.06 ), vec3( 2.2 ) );
}
vec3 RRTAndODTFit( vec3 v ) {
	vec3 a = v * ( v + 0.0245786 ) - 0.000090537;
	vec3 b = v * ( 0.983729 * v + 0.4329510 ) + 0.238081;
	return a / b;
}
vec3 ACESFilmicToneMapping( vec3 color ) {
	const mat3 ACESInputMat = mat3(
		vec3( 0.59719, 0.07600, 0.02840 ),		vec3( 0.35458, 0.90834, 0.13383 ),
		vec3( 0.04823, 0.01566, 0.83777 )
	);
	const mat3 ACESOutputMat = mat3(
		vec3(  1.60475, -0.10208, -0.00327 ),		vec3( -0.53108,  1.10813, -0.07276 ),
		vec3( -0.07367, -0.00605,  1.07602 )
	);
	color *= toneMappingExposure / 0.6;
	color = ACESInputMat * color;
	color = RRTAndODTFit( color );
	color = ACESOutputMat * color;
	return saturate( color );
}
const mat3 LINEAR_REC2020_TO_LINEAR_SRGB = mat3(
	vec3( 1.6605, - 0.1246, - 0.0182 ),
	vec3( - 0.5876, 1.1329, - 0.1006 ),
	vec3( - 0.0728, - 0.0083, 1.1187 )
);
const mat3 LINEAR_SRGB_TO_LINEAR_REC2020 = mat3(
	vec3( 0.6274, 0.0691, 0.0164 ),
	vec3( 0.3293, 0.9195, 0.0880 ),
	vec3( 0.0433, 0.0113, 0.8956 )
);
vec3 agxDefaultContrastApprox( vec3 x ) {
	vec3 x2 = x * x;
	vec3 x4 = x2 * x2;
	return + 15.5 * x4 * x2
		- 40.14 * x4 * x
		+ 31.96 * x4
		- 6.868 * x2 * x
		+ 0.4298 * x2
		+ 0.1191 * x
		- 0.00232;
}
vec3 AgXToneMapping( vec3 color ) {
	const mat3 AgXInsetMatrix = mat3(
		vec3( 0.856627153315983, 0.137318972929847, 0.11189821299995 ),
		vec3( 0.0951212405381588, 0.761241990602591, 0.0767994186031903 ),
		vec3( 0.0482516061458583, 0.101439036467562, 0.811302368396859 )
	);
	const mat3 AgXOutsetMatrix = mat3(
		vec3( 1.1271005818144368, - 0.1413297634984383, - 0.14132976349843826 ),
		vec3( - 0.11060664309660323, 1.157823702216272, - 0.11060664309660294 ),
		vec3( - 0.016493938717834573, - 0.016493938717834257, 1.2519364065950405 )
	);
	const float AgxMinEv = - 12.47393;	const float AgxMaxEv = 4.026069;
	color *= toneMappingExposure;
	color = LINEAR_SRGB_TO_LINEAR_REC2020 * color;
	color = AgXInsetMatrix * color;
	color = max( color, 1e-10 );	color = log2( color );
	color = ( color - AgxMinEv ) / ( AgxMaxEv - AgxMinEv );
	color = clamp( color, 0.0, 1.0 );
	color = agxDefaultContrastApprox( color );
	color = AgXOutsetMatrix * color;
	color = pow( max( vec3( 0.0 ), color ), vec3( 2.2 ) );
	color = LINEAR_REC2020_TO_LINEAR_SRGB * color;
	color = clamp( color, 0.0, 1.0 );
	return color;
}
vec3 NeutralToneMapping( vec3 color ) {
	const float StartCompression = 0.8 - 0.04;
	const float Desaturation = 0.15;
	color *= toneMappingExposure;
	float x = min( color.r, min( color.g, color.b ) );
	float offset = x < 0.08 ? x - 6.25 * x * x : 0.04;
	color -= offset;
	float peak = max( color.r, max( color.g, color.b ) );
	if ( peak < StartCompression ) return color;
	float d = 1. - StartCompression;
	float newPeak = 1. - d * d / ( peak + d - StartCompression );
	color *= newPeak / peak;
	float g = 1. - 1. / ( Desaturation * ( peak - newPeak ) + 1. );
	return mix( color, vec3( newPeak ), g );
}
vec3 CustomToneMapping( vec3 color ) { return color; }`,wx=`#ifdef USE_TRANSMISSION
	material.transmission = transmission;
	material.transmissionAlpha = 1.0;
	material.thickness = thickness;
	material.attenuationDistance = attenuationDistance;
	material.attenuationColor = attenuationColor;
	#ifdef USE_TRANSMISSIONMAP
		material.transmission *= texture2D( transmissionMap, vTransmissionMapUv ).r;
	#endif
	#ifdef USE_THICKNESSMAP
		material.thickness *= texture2D( thicknessMap, vThicknessMapUv ).g;
	#endif
	vec3 pos = vWorldPosition;
	vec3 v = normalize( cameraPosition - pos );
	vec3 n = transformNormalByInverseViewMatrix( normal, viewMatrix );
	vec4 transmitted = getIBLVolumeRefraction(
		n, v, material.roughness, material.diffuseContribution, material.specularColorBlended, material.specularF90,
		pos, modelMatrix, viewMatrix, projectionMatrix, material.dispersion, material.ior, material.thickness,
		material.attenuationColor, material.attenuationDistance );
	material.transmissionAlpha = mix( material.transmissionAlpha, transmitted.a, material.transmission );
	totalDiffuse = mix( totalDiffuse, transmitted.rgb, material.transmission );
#endif`,Tx=`#ifdef USE_TRANSMISSION
	uniform float transmission;
	uniform float thickness;
	uniform float attenuationDistance;
	uniform vec3 attenuationColor;
	#ifdef USE_TRANSMISSIONMAP
		uniform sampler2D transmissionMap;
	#endif
	#ifdef USE_THICKNESSMAP
		uniform sampler2D thicknessMap;
	#endif
	uniform vec2 transmissionSamplerSize;
	uniform sampler2D transmissionSamplerMap;
	uniform mat4 modelMatrix;
	uniform mat4 projectionMatrix;
	varying vec3 vWorldPosition;
	float w0( float a ) {
		return ( 1.0 / 6.0 ) * ( a * ( a * ( - a + 3.0 ) - 3.0 ) + 1.0 );
	}
	float w1( float a ) {
		return ( 1.0 / 6.0 ) * ( a *  a * ( 3.0 * a - 6.0 ) + 4.0 );
	}
	float w2( float a ){
		return ( 1.0 / 6.0 ) * ( a * ( a * ( - 3.0 * a + 3.0 ) + 3.0 ) + 1.0 );
	}
	float w3( float a ) {
		return ( 1.0 / 6.0 ) * ( a * a * a );
	}
	float g0( float a ) {
		return w0( a ) + w1( a );
	}
	float g1( float a ) {
		return w2( a ) + w3( a );
	}
	float h0( float a ) {
		return - 1.0 + w1( a ) / ( w0( a ) + w1( a ) );
	}
	float h1( float a ) {
		return 1.0 + w3( a ) / ( w2( a ) + w3( a ) );
	}
	vec4 bicubic( sampler2D tex, vec2 uv, vec4 texelSize, float lod ) {
		uv = uv * texelSize.zw + 0.5;
		vec2 iuv = floor( uv );
		vec2 fuv = fract( uv );
		float g0x = g0( fuv.x );
		float g1x = g1( fuv.x );
		float h0x = h0( fuv.x );
		float h1x = h1( fuv.x );
		float h0y = h0( fuv.y );
		float h1y = h1( fuv.y );
		vec2 p0 = ( vec2( iuv.x + h0x, iuv.y + h0y ) - 0.5 ) * texelSize.xy;
		vec2 p1 = ( vec2( iuv.x + h1x, iuv.y + h0y ) - 0.5 ) * texelSize.xy;
		vec2 p2 = ( vec2( iuv.x + h0x, iuv.y + h1y ) - 0.5 ) * texelSize.xy;
		vec2 p3 = ( vec2( iuv.x + h1x, iuv.y + h1y ) - 0.5 ) * texelSize.xy;
		return g0( fuv.y ) * ( g0x * textureLod( tex, p0, lod ) + g1x * textureLod( tex, p1, lod ) ) +
			g1( fuv.y ) * ( g0x * textureLod( tex, p2, lod ) + g1x * textureLod( tex, p3, lod ) );
	}
	vec4 textureBicubic( sampler2D sampler, vec2 uv, float lod ) {
		vec2 fLodSize = vec2( textureSize( sampler, int( lod ) ) );
		vec2 cLodSize = vec2( textureSize( sampler, int( lod + 1.0 ) ) );
		vec2 fLodSizeInv = 1.0 / fLodSize;
		vec2 cLodSizeInv = 1.0 / cLodSize;
		vec4 fSample = bicubic( sampler, uv, vec4( fLodSizeInv, fLodSize ), floor( lod ) );
		vec4 cSample = bicubic( sampler, uv, vec4( cLodSizeInv, cLodSize ), ceil( lod ) );
		return mix( fSample, cSample, fract( lod ) );
	}
	vec3 getVolumeTransmissionRay( const in vec3 n, const in vec3 v, const in float thickness, const in float ior, const in mat4 modelMatrix ) {
		vec3 refractionVector = refract( - v, normalize( n ), 1.0 / ior );
		vec3 modelScale;
		modelScale.x = length( vec3( modelMatrix[ 0 ].xyz ) );
		modelScale.y = length( vec3( modelMatrix[ 1 ].xyz ) );
		modelScale.z = length( vec3( modelMatrix[ 2 ].xyz ) );
		return normalize( refractionVector ) * thickness * modelScale;
	}
	float applyIorToRoughness( const in float roughness, const in float ior ) {
		return roughness * clamp( ior * 2.0 - 2.0, 0.0, 1.0 );
	}
	vec4 getTransmissionSample( const in vec2 fragCoord, const in float roughness, const in float ior ) {
		float lod = log2( transmissionSamplerSize.x ) * applyIorToRoughness( roughness, ior );
		return textureBicubic( transmissionSamplerMap, fragCoord.xy, lod );
	}
	vec3 volumeAttenuation( const in float transmissionDistance, const in vec3 attenuationColor, const in float attenuationDistance ) {
		if ( isinf( attenuationDistance ) ) {
			return vec3( 1.0 );
		} else {
			vec3 attenuationCoefficient = -log( attenuationColor ) / attenuationDistance;
			vec3 transmittance = exp( - attenuationCoefficient * transmissionDistance );			return transmittance;
		}
	}
	vec4 getIBLVolumeRefraction( const in vec3 n, const in vec3 v, const in float roughness, const in vec3 diffuseColor,
		const in vec3 specularColor, const in float specularF90, const in vec3 position, const in mat4 modelMatrix,
		const in mat4 viewMatrix, const in mat4 projMatrix, const in float dispersion, const in float ior, const in float thickness,
		const in vec3 attenuationColor, const in float attenuationDistance ) {
		vec4 transmittedLight;
		vec3 transmittance;
		#ifdef USE_DISPERSION
			float halfSpread = ( ior - 1.0 ) * 0.025 * dispersion;
			vec3 iors = vec3( ior - halfSpread, ior, ior + halfSpread );
			for ( int i = 0; i < 3; i ++ ) {
				vec3 transmissionRay = getVolumeTransmissionRay( n, v, thickness, iors[ i ], modelMatrix );
				vec3 refractedRayExit = position + transmissionRay;
				vec4 ndcPos = projMatrix * viewMatrix * vec4( refractedRayExit, 1.0 );
				vec2 refractionCoords = ndcPos.xy / ndcPos.w;
				refractionCoords += 1.0;
				refractionCoords /= 2.0;
				vec4 transmissionSample = getTransmissionSample( refractionCoords, roughness, iors[ i ] );
				transmittedLight[ i ] = transmissionSample[ i ];
				transmittedLight.a += transmissionSample.a;
				transmittance[ i ] = diffuseColor[ i ] * volumeAttenuation( length( transmissionRay ), attenuationColor, attenuationDistance )[ i ];
			}
			transmittedLight.a /= 3.0;
		#else
			vec3 transmissionRay = getVolumeTransmissionRay( n, v, thickness, ior, modelMatrix );
			vec3 refractedRayExit = position + transmissionRay;
			vec4 ndcPos = projMatrix * viewMatrix * vec4( refractedRayExit, 1.0 );
			vec2 refractionCoords = ndcPos.xy / ndcPos.w;
			refractionCoords += 1.0;
			refractionCoords /= 2.0;
			transmittedLight = getTransmissionSample( refractionCoords, roughness, ior );
			transmittance = diffuseColor * volumeAttenuation( length( transmissionRay ), attenuationColor, attenuationDistance );
		#endif
		vec3 attenuatedColor = transmittance * transmittedLight.rgb;
		vec3 F = EnvironmentBRDF( n, v, specularColor, specularF90, roughness );
		float transmittanceFactor = ( transmittance.r + transmittance.g + transmittance.b ) / 3.0;
		return vec4( ( 1.0 - F ) * attenuatedColor, 1.0 - ( 1.0 - transmittedLight.a ) * transmittanceFactor );
	}
#endif`,Ex=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
	varying vec2 vUv;
#endif
#ifdef USE_MAP
	varying vec2 vMapUv;
#endif
#ifdef USE_ALPHAMAP
	varying vec2 vAlphaMapUv;
#endif
#ifdef USE_LIGHTMAP
	varying vec2 vLightMapUv;
#endif
#ifdef USE_AOMAP
	varying vec2 vAoMapUv;
#endif
#ifdef USE_BUMPMAP
	varying vec2 vBumpMapUv;
#endif
#ifdef USE_NORMALMAP
	varying vec2 vNormalMapUv;
#endif
#ifdef USE_EMISSIVEMAP
	varying vec2 vEmissiveMapUv;
#endif
#ifdef USE_METALNESSMAP
	varying vec2 vMetalnessMapUv;
#endif
#ifdef USE_ROUGHNESSMAP
	varying vec2 vRoughnessMapUv;
#endif
#ifdef USE_DIFFUSE_ROUGHNESSMAP
	varying vec2 vDiffuseRoughnessMapUv;
#endif
#ifdef USE_ANISOTROPYMAP
	varying vec2 vAnisotropyMapUv;
#endif
#ifdef USE_CLEARCOATMAP
	varying vec2 vClearcoatMapUv;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	varying vec2 vClearcoatNormalMapUv;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	varying vec2 vClearcoatRoughnessMapUv;
#endif
#ifdef USE_IRIDESCENCEMAP
	varying vec2 vIridescenceMapUv;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	varying vec2 vIridescenceThicknessMapUv;
#endif
#ifdef USE_SHEEN_COLORMAP
	varying vec2 vSheenColorMapUv;
#endif
#ifdef USE_SHEEN_ROUGHNESSMAP
	varying vec2 vSheenRoughnessMapUv;
#endif
#ifdef USE_SPECULARMAP
	varying vec2 vSpecularMapUv;
#endif
#ifdef USE_SPECULAR_COLORMAP
	varying vec2 vSpecularColorMapUv;
#endif
#ifdef USE_SPECULAR_INTENSITYMAP
	varying vec2 vSpecularIntensityMapUv;
#endif
#ifdef USE_TRANSMISSIONMAP
	uniform mat3 transmissionMapTransform;
	varying vec2 vTransmissionMapUv;
#endif
#ifdef USE_THICKNESSMAP
	uniform mat3 thicknessMapTransform;
	varying vec2 vThicknessMapUv;
#endif`,Ax=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
	varying vec2 vUv;
#endif
#ifdef USE_MAP
	uniform mat3 mapTransform;
	varying vec2 vMapUv;
#endif
#ifdef USE_ALPHAMAP
	uniform mat3 alphaMapTransform;
	varying vec2 vAlphaMapUv;
#endif
#ifdef USE_LIGHTMAP
	uniform mat3 lightMapTransform;
	varying vec2 vLightMapUv;
#endif
#ifdef USE_AOMAP
	uniform mat3 aoMapTransform;
	varying vec2 vAoMapUv;
#endif
#ifdef USE_BUMPMAP
	uniform mat3 bumpMapTransform;
	varying vec2 vBumpMapUv;
#endif
#ifdef USE_NORMALMAP
	uniform mat3 normalMapTransform;
	varying vec2 vNormalMapUv;
#endif
#ifdef USE_DISPLACEMENTMAP
	uniform mat3 displacementMapTransform;
	varying vec2 vDisplacementMapUv;
#endif
#ifdef USE_EMISSIVEMAP
	uniform mat3 emissiveMapTransform;
	varying vec2 vEmissiveMapUv;
#endif
#ifdef USE_METALNESSMAP
	uniform mat3 metalnessMapTransform;
	varying vec2 vMetalnessMapUv;
#endif
#ifdef USE_ROUGHNESSMAP
	uniform mat3 roughnessMapTransform;
	varying vec2 vRoughnessMapUv;
#endif
#ifdef USE_DIFFUSE_ROUGHNESSMAP
	uniform mat3 diffuseRoughnessMapTransform;
	varying vec2 vDiffuseRoughnessMapUv;
#endif
#ifdef USE_ANISOTROPYMAP
	uniform mat3 anisotropyMapTransform;
	varying vec2 vAnisotropyMapUv;
#endif
#ifdef USE_CLEARCOATMAP
	uniform mat3 clearcoatMapTransform;
	varying vec2 vClearcoatMapUv;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	uniform mat3 clearcoatNormalMapTransform;
	varying vec2 vClearcoatNormalMapUv;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	uniform mat3 clearcoatRoughnessMapTransform;
	varying vec2 vClearcoatRoughnessMapUv;
#endif
#ifdef USE_SHEEN_COLORMAP
	uniform mat3 sheenColorMapTransform;
	varying vec2 vSheenColorMapUv;
#endif
#ifdef USE_SHEEN_ROUGHNESSMAP
	uniform mat3 sheenRoughnessMapTransform;
	varying vec2 vSheenRoughnessMapUv;
#endif
#ifdef USE_IRIDESCENCEMAP
	uniform mat3 iridescenceMapTransform;
	varying vec2 vIridescenceMapUv;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	uniform mat3 iridescenceThicknessMapTransform;
	varying vec2 vIridescenceThicknessMapUv;
#endif
#ifdef USE_SPECULARMAP
	uniform mat3 specularMapTransform;
	varying vec2 vSpecularMapUv;
#endif
#ifdef USE_SPECULAR_COLORMAP
	uniform mat3 specularColorMapTransform;
	varying vec2 vSpecularColorMapUv;
#endif
#ifdef USE_SPECULAR_INTENSITYMAP
	uniform mat3 specularIntensityMapTransform;
	varying vec2 vSpecularIntensityMapUv;
#endif
#ifdef USE_TRANSMISSIONMAP
	uniform mat3 transmissionMapTransform;
	varying vec2 vTransmissionMapUv;
#endif
#ifdef USE_THICKNESSMAP
	uniform mat3 thicknessMapTransform;
	varying vec2 vThicknessMapUv;
#endif`,Rx=`#if defined( USE_UV ) || defined( USE_ANISOTROPY )
	vUv = vec3( uv, 1 ).xy;
#endif
#ifdef USE_MAP
	vMapUv = ( mapTransform * vec3( MAP_UV, 1 ) ).xy;
#endif
#ifdef USE_ALPHAMAP
	vAlphaMapUv = ( alphaMapTransform * vec3( ALPHAMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_LIGHTMAP
	vLightMapUv = ( lightMapTransform * vec3( LIGHTMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_AOMAP
	vAoMapUv = ( aoMapTransform * vec3( AOMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_BUMPMAP
	vBumpMapUv = ( bumpMapTransform * vec3( BUMPMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_NORMALMAP
	vNormalMapUv = ( normalMapTransform * vec3( NORMALMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_DISPLACEMENTMAP
	vDisplacementMapUv = ( displacementMapTransform * vec3( DISPLACEMENTMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_EMISSIVEMAP
	vEmissiveMapUv = ( emissiveMapTransform * vec3( EMISSIVEMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_METALNESSMAP
	vMetalnessMapUv = ( metalnessMapTransform * vec3( METALNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_ROUGHNESSMAP
	vRoughnessMapUv = ( roughnessMapTransform * vec3( ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_DIFFUSE_ROUGHNESSMAP
	vDiffuseRoughnessMapUv = ( diffuseRoughnessMapTransform * vec3( DIFFUSE_ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_ANISOTROPYMAP
	vAnisotropyMapUv = ( anisotropyMapTransform * vec3( ANISOTROPYMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_CLEARCOATMAP
	vClearcoatMapUv = ( clearcoatMapTransform * vec3( CLEARCOATMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_CLEARCOAT_NORMALMAP
	vClearcoatNormalMapUv = ( clearcoatNormalMapTransform * vec3( CLEARCOAT_NORMALMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_CLEARCOAT_ROUGHNESSMAP
	vClearcoatRoughnessMapUv = ( clearcoatRoughnessMapTransform * vec3( CLEARCOAT_ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_IRIDESCENCEMAP
	vIridescenceMapUv = ( iridescenceMapTransform * vec3( IRIDESCENCEMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_IRIDESCENCE_THICKNESSMAP
	vIridescenceThicknessMapUv = ( iridescenceThicknessMapTransform * vec3( IRIDESCENCE_THICKNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SHEEN_COLORMAP
	vSheenColorMapUv = ( sheenColorMapTransform * vec3( SHEEN_COLORMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SHEEN_ROUGHNESSMAP
	vSheenRoughnessMapUv = ( sheenRoughnessMapTransform * vec3( SHEEN_ROUGHNESSMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SPECULARMAP
	vSpecularMapUv = ( specularMapTransform * vec3( SPECULARMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SPECULAR_COLORMAP
	vSpecularColorMapUv = ( specularColorMapTransform * vec3( SPECULAR_COLORMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_SPECULAR_INTENSITYMAP
	vSpecularIntensityMapUv = ( specularIntensityMapTransform * vec3( SPECULAR_INTENSITYMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_TRANSMISSIONMAP
	vTransmissionMapUv = ( transmissionMapTransform * vec3( TRANSMISSIONMAP_UV, 1 ) ).xy;
#endif
#ifdef USE_THICKNESSMAP
	vThicknessMapUv = ( thicknessMapTransform * vec3( THICKNESSMAP_UV, 1 ) ).xy;
#endif`,Cx=`#if defined( USE_ENVMAP ) || defined( DISTANCE ) || defined ( USE_SHADOWMAP ) || defined ( USE_TRANSMISSION ) || NUM_SPOT_LIGHT_COORDS > 0
	vec4 worldPosition = vec4( transformed, 1.0 );
	#ifdef USE_BATCHING
		worldPosition = batchingMatrix * worldPosition;
	#endif
	#ifdef USE_INSTANCING
		worldPosition = instanceMatrix * worldPosition;
	#endif
	worldPosition = modelMatrix * worldPosition;
#endif`;const Px=`varying vec2 vUv;
uniform mat3 uvTransform;
void main() {
	vUv = ( uvTransform * vec3( uv, 1 ) ).xy;
	gl_Position = vec4( position.xy, 1.0, 1.0 );
}`,Dx=`uniform sampler2D t2D;
uniform float backgroundIntensity;
varying vec2 vUv;
void main() {
	vec4 texColor = texture2D( t2D, vUv );
	#ifdef DECODE_VIDEO_TEXTURE
		texColor = vec4( mix( pow( texColor.rgb * 0.9478672986 + vec3( 0.0521327014 ), vec3( 2.4 ) ), texColor.rgb * 0.0773993808, vec3( lessThanEqual( texColor.rgb, vec3( 0.04045 ) ) ) ), texColor.w );
	#endif
	texColor.rgb *= backgroundIntensity;
	gl_FragColor = texColor;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,Lx=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`,Ix=`uniform float backgroundBlurriness;
uniform float backgroundIntensity;
uniform mat3 backgroundRotation;
varying vec3 vWorldDirection;
#include <envmap_common_pars_fragment>
void main() {
	#ifdef ENVMAP_TYPE_PMREM
		vec4 texColor = textureLod( envMap, backgroundRotation * vWorldDirection, roughnessToMip( backgroundBlurriness ) );
	#else
		vec4 texColor = textureCube( envMap, backgroundRotation * vWorldDirection );
	#endif
	texColor.rgb *= backgroundIntensity;
	gl_FragColor = texColor;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,Nx=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
	gl_Position.z = gl_Position.w;
}`,Fx=`uniform samplerCube tCube;
uniform float tFlip;
uniform float opacity;
varying vec3 vWorldDirection;
void main() {
	vec4 texColor = textureCube( tCube, vec3( tFlip * vWorldDirection.x, vWorldDirection.yz ) );
	gl_FragColor = texColor;
	gl_FragColor.a *= opacity;
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,Ux=`#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
varying vec2 vHighPrecisionZW;
void main() {
	#include <uv_vertex>
	#include <batching_vertex>
	#include <skinbase_vertex>
	#include <morphinstance_vertex>
	#ifdef USE_DISPLACEMENTMAP
		#include <beginnormal_vertex>
		#include <morphnormal_vertex>
		#include <skinnormal_vertex>
	#endif
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vHighPrecisionZW = gl_Position.zw;
}`,Ox=`#if DEPTH_PACKING == 3200
	uniform float opacity;
#endif
#include <common>
#include <packing>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
varying vec2 vHighPrecisionZW;
void main() {
	vec4 diffuseColor = vec4( 1.0 );
	#include <clipping_planes_fragment>
	#if DEPTH_PACKING == 3200
		diffuseColor.a = opacity;
	#endif
	#include <map_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <logdepthbuf_fragment>
	#ifdef USE_REVERSED_DEPTH_BUFFER
		float fragCoordZ = vHighPrecisionZW[ 0 ] / vHighPrecisionZW[ 1 ];
	#else
		float fragCoordZ = 0.5 * vHighPrecisionZW[ 0 ] / vHighPrecisionZW[ 1 ] + 0.5;
	#endif
	#if DEPTH_PACKING == 3200
		gl_FragColor = vec4( vec3( 1.0 - fragCoordZ ), opacity );
	#elif DEPTH_PACKING == 3201
		gl_FragColor = packDepthToRGBA( fragCoordZ );
	#elif DEPTH_PACKING == 3202
		gl_FragColor = vec4( packDepthToRGB( fragCoordZ ), 1.0 );
	#elif DEPTH_PACKING == 3203
		gl_FragColor = vec4( packDepthToRG( fragCoordZ ), 0.0, 1.0 );
	#endif
}`,kx=`#define DISTANCE
varying vec3 vWorldPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <batching_vertex>
	#include <skinbase_vertex>
	#include <morphinstance_vertex>
	#ifdef USE_DISPLACEMENTMAP
		#include <beginnormal_vertex>
		#include <morphnormal_vertex>
		#include <skinnormal_vertex>
	#endif
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <worldpos_vertex>
	#include <clipping_planes_vertex>
	vWorldPosition = worldPosition.xyz;
}`,Bx=`#define DISTANCE
uniform vec3 referencePosition;
uniform float nearDistance;
uniform float farDistance;
varying vec3 vWorldPosition;
#include <common>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( 1.0 );
	#include <clipping_planes_fragment>
	#include <map_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	float dist = length( vWorldPosition - referencePosition );
	dist = ( dist - nearDistance ) / ( farDistance - nearDistance );
	dist = saturate( dist );
	gl_FragColor = vec4( dist, 0.0, 0.0, 1.0 );
}`,zx=`varying vec3 vWorldDirection;
#include <common>
void main() {
	vWorldDirection = transformDirection( position, modelMatrix );
	#include <begin_vertex>
	#include <project_vertex>
}`,Gx=`uniform sampler2D tEquirect;
varying vec3 vWorldDirection;
#include <common>
void main() {
	vec3 direction = normalize( vWorldDirection );
	vec2 sampleUV = equirectUv( direction );
	gl_FragColor = texture2D( tEquirect, sampleUV );
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
}`,Hx=`uniform float scale;
attribute float lineDistance;
varying float vLineDistance;
#include <common>
#include <uv_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	vLineDistance = scale * lineDistance;
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <fog_vertex>
}`,Vx=`uniform vec3 diffuse;
uniform float opacity;
uniform float dashSize;
uniform float totalSize;
varying float vLineDistance;
#include <common>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <fog_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	if ( mod( vLineDistance, totalSize ) > dashSize ) {
		discard;
	}
	vec3 outgoingLight = vec3( 0.0 );
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	outgoingLight = diffuseColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
}`,Wx=`#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <envmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#if defined ( USE_ENVMAP ) || defined ( USE_SKINNING )
		#include <beginnormal_vertex>
		#include <morphnormal_vertex>
		#include <skinbase_vertex>
		#include <skinnormal_vertex>
		#include <defaultnormal_vertex>
	#endif
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <worldpos_vertex>
	#include <envmap_vertex>
	#include <fog_vertex>
}`,qx=`uniform vec3 diffuse;
uniform float opacity;
#ifndef FLAT_SHADED
	varying vec3 vNormal;
#endif
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_pars_fragment>
#include <fog_pars_fragment>
#include <specularmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <specularmap_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	#ifdef USE_LIGHTMAP
		vec4 lightMapTexel = texture2D( lightMap, vLightMapUv );
		reflectedLight.indirectDiffuse += lightMapTexel.rgb * lightMapIntensity * RECIPROCAL_PI;
	#else
		reflectedLight.indirectDiffuse += vec3( 1.0 );
	#endif
	#include <aomap_fragment>
	reflectedLight.indirectDiffuse *= diffuseColor.rgb;
	vec3 outgoingLight = reflectedLight.indirectDiffuse;
	#include <envmap_fragment>
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`,Xx=`#define LAMBERT
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <envmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <envmap_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`,jx=`#define LAMBERT
uniform vec3 diffuse;
uniform vec3 emissive;
uniform float opacity;
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_pars_fragment>
#include <envmap_physical_pars_fragment>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_lambert_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <specularmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <specularmap_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_lambert_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 outgoingLight = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse + totalEmissiveRadiance;
	#include <envmap_fragment>
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`,Kx=`#define MATCAP
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <color_pars_vertex>
#include <displacementmap_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <fog_vertex>
	vViewPosition = - mvPosition.xyz;
}`,Yx=`#define MATCAP
uniform vec3 diffuse;
uniform float opacity;
uniform sampler2D matcap;
varying vec3 vViewPosition;
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <fog_pars_fragment>
#include <normal_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	vec3 viewDir = normalize( vViewPosition );
	vec3 x = normalize( vec3( viewDir.z, 0.0, - viewDir.x ) );
	vec3 y = cross( viewDir, x );
	vec2 uv = vec2( dot( x, normal ), dot( y, normal ) ) * 0.495 + 0.5;
	#ifdef USE_MATCAP
		vec4 matcapColor = texture2D( matcap, uv );
	#else
		vec4 matcapColor = vec4( vec3( mix( 0.2, 0.8, uv.y ) ), 1.0 );
	#endif
	vec3 outgoingLight = diffuseColor.rgb * matcapColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`,Jx=`#define NORMAL
#if defined( FLAT_SHADED ) || defined( USE_BUMPMAP ) || defined( USE_NORMALMAP_TANGENTSPACE )
	varying vec3 vViewPosition;
#endif
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphinstance_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
#if defined( FLAT_SHADED ) || defined( USE_BUMPMAP ) || defined( USE_NORMALMAP_TANGENTSPACE )
	vViewPosition = - mvPosition.xyz;
#endif
}`,$x=`#define NORMAL
uniform float opacity;
#if defined( FLAT_SHADED ) || defined( USE_BUMPMAP ) || defined( USE_NORMALMAP_TANGENTSPACE )
	varying vec3 vViewPosition;
#endif
#include <uv_pars_fragment>
#include <normal_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( 0.0, 0.0, 0.0, opacity );
	#include <clipping_planes_fragment>
	#include <logdepthbuf_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	gl_FragColor = vec4( normalize( normal ) * 0.5 + 0.5, diffuseColor.a );
	#ifdef OPAQUE
		gl_FragColor.a = 1.0;
	#endif
}`,Zx=`#define PHONG
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <envmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphinstance_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <envmap_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`,Qx=`#define PHONG
uniform vec3 diffuse;
uniform vec3 emissive;
uniform vec3 specular;
uniform float shininess;
uniform float opacity;
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_pars_fragment>
#include <envmap_physical_pars_fragment>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_phong_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <specularmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <specularmap_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_phong_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 outgoingLight = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse + reflectedLight.directSpecular + reflectedLight.indirectSpecular + totalEmissiveRadiance;
	#include <envmap_fragment>
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`,eS=`#define STANDARD
varying vec3 vViewPosition;
#ifdef USE_TRANSMISSION
	varying vec3 vWorldPosition;
#endif
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
#ifdef USE_TRANSMISSION
	vWorldPosition = worldPosition.xyz;
#endif
}`,tS=`#define STANDARD
#ifdef PHYSICAL
	#define IOR
	#define USE_SPECULAR
#endif
uniform vec3 diffuse;
uniform vec3 emissive;
uniform float roughness;
uniform float metalness;
uniform float opacity;
#ifdef IOR
	uniform float ior;
#endif
#ifdef USE_SPECULAR
	uniform float specularIntensity;
	uniform vec3 specularColor;
	#ifdef USE_SPECULAR_COLORMAP
		uniform sampler2D specularColorMap;
	#endif
	#ifdef USE_SPECULAR_INTENSITYMAP
		uniform sampler2D specularIntensityMap;
	#endif
#endif
#ifdef USE_CLEARCOAT
	uniform float clearcoat;
	uniform float clearcoatRoughness;
#endif
#ifdef USE_DIFFUSE_ROUGHNESS
	uniform float diffuseRoughness;
	#ifdef USE_DIFFUSE_ROUGHNESSMAP
		uniform sampler2D diffuseRoughnessMap;
	#endif
#endif
#ifdef USE_DISPERSION
	uniform float dispersion;
#endif
#ifdef USE_RETROREFLECTION
	uniform float retroreflectivity;
#endif
#ifdef USE_IRIDESCENCE
	uniform float iridescence;
	uniform float iridescenceIOR;
	uniform float iridescenceThicknessMinimum;
	uniform float iridescenceThicknessMaximum;
#endif
#ifdef USE_SHEEN
	uniform vec3 sheenColor;
	uniform float sheenRoughness;
	#ifdef USE_SHEEN_COLORMAP
		uniform sampler2D sheenColorMap;
	#endif
	#ifdef USE_SHEEN_ROUGHNESSMAP
		uniform sampler2D sheenRoughnessMap;
	#endif
#endif
#ifdef USE_ANISOTROPY
	uniform vec2 anisotropyVector;
	#ifdef USE_ANISOTROPYMAP
		uniform sampler2D anisotropyMap;
	#endif
#endif
varying vec3 vViewPosition;
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <iridescence_fragment>
#include <envmap_common_pars_fragment>
#include <envmap_physical_pars_fragment>
#include <fog_pars_fragment>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_physical_pars_fragment>
#include <transmission_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <clearcoat_pars_fragment>
#include <iridescence_pars_fragment>
#include <roughnessmap_pars_fragment>
#include <metalnessmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <roughnessmap_fragment>
	#include <metalnessmap_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <clearcoat_normal_fragment_begin>
	#include <clearcoat_normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_physical_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 totalDiffuse = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse;
	vec3 totalSpecular = reflectedLight.directSpecular + reflectedLight.indirectSpecular;
	#include <transmission_fragment>
	vec3 outgoingLight = totalDiffuse + totalSpecular + totalEmissiveRadiance;
	#ifdef USE_SHEEN
 
		outgoingLight = outgoingLight + sheenSpecularDirect + sheenSpecularIndirect;
 
 	#endif
	#ifdef USE_CLEARCOAT
		float dotNVcc = saturate( dot( geometryClearcoatNormal, geometryViewDir ) );
		vec3 Fcc = F_Schlick( material.clearcoatF0, material.clearcoatF90, dotNVcc );
		outgoingLight = outgoingLight * ( 1.0 - material.clearcoat * Fcc ) + ( clearcoatSpecularDirect + clearcoatSpecularIndirect ) * material.clearcoat;
	#endif
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`,nS=`#define TOON
varying vec3 vViewPosition;
#include <common>
#include <batching_pars_vertex>
#include <uv_pars_vertex>
#include <displacementmap_pars_vertex>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <normal_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <shadowmap_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <normal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <displacementmap_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	vViewPosition = - mvPosition.xyz;
	#include <worldpos_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`,iS=`#define TOON
uniform vec3 diffuse;
uniform vec3 emissive;
uniform float opacity;
#include <common>
#include <dithering_pars_fragment>
#include <color_pars_fragment>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <aomap_pars_fragment>
#include <lightmap_pars_fragment>
#include <emissivemap_pars_fragment>
#include <gradientmap_pars_fragment>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <normal_pars_fragment>
#include <lights_toon_pars_fragment>
#include <shadowmap_pars_fragment>
#include <bumpmap_pars_fragment>
#include <normalmap_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	ReflectedLight reflectedLight = ReflectedLight( vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ), vec3( 0.0 ) );
	vec3 totalEmissiveRadiance = emissive;
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <color_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	#include <normal_fragment_begin>
	#include <normal_fragment_maps>
	#include <emissivemap_fragment>
	#include <lights_toon_fragment>
	#include <lights_fragment_begin>
	#include <lights_fragment_maps>
	#include <lights_fragment_end>
	#include <aomap_fragment>
	vec3 outgoingLight = reflectedLight.directDiffuse + reflectedLight.indirectDiffuse + totalEmissiveRadiance;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
	#include <dithering_fragment>
}`,sS=`uniform float size;
uniform float scale;
#include <common>
#include <color_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
#ifdef USE_POINTS_UV
	varying vec2 vUv;
	uniform mat3 uvTransform;
#endif
void main() {
	#ifdef USE_POINTS_UV
		vUv = ( uvTransform * vec3( uv, 1 ) ).xy;
	#endif
	#include <color_vertex>
	#include <morphinstance_vertex>
	#include <morphcolor_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <project_vertex>
	gl_PointSize = size;
	#ifdef USE_SIZEATTENUATION
		bool isPerspective = isPerspectiveMatrix( projectionMatrix );
		if ( isPerspective ) gl_PointSize *= ( scale / - mvPosition.z );
	#endif
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <worldpos_vertex>
	#include <fog_vertex>
}`,aS=`uniform vec3 diffuse;
uniform float opacity;
#include <common>
#include <color_pars_fragment>
#include <map_particle_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <fog_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	vec3 outgoingLight = vec3( 0.0 );
	#include <logdepthbuf_fragment>
	#include <map_particle_fragment>
	#include <color_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	outgoingLight = diffuseColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
}`,rS=`#include <common>
#include <batching_pars_vertex>
#include <fog_pars_vertex>
#include <morphtarget_pars_vertex>
#include <skinning_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <shadowmap_pars_vertex>
void main() {
	#include <batching_vertex>
	#include <beginnormal_vertex>
	#include <morphinstance_vertex>
	#include <morphnormal_vertex>
	#include <skinbase_vertex>
	#include <skinnormal_vertex>
	#include <defaultnormal_vertex>
	#include <begin_vertex>
	#include <morphtarget_vertex>
	#include <skinning_vertex>
	#include <project_vertex>
	#include <logdepthbuf_vertex>
	#include <worldpos_vertex>
	#include <shadowmap_vertex>
	#include <fog_vertex>
}`,oS=`uniform vec3 color;
uniform float opacity;
#include <common>
#include <fog_pars_fragment>
#include <bsdfs>
#include <lights_pars_begin>
#include <logdepthbuf_pars_fragment>
#include <shadowmap_pars_fragment>
#include <shadowmask_pars_fragment>
void main() {
	#include <logdepthbuf_fragment>
	gl_FragColor = vec4( color, opacity * ( 1.0 - getShadowMask() ) );
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
	#include <premultiplied_alpha_fragment>
}`,lS=`uniform float rotation;
uniform vec2 center;
#include <common>
#include <uv_pars_vertex>
#include <fog_pars_vertex>
#include <logdepthbuf_pars_vertex>
#include <clipping_planes_pars_vertex>
void main() {
	#include <uv_vertex>
	vec4 mvPosition = modelViewMatrix[ 3 ];
	vec2 scale = vec2( length( modelMatrix[ 0 ].xyz ), length( modelMatrix[ 1 ].xyz ) );
	#ifndef USE_SIZEATTENUATION
		bool isPerspective = isPerspectiveMatrix( projectionMatrix );
		if ( isPerspective ) scale *= - mvPosition.z;
	#endif
	vec2 alignedPosition = ( position.xy - ( center - vec2( 0.5 ) ) ) * scale;
	vec2 rotatedPosition;
	rotatedPosition.x = cos( rotation ) * alignedPosition.x - sin( rotation ) * alignedPosition.y;
	rotatedPosition.y = sin( rotation ) * alignedPosition.x + cos( rotation ) * alignedPosition.y;
	mvPosition.xy += rotatedPosition;
	gl_Position = projectionMatrix * mvPosition;
	#include <logdepthbuf_vertex>
	#include <clipping_planes_vertex>
	#include <fog_vertex>
}`,cS=`uniform vec3 diffuse;
uniform float opacity;
#include <common>
#include <uv_pars_fragment>
#include <map_pars_fragment>
#include <alphamap_pars_fragment>
#include <alphatest_pars_fragment>
#include <alphahash_pars_fragment>
#include <fog_pars_fragment>
#include <logdepthbuf_pars_fragment>
#include <clipping_planes_pars_fragment>
void main() {
	vec4 diffuseColor = vec4( diffuse, opacity );
	#include <clipping_planes_fragment>
	vec3 outgoingLight = vec3( 0.0 );
	#include <logdepthbuf_fragment>
	#include <map_fragment>
	#include <alphamap_fragment>
	#include <alphatest_fragment>
	#include <alphahash_fragment>
	outgoingLight = diffuseColor.rgb;
	#include <opaque_fragment>
	#include <tonemapping_fragment>
	#include <colorspace_fragment>
	#include <fog_fragment>
}`,tt={alphahash_fragment:D_,alphahash_pars_fragment:L_,alphamap_fragment:I_,alphamap_pars_fragment:N_,alphatest_fragment:F_,alphatest_pars_fragment:U_,aomap_fragment:O_,aomap_pars_fragment:k_,batching_pars_vertex:B_,batching_vertex:z_,begin_vertex:G_,beginnormal_vertex:H_,bsdfs:V_,iridescence_fragment:W_,bumpmap_pars_fragment:q_,clipping_planes_fragment:X_,clipping_planes_pars_fragment:j_,clipping_planes_pars_vertex:K_,clipping_planes_vertex:Y_,color_fragment:J_,color_pars_fragment:$_,color_pars_vertex:Z_,color_vertex:Q_,common:ev,defaultnormal_vertex:tv,displacementmap_pars_vertex:nv,displacementmap_vertex:iv,emissivemap_fragment:sv,emissivemap_pars_fragment:av,colorspace_fragment:rv,colorspace_pars_fragment:ov,envmap_fragment:lv,envmap_common_pars_fragment:cv,envmap_pars_fragment:hv,envmap_pars_vertex:dv,envmap_physical_pars_fragment:Mv,envmap_vertex:uv,fog_vertex:fv,fog_pars_vertex:pv,fog_fragment:mv,fog_pars_fragment:gv,gradientmap_pars_fragment:bv,lightmap_pars_fragment:_v,lights_lambert_fragment:vv,lights_lambert_pars_fragment:xv,lights_pars_begin:Sv,lights_toon_fragment:yv,lights_toon_pars_fragment:wv,lights_phong_fragment:Tv,lights_phong_pars_fragment:Ev,lights_physical_fragment:Av,lights_physical_pars_fragment:Rv,lights_fragment_begin:Cv,lights_fragment_maps:Pv,lights_fragment_end:Dv,lightprobes_pars_fragment:Lv,logdepthbuf_fragment:Iv,logdepthbuf_pars_fragment:Nv,logdepthbuf_pars_vertex:Fv,logdepthbuf_vertex:Uv,map_fragment:Ov,map_pars_fragment:kv,map_particle_fragment:Bv,map_particle_pars_fragment:zv,metalnessmap_fragment:Gv,metalnessmap_pars_fragment:Hv,morphinstance_vertex:Vv,morphcolor_vertex:Wv,morphnormal_vertex:qv,morphtarget_pars_vertex:Xv,morphtarget_vertex:jv,normal_fragment_begin:Kv,normal_fragment_maps:Yv,normal_pars_fragment:Jv,normal_pars_vertex:$v,normal_vertex:Zv,normalmap_pars_fragment:Qv,clearcoat_normal_fragment_begin:ex,clearcoat_normal_fragment_maps:tx,clearcoat_pars_fragment:nx,iridescence_pars_fragment:ix,opaque_fragment:sx,packing:ax,premultiplied_alpha_fragment:rx,project_vertex:ox,dithering_fragment:lx,dithering_pars_fragment:cx,roughnessmap_fragment:hx,roughnessmap_pars_fragment:dx,shadowmap_pars_fragment:ux,shadowmap_pars_vertex:fx,shadowmap_vertex:px,shadowmask_pars_fragment:mx,skinbase_vertex:gx,skinning_pars_vertex:bx,skinning_vertex:_x,skinnormal_vertex:vx,specularmap_fragment:xx,specularmap_pars_fragment:Sx,tonemapping_fragment:Mx,tonemapping_pars_fragment:yx,transmission_fragment:wx,transmission_pars_fragment:Tx,uv_pars_fragment:Ex,uv_pars_vertex:Ax,uv_vertex:Rx,worldpos_vertex:Cx,background_vert:Px,background_frag:Dx,backgroundCube_vert:Lx,backgroundCube_frag:Ix,cube_vert:Nx,cube_frag:Fx,depth_vert:Ux,depth_frag:Ox,distance_vert:kx,distance_frag:Bx,equirect_vert:zx,equirect_frag:Gx,linedashed_vert:Hx,linedashed_frag:Vx,meshbasic_vert:Wx,meshbasic_frag:qx,meshlambert_vert:Xx,meshlambert_frag:jx,meshmatcap_vert:Kx,meshmatcap_frag:Yx,meshnormal_vert:Jx,meshnormal_frag:$x,meshphong_vert:Zx,meshphong_frag:Qx,meshphysical_vert:eS,meshphysical_frag:tS,meshtoon_vert:nS,meshtoon_frag:iS,points_vert:sS,points_frag:aS,shadow_vert:rS,shadow_frag:oS,sprite_vert:lS,sprite_frag:cS},ve={common:{diffuse:{value:new He(16777215)},opacity:{value:1},map:{value:null},mapTransform:{value:new $e},alphaMap:{value:null},alphaMapTransform:{value:new $e},alphaTest:{value:0}},specularmap:{specularMap:{value:null},specularMapTransform:{value:new $e}},envmap:{envMap:{value:null},envMapRotation:{value:new $e},reflectivity:{value:1},ior:{value:1.5},refractionRatio:{value:.98},dfgLUT:{value:null}},aomap:{aoMap:{value:null},aoMapIntensity:{value:1},aoMapTransform:{value:new $e}},lightmap:{lightMap:{value:null},lightMapIntensity:{value:1},lightMapTransform:{value:new $e}},bumpmap:{bumpMap:{value:null},bumpMapTransform:{value:new $e},bumpScale:{value:1}},normalmap:{normalMap:{value:null},normalMapTransform:{value:new $e},normalScale:{value:new ye(1,1)}},displacementmap:{displacementMap:{value:null},displacementMapTransform:{value:new $e},displacementScale:{value:1},displacementBias:{value:0}},emissivemap:{emissiveMap:{value:null},emissiveMapTransform:{value:new $e}},metalnessmap:{metalnessMap:{value:null},metalnessMapTransform:{value:new $e}},roughnessmap:{roughnessMap:{value:null},roughnessMapTransform:{value:new $e}},gradientmap:{gradientMap:{value:null}},fog:{fogDensity:{value:25e-5},fogNear:{value:1},fogFar:{value:2e3},fogColor:{value:new He(16777215)}},lights:{ambientLightColor:{value:[]},lightProbe:{value:[]},sunLights:{value:[],properties:{direction:{},color:{}}},sunLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},sunShadowMatrix:{value:[]},sunShadowCascade:{value:[]},directionalLights:{value:[],properties:{direction:{},color:{}}},directionalLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},directionalShadowMatrix:{value:[]},spotLights:{value:[],properties:{color:{},position:{},direction:{},distance:{},coneCos:{},penumbraCos:{},decay:{}}},spotLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{}}},spotLightMap:{value:[]},spotLightMatrix:{value:[]},pointLights:{value:[],properties:{color:{},position:{},decay:{},distance:{}}},pointLightShadows:{value:[],properties:{shadowIntensity:1,shadowBias:{},shadowNormalBias:{},shadowRadius:{},shadowMapSize:{},shadowCameraNear:{},shadowCameraFar:{}}},pointShadowMatrix:{value:[]},hemisphereLights:{value:[],properties:{direction:{},skyColor:{},groundColor:{}}},rectAreaLights:{value:[],properties:{color:{},position:{},width:{},height:{}}},ltc_1:{value:null},ltc_2:{value:null},probesSH:{value:[]},probesMin:{value:[]},probesMax:{value:[]},probesResolution:{value:[]}},points:{diffuse:{value:new He(16777215)},opacity:{value:1},size:{value:1},scale:{value:1},map:{value:null},alphaMap:{value:null},alphaMapTransform:{value:new $e},alphaTest:{value:0},uvTransform:{value:new $e}},sprite:{diffuse:{value:new He(16777215)},opacity:{value:1},center:{value:new ye(.5,.5)},rotation:{value:0},map:{value:null},mapTransform:{value:new $e},alphaMap:{value:null},alphaMapTransform:{value:new $e},alphaTest:{value:0}}},hi={basic:{uniforms:pn([ve.common,ve.specularmap,ve.envmap,ve.aomap,ve.lightmap,ve.fog]),vertexShader:tt.meshbasic_vert,fragmentShader:tt.meshbasic_frag},lambert:{uniforms:pn([ve.common,ve.specularmap,ve.envmap,ve.aomap,ve.lightmap,ve.emissivemap,ve.bumpmap,ve.normalmap,ve.displacementmap,ve.fog,ve.lights,{emissive:{value:new He(0)},envMapIntensity:{value:1}}]),vertexShader:tt.meshlambert_vert,fragmentShader:tt.meshlambert_frag},phong:{uniforms:pn([ve.common,ve.specularmap,ve.envmap,ve.aomap,ve.lightmap,ve.emissivemap,ve.bumpmap,ve.normalmap,ve.displacementmap,ve.fog,ve.lights,{emissive:{value:new He(0)},specular:{value:new He(1118481)},shininess:{value:30},envMapIntensity:{value:1}}]),vertexShader:tt.meshphong_vert,fragmentShader:tt.meshphong_frag},standard:{uniforms:pn([ve.common,ve.envmap,ve.aomap,ve.lightmap,ve.emissivemap,ve.bumpmap,ve.normalmap,ve.displacementmap,ve.roughnessmap,ve.metalnessmap,ve.fog,ve.lights,{emissive:{value:new He(0)},roughness:{value:1},metalness:{value:0},envMapIntensity:{value:1}}]),vertexShader:tt.meshphysical_vert,fragmentShader:tt.meshphysical_frag},toon:{uniforms:pn([ve.common,ve.aomap,ve.lightmap,ve.emissivemap,ve.bumpmap,ve.normalmap,ve.displacementmap,ve.gradientmap,ve.fog,ve.lights,{emissive:{value:new He(0)}}]),vertexShader:tt.meshtoon_vert,fragmentShader:tt.meshtoon_frag},matcap:{uniforms:pn([ve.common,ve.bumpmap,ve.normalmap,ve.displacementmap,ve.fog,{matcap:{value:null}}]),vertexShader:tt.meshmatcap_vert,fragmentShader:tt.meshmatcap_frag},points:{uniforms:pn([ve.points,ve.fog]),vertexShader:tt.points_vert,fragmentShader:tt.points_frag},dashed:{uniforms:pn([ve.common,ve.fog,{scale:{value:1},dashSize:{value:1},totalSize:{value:2}}]),vertexShader:tt.linedashed_vert,fragmentShader:tt.linedashed_frag},depth:{uniforms:pn([ve.common,ve.displacementmap]),vertexShader:tt.depth_vert,fragmentShader:tt.depth_frag},normal:{uniforms:pn([ve.common,ve.bumpmap,ve.normalmap,ve.displacementmap,{opacity:{value:1}}]),vertexShader:tt.meshnormal_vert,fragmentShader:tt.meshnormal_frag},sprite:{uniforms:pn([ve.sprite,ve.fog]),vertexShader:tt.sprite_vert,fragmentShader:tt.sprite_frag},background:{uniforms:{uvTransform:{value:new $e},t2D:{value:null},backgroundIntensity:{value:1}},vertexShader:tt.background_vert,fragmentShader:tt.background_frag},backgroundCube:{uniforms:{envMap:{value:null},backgroundBlurriness:{value:0},backgroundIntensity:{value:1},backgroundRotation:{value:new $e}},vertexShader:tt.backgroundCube_vert,fragmentShader:tt.backgroundCube_frag},cube:{uniforms:{tCube:{value:null},tFlip:{value:-1},opacity:{value:1}},vertexShader:tt.cube_vert,fragmentShader:tt.cube_frag},equirect:{uniforms:{tEquirect:{value:null}},vertexShader:tt.equirect_vert,fragmentShader:tt.equirect_frag},distance:{uniforms:pn([ve.common,ve.displacementmap,{referencePosition:{value:new F},nearDistance:{value:1},farDistance:{value:1e3}}]),vertexShader:tt.distance_vert,fragmentShader:tt.distance_frag},shadow:{uniforms:pn([ve.lights,ve.fog,{color:{value:new He(0)},opacity:{value:1}}]),vertexShader:tt.shadow_vert,fragmentShader:tt.shadow_frag}};hi.physical={uniforms:pn([hi.standard.uniforms,{clearcoat:{value:0},clearcoatMap:{value:null},clearcoatMapTransform:{value:new $e},clearcoatNormalMap:{value:null},clearcoatNormalMapTransform:{value:new $e},clearcoatNormalScale:{value:new ye(1,1)},clearcoatRoughness:{value:0},clearcoatRoughnessMap:{value:null},clearcoatRoughnessMapTransform:{value:new $e},diffuseRoughness:{value:0},diffuseRoughnessMap:{value:null},diffuseRoughnessMapTransform:{value:new $e},dispersion:{value:0},retroreflectivity:{value:0},iridescence:{value:0},iridescenceMap:{value:null},iridescenceMapTransform:{value:new $e},iridescenceIOR:{value:1.3},iridescenceThicknessMinimum:{value:100},iridescenceThicknessMaximum:{value:400},iridescenceThicknessMap:{value:null},iridescenceThicknessMapTransform:{value:new $e},sheen:{value:0},sheenColor:{value:new He(0)},sheenColorMap:{value:null},sheenColorMapTransform:{value:new $e},sheenRoughness:{value:1},sheenRoughnessMap:{value:null},sheenRoughnessMapTransform:{value:new $e},transmission:{value:0},transmissionMap:{value:null},transmissionMapTransform:{value:new $e},transmissionSamplerSize:{value:new ye},transmissionSamplerMap:{value:null},thickness:{value:0},thicknessMap:{value:null},thicknessMapTransform:{value:new $e},attenuationDistance:{value:0},attenuationColor:{value:new He(0)},specularColor:{value:new He(1,1,1)},specularColorMap:{value:null},specularColorMapTransform:{value:new $e},specularIntensity:{value:1},specularIntensityMap:{value:null},specularIntensityMapTransform:{value:new $e},anisotropyVector:{value:new ye},anisotropyMap:{value:null},anisotropyMapTransform:{value:new $e}}]),vertexShader:tt.meshphysical_vert,fragmentShader:tt.meshphysical_frag};const mo={r:0,b:0,g:0},hS=new je,gm=new $e;gm.set(-1,0,0,0,1,0,0,0,1);function dS(i,e,t,n,s,a){const r=new He(0);let o=s===!0?0:1,l,c,h=null,d=0,u=null;function f(_){let M=_.isScene===!0?_.background:null;if(M&&M.isTexture){const x=_.backgroundBlurriness>0;M=e.get(M,x)}return M}function g(_){let M=!1;const x=f(_);x===null?m(r,o):x&&x.isColor&&(m(x,1),M=!0);const E=i.xr.getEnvironmentBlendMode();E==="additive"?t.buffers.color.setClear(0,0,0,1,a):E==="alpha-blend"&&t.buffers.color.setClear(0,0,0,0,a),(i.autoClear||M)&&(t.buffers.depth.setTest(!0),t.buffers.depth.setMask(!0),t.buffers.color.setMask(!0),i.clear(i.autoClearColor,i.autoClearDepth,i.autoClearStencil))}function v(_,M){const x=f(M);x&&x.isCubeTexture?(c===void 0&&(c=new Tt(new ti(1,1,1),new Ft({name:"BackgroundCubeMaterial",uniforms:Ma(hi.backgroundCube.uniforms),vertexShader:hi.backgroundCube.vertexShader,fragmentShader:hi.backgroundCube.fragmentShader,side:yn,depthTest:!1,depthWrite:!1,fog:!1,allowOverride:!1})),c.geometry.deleteAttribute("normal"),c.geometry.deleteAttribute("uv"),c.onBeforeRender=function(E,T,b){this.matrixWorld.copyPosition(b.matrixWorld)},Object.defineProperty(c.material,"envMap",{get:function(){return this.uniforms.envMap.value}}),n.update(c)),c.material.uniforms.envMap.value=x,c.material.uniforms.backgroundBlurriness.value=M.backgroundBlurriness,c.material.uniforms.backgroundIntensity.value=M.backgroundIntensity,c.material.uniforms.backgroundRotation.value.setFromMatrix4(hS.makeRotationFromEuler(M.backgroundRotation)).transpose(),x.isRenderTargetTexture===!1&&c.material.uniforms.backgroundRotation.value.premultiply(gm),c.material.toneMapped=ct.getTransfer(x.colorSpace)!==Mt,(h!==x||d!==x.version||u!==i.toneMapping)&&(c.material.needsUpdate=!0,h=x,d=x.version,u=i.toneMapping),c.layers.enableAll(),_.unshift(c,c.geometry,c.material,0,0,null)):x&&x.isTexture&&(l===void 0&&(l=new Tt(new _i(2,2),new Ft({name:"BackgroundMaterial",uniforms:Ma(hi.background.uniforms),vertexShader:hi.background.vertexShader,fragmentShader:hi.background.fragmentShader,side:as,depthTest:!1,depthWrite:!1,fog:!1,allowOverride:!1})),l.geometry.deleteAttribute("normal"),Object.defineProperty(l.material,"map",{get:function(){return this.uniforms.t2D.value}}),n.update(l)),l.material.uniforms.t2D.value=x,l.material.uniforms.backgroundIntensity.value=M.backgroundIntensity,l.material.toneMapped=ct.getTransfer(x.colorSpace)!==Mt,x.matrixAutoUpdate===!0&&x.updateMatrix(),l.material.uniforms.uvTransform.value.copy(x.matrix),(h!==x||d!==x.version||u!==i.toneMapping)&&(l.material.needsUpdate=!0,h=x,d=x.version,u=i.toneMapping),l.layers.enableAll(),_.unshift(l,l.geometry,l.material,0,0,null))}function m(_,M){_.getRGB(mo,cm(i)),t.buffers.color.setClear(mo.r,mo.g,mo.b,M,a)}function p(){c!==void 0&&(c.geometry.dispose(),c.material.dispose(),c=void 0),l!==void 0&&(l.geometry.dispose(),l.material.dispose(),l=void 0)}return{getClearColor:function(){return r},setClearColor:function(_,M=1){r.set(_),o=M,m(r,o)},getClearAlpha:function(){return o},setClearAlpha:function(_){o=_,m(r,o)},render:g,addToRenderList:v,dispose:p}}function uS(i,e){const t=i.getParameter(i.MAX_VERTEX_ATTRIBS),n={},s=u(null);let a=s,r=!1;function o(C,I,O,P,z){let G=!1;const B=d(C,P,O,I);a!==B&&(a=B,c(a.object)),G=f(C,P,O,z),G&&g(C,P,O,z),z!==null&&e.update(z,i.ELEMENT_ARRAY_BUFFER),(G||r)&&(r=!1,x(C,I,O,P),z!==null&&i.bindBuffer(i.ELEMENT_ARRAY_BUFFER,e.get(z).buffer))}function l(){return i.createVertexArray()}function c(C){return i.bindVertexArray(C)}function h(C){return i.deleteVertexArray(C)}function d(C,I,O,P){const z=P.wireframe===!0;let G=n[I.id];G===void 0&&(G={},n[I.id]=G);const B=C.isInstancedMesh===!0?C.id:0;let ne=G[B];ne===void 0&&(ne={},G[B]=ne);let W=ne[O.id];W===void 0&&(W={},ne[O.id]=W);let j=W[z];return j===void 0&&(j=u(l()),W[z]=j),j}function u(C){const I=[],O=[],P=[];for(let z=0;z<t;z++)I[z]=0,O[z]=0,P[z]=0;return{geometry:null,program:null,wireframe:!1,newAttributes:I,enabledAttributes:O,attributeDivisors:P,object:C,attributes:{},index:null}}function f(C,I,O,P){const z=a.attributes,G=I.attributes;let B=0;const ne=O.getAttributes();for(const W in ne)if(ne[W].location>=0){const ee=z[W];let de=G[W];if(de===void 0&&(W==="instanceMatrix"&&C.instanceMatrix&&(de=C.instanceMatrix),W==="instanceColor"&&C.instanceColor&&(de=C.instanceColor)),ee===void 0||ee.attribute!==de||de&&ee.data!==de.data)return!0;B++}return a.attributesNum!==B||a.index!==P}function g(C,I,O,P){const z={},G=I.attributes;let B=0;const ne=O.getAttributes();for(const W in ne)if(ne[W].location>=0){let ee=G[W];ee===void 0&&(W==="instanceMatrix"&&C.instanceMatrix&&(ee=C.instanceMatrix),W==="instanceColor"&&C.instanceColor&&(ee=C.instanceColor));const de={};de.attribute=ee,ee&&ee.data&&(de.data=ee.data),z[W]=de,B++}a.attributes=z,a.attributesNum=B,a.index=P}function v(){const C=a.newAttributes;for(let I=0,O=C.length;I<O;I++)C[I]=0}function m(C){p(C,0)}function p(C,I){const O=a.newAttributes,P=a.enabledAttributes,z=a.attributeDivisors;O[C]=1,P[C]===0&&(i.enableVertexAttribArray(C),P[C]=1),z[C]!==I&&(i.vertexAttribDivisor(C,I),z[C]=I)}function _(){const C=a.newAttributes,I=a.enabledAttributes;for(let O=0,P=I.length;O<P;O++)I[O]!==C[O]&&(i.disableVertexAttribArray(O),I[O]=0)}function M(C,I,O,P,z,G,B){B===!0?i.vertexAttribIPointer(C,I,O,z,G):i.vertexAttribPointer(C,I,O,P,z,G)}function x(C,I,O,P){v();const z=P.attributes,G=O.getAttributes(),B=I.defaultAttributeValues;for(const ne in G){const W=G[ne];if(W.location>=0){let j=z[ne];if(j===void 0&&(ne==="instanceMatrix"&&C.instanceMatrix&&(j=C.instanceMatrix),ne==="instanceColor"&&C.instanceColor&&(j=C.instanceColor)),j!==void 0){const ee=j.normalized,de=j.itemSize,Ae=e.get(j);if(Ae===void 0)continue;const K=Ae.buffer,fe=Ae.type,Se=Ae.bytesPerElement,Re=fe===i.INT||fe===i.UNSIGNED_INT||j.gpuType===Yh;if(j.isInterleavedBufferAttribute){const le=j.data,Ue=le.isInterleavedBuffer===!0?le.stride:le.itemSize,ft=j.offset;if(le.isInstancedInterleavedBuffer||le.isInstancedBufferAttribute){for(let ke=0;ke<W.locationSize;ke++)p(W.location+ke,le.meshPerAttribute);C.isInstancedMesh!==!0&&P._maxInstanceCount===void 0&&(P._maxInstanceCount=le.meshPerAttribute*le.count)}else for(let ke=0;ke<W.locationSize;ke++)m(W.location+ke);i.bindBuffer(i.ARRAY_BUFFER,K);for(let ke=0;ke<W.locationSize;ke++)M(W.location+ke,de/W.locationSize,fe,ee,Ue*Se,(ft+de/W.locationSize*ke)*Se,Re)}else{if(j.isInstancedBufferAttribute){for(let le=0;le<W.locationSize;le++)p(W.location+le,j.meshPerAttribute);C.isInstancedMesh!==!0&&P._maxInstanceCount===void 0&&(P._maxInstanceCount=j.meshPerAttribute*j.count)}else for(let le=0;le<W.locationSize;le++)m(W.location+le);i.bindBuffer(i.ARRAY_BUFFER,K);for(let le=0;le<W.locationSize;le++)M(W.location+le,de/W.locationSize,fe,ee,de*Se,de/W.locationSize*le*Se,Re)}}else if(B!==void 0){const ee=B[ne];if(ee!==void 0)switch(ee.length){case 2:i.vertexAttrib2fv(W.location,ee);break;case 3:i.vertexAttrib3fv(W.location,ee);break;case 4:i.vertexAttrib4fv(W.location,ee);break;default:i.vertexAttrib1fv(W.location,ee)}}}}_()}function E(){D();for(const C in n){const I=n[C];for(const O in I){const P=I[O];for(const z in P){const G=P[z];for(const B in G)h(G[B].object),delete G[B];delete P[z]}}delete n[C]}}function T(C){if(n[C.id]===void 0)return;const I=n[C.id];for(const O in I){const P=I[O];for(const z in P){const G=P[z];for(const B in G)h(G[B].object),delete G[B];delete P[z]}}delete n[C.id]}function b(C){for(const I in n){const O=n[I];for(const P in O){const z=O[P];if(z[C.id]===void 0)continue;const G=z[C.id];for(const B in G)h(G[B].object),delete G[B];delete z[C.id]}}}function S(C){for(const I in n){const O=n[I],P=C.isInstancedMesh===!0?C.id:0,z=O[P];if(z!==void 0){for(const G in z){const B=z[G];for(const ne in B)h(B[ne].object),delete B[ne];delete z[G]}delete O[P],Object.keys(O).length===0&&delete n[I]}}}function D(){R(),r=!0,a!==s&&(a=s,c(a.object))}function R(){s.geometry=null,s.program=null,s.wireframe=!1}return{setup:o,reset:D,resetDefaultState:R,dispose:E,releaseStatesOfGeometry:T,releaseStatesOfObject:S,releaseStatesOfProgram:b,initAttributes:v,enableAttribute:m,disableUnusedAttributes:_}}function fS(i,e,t){let n;function s(l){n=l}function a(l,c){i.drawArrays(n,l,c),t.update(c,n,1)}function r(l,c,h){h!==0&&(i.drawArraysInstanced(n,l,c,h),t.update(c,n,h))}function o(l,c,h){if(h===0)return;e.get("WEBGL_multi_draw").multiDrawArraysWEBGL(n,l,0,c,0,h);let u=0;for(let f=0;f<h;f++)u+=c[f];t.update(u,n,1)}this.setMode=s,this.render=a,this.renderInstances=r,this.renderMultiDraw=o}function pS(i,e,t,n){let s;function a(){if(s!==void 0)return s;if(e.has("EXT_texture_filter_anisotropic")===!0){const b=e.get("EXT_texture_filter_anisotropic");s=i.getParameter(b.MAX_TEXTURE_MAX_ANISOTROPY_EXT)}else s=0;return s}function r(b){return!(b!==Wn&&n.convert(b)!==i.getParameter(i.IMPLEMENTATION_COLOR_READ_FORMAT))}function o(b){const S=b===Xt&&(e.has("EXT_color_buffer_half_float")||e.has("EXT_color_buffer_float"));return!(b!==Sn&&b!==Mn&&!S&&n.convert(b)!==i.getParameter(i.IMPLEMENTATION_COLOR_READ_TYPE))}function l(b){if(b==="highp"){if(i.getShaderPrecisionFormat(i.VERTEX_SHADER,i.HIGH_FLOAT).precision>0&&i.getShaderPrecisionFormat(i.FRAGMENT_SHADER,i.HIGH_FLOAT).precision>0)return"highp";b="mediump"}return b==="mediump"&&i.getShaderPrecisionFormat(i.VERTEX_SHADER,i.MEDIUM_FLOAT).precision>0&&i.getShaderPrecisionFormat(i.FRAGMENT_SHADER,i.MEDIUM_FLOAT).precision>0?"mediump":"lowp"}let c=t.precision!==void 0?t.precision:"highp";const h=l(c);h!==c&&(Oe("WebGLRenderer:",c,"not supported, using",h,"instead."),c=h);const d=t.reversedDepthBuffer===!0&&e.has("EXT_clip_control"),u=t.logarithmicDepthBuffer===!0&&d===!1;t.reversedDepthBuffer===!0&&d===!1&&Oe("WebGLRenderer: Unable to use reversed depth buffer due to missing EXT_clip_control extension. Fallback to default depth buffer."),t.logarithmicDepthBuffer===!0&&d===!0&&Oe("WebGLRenderer: Logarithmic depth buffer is ignored when reversed depth buffer is enabled.");const f=i.getParameter(i.MAX_TEXTURE_IMAGE_UNITS),g=i.getParameter(i.MAX_VERTEX_TEXTURE_IMAGE_UNITS),v=i.getParameter(i.MAX_TEXTURE_SIZE),m=i.getParameter(i.MAX_CUBE_MAP_TEXTURE_SIZE),p=i.getParameter(i.MAX_VERTEX_ATTRIBS),_=i.getParameter(i.MAX_VERTEX_UNIFORM_VECTORS),M=i.getParameter(i.MAX_VARYING_VECTORS),x=i.getParameter(i.MAX_FRAGMENT_UNIFORM_VECTORS),E=i.getParameter(i.MAX_SAMPLES),T=i.getParameter(i.SAMPLES);return{isWebGL2:!0,getMaxAnisotropy:a,getMaxPrecision:l,textureFormatReadable:r,textureTypeReadable:o,precision:c,logarithmicDepthBuffer:u,reversedDepthBuffer:d,maxTextures:f,maxVertexTextures:g,maxTextureSize:v,maxCubemapSize:m,maxAttributes:p,maxVertexUniforms:_,maxVaryings:M,maxFragmentUniforms:x,maxSamples:E,samples:T}}function mS(i){const e=this;let t=null,n=0,s=!1,a=!1;const r=new ki,o=new $e,l={value:null,needsUpdate:!1};this.uniform=l,this.numPlanes=0,this.numIntersection=0,this.init=function(d,u){const f=d.length!==0||u||n!==0||s;return s=u,n=d.length,f},this.beginShadows=function(){a=!0,h(null)},this.endShadows=function(){a=!1},this.setGlobalState=function(d,u){t=h(d,u,0)},this.setState=function(d,u,f){const g=d.clippingPlanes,v=d.clipIntersection,m=d.clipShadows,p=i.get(d);if(!s||g===null||g.length===0||a&&!m)a?h(null):c();else{const _=a?0:n,M=_*4;let x=p.clippingState||null;l.value=x,x=h(g,u,M,f);for(let E=0;E!==M;++E)x[E]=t[E];p.clippingState=x,this.numIntersection=v?this.numPlanes:0,this.numPlanes+=_}};function c(){l.value!==t&&(l.value=t,l.needsUpdate=n>0),e.numPlanes=n,e.numIntersection=0}function h(d,u,f,g){const v=d!==null?d.length:0;let m=null;if(v!==0){if(m=l.value,g!==!0||m===null){const p=f+v*4,_=u.matrixWorldInverse;o.getNormalMatrix(_),(m===null||m.length<p)&&(m=new Float32Array(p));for(let M=0,x=f;M!==v;++M,x+=4)r.copy(d[M]).applyMatrix4(_,o),r.normal.toArray(m,x),m[x+3]=r.constant}l.value=m,l.needsUpdate=!0}return e.numPlanes=v,e.numIntersection=0,m}}class _d extends gn{constructor(e=1,t={}){super(e,e,t),this.isWebGLCubeRenderTarget=!0;const n={width:e,height:e,depth:1},s=[n,n,n,n,n,n];this.texture=new rm(s),this._setTextureOptions(t),this.texture.isRenderTargetTexture=!0}fromEquirectangularTexture(e,t){this.texture.type=t.type,this.texture.colorSpace=t.colorSpace,this.texture.generateMipmaps=t.generateMipmaps,this.texture.minFilter=t.minFilter,this.texture.magFilter=t.magFilter;const n={uniforms:{tEquirect:{value:null}},vertexShader:`

				varying vec3 vWorldDirection;

				vec3 transformDirection( in vec3 dir, in mat4 matrix ) {

					return normalize( ( matrix * vec4( dir, 0.0 ) ).xyz );

				}

				void main() {

					vWorldDirection = transformDirection( position, modelMatrix );

					#include <begin_vertex>
					#include <project_vertex>

				}
			`,fragmentShader:`

				uniform sampler2D tEquirect;

				varying vec3 vWorldDirection;

				#include <common>

				void main() {

					vec3 direction = normalize( vWorldDirection );

					vec2 sampleUV = equirectUv( direction );

					gl_FragColor = texture2D( tEquirect, sampleUV );

				}
			`},s=new ti(5,5,5),a=new Ft({name:"CubemapFromEquirect",uniforms:Ma(n.uniforms),vertexShader:n.vertexShader,fragmentShader:n.fragmentShader,side:yn,blending:_n});a.uniforms.tEquirect.value=t;const r=new Tt(s,a),o=t.minFilter;return t.minFilter===Qn&&(t.minFilter=Nt),new Mh(1,10,this).update(e,r),t.minFilter=o,r.geometry.dispose(),r.material.dispose(),this}clear(e,t=!0,n=!0,s=!0){const a=e.getRenderTarget();for(let r=0;r<6;r++)e.setRenderTarget(this,r),e.clear(t,n,s);e.setRenderTarget(a)}}const rf=256,gS=3,bS=20,bm=256,_m=16,_S=3,vS=new F,xS=new He;class tl{constructor(e){this._renderer=e,this._cubeSize=0,this._sourceTarget=null,this._cubeCamera=new Mh(1,10,null),this._boxMesh=new Tt(new ti(5,5,5),null),this._cubemapMaterial=null,this._equirectMaterial=null,this._blurMaterial=null,this._ggxMaterial=null,this._integrationMaterial=null}fromScene(e,t=0,n=.1,s=100,a={}){const{size:r=256,position:o=vS}=a,l=this._renderer;this._setSize(r);const c=this._allocateTarget(),h=this._getSourceTarget(!0);t>0&&(h.texture.mipmapsAutoUpdate=!1);const d=l.autoClear,u=l.autoClearColor,f=l.autoClearDepth,g=l.autoClearStencil,v=e.background;l.autoClear=!0,l.autoClearColor=!0,l.autoClearDepth=!0,l.autoClearStencil=!0,v===null&&(e.background=l.getClearColor(xS));const m=new Mh(n,s,h);return m.position.copy(o),m.update(l,e),l.autoClear=d,l.autoClearColor=u,l.autoClearDepth=f,l.autoClearStencil=g,e.background=v,t>0&&(h.texture.mipmapsAutoUpdate=!0,this._blur(c,t)),this._applyPMREM(c),c}fromEquirectangular(e,t=null){return this._fromTexture(e,t)}fromCubemap(e,t=null){return this._fromTexture(e,t)}compileCubemapShader(){this._cubemapMaterial===null&&(this._cubemapMaterial=cf(),this._compileMaterial(this._cubemapMaterial))}compileEquirectangularShader(){this._equirectMaterial===null&&(this._equirectMaterial=lf(),this._compileMaterial(this._equirectMaterial))}dispose(){this._sourceTarget!==null&&this._sourceTarget.dispose(),this._cubemapMaterial!==null&&this._cubemapMaterial.dispose(),this._equirectMaterial!==null&&this._equirectMaterial.dispose(),this._blurMaterial!==null&&this._blurMaterial.dispose(),this._ggxMaterial!==null&&this._ggxMaterial.dispose(),this._integrationMaterial!==null&&this._integrationMaterial.dispose(),this._boxMesh.geometry.dispose()}static lodToRoughness(e,t){return t>0?1-Math.sqrt(1-e/t):0}_setSize(e){this._cubeSize=Math.max(rf,Kp(e))}_fromTexture(e,t){e.mapping===xa||e.mapping===br?this._setSize(e.image.length===0?rf:e.image[0].width||e.image[0].image.width):this._setSize(e.image.width/4);const n=t||this._allocateTarget();return this._textureToCubemap(e),this._applyPMREM(n),n}_allocateTarget(){const e=this._cubeSize,t=of(e,!1,!1),n=Math.log2(e)-gS;for(let s=0;s<=n;s++)t.texture.mipmaps.push({width:e>>s,height:e>>s});return t.texture.name="PMREM",t.texture.isPMREMTexture=!0,t}_getSourceTarget(e=!1){const t=this._cubeSize,n=this._sourceTarget;return(n===null||n.width!==t||e&&n.depthBuffer===!1)&&(n!==null&&n.dispose(),this._sourceTarget=of(t,!0,e)),this._sourceTarget}_compileMaterial(e){this._boxMesh.material=e,this._renderer.compile(this._boxMesh,this._cubeCamera.children[0])}_renderCube(e,t,n){const s=this._boxMesh,a=this._cubeCamera;s.material=n,a.renderTarget=e,a.activeMipmapLevel=t;const r=e.width>>t;e.viewport.set(0,0,r,r),a.update(this._renderer,s),e.viewport.set(0,0,e.width,e.height)}_textureToCubemap(e){let t;e.mapping===xa||e.mapping===br?(this._cubemapMaterial===null&&(this._cubemapMaterial=cf()),t=this._cubemapMaterial,t.uniforms.flipEnvMap.value=e.isRenderTargetTexture===!1?-1:1):(this._equirectMaterial===null&&(this._equirectMaterial=lf()),t=this._equirectMaterial),t.uniforms.envMap.value=e,this._renderCube(this._getSourceTarget(),0,t)}_applyPMREM(e){this._ggxMaterial===null&&(this._ggxMaterial=SS(),this._integrationMaterial=MS());const t=this._cubeSize,n=e.texture.mipmaps.length-1,s=this._ggxMaterial.uniforms;s.envMap.value=this._sourceTarget.texture;const a=this._integrationMaterial.uniforms;a.envMap.value=this._sourceTarget.texture,a.sourceLod.value=Math.log2(t/_m);for(let r=0;r<=n;r++){const o=tl.lodToRoughness(r,n);if(r>n-_S)a.roughness.value=o,this._renderCube(e,r,this._integrationMaterial);else{const l=o>0?Math.log2(t)+.5*Math.log2(6/(bm*Math.pow(o,4)))+.5:0;s.roughness.value=o,s.lodBias.value=l,this._renderCube(e,r,this._ggxMaterial)}}}_blur(e,t){this._blurMaterial===null&&(this._blurMaterial=yS());const n=this._blurMaterial,s=n.uniforms,a=this._sourceTarget;s.sigma.value=Math.min(t,Math.PI)/Math.SQRT2,s.envMap.value=a.texture,this._renderCube(e,0,n),s.envMap.value=e.texture,this._renderCube(a,0,n)}}function of(i,e,t){return new _d(i,{minFilter:Qn,generateMipmaps:e,type:Xt,colorSpace:Tn,depthBuffer:t})}function Fr(i,e,t){return new Ft({name:i,uniforms:e,vertexShader:tt.cube_vert,fragmentShader:t,side:yn,blending:_n,depthTest:!1,depthWrite:!1})}function SS(){return Fr("PMREMGGXConvolution",{envMap:{value:null},roughness:{value:0},lodBias:{value:0}},`

		#define GGX_SAMPLES ${bm}u

		varying vec3 vWorldDirection;

		uniform samplerCube envMap;
		uniform float roughness;
		uniform float lodBias;

		#include <common>

		// Van der Corput radical inverse
		float radicalInverse_VdC( uint bits ) {

			bits = ( bits << 16u ) | ( bits >> 16u );
			bits = ( ( bits & 0x55555555u ) << 1u ) | ( ( bits & 0xAAAAAAAAu ) >> 1u );
			bits = ( ( bits & 0x33333333u ) << 2u ) | ( ( bits & 0xCCCCCCCCu ) >> 2u );
			bits = ( ( bits & 0x0F0F0F0Fu ) << 4u ) | ( ( bits & 0xF0F0F0F0u ) >> 4u );
			bits = ( ( bits & 0x00FF00FFu ) << 8u ) | ( ( bits & 0xFF00FF00u ) >> 8u );
			return float( bits ) * 2.3283064365386963e-10; // / 0x100000000

		}

		// Hammersley sequence
		vec2 hammersley( uint i, uint N ) {

			return vec2( float( i ) / float( N ), radicalInverse_VdC( i ) );

		}

		void main() {

			vec3 N = normalize( vWorldDirection );

			// For very low roughness, just sample the environment directly
			if ( roughness < 0.001 ) {

				gl_FragColor = vec4( textureLod( envMap, N, 0.0 ).rgb, 1.0 );
				return;

			}

			float alpha = roughness * roughness;
			float alpha2 = alpha * alpha;

			// Tangent space basis for VNDF sampling
			vec3 up = abs( N.z ) < 0.999 ? vec3( 0.0, 0.0, 1.0 ) : vec3( 1.0, 0.0, 0.0 );
			vec3 tangent = normalize( cross( up, N ) );
			vec3 bitangent = cross( N, tangent );

			vec3 prefilteredColor = vec3( 0.0 );
			float totalWeight = 0.0;

			for ( uint i = 0u; i < GGX_SAMPLES; i ++ ) {

				vec2 Xi = hammersley( i, GGX_SAMPLES );

				// With V = N, sample the reflected direction directly.
				float invQ = 1.0 / ( 1.0 - Xi.x + alpha2 * Xi.x );
				float NdotL = ( 1.0 - Xi.x - alpha2 * Xi.x ) * invQ;

				if ( NdotL > 0.0 ) {

					float phi = 2.0 * PI * Xi.y;
					float sinTheta = 2.0 * alpha * sqrt( Xi.x * ( 1.0 - Xi.x ) ) * invQ;
					vec3 L = N * NdotL + ( tangent * cos( phi ) + bitangent * sin( phi ) ) * sinTheta;

					// Match the source mip to the sample's solid angle. The terms
					// independent of the sample are precomputed in lodBias.
					float d = alpha2 * invQ;
					float lod = max( log2( d ) + lodBias, 0.0 );

					// Weight by NdotL for the split-sum approximation
					prefilteredColor += textureLod( envMap, L, lod ).rgb * NdotL;
					totalWeight += NdotL;

				}

			}

			gl_FragColor = vec4( prefilteredColor / totalWeight, 1.0 );

		}
	`)}function MS(){return Fr("PMREMGGXIntegration",{envMap:{value:null},roughness:{value:0},sourceLod:{value:0},sourceSize:{value:_m}},`

		varying vec3 vWorldDirection;

		uniform samplerCube envMap;
		uniform float roughness;
		uniform float sourceLod;
		uniform int sourceSize;

		void main() {

			vec3 N = normalize( vWorldDirection );

			float alpha = roughness * roughness;
			float alpha2 = alpha * alpha;

			float texelSize = 2.0 / float( sourceSize );

			vec3 prefilteredColor = vec3( 0.0 );
			float totalWeight = 0.0;

			// Pair opposite texels: only the one in N's hemisphere contributes.
			for ( int face = 0; face < 3; face ++ ) {

				for ( int y = 0; y < sourceSize; y ++ ) {

					for ( int x = 0; x < sourceSize; x ++ ) {

						vec2 uv = ( vec2( x, y ) + 0.5 ) * texelSize - 1.0;
						vec3 texelDirection = face == 0 ? vec3( 1.0, uv ) : ( face == 1 ? vec3( uv.x, 1.0, uv.y ) : vec3( uv, 1.0 ) );

						float invDistance = inversesqrt( 1.0 + dot( uv, uv ) );
						float NdotL = dot( N, texelDirection );
						texelDirection *= NdotL < 0.0 ? - 1.0 : 1.0;
						NdotL = abs( NdotL ) * invDistance;

						// With V = N, NdotH squared is ( 1 + NdotL ) / 2. Common factors
						// in the GGX distribution and texel solid angle cancel when normalized.
						float d = 1.0 + alpha2 + ( alpha2 - 1.0 ) * NdotL;
						float weight = NdotL * invDistance * invDistance * invDistance / ( d * d );

						prefilteredColor += textureLod( envMap, texelDirection, sourceLod ).rgb * weight;
						totalWeight += weight;

					}

				}

			}

			gl_FragColor = vec4( prefilteredColor / totalWeight, 1.0 );

		}
	`)}function yS(){return Fr("PMREMSphericalGaussianBlur",{envMap:{value:null},sigma:{value:0}},`

		#define SAMPLES ${bS}
		#define GOLDEN_ANGLE 2.39996322973

		varying vec3 vWorldDirection;

		uniform samplerCube envMap;
		uniform float sigma;

		#include <common>

		void main() {

			vec3 outputDirection = normalize( vWorldDirection );

			vec3 up = abs( outputDirection.z ) < 0.999 ? vec3( 0.0, 0.0, 1.0 ) : vec3( 1.0, 0.0, 0.0 );
			vec3 tangent = normalize( cross( up, outputDirection ) );
			vec3 bitangent = cross( outputDirection, tangent );

			// Truncate the kernel at three standard deviations or at the antipode.
			float thetaMax = min( 3.0 * sigma, PI );
			float truncation = 1.0 - exp( - 0.5 * thetaMax * thetaMax / ( sigma * sigma ) );

			vec3 accumColor = vec3( 0.0 );
			float accumWeight = 0.0;

			for ( int i = 0; i < SAMPLES; i ++ ) {

				// Stratified inverse-CDF sampling of the Gaussian, placed on a golden-angle spiral.
				float stratum = ( float( i ) + 0.5 ) / float( SAMPLES );
				float theta = sigma * sqrt( - 2.0 * log( 1.0 - stratum * truncation ) );
				float phi = float( i ) * GOLDEN_ANGLE;

				vec3 offset = cos( phi ) * tangent + sin( phi ) * bitangent;
				vec3 sampleDirection = cos( theta ) * outputDirection + sin( theta ) * offset;

				// Correct the planar sample density to solid angle.
				float weight = sin( theta ) / theta;

				accumColor += weight * textureLod( envMap, sampleDirection, 0.0 ).rgb;
				accumWeight += weight;

			}

			gl_FragColor = vec4( accumColor / accumWeight, 1.0 );

		}
	`)}function lf(){return Fr("PMREMEquirectangularToCubemap",{envMap:{value:null}},`

		varying vec3 vWorldDirection;

		uniform sampler2D envMap;

		#include <common>

		void main() {

			// Average four subpixel samples to preserve small, bright features.
			vec3 direction = normalize( vWorldDirection );
			vec3 dx = dFdx( direction ) * 0.25;
			vec3 dy = dFdy( direction ) * 0.25;

			vec3 color = textureLod( envMap, equirectUv( normalize( direction - dx - dy ) ), 0.0 ).rgb;
			color += textureLod( envMap, equirectUv( normalize( direction + dx - dy ) ), 0.0 ).rgb;
			color += textureLod( envMap, equirectUv( normalize( direction - dx + dy ) ), 0.0 ).rgb;
			color += textureLod( envMap, equirectUv( normalize( direction + dx + dy ) ), 0.0 ).rgb;
			gl_FragColor = vec4( color * 0.25, 1.0 );

		}
	`)}function cf(){return Fr("PMREMCubemapToCubemap",{envMap:{value:null},flipEnvMap:{value:-1}},`

		varying vec3 vWorldDirection;

		uniform samplerCube envMap;
		uniform float flipEnvMap;

		void main() {

			gl_FragColor = vec4( textureCube( envMap, vec3( flipEnvMap * vWorldDirection.x, vWorldDirection.yz ) ).rgb, 1.0 );

		}
	`)}function wS(i){let e=new WeakMap,t=new WeakMap,n=null;function s(u,f=!1){return u==null?null:f?r(u):a(u)}function a(u){if(u&&u.isTexture){const f=u.mapping;if(f===Do||f===Rl)if(e.has(u)){const g=e.get(u).texture;return o(g,u.mapping)}else{const g=u.image;if(g&&g.height>0){const v=new _d(g.height);return v.fromEquirectangularTexture(i,u),e.set(u,v),u.addEventListener("dispose",c),o(v.texture,u.mapping)}else return null}}return u}function r(u){if(u&&u.isTexture&&u.isPMREMTexture!==!0){const f=u.mapping,g=f===Do||f===Rl,v=f===xa||f===br;if(g||v){let m=t.get(u);const p=m!==void 0?m.texture.pmremVersion:0;if(u.isRenderTargetTexture&&u.pmremVersion!==p)return n===null&&(n=new tl(i)),m=g?n.fromEquirectangular(u,m):n.fromCubemap(u,m),m.texture.pmremVersion=u.pmremVersion,t.set(u,m),m.texture;if(m!==void 0)return m.texture;{const _=u.image;return g&&_&&_.height>0||v&&_&&l(_)?(n===null&&(n=new tl(i)),m=g?n.fromEquirectangular(u):n.fromCubemap(u),m.texture.pmremVersion=u.pmremVersion,t.set(u,m),u.addEventListener("dispose",h),m.texture):null}}}return u}function o(u,f){return f===Do?u.mapping=xa:f===Rl&&(u.mapping=br),u}function l(u){let f=0;const g=6;for(let v=0;v<g;v++)u[v]!==void 0&&f++;return f===g}function c(u){const f=u.target;f.removeEventListener("dispose",c);const g=e.get(f);g!==void 0&&(e.delete(f),g.dispose())}function h(u){const f=u.target;f.removeEventListener("dispose",h);const g=t.get(f);g!==void 0&&(t.delete(f),g.dispose())}function d(){e=new WeakMap,t=new WeakMap,n!==null&&(n.dispose(),n=null)}return{get:s,dispose:d}}function TS(i){const e={};function t(n){if(e[n]!==void 0)return e[n];const s=i.getExtension(n);return e[n]=s,s}return{has:function(n){return t(n)!==null},init:function(){t("EXT_color_buffer_float"),t("WEBGL_clip_cull_distance"),t("OES_texture_float_linear"),t("EXT_color_buffer_half_float"),t("WEBGL_multisampled_render_to_texture"),t("WEBGL_render_shared_exponent")},get:function(n){const s=t(n);return s===null&&ua("WebGLRenderer: "+n+" extension not supported."),s}}}function ES(i,e,t,n){const s={},a=new WeakMap,r=new FinalizationRegistry(g=>delete s[g]);function o(g){l(g.target)}function l(g){g.index!==null&&e.remove(g.index);for(const m in g.attributes)e.remove(g.attributes[m]);g.removeEventListener("dispose",o),delete s[g.id],r.unregister(g);const v=a.get(g);v&&(e.remove(v),a.delete(g)),n.releaseStatesOfGeometry(g),g.isInstancedBufferGeometry===!0&&delete g._maxInstanceCount,t.memory.geometries--}function c(g,v){return s[v.id]!==void 0||(v.addEventListener("dispose",o),s[v.id]=new WeakRef(v),r.register(v,v.id,v),t.memory.geometries++),v}function h(g){const v=g.attributes;for(const m in v)e.update(v[m],i.ARRAY_BUFFER)}function d(g){const v=g.index,m=g.attributes.position;let p=0;if(m===void 0)return;const _=v!==null?v.array.length:m.array.length/3-1,M=m.count>=65535?Zp:$p,x=new M(Math.ceil(_/3)*6,1),E=x.array;if(v!==null){const b=v.array;p=v.version;for(let S=0,D=0;S<_;S+=3){const R=b[S+0],C=b[S+1],I=b[S+2];E[D++]=R,E[D++]=C,E[D++]=C,E[D++]=I,E[D++]=I,E[D++]=R}}else{p=m.version;for(let b=0,S=0;b<_;b+=3){const D=b+0,R=b+1,C=b+2;E[S++]=D,E[S++]=R,E[S++]=R,E[S++]=C,E[S++]=C,E[S++]=D}}x.version=p;const T=a.get(g);T&&e.remove(T),a.set(g,x)}function u(g){const v=a.get(g);if(v){const m=g.index;m!==null&&v.version<m.version&&d(g)}else d(g);return a.get(g)}function f(){for(const g in s){const v=s[g].deref();v!==void 0&&l(v)}}return{get:c,update:h,getWireframeAttribute:u,dispose:f}}function AS(i,e,t){let n;function s(d){n=d}let a,r;function o(d){a=d.type,r=d.bytesPerElement}function l(d,u){i.drawElements(n,u,a,d*r),t.update(u,n,1)}function c(d,u,f){f!==0&&(i.drawElementsInstanced(n,u,a,d*r,f),t.update(u,n,f))}function h(d,u,f){if(f===0)return;e.get("WEBGL_multi_draw").multiDrawElementsWEBGL(n,u,0,a,d,0,f);let v=0;for(let m=0;m<f;m++)v+=u[m];t.update(v,n,1)}this.setMode=s,this.setIndex=o,this.render=l,this.renderInstances=c,this.renderMultiDraw=h}function RS(i){const e={geometries:0,textures:0},t={frame:0,calls:0,triangles:0,points:0,lines:0};function n(a,r,o){switch(t.calls++,r){case i.TRIANGLES:t.triangles+=o*(a/3);break;case i.LINES:t.lines+=o*(a/2);break;case i.LINE_STRIP:t.lines+=o*(a-1);break;case i.LINE_LOOP:t.lines+=o*a;break;case i.POINTS:t.points+=o*a;break;default:qe("WebGLInfo: Unknown draw mode:",r);break}}function s(){t.calls=0,t.triangles=0,t.points=0,t.lines=0}return{memory:e,render:t,programs:null,autoReset:!0,reset:s,update:n}}function CS(i,e,t){const n=new WeakMap,s=new Ct;function a(r,o,l){const c=r.morphTargetInfluences,h=o.morphAttributes.position||o.morphAttributes.normal||o.morphAttributes.color,d=h!==void 0?h.length:0;let u=n.get(o);if(u===void 0||u.count!==d){let R=function(){S.dispose(),n.delete(o),o.removeEventListener("dispose",R)};var f=R;u!==void 0&&u.texture.dispose();const g=o.morphAttributes.position!==void 0,v=o.morphAttributes.normal!==void 0,m=o.morphAttributes.color!==void 0,p=o.morphAttributes.position||[],_=o.morphAttributes.normal||[],M=o.morphAttributes.color||[];let x=0;g===!0&&(x=1),v===!0&&(x=2),m===!0&&(x=3);let E=o.attributes.position.count*x,T=1;E>e.maxTextureSize&&(T=Math.ceil(E/e.maxTextureSize),E=e.maxTextureSize);const b=new Float32Array(E*T*4*d),S=new Yp(b,E,T,d);S.type=Mn,S.needsUpdate=!0;const D=x*4;for(let C=0;C<d;C++){const I=p[C],O=_[C],P=M[C],z=E*T*4*C;for(let G=0;G<I.count;G++){const B=G*D;g===!0&&(s.fromBufferAttribute(I,G),b[z+B+0]=s.x,b[z+B+1]=s.y,b[z+B+2]=s.z,b[z+B+3]=0),v===!0&&(s.fromBufferAttribute(O,G),b[z+B+4]=s.x,b[z+B+5]=s.y,b[z+B+6]=s.z,b[z+B+7]=0),m===!0&&(s.fromBufferAttribute(P,G),b[z+B+8]=s.x,b[z+B+9]=s.y,b[z+B+10]=s.z,b[z+B+11]=P.itemSize===4?s.w:1)}}u={count:d,texture:S,size:new ye(E,T)},n.set(o,u),o.addEventListener("dispose",R)}if(r.isInstancedMesh===!0&&r.morphTexture!==null)l.getUniforms().setValue(i,"morphTexture",r.morphTexture,t);else{let g=0;for(let m=0;m<c.length;m++)g+=c[m];const v=o.morphTargetsRelative?1:1-g;l.getUniforms().setValue(i,"morphTargetBaseInfluence",v),l.getUniforms().setValue(i,"morphTargetInfluences",c)}l.getUniforms().setValue(i,"morphTargetsTexture",u.texture,t),l.getUniforms().setValue(i,"morphTargetsTextureSize",u.size)}return{update:a}}function PS(i,e,t,n,s){let a=new WeakMap;function r(c){const h=s.render.frame,d=c.geometry,u=e.get(c,d);if(a.get(u)!==h&&(e.update(u),a.set(u,h)),c.isInstancedMesh&&(c.hasEventListener("dispose",l)===!1&&c.addEventListener("dispose",l),a.get(c)!==h&&(t.update(c.instanceMatrix,i.ARRAY_BUFFER),c.instanceColor!==null&&t.update(c.instanceColor,i.ARRAY_BUFFER),a.set(c,h))),c.isSkinnedMesh){const f=c.skeleton;a.get(f)!==h&&(f.update(),a.set(f,h))}return u}function o(){a=new WeakMap}function l(c){const h=c.target;h.removeEventListener("dispose",l),n.releaseStatesOfObject(h),t.remove(h.instanceMatrix),h.instanceColor!==null&&t.remove(h.instanceColor)}return{update:r,dispose:o}}const DS={[Cp]:"LINEAR_TONE_MAPPING",[Pp]:"REINHARD_TONE_MAPPING",[Dp]:"CINEON_TONE_MAPPING",[hl]:"ACES_FILMIC_TONE_MAPPING",[Kh]:"AGX_TONE_MAPPING",[Ip]:"NEUTRAL_TONE_MAPPING",[Lp]:"CUSTOM_TONE_MAPPING"};function LS(i,e,t,n,s,a){const r=new gn(e,t,{type:i,depthBuffer:s,stencilBuffer:a,samples:n?4:0,storeMultisampledDepthBuffer:!1,storeMultisampledStencilBuffer:!1,resolveDepthBuffer:!1,resolveStencilBuffer:!1});let o=null,l=null,c=null;const h=new nn;h.setAttribute("position",new Pt([-1,3,0,-1,-1,0,3,-1,0],3)),h.setAttribute("uv",new Pt([0,2,0,0,2,0],2));const d=new qb({uniforms:{tDiffuse:{value:null}},vertexShader:`
			precision highp float;

			uniform mat4 modelViewMatrix;
			uniform mat4 projectionMatrix;

			attribute vec3 position;
			attribute vec2 uv;

			varying vec2 vUv;

			void main() {
				vUv = uv;
				gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
			}`,fragmentShader:`
			precision highp float;

			uniform sampler2D tDiffuse;

			varying vec2 vUv;

			#include <tonemapping_pars_fragment>
			#include <colorspace_pars_fragment>

			void main() {
				gl_FragColor = texture2D( tDiffuse, vUv );

				#ifdef LINEAR_TONE_MAPPING
					gl_FragColor.rgb = LinearToneMapping( gl_FragColor.rgb );
				#elif defined( REINHARD_TONE_MAPPING )
					gl_FragColor.rgb = ReinhardToneMapping( gl_FragColor.rgb );
				#elif defined( CINEON_TONE_MAPPING )
					gl_FragColor.rgb = CineonToneMapping( gl_FragColor.rgb );
				#elif defined( ACES_FILMIC_TONE_MAPPING )
					gl_FragColor.rgb = ACESFilmicToneMapping( gl_FragColor.rgb );
				#elif defined( AGX_TONE_MAPPING )
					gl_FragColor.rgb = AgXToneMapping( gl_FragColor.rgb );
				#elif defined( NEUTRAL_TONE_MAPPING )
					gl_FragColor.rgb = NeutralToneMapping( gl_FragColor.rgb );
				#elif defined( CUSTOM_TONE_MAPPING )
					gl_FragColor.rgb = CustomToneMapping( gl_FragColor.rgb );
				#endif

				#ifdef SRGB_TRANSFER
					gl_FragColor = sRGBTransferOETF( gl_FragColor );
				#endif
			}`,depthTest:!1,depthWrite:!1}),u=new Tt(h,d),f=new pl(-1,1,1,-1,0,1);let g=null,v=null,m=!1,p,_=null,M=[],x=!1;this.setSize=function(E,T){r.setSize(E,T),o!==null&&o.setSize(E,T),l!==null&&l.setSize(E,T);for(let b=0;b<M.length;b++){const S=M[b];S.setSize&&S.setSize(E,T)}},this.setEffects=function(E){M=E,x=M.length>0&&M[0].isRenderPass===!0;const T=r.width,b=r.height;M.length>0&&o===null&&(o=new gn(T,b,{type:Xt,depthBuffer:!1,stencilBuffer:!1}),l=new gn(T,b,{type:Xt,depthBuffer:!1,stencilBuffer:!1}));const S=s===!0&&M.some(D=>D.needsDepthTexture===!0);S!==(r.depthTexture!==null)&&(S===!0&&c===null&&(c=new Ns(T,b),a===!0&&(c.format=Gi,c.type=Ds)),r.dispose(),r.depthTexture=S?c:null,r.resolveDepthBuffer=S,r.storeMultisampledDepthBuffer=S);for(let D=0;D<M.length;D++){const R=M[D];R.setSize&&R.setSize(T,b),S&&R.needsDepthTexture===!0&&R.setDepthTexture&&R.setDepthTexture(c)}},this.begin=function(E,T){if(m||E.toneMapping===Wi&&M.length===0)return!1;if(_=T,T!==null){const b=T.width,S=T.height;(r.width!==b||r.height!==S)&&this.setSize(b,S)}return x===!1&&E.setRenderTarget(r),p=E.toneMapping,E.toneMapping=Wi,!0},this.hasRenderPass=function(){return x},this.end=function(E,T){E.toneMapping=p,m=!0;let b=r,S=o;for(let D=0;D<M.length;D++){const R=M[D];R.enabled!==!1&&(R.render(E,S,b,T),R.needsSwap!==!1&&(b=S,S=S===o?l:o))}if(g!==E.outputColorSpace||v!==E.toneMapping){g=E.outputColorSpace,v=E.toneMapping,d.defines={},ct.getTransfer(g)===Mt&&(d.defines.SRGB_TRANSFER="");const D=DS[v];D&&(d.defines[D]=""),d.needsUpdate=!0}d.uniforms.tDiffuse.value=b.texture,E.setRenderTarget(_),E.render(u,f),_=null,m=!1},this.isCompositing=function(){return m},this.dispose=function(){r.dispose(),o!==null&&o.dispose(),l!==null&&l.dispose(),h.dispose(),d.dispose()}}const vm=new jt,xm=new Ns(1,1),Sm=new om(1),Mm=new Yp,ym=new pb,wm=new rm,hf=[],df=[],uf=new Float32Array(16),ff=new Float32Array(9),pf=new Float32Array(4);function Ca(i,e,t){const n=i[0];if(n<=0||n>0)return i;const s=e*t;let a=hf[s];if(a===void 0&&(a=new Float32Array(s),hf[s]=a),e!==0){n.toArray(a,0);for(let r=1,o=0;r!==e;++r)o+=t,i[r].toArray(a,o)}return a}function Kt(i,e){if(i.length!==e.length)return!1;for(let t=0,n=i.length;t<n;t++)if(i[t]!==e[t])return!1;return!0}function Yt(i,e){for(let t=0,n=e.length;t<n;t++)i[t]=e[t]}function ml(i,e){let t=df[e];t===void 0&&(t=new Int32Array(e),df[e]=t);for(let n=0;n!==e;++n)t[n]=i.allocateTextureUnit();return t}function IS(i,e){const t=this.cache;t[0]!==e&&(i.uniform1f(this.addr,e),t[0]=e)}function NS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2f(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Kt(t,e))return;i.uniform2fv(this.addr,e),Yt(t,e)}}function FS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3f(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else if(e.r!==void 0)(t[0]!==e.r||t[1]!==e.g||t[2]!==e.b)&&(i.uniform3f(this.addr,e.r,e.g,e.b),t[0]=e.r,t[1]=e.g,t[2]=e.b);else{if(Kt(t,e))return;i.uniform3fv(this.addr,e),Yt(t,e)}}function US(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4f(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Kt(t,e))return;i.uniform4fv(this.addr,e),Yt(t,e)}}function OS(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Kt(t,e))return;i.uniformMatrix2fv(this.addr,!1,e),Yt(t,e)}else{if(Kt(t,n))return;pf.set(n),i.uniformMatrix2fv(this.addr,!1,pf),Yt(t,n)}}function kS(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Kt(t,e))return;i.uniformMatrix3fv(this.addr,!1,e),Yt(t,e)}else{if(Kt(t,n))return;ff.set(n),i.uniformMatrix3fv(this.addr,!1,ff),Yt(t,n)}}function BS(i,e){const t=this.cache,n=e.elements;if(n===void 0){if(Kt(t,e))return;i.uniformMatrix4fv(this.addr,!1,e),Yt(t,e)}else{if(Kt(t,n))return;uf.set(n),i.uniformMatrix4fv(this.addr,!1,uf),Yt(t,n)}}function zS(i,e){const t=this.cache;t[0]!==e&&(i.uniform1i(this.addr,e),t[0]=e)}function GS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2i(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Kt(t,e))return;i.uniform2iv(this.addr,e),Yt(t,e)}}function HS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3i(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else{if(Kt(t,e))return;i.uniform3iv(this.addr,e),Yt(t,e)}}function VS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4i(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Kt(t,e))return;i.uniform4iv(this.addr,e),Yt(t,e)}}function WS(i,e){const t=this.cache;t[0]!==e&&(i.uniform1ui(this.addr,e),t[0]=e)}function qS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y)&&(i.uniform2ui(this.addr,e.x,e.y),t[0]=e.x,t[1]=e.y);else{if(Kt(t,e))return;i.uniform2uiv(this.addr,e),Yt(t,e)}}function XS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z)&&(i.uniform3ui(this.addr,e.x,e.y,e.z),t[0]=e.x,t[1]=e.y,t[2]=e.z);else{if(Kt(t,e))return;i.uniform3uiv(this.addr,e),Yt(t,e)}}function jS(i,e){const t=this.cache;if(e.x!==void 0)(t[0]!==e.x||t[1]!==e.y||t[2]!==e.z||t[3]!==e.w)&&(i.uniform4ui(this.addr,e.x,e.y,e.z,e.w),t[0]=e.x,t[1]=e.y,t[2]=e.z,t[3]=e.w);else{if(Kt(t,e))return;i.uniform4uiv(this.addr,e),Yt(t,e)}}function gl(i){return i.version===0&&(i.compareFunction=qp,i.needsUpdate=!0),i}function KS(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s);let a;this.type===i.SAMPLER_2D_SHADOW?a=gl(xm):a=vm,t.setTexture2D(e||a,s)}function YS(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s),t.setTexture3D(e||ym,s)}function JS(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s);let a;this.type===i.SAMPLER_CUBE_SHADOW?a=gl(Sm):a=wm,t.setTextureCube(e||a,s)}function $S(i,e,t){const n=this.cache,s=t.allocateTextureUnit();n[0]!==s&&(i.uniform1i(this.addr,s),n[0]=s),t.setTexture2DArray(e||Mm,s)}function ZS(i){switch(i){case 5126:return IS;case 35664:return NS;case 35665:return FS;case 35666:return US;case 35674:return OS;case 35675:return kS;case 35676:return BS;case 5124:case 35670:return zS;case 35667:case 35671:return GS;case 35668:case 35672:return HS;case 35669:case 35673:return VS;case 5125:return WS;case 36294:return qS;case 36295:return XS;case 36296:return jS;case 35678:case 36198:case 36298:case 36306:case 35682:return KS;case 35679:case 36299:case 36307:return YS;case 35680:case 36300:case 36308:case 36293:return JS;case 36289:case 36303:case 36311:case 36292:return $S}}function QS(i,e){i.uniform1fv(this.addr,e)}function eM(i,e){const t=Ca(e,this.size,2);i.uniform2fv(this.addr,t)}function tM(i,e){const t=Ca(e,this.size,3);i.uniform3fv(this.addr,t)}function nM(i,e){const t=Ca(e,this.size,4);i.uniform4fv(this.addr,t)}function iM(i,e){const t=Ca(e,this.size,4);i.uniformMatrix2fv(this.addr,!1,t)}function sM(i,e){const t=Ca(e,this.size,9);i.uniformMatrix3fv(this.addr,!1,t)}function aM(i,e){const t=Ca(e,this.size,16);i.uniformMatrix4fv(this.addr,!1,t)}function rM(i,e){i.uniform1iv(this.addr,e)}function oM(i,e){i.uniform2iv(this.addr,e)}function lM(i,e){i.uniform3iv(this.addr,e)}function cM(i,e){i.uniform4iv(this.addr,e)}function hM(i,e){i.uniform1uiv(this.addr,e)}function dM(i,e){i.uniform2uiv(this.addr,e)}function uM(i,e){i.uniform3uiv(this.addr,e)}function fM(i,e){i.uniform4uiv(this.addr,e)}function pM(i,e,t){const n=this.cache,s=e.length,a=ml(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),Yt(n,a));let r;this.type===i.SAMPLER_2D_SHADOW?r=gl(xm):r=vm;for(let o=0;o!==s;++o)t.setTexture2D(e[o]||r,a[o])}function mM(i,e,t){const n=this.cache,s=e.length,a=ml(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),Yt(n,a));for(let r=0;r!==s;++r)t.setTexture3D(e[r]||ym,a[r])}function gM(i,e,t){const n=this.cache,s=e.length,a=ml(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),Yt(n,a));let r;this.type===i.SAMPLER_CUBE_SHADOW?r=gl(Sm):r=wm;for(let o=0;o!==s;++o)t.setTextureCube(e[o]||r,a[o])}function bM(i,e,t){const n=this.cache,s=e.length,a=ml(t,s);Kt(n,a)||(i.uniform1iv(this.addr,a),Yt(n,a));for(let r=0;r!==s;++r)t.setTexture2DArray(e[r]||Mm,a[r])}function _M(i){switch(i){case 5126:return QS;case 35664:return eM;case 35665:return tM;case 35666:return nM;case 35674:return iM;case 35675:return sM;case 35676:return aM;case 5124:case 35670:return rM;case 35667:case 35671:return oM;case 35668:case 35672:return lM;case 35669:case 35673:return cM;case 5125:return hM;case 36294:return dM;case 36295:return uM;case 36296:return fM;case 35678:case 36198:case 36298:case 36306:case 35682:return pM;case 35679:case 36299:case 36307:return mM;case 35680:case 36300:case 36308:case 36293:return gM;case 36289:case 36303:case 36311:case 36292:return bM}}class vM{constructor(e,t,n){this.id=e,this.addr=n,this.cache=[],this.type=t.type,this.setValue=ZS(t.type)}}class xM{constructor(e,t,n){this.id=e,this.addr=n,this.cache=[],this.type=t.type,this.size=t.size,this.setValue=_M(t.type)}}class SM{constructor(e){this.id=e,this.seq=[],this.map={}}setValue(e,t,n){const s=this.seq;for(let a=0,r=s.length;a!==r;++a){const o=s[a];o.setValue(e,t[o.id],n)}}}const ic=/(\w+)(\])?(\[|\.)?/g;function mf(i,e){i.seq.push(e),i.map[e.id]=e}function MM(i,e,t){const n=i.name,s=n.length;for(ic.lastIndex=0;;){const a=ic.exec(n),r=ic.lastIndex;let o=a[1];const l=a[2]==="]",c=a[3];if(l&&(o=o|0),c===void 0||c==="["&&r+2===s){mf(t,c===void 0?new vM(o,i,e):new xM(o,i,e));break}else{let d=t.map[o];d===void 0&&(d=new SM(o),mf(t,d)),t=d}}}class Oo{constructor(e,t){this.seq=[],this.map={};const n=e.getProgramParameter(t,e.ACTIVE_UNIFORMS);for(let r=0;r<n;++r){const o=e.getActiveUniform(t,r),l=e.getUniformLocation(t,o.name);MM(o,l,this)}const s=[],a=[];for(const r of this.seq)r.type===e.SAMPLER_2D_SHADOW||r.type===e.SAMPLER_CUBE_SHADOW||r.type===e.SAMPLER_2D_ARRAY_SHADOW?s.push(r):a.push(r);s.length>0&&(this.seq=s.concat(a))}setValue(e,t,n,s){const a=this.map[t];a!==void 0&&a.setValue(e,n,s)}setOptional(e,t,n){const s=t[n];s!==void 0&&this.setValue(e,n,s)}static upload(e,t,n,s){for(let a=0,r=t.length;a!==r;++a){const o=t[a],l=n[o.id];l.needsUpdate!==!1&&o.setValue(e,l.value,s)}}static seqWithValue(e,t){const n=[];for(let s=0,a=e.length;s!==a;++s){const r=e[s];r.id in t&&n.push(r)}return n}}function gf(i,e,t){const n=i.createShader(e);return i.shaderSource(n,t),i.compileShader(n),n}const yM=37297;let wM=0;function TM(i,e){const t=i.split(`
`),n=[],s=Math.max(e-6,0),a=Math.min(e+6,t.length);for(let r=s;r<a;r++){const o=r+1;n.push(`${o===e?">":" "} ${o}: ${t[r]}`)}return n.join(`
`)}const bf=new $e;function EM(i){ct._getMatrix(bf,ct.workingColorSpace,i);const e=`mat3( ${bf.elements.map(t=>t.toFixed(4))} )`;switch(ct.getTransfer(i)){case Yo:return[e,"LinearTransferOETF"];case Mt:return[e,"sRGBTransferOETF"];default:return Oe("WebGLProgram: Unsupported color space: ",i),[e,"LinearTransferOETF"]}}function _f(i,e,t){const n=i.getShaderParameter(e,i.COMPILE_STATUS),a=(i.getShaderInfoLog(e)||"").trim();if(n&&a==="")return"";const r=/ERROR: 0:(\d+)/.exec(a);if(r){const o=parseInt(r[1]);return t.toUpperCase()+`

`+a+`

`+TM(i.getShaderSource(e),o)}else return a}function AM(i,e){const t=EM(e);return[`vec4 ${i}( vec4 value ) {`,`	return ${t[1]}( vec4( ${t[0]} * value.rgb, value.a ) );`,"}"].join(`
`)}const RM={[Cp]:"Linear",[Pp]:"Reinhard",[Dp]:"Cineon",[hl]:"ACESFilmic",[Kh]:"AgX",[Ip]:"Neutral",[Lp]:"Custom"};function CM(i,e){const t=RM[e];return t===void 0?(Oe("WebGLProgram: Unsupported toneMapping:",e),"vec3 "+i+"( vec3 color ) { return LinearToneMapping( color ); }"):"vec3 "+i+"( vec3 color ) { return "+t+"ToneMapping( color ); }"}const go=new F;function PM(){ct.getLuminanceCoefficients(go);const i=go.x.toFixed(4),e=go.y.toFixed(4),t=go.z.toFixed(4);return["float luminance( const in vec3 rgb ) {",`	const vec3 weights = vec3( ${i}, ${e}, ${t} );`,"	return dot( weights, rgb );","}"].join(`
`)}function DM(i){return[i.extensionClipCullDistance?"#extension GL_ANGLE_clip_cull_distance : require":"",i.extensionMultiDraw?"#extension GL_ANGLE_multi_draw : require":""].filter(er).join(`
`)}function LM(i){const e=[];for(const t in i){const n=i[t];n!==!1&&e.push("#define "+t+" "+n)}return e.join(`
`)}function IM(i,e){const t={},n=i.getProgramParameter(e,i.ACTIVE_ATTRIBUTES);for(let s=0;s<n;s++){const a=i.getActiveAttrib(e,s),r=a.name;let o=1;a.type===i.FLOAT_MAT2&&(o=2),a.type===i.FLOAT_MAT3&&(o=3),a.type===i.FLOAT_MAT4&&(o=4),t[r]={type:a.type,location:i.getAttribLocation(e,r),locationSize:o}}return t}function er(i){return i!==""}function vf(i,e){const t=e.numSpotLightShadows+e.numSpotLightMaps-e.numSpotLightShadowsWithMaps;return i.replace(/NUM_SUN_LIGHTS/g,e.numSunLights).replace(/NUM_DIR_LIGHTS/g,e.numDirLights).replace(/NUM_SPOT_LIGHTS/g,e.numSpotLights).replace(/NUM_SPOT_LIGHT_MAPS/g,e.numSpotLightMaps).replace(/NUM_SPOT_LIGHT_COORDS/g,t).replace(/NUM_RECT_AREA_LIGHTS/g,e.numRectAreaLights).replace(/NUM_POINT_LIGHTS/g,e.numPointLights).replace(/NUM_HEMI_LIGHTS/g,e.numHemiLights).replace(/NUM_SUN_LIGHT_SHADOWS/g,e.numSunLightShadows).replace(/NUM_DIR_LIGHT_SHADOWS/g,e.numDirLightShadows).replace(/NUM_SPOT_LIGHT_SHADOWS_WITH_MAPS/g,e.numSpotLightShadowsWithMaps).replace(/NUM_SPOT_LIGHT_SHADOWS/g,e.numSpotLightShadows).replace(/NUM_POINT_LIGHT_SHADOWS/g,e.numPointLightShadows).replace(/NUM_LIGHT_PROBE_GRIDS/g,e.numLightProbeGrids)}function xf(i,e){return i.replace(/NUM_CLIPPING_PLANES/g,e.numClippingPlanes).replace(/UNION_CLIPPING_PLANES/g,e.numClippingPlanes-e.numClipIntersection)}const NM=/^[ \t]*#include +<([\w\d./]+)>/gm;function wh(i){return i.replace(NM,FM)}function FM(i,e){const t=tt[e];if(t===void 0)throw new Error("THREE.WebGLProgram: Can not resolve #include <"+e+">");return wh(t)}const UM=/#pragma unroll_loop_start\s+for\s*\(\s*int\s+i\s*=\s*(\d+)\s*;\s*i\s*<\s*(\d+)\s*;\s*i\s*\+\+\s*\)\s*{([\s\S]+?)}\s+#pragma unroll_loop_end/g;function Sf(i){return i.replace(UM,OM)}function OM(i,e,t,n){let s="";for(let a=parseInt(e);a<parseInt(t);a++)s+=n.replace(/\[\s*i\s*\]/g,"[ "+a+" ]").replace(/UNROLLED_LOOP_INDEX/g,a);return s}function Mf(i){let e=`precision ${i.precision} float;
	precision ${i.precision} int;
	precision ${i.precision} sampler2D;
	precision ${i.precision} samplerCube;
	precision ${i.precision} sampler3D;
	precision ${i.precision} sampler2DArray;
	precision ${i.precision} sampler2DShadow;
	precision ${i.precision} samplerCubeShadow;
	precision ${i.precision} sampler2DArrayShadow;
	precision ${i.precision} isampler2D;
	precision ${i.precision} isampler3D;
	precision ${i.precision} isamplerCube;
	precision ${i.precision} isampler2DArray;
	precision ${i.precision} usampler2D;
	precision ${i.precision} usampler3D;
	precision ${i.precision} usamplerCube;
	precision ${i.precision} usampler2DArray;
	`;return i.precision==="highp"?e+=`
#define HIGH_PRECISION`:i.precision==="mediump"?e+=`
#define MEDIUM_PRECISION`:i.precision==="lowp"&&(e+=`
#define LOW_PRECISION`),e}const kM={[rr]:"SHADOWMAP_TYPE_PCF",[Ja]:"SHADOWMAP_TYPE_VSM"};function BM(i){return kM[i.shadowMapType]||"SHADOWMAP_TYPE_BASIC"}const zM={[br]:"ENVMAP_MODE_REFRACTION"};function GM(i){return i.envMap===!1?"ENVMAP_MODE_REFLECTION":zM[i.envMapMode]||"ENVMAP_MODE_REFLECTION"}const HM={[Rp]:"ENVMAP_BLENDING_MULTIPLY",[P1]:"ENVMAP_BLENDING_MIX",[D1]:"ENVMAP_BLENDING_ADD"};function VM(i){return i.envMap===!1?"ENVMAP_BLENDING_NONE":HM[i.combine]||"ENVMAP_BLENDING_NONE"}function WM(i,e,t,n){const s=i.getContext(),a=t.defines;let r=t.vertexShader,o=t.fragmentShader;const l=BM(t),c=t.envMapPMREM===!0?"ENVMAP_TYPE_PMREM":"ENVMAP_TYPE_CUBE",h=GM(t),d=VM(t),u=DM(t),f=LM(a),g=s.createProgram();let v,m,p=t.glslVersion?"#version "+t.glslVersion+`
`:"";t.isRawShaderMaterial?(v=["#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f].filter(er).join(`
`),v.length>0&&(v+=`
`),m=["#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f].filter(er).join(`
`),m.length>0&&(m+=`
`)):(v=[Mf(t),"#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f,t.extensionClipCullDistance?"#define USE_CLIP_DISTANCE":"",t.batching?"#define USE_BATCHING":"",t.batchingColor?"#define USE_BATCHING_COLOR":"",t.instancing?"#define USE_INSTANCING":"",t.instancingColor?"#define USE_INSTANCING_COLOR":"",t.instancingMorph?"#define USE_INSTANCING_MORPH":"",t.useFog&&t.fog?"#define USE_FOG":"",t.useFog&&t.fogExp2?"#define FOG_EXP2":"",t.map?"#define USE_MAP":"",t.envMap?"#define USE_ENVMAP":"",t.envMap?"#define "+h:"",t.lightMap?"#define USE_LIGHTMAP":"",t.aoMap?"#define USE_AOMAP":"",t.bumpMap?"#define USE_BUMPMAP":"",t.normalMap?"#define USE_NORMALMAP":"",t.normalMapObjectSpace?"#define USE_NORMALMAP_OBJECTSPACE":"",t.normalMapTangentSpace?"#define USE_NORMALMAP_TANGENTSPACE":"",t.displacementMap?"#define USE_DISPLACEMENTMAP":"",t.emissiveMap?"#define USE_EMISSIVEMAP":"",t.anisotropy?"#define USE_ANISOTROPY":"",t.anisotropyMap?"#define USE_ANISOTROPYMAP":"",t.clearcoatMap?"#define USE_CLEARCOATMAP":"",t.clearcoatRoughnessMap?"#define USE_CLEARCOAT_ROUGHNESSMAP":"",t.clearcoatNormalMap?"#define USE_CLEARCOAT_NORMALMAP":"",t.diffuseRoughnessMap?"#define USE_DIFFUSE_ROUGHNESSMAP":"",t.iridescenceMap?"#define USE_IRIDESCENCEMAP":"",t.iridescenceThicknessMap?"#define USE_IRIDESCENCE_THICKNESSMAP":"",t.specularMap?"#define USE_SPECULARMAP":"",t.specularColorMap?"#define USE_SPECULAR_COLORMAP":"",t.specularIntensityMap?"#define USE_SPECULAR_INTENSITYMAP":"",t.roughnessMap?"#define USE_ROUGHNESSMAP":"",t.metalnessMap?"#define USE_METALNESSMAP":"",t.alphaMap?"#define USE_ALPHAMAP":"",t.alphaHash?"#define USE_ALPHAHASH":"",t.transmission?"#define USE_TRANSMISSION":"",t.transmissionMap?"#define USE_TRANSMISSIONMAP":"",t.thicknessMap?"#define USE_THICKNESSMAP":"",t.sheenColorMap?"#define USE_SHEEN_COLORMAP":"",t.sheenRoughnessMap?"#define USE_SHEEN_ROUGHNESSMAP":"",t.mapUv?"#define MAP_UV "+t.mapUv:"",t.alphaMapUv?"#define ALPHAMAP_UV "+t.alphaMapUv:"",t.lightMapUv?"#define LIGHTMAP_UV "+t.lightMapUv:"",t.aoMapUv?"#define AOMAP_UV "+t.aoMapUv:"",t.emissiveMapUv?"#define EMISSIVEMAP_UV "+t.emissiveMapUv:"",t.bumpMapUv?"#define BUMPMAP_UV "+t.bumpMapUv:"",t.normalMapUv?"#define NORMALMAP_UV "+t.normalMapUv:"",t.displacementMapUv?"#define DISPLACEMENTMAP_UV "+t.displacementMapUv:"",t.metalnessMapUv?"#define METALNESSMAP_UV "+t.metalnessMapUv:"",t.roughnessMapUv?"#define ROUGHNESSMAP_UV "+t.roughnessMapUv:"",t.anisotropyMapUv?"#define ANISOTROPYMAP_UV "+t.anisotropyMapUv:"",t.clearcoatMapUv?"#define CLEARCOATMAP_UV "+t.clearcoatMapUv:"",t.clearcoatNormalMapUv?"#define CLEARCOAT_NORMALMAP_UV "+t.clearcoatNormalMapUv:"",t.clearcoatRoughnessMapUv?"#define CLEARCOAT_ROUGHNESSMAP_UV "+t.clearcoatRoughnessMapUv:"",t.diffuseRoughnessMapUv?"#define DIFFUSE_ROUGHNESSMAP_UV "+t.diffuseRoughnessMapUv:"",t.iridescenceMapUv?"#define IRIDESCENCEMAP_UV "+t.iridescenceMapUv:"",t.iridescenceThicknessMapUv?"#define IRIDESCENCE_THICKNESSMAP_UV "+t.iridescenceThicknessMapUv:"",t.sheenColorMapUv?"#define SHEEN_COLORMAP_UV "+t.sheenColorMapUv:"",t.sheenRoughnessMapUv?"#define SHEEN_ROUGHNESSMAP_UV "+t.sheenRoughnessMapUv:"",t.specularMapUv?"#define SPECULARMAP_UV "+t.specularMapUv:"",t.specularColorMapUv?"#define SPECULAR_COLORMAP_UV "+t.specularColorMapUv:"",t.specularIntensityMapUv?"#define SPECULAR_INTENSITYMAP_UV "+t.specularIntensityMapUv:"",t.transmissionMapUv?"#define TRANSMISSIONMAP_UV "+t.transmissionMapUv:"",t.thicknessMapUv?"#define THICKNESSMAP_UV "+t.thicknessMapUv:"",t.vertexTangents&&t.flatShading===!1?"#define USE_TANGENT":"",t.vertexNormals?"#define HAS_NORMAL":"",t.vertexColors?"#define USE_COLOR":"",t.vertexAlphas?"#define USE_COLOR_ALPHA":"",t.vertexUv1s?"#define USE_UV1":"",t.vertexUv2s?"#define USE_UV2":"",t.vertexUv3s?"#define USE_UV3":"",t.pointsUvs?"#define USE_POINTS_UV":"",t.flatShading?"#define FLAT_SHADED":"",t.skinning?"#define USE_SKINNING":"",t.morphTargets?"#define USE_MORPHTARGETS":"",t.morphNormals&&t.flatShading===!1?"#define USE_MORPHNORMALS":"",t.morphColors?"#define USE_MORPHCOLORS":"",t.morphTargetsCount>0?"#define MORPHTARGETS_TEXTURE_STRIDE "+t.morphTextureStride:"",t.morphTargetsCount>0?"#define MORPHTARGETS_COUNT "+t.morphTargetsCount:"",t.doubleSided?"#define DOUBLE_SIDED":"",t.flipSided?"#define FLIP_SIDED":"",t.shadowMapEnabled?"#define USE_SHADOWMAP":"",t.shadowMapEnabled?"#define "+l:"",t.sizeAttenuation?"#define USE_SIZEATTENUATION":"",t.numLightProbes>0?"#define USE_LIGHT_PROBES":"",t.logarithmicDepthBuffer?"#define USE_LOGARITHMIC_DEPTH_BUFFER":"",t.reversedDepthBuffer?"#define USE_REVERSED_DEPTH_BUFFER":"","uniform mat4 modelMatrix;","uniform mat4 modelViewMatrix;","uniform mat4 projectionMatrix;","uniform mat4 viewMatrix;","uniform mat3 normalMatrix;","uniform vec3 cameraPosition;","uniform bool isOrthographic;","#ifdef USE_INSTANCING","	attribute mat4 instanceMatrix;","#endif","#ifdef USE_INSTANCING_COLOR","	attribute vec3 instanceColor;","#endif","#ifdef USE_INSTANCING_MORPH","	uniform sampler2D morphTexture;","#endif","attribute vec3 position;","attribute vec3 normal;","attribute vec2 uv;","#ifdef USE_UV1","	attribute vec2 uv1;","#endif","#ifdef USE_UV2","	attribute vec2 uv2;","#endif","#ifdef USE_UV3","	attribute vec2 uv3;","#endif","#ifdef USE_TANGENT","	attribute vec4 tangent;","#endif","#if defined( USE_COLOR_ALPHA )","	attribute vec4 color;","#elif defined( USE_COLOR )","	attribute vec3 color;","#endif","#ifdef USE_SKINNING","	attribute vec4 skinIndex;","	attribute vec4 skinWeight;","#endif",`
`].filter(er).join(`
`),m=[Mf(t),"#define SHADER_TYPE "+t.shaderType,"#define SHADER_NAME "+t.shaderName,f,t.useFog&&t.fog?"#define USE_FOG":"",t.useFog&&t.fogExp2?"#define FOG_EXP2":"",t.alphaToCoverage?"#define ALPHA_TO_COVERAGE":"",t.map?"#define USE_MAP":"",t.matcap?"#define USE_MATCAP":"",t.envMap?"#define USE_ENVMAP":"",t.envMap?"#define "+c:"",t.envMap?"#define "+h:"",t.envMap?"#define "+d:"",t.envMapPMREM?"#define ENVMAP_MAX_LOD "+t.envMapMaxLod+".0":"",t.envMapPMREM?"#define ENVMAP_SIZE "+t.envMapSize+".0":"",t.lightMap?"#define USE_LIGHTMAP":"",t.aoMap?"#define USE_AOMAP":"",t.bumpMap?"#define USE_BUMPMAP":"",t.normalMap?"#define USE_NORMALMAP":"",t.normalMapObjectSpace?"#define USE_NORMALMAP_OBJECTSPACE":"",t.normalMapTangentSpace?"#define USE_NORMALMAP_TANGENTSPACE":"",t.packedNormalMap?"#define USE_PACKED_NORMALMAP":"",t.emissiveMap?"#define USE_EMISSIVEMAP":"",t.anisotropy?"#define USE_ANISOTROPY":"",t.anisotropyMap?"#define USE_ANISOTROPYMAP":"",t.clearcoat?"#define USE_CLEARCOAT":"",t.clearcoatMap?"#define USE_CLEARCOATMAP":"",t.clearcoatRoughnessMap?"#define USE_CLEARCOAT_ROUGHNESSMAP":"",t.clearcoatNormalMap?"#define USE_CLEARCOAT_NORMALMAP":"",t.diffuseRoughness?"#define USE_DIFFUSE_ROUGHNESS":"",t.diffuseRoughnessMap?"#define USE_DIFFUSE_ROUGHNESSMAP":"",t.dispersion?"#define USE_DISPERSION":"",t.retroreflection?"#define USE_RETROREFLECTION":"",t.iridescence?"#define USE_IRIDESCENCE":"",t.iridescenceMap?"#define USE_IRIDESCENCEMAP":"",t.iridescenceThicknessMap?"#define USE_IRIDESCENCE_THICKNESSMAP":"",t.specularMap?"#define USE_SPECULARMAP":"",t.specularColorMap?"#define USE_SPECULAR_COLORMAP":"",t.specularIntensityMap?"#define USE_SPECULAR_INTENSITYMAP":"",t.roughnessMap?"#define USE_ROUGHNESSMAP":"",t.metalnessMap?"#define USE_METALNESSMAP":"",t.alphaMap?"#define USE_ALPHAMAP":"",t.alphaTest?"#define USE_ALPHATEST":"",t.alphaHash?"#define USE_ALPHAHASH":"",t.sheen?"#define USE_SHEEN":"",t.sheenColorMap?"#define USE_SHEEN_COLORMAP":"",t.sheenRoughnessMap?"#define USE_SHEEN_ROUGHNESSMAP":"",t.transmission?"#define USE_TRANSMISSION":"",t.transmissionMap?"#define USE_TRANSMISSIONMAP":"",t.thicknessMap?"#define USE_THICKNESSMAP":"",t.vertexTangents&&t.flatShading===!1?"#define USE_TANGENT":"",t.vertexColors||t.instancingColor?"#define USE_COLOR":"",t.vertexAlphas||t.batchingColor?"#define USE_COLOR_ALPHA":"",t.vertexUv1s?"#define USE_UV1":"",t.vertexUv2s?"#define USE_UV2":"",t.vertexUv3s?"#define USE_UV3":"",t.pointsUvs?"#define USE_POINTS_UV":"",t.gradientMap?"#define USE_GRADIENTMAP":"",t.flatShading?"#define FLAT_SHADED":"",t.doubleSided?"#define DOUBLE_SIDED":"",t.flipSided?"#define FLIP_SIDED":"",t.shadowMapEnabled?"#define USE_SHADOWMAP":"",t.shadowMapEnabled?"#define "+l:"",t.premultipliedAlpha?"#define PREMULTIPLIED_ALPHA":"",t.numLightProbes>0?"#define USE_LIGHT_PROBES":"",t.decodeVideoTexture?"#define DECODE_VIDEO_TEXTURE":"",t.decodeVideoTextureEmissive?"#define DECODE_VIDEO_TEXTURE_EMISSIVE":"",t.logarithmicDepthBuffer?"#define USE_LOGARITHMIC_DEPTH_BUFFER":"",t.reversedDepthBuffer?"#define USE_REVERSED_DEPTH_BUFFER":"","uniform mat4 viewMatrix;","uniform vec3 cameraPosition;","uniform bool isOrthographic;",t.toneMapping!==Wi?"#define TONE_MAPPING":"",t.toneMapping!==Wi?tt.tonemapping_pars_fragment:"",t.toneMapping!==Wi?CM("toneMapping",t.toneMapping):"",t.dithering?"#define DITHERING":"",t.opaque?"#define OPAQUE":"",tt.colorspace_pars_fragment,AM("linearToOutputTexel",t.outputColorSpace),PM(),t.useDepthPacking?"#define DEPTH_PACKING "+t.depthPacking:"",`
`].filter(er).join(`
`)),r=wh(r),r=vf(r,t),r=xf(r,t),o=wh(o),o=vf(o,t),o=xf(o,t),r=Sf(r),o=Sf(o),t.isRawShaderMaterial!==!0&&(p=`#version 300 es
`,v=[u,"#define attribute in","#define varying out","#define texture2D texture"].join(`
`)+`
`+v,m=["#define varying in",t.glslVersion===uu?"":"layout(location = 0) out highp vec4 pc_fragColor;",t.glslVersion===uu?"":"#define gl_FragColor pc_fragColor","#define gl_FragDepthEXT gl_FragDepth","#define texture2D texture","#define textureCube texture","#define texture2DProj textureProj","#define texture2DLodEXT textureLod","#define texture2DProjLodEXT textureProjLod","#define textureCubeLodEXT textureLod","#define texture2DGradEXT textureGrad","#define texture2DProjGradEXT textureProjGrad","#define textureCubeGradEXT textureGrad"].join(`
`)+`
`+m);const _=p+v+r,M=p+m+o,x=gf(s,s.VERTEX_SHADER,_),E=gf(s,s.FRAGMENT_SHADER,M);s.attachShader(g,x),s.attachShader(g,E),t.index0AttributeName!==void 0?s.bindAttribLocation(g,0,t.index0AttributeName):t.hasPositionAttribute===!0&&s.bindAttribLocation(g,0,"position"),s.linkProgram(g);function T(R){if(i.debug.checkShaderErrors){const C=s.getProgramInfoLog(g)||"",I=s.getShaderInfoLog(x)||"",O=s.getShaderInfoLog(E)||"",P=C.trim(),z=I.trim(),G=O.trim();let B=!0,ne=!0;if(s.getProgramParameter(g,s.LINK_STATUS)===!1)if(B=!1,typeof i.debug.onShaderError=="function")i.debug.onShaderError(s,g,x,E);else{const W=_f(s,x,"vertex"),j=_f(s,E,"fragment");qe("WebGLProgram: Shader Error "+s.getError()+" - VALIDATE_STATUS "+s.getProgramParameter(g,s.VALIDATE_STATUS)+`

Material Name: `+R.name+`
Material Type: `+R.type+`

Program Info Log: `+P+`
`+W+`
`+j)}else P!==""?Oe("WebGLProgram: Program Info Log:",P):(z===""||G==="")&&(ne=!1);ne&&(R.diagnostics={runnable:B,programLog:P,vertexShader:{log:z,prefix:v},fragmentShader:{log:G,prefix:m}})}s.deleteShader(x),s.deleteShader(E),b=new Oo(s,g),S=IM(s,g)}let b;this.getUniforms=function(){return b===void 0&&T(this),b};let S;this.getAttributes=function(){return S===void 0&&T(this),S};let D=t.rendererExtensionParallelShaderCompile===!1;return this.isReady=function(){return D===!1&&(D=s.getProgramParameter(g,yM)),D},this.destroy=function(){n.releaseStatesOfProgram(this),s.deleteProgram(g),this.program=void 0},this.type=t.shaderType,this.name=t.shaderName,this.id=wM++,this.cacheKey=e,this.usedTimes=1,this.program=g,this.vertexShader=x,this.fragmentShader=E,this}let qM=0;class XM{constructor(){this.shaderCache=new Map,this.materialCache=new Map}update(e,t,n){const s=this._getShaderCacheForMaterial(e);return s.has(t)===!1&&(s.add(t),t.usedTimes++),s.has(n)===!1&&(s.add(n),n.usedTimes++),this}remove(e){const t=this.materialCache.get(e);for(const n of t)n.usedTimes--,n.usedTimes===0&&this.shaderCache.delete(n.code);return this.materialCache.delete(e),this}getVertexShaderStage(e){return this._getShaderStage(e.vertexShader)}getFragmentShaderStage(e){return this._getShaderStage(e.fragmentShader)}dispose(){this.shaderCache.clear(),this.materialCache.clear()}_getShaderCacheForMaterial(e){const t=this.materialCache;let n=t.get(e);return n===void 0&&(n=new Set,t.set(e,n)),n}_getShaderStage(e){const t=this.shaderCache;let n=t.get(e);return n===void 0&&(n=new jM(e),t.set(e,n)),n}}class jM{constructor(e){this.id=qM++,this.code=e,this.usedTimes=0}}function KM(i){return i===Ls||i===Xo||i===jo}function YM(i,e,t,n,s,a){const r=new rd,o=new XM,l=new Set,c=[],h=new Map,d=n.logarithmicDepthBuffer,u={MeshDepthMaterial:"depth",MeshDistanceMaterial:"distance",MeshNormalMaterial:"normal",MeshBasicMaterial:"basic",MeshLambertMaterial:"lambert",MeshPhongMaterial:"phong",MeshToonMaterial:"toon",MeshStandardMaterial:"physical",MeshPhysicalMaterial:"physical",MeshMatcapMaterial:"matcap",LineBasicMaterial:"basic",LineDashedMaterial:"dashed",PointsMaterial:"points",ShadowMaterial:"shadow",SpriteMaterial:"sprite"};function f(b){return l.add(b),b===0?"uv":`uv${b}`}function g(b,S,D,R,C,I){const O=R.fog,P=C.geometry,z=b.isMeshStandardMaterial||b.isMeshLambertMaterial||b.isMeshPhongMaterial?R.environment:null,G=b.isMeshStandardMaterial||b.isMeshLambertMaterial&&!b.envMap||b.isMeshPhongMaterial&&!b.envMap,B=e.get(b.envMap||z,G),ne=u[b.type];let W=n.precision;b.precision!==null&&(W=n.getMaxPrecision(b.precision),W!==b.precision&&Oe("WebGLProgram.getParameters:",b.precision,"not supported, using",W,"instead."));const j=P.morphAttributes.position||P.morphAttributes.normal||P.morphAttributes.color,ee=j!==void 0?j.length:0;let de=0;P.morphAttributes.position!==void 0&&(de=1),P.morphAttributes.normal!==void 0&&(de=2),P.morphAttributes.color!==void 0&&(de=3);let Ae,K,fe,Se;if(ne){const _e=hi[ne];Ae=_e.vertexShader,K=_e.fragmentShader}else{Ae=b.vertexShader,K=b.fragmentShader;const _e=o.getVertexShaderStage(b),St=o.getFragmentShaderStage(b);o.update(b,_e,St),fe=_e.id,Se=St.id}const Re=i.getRenderTarget(),le=i.state.buffers.depth.getReversed(),Ue=C.isInstancedMesh===!0,ft=C.isBatchedMesh===!0,ke=!!b.map,at=!!b.matcap,ot=!!B,ie=ot&&B.isPMREMTexture===!0,we=!!b.aoMap,Me=!!b.lightMap,Ze=!!b.bumpMap&&b.wireframe===!1,Ke=!!b.normalMap,wt=!!b.displacementMap,Ye=!!b.emissiveMap,pt=!!b.metalnessMap,lt=!!b.roughnessMap,te=b.anisotropy>0,L=b.clearcoat>0,Ee=b.diffuseRoughness>0,ze=b.dispersion>0,Ne=b.retroreflectivity>0,se=b.iridescence>0,mt=b.sheen>0,Fe=b.transmission>0,Pe=te&&!!b.anisotropyMap,A=L&&!!b.clearcoatMap,y=L&&!!b.clearcoatNormalMap,H=L&&!!b.clearcoatRoughnessMap,ae=Ee&&!!b.diffuseRoughnessMap,Q=se&&!!b.iridescenceMap,oe=se&&!!b.iridescenceThicknessMap,ue=mt&&!!b.sheenColorMap,Y=mt&&!!b.sheenRoughnessMap,$=!!b.specularMap,ce=!!b.specularColorMap,N=!!b.specularIntensityMap,Z=Fe&&!!b.transmissionMap,J=Fe&&!!b.thicknessMap,me=!!b.gradientMap,he=!!b.alphaMap,pe=b.alphaTest>0,Be=!!b.alphaHash,et=!!b.extensions;let re=Wi;b.toneMapped&&(Re===null||Re.isXRRenderTarget===!0)&&(re=i.toneMapping);const We=ie?B.isCompressedCubeTexture?B.image[0].mipmaps:B.mipmaps:null,Qe={shaderID:ne,shaderType:b.type,shaderName:b.name,vertexShader:Ae,fragmentShader:K,defines:b.defines,customVertexShaderID:fe,customFragmentShaderID:Se,isRawShaderMaterial:b.isRawShaderMaterial===!0,glslVersion:b.glslVersion,precision:W,batching:ft,batchingColor:ft&&C._colorsTexture!==null,instancing:Ue,instancingColor:Ue&&C.instanceColor!==null,instancingMorph:Ue&&C.morphTexture!==null,outputColorSpace:Re===null?i.outputColorSpace:Re.isXRRenderTarget===!0?Re.texture.colorSpace:ct.workingColorSpace,alphaToCoverage:!!b.alphaToCoverage,map:ke,matcap:at,envMap:ot,envMapMode:ot&&B.mapping,envMapPMREM:ie,envMapMaxLod:ie?We.length-1:null,envMapSize:ie?We[0].width:null,aoMap:we,lightMap:Me,bumpMap:Ze,normalMap:Ke,displacementMap:wt,emissiveMap:Ye,normalMapObjectSpace:Ke&&b.normalMapType===U1,normalMapTangentSpace:Ke&&b.normalMapType===Ko,packedNormalMap:Ke&&b.normalMapType===Ko&&KM(b.normalMap.format),metalnessMap:pt,roughnessMap:lt,anisotropy:te,anisotropyMap:Pe,clearcoat:L,clearcoatMap:A,clearcoatNormalMap:y,clearcoatRoughnessMap:H,diffuseRoughness:Ee,diffuseRoughnessMap:ae,dispersion:ze,retroreflection:Ne,iridescence:se,iridescenceMap:Q,iridescenceThicknessMap:oe,sheen:mt,sheenColorMap:ue,sheenRoughnessMap:Y,specularMap:$,specularColorMap:ce,specularIntensityMap:N,transmission:Fe,transmissionMap:Z,thicknessMap:J,gradientMap:me,opaque:b.transparent===!1&&b.blending===or&&b.alphaToCoverage===!1,alphaMap:he,alphaTest:pe,alphaHash:Be,combine:b.combine,mapUv:ke&&f(b.map.channel),aoMapUv:we&&f(b.aoMap.channel),lightMapUv:Me&&f(b.lightMap.channel),bumpMapUv:Ze&&f(b.bumpMap.channel),normalMapUv:Ke&&f(b.normalMap.channel),displacementMapUv:wt&&f(b.displacementMap.channel),emissiveMapUv:Ye&&f(b.emissiveMap.channel),metalnessMapUv:pt&&f(b.metalnessMap.channel),roughnessMapUv:lt&&f(b.roughnessMap.channel),anisotropyMapUv:Pe&&f(b.anisotropyMap.channel),clearcoatMapUv:A&&f(b.clearcoatMap.channel),clearcoatNormalMapUv:y&&f(b.clearcoatNormalMap.channel),clearcoatRoughnessMapUv:H&&f(b.clearcoatRoughnessMap.channel),diffuseRoughnessMapUv:ae&&f(b.diffuseRoughnessMap.channel),iridescenceMapUv:Q&&f(b.iridescenceMap.channel),iridescenceThicknessMapUv:oe&&f(b.iridescenceThicknessMap.channel),sheenColorMapUv:ue&&f(b.sheenColorMap.channel),sheenRoughnessMapUv:Y&&f(b.sheenRoughnessMap.channel),specularMapUv:$&&f(b.specularMap.channel),specularColorMapUv:ce&&f(b.specularColorMap.channel),specularIntensityMapUv:N&&f(b.specularIntensityMap.channel),transmissionMapUv:Z&&f(b.transmissionMap.channel),thicknessMapUv:J&&f(b.thicknessMap.channel),alphaMapUv:he&&f(b.alphaMap.channel),vertexTangents:!!P.attributes.tangent&&(Ke||te),vertexNormals:!!P.attributes.normal,vertexColors:b.vertexColors,vertexAlphas:b.vertexColors===!0&&!!P.attributes.color&&P.attributes.color.itemSize===4,pointsUvs:C.isPoints===!0&&!!P.attributes.uv&&(ke||he),fog:!!O,useFog:b.fog===!0,fogExp2:!!O&&O.isFogExp2,flatShading:b.wireframe===!1&&(b.flatShading===!0||P.attributes.normal===void 0&&Ke===!1&&(b.isMeshLambertMaterial||b.isMeshPhongMaterial||b.isMeshStandardMaterial||b.isMeshPhysicalMaterial)),sizeAttenuation:b.sizeAttenuation===!0,logarithmicDepthBuffer:d,reversedDepthBuffer:le,skinning:C.isSkinnedMesh===!0,hasPositionAttribute:P.attributes.position!==void 0,morphTargets:P.morphAttributes.position!==void 0,morphNormals:P.morphAttributes.normal!==void 0,morphColors:P.morphAttributes.color!==void 0,morphTargetsCount:ee,morphTextureStride:de,numSunLights:S.sun.length,numDirLights:S.directional.length,numPointLights:S.point.length,numSpotLights:S.spot.length,numSpotLightMaps:S.spotLightMap.length,numRectAreaLights:S.rectArea.length,numHemiLights:S.hemi.length,numSunLightShadows:S.sunShadowMap.length,numDirLightShadows:S.directionalShadowMap.length,numPointLightShadows:S.pointShadowMap.length,numSpotLightShadows:S.spotShadowMap.length,numSpotLightShadowsWithMaps:S.numSpotLightShadowsWithMaps,numLightProbes:S.numLightProbes,numLightProbeGrids:I.filter(_e=>_e.texture!==null).length,numClippingPlanes:a.numPlanes,numClipIntersection:a.numIntersection,dithering:b.dithering,shadowMapEnabled:i.shadowMap.enabled&&D.length>0,shadowMapType:i.shadowMap.type,toneMapping:re,decodeVideoTexture:ke&&b.map.isVideoTexture===!0&&ct.getTransfer(b.map.colorSpace)===Mt,decodeVideoTextureEmissive:Ye&&b.emissiveMap.isVideoTexture===!0&&ct.getTransfer(b.emissiveMap.colorSpace)===Mt,premultipliedAlpha:b.premultipliedAlpha,doubleSided:b.side===In,flipSided:b.side===yn,useDepthPacking:b.depthPacking>=0,depthPacking:b.depthPacking||0,index0AttributeName:b.index0AttributeName,extensionClipCullDistance:et&&b.extensions.clipCullDistance===!0&&t.has("WEBGL_clip_cull_distance"),extensionMultiDraw:(et&&b.extensions.multiDraw===!0||ft)&&t.has("WEBGL_multi_draw"),rendererExtensionParallelShaderCompile:t.has("KHR_parallel_shader_compile"),customProgramCacheKey:b.customProgramCacheKey()};return Qe.vertexUv1s=l.has(1),Qe.vertexUv2s=l.has(2),Qe.vertexUv3s=l.has(3),l.clear(),Qe}function v(b){const S=[];if(b.shaderID?S.push(b.shaderID):(S.push(b.customVertexShaderID),S.push(b.customFragmentShaderID)),b.defines!==void 0)for(const D in b.defines)S.push(D),S.push(b.defines[D]);return b.isRawShaderMaterial===!1&&(m(S,b),p(S,b),S.push(i.outputColorSpace)),S.push(b.customProgramCacheKey),S.join()}function m(b,S){b.push(S.precision),b.push(S.outputColorSpace),b.push(S.envMapMode),b.push(S.envMapPMREM),b.push(S.envMapMaxLod),b.push(S.envMapSize),b.push(S.mapUv),b.push(S.alphaMapUv),b.push(S.lightMapUv),b.push(S.aoMapUv),b.push(S.bumpMapUv),b.push(S.normalMapUv),b.push(S.displacementMapUv),b.push(S.emissiveMapUv),b.push(S.metalnessMapUv),b.push(S.roughnessMapUv),b.push(S.anisotropyMapUv),b.push(S.clearcoatMapUv),b.push(S.clearcoatNormalMapUv),b.push(S.clearcoatRoughnessMapUv),b.push(S.diffuseRoughnessMapUv),b.push(S.iridescenceMapUv),b.push(S.iridescenceThicknessMapUv),b.push(S.sheenColorMapUv),b.push(S.sheenRoughnessMapUv),b.push(S.specularMapUv),b.push(S.specularColorMapUv),b.push(S.specularIntensityMapUv),b.push(S.transmissionMapUv),b.push(S.thicknessMapUv),b.push(S.combine),b.push(S.fogExp2),b.push(S.sizeAttenuation),b.push(S.morphTargetsCount),b.push(S.numSunLights),b.push(S.numDirLights),b.push(S.numPointLights),b.push(S.numSpotLights),b.push(S.numSpotLightMaps),b.push(S.numHemiLights),b.push(S.numRectAreaLights),b.push(S.numSunLightShadows),b.push(S.numDirLightShadows),b.push(S.numPointLightShadows),b.push(S.numSpotLightShadows),b.push(S.numSpotLightShadowsWithMaps),b.push(S.numLightProbes),b.push(S.numLightProbeGrids),b.push(S.shadowMapType),b.push(S.toneMapping),b.push(S.numClippingPlanes),b.push(S.numClipIntersection),b.push(S.depthPacking)}function p(b,S){r.disableAll(),S.instancing&&r.enable(0),S.instancingColor&&r.enable(1),S.instancingMorph&&r.enable(2),S.matcap&&r.enable(3),S.envMap&&r.enable(4),S.normalMapObjectSpace&&r.enable(5),S.normalMapTangentSpace&&r.enable(6),S.clearcoat&&r.enable(7),S.iridescence&&r.enable(8),S.alphaTest&&r.enable(9),S.vertexColors&&r.enable(10),S.vertexAlphas&&r.enable(11),S.vertexUv1s&&r.enable(12),S.vertexUv2s&&r.enable(13),S.vertexUv3s&&r.enable(14),S.vertexTangents&&r.enable(15),S.anisotropy&&r.enable(16),S.alphaHash&&r.enable(17),S.batching&&r.enable(18),S.dispersion&&r.enable(19),S.retroreflection&&r.enable(24),S.diffuseRoughness&&r.enable(25),S.batchingColor&&r.enable(20),S.gradientMap&&r.enable(21),S.packedNormalMap&&r.enable(22),S.vertexNormals&&r.enable(23),b.push(r.mask),r.disableAll(),S.fog&&r.enable(0),S.useFog&&r.enable(1),S.flatShading&&r.enable(2),S.logarithmicDepthBuffer&&r.enable(3),S.reversedDepthBuffer&&r.enable(4),S.skinning&&r.enable(5),S.morphTargets&&r.enable(6),S.morphNormals&&r.enable(7),S.morphColors&&r.enable(8),S.premultipliedAlpha&&r.enable(9),S.shadowMapEnabled&&r.enable(10),S.doubleSided&&r.enable(11),S.flipSided&&r.enable(12),S.useDepthPacking&&r.enable(13),S.dithering&&r.enable(14),S.transmission&&r.enable(15),S.sheen&&r.enable(16),S.opaque&&r.enable(17),S.pointsUvs&&r.enable(18),S.decodeVideoTexture&&r.enable(19),S.decodeVideoTextureEmissive&&r.enable(20),S.alphaToCoverage&&r.enable(21),S.numLightProbeGrids>0&&r.enable(22),S.hasPositionAttribute&&r.enable(23),b.push(r.mask)}function _(b){const S=u[b.type];let D;if(S){const R=hi[S];D=zi.clone(R.uniforms)}else D=b.uniforms;return D}function M(b,S){let D=h.get(S);return D!==void 0?++D.usedTimes:(D=new WM(i,S,b,s),c.push(D),h.set(S,D)),D}function x(b){if(--b.usedTimes===0){const S=c.indexOf(b);c[S]=c[c.length-1],c.pop(),h.delete(b.cacheKey),b.destroy()}}function E(b){o.remove(b)}function T(){o.dispose()}return{getParameters:g,getProgramCacheKey:v,getUniforms:_,acquireProgram:M,releaseProgram:x,releaseShaderCache:E,programs:c,dispose:T}}function JM(){let i=new WeakMap;function e(r){return i.has(r)}function t(r){let o=i.get(r);return o===void 0&&(o={},i.set(r,o)),o}function n(r){i.delete(r)}function s(r,o,l){i.get(r)[o]=l}function a(){i=new WeakMap}return{has:e,get:t,remove:n,update:s,dispose:a}}function $M(i,e){return i.groupOrder!==e.groupOrder?i.groupOrder-e.groupOrder:i.renderOrder!==e.renderOrder?i.renderOrder-e.renderOrder:i.material.id!==e.material.id?i.material.id-e.material.id:i.materialVariant!==e.materialVariant?i.materialVariant-e.materialVariant:i.z!==e.z?i.z-e.z:i.id-e.id}function yf(i,e){return i.groupOrder!==e.groupOrder?i.groupOrder-e.groupOrder:i.renderOrder!==e.renderOrder?i.renderOrder-e.renderOrder:i.z!==e.z?e.z-i.z:i.id-e.id}function wf(){const i=[];let e=0;const t=[],n=[],s=[];function a(){e=0,t.length=0,n.length=0,s.length=0}function r(u){let f=0;return u.isInstancedMesh&&(f+=2),u.isSkinnedMesh&&(f+=1),f}function o(u,f,g,v,m,p){let _=i[e];return _===void 0?(_={id:u.id,object:u,geometry:f,material:g,materialVariant:r(u),groupOrder:v,renderOrder:u.renderOrder,z:m,group:p},i[e]=_):(_.id=u.id,_.object=u,_.geometry=f,_.material=g,_.materialVariant=r(u),_.groupOrder=v,_.renderOrder=u.renderOrder,_.z=m,_.group=p),e++,_}function l(u,f,g,v,m,p,_){_.reversedDepth===!0&&(m=-m);const M=o(u,f,g,v,m,p);g.transmission>0?n.push(M):g.transparent===!0?s.push(M):t.push(M)}function c(u,f,g,v,m,p){const _=o(u,f,g,v,m,p);g.transmission>0?n.unshift(_):g.transparent===!0?s.unshift(_):t.unshift(_)}function h(u,f){t.length>1&&t.sort(u||$M),n.length>1&&n.sort(f||yf),s.length>1&&s.sort(f||yf)}function d(){for(let u=e,f=i.length;u<f;u++){const g=i[u];if(g.id===null)break;g.id=null,g.object=null,g.geometry=null,g.material=null,g.group=null}}return{opaque:t,transmissive:n,transparent:s,init:a,push:l,unshift:c,finish:d,sort:h}}function ZM(){let i=new WeakMap;function e(n,s){const a=i.get(n);let r;return a===void 0?(r=new wf,i.set(n,[r])):s>=a.length?(r=new wf,a.push(r)):r=a[s],r}function t(){i=new WeakMap}return{get:e,dispose:t}}function QM(){const i={};return{get:function(e){if(i[e.id]!==void 0)return i[e.id];let t;switch(e.type){case"SunLight":case"DirectionalLight":t={direction:new F,color:new He};break;case"SpotLight":t={position:new F,direction:new F,color:new He,distance:0,coneCos:0,penumbraCos:0,decay:0};break;case"PointLight":t={position:new F,color:new He,distance:0,decay:0};break;case"HemisphereLight":t={direction:new F,skyColor:new He,groundColor:new He};break;case"RectAreaLight":t={color:new He,position:new F,halfWidth:new F,halfHeight:new F};break}return i[e.id]=t,t}}}function ey(){const i={};return{get:function(e){if(i[e.id]!==void 0)return i[e.id];let t;switch(e.type){case"SunLight":case"DirectionalLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new ye};break;case"SpotLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new ye};break;case"PointLight":t={shadowIntensity:1,shadowBias:0,shadowNormalBias:0,shadowRadius:1,shadowMapSize:new ye,shadowCameraNear:1,shadowCameraFar:1e3};break}return i[e.id]=t,t}}}let ty=0;function ny(i,e){return(e.castShadow?2:0)-(i.castShadow?2:0)+(e.map?1:0)-(i.map?1:0)}function iy(i){const e=new QM,t=ey(),n={version:0,hash:{sunLength:-1,directionalLength:-1,pointLength:-1,spotLength:-1,rectAreaLength:-1,hemiLength:-1,numSunShadows:-1,numDirectionalShadows:-1,numPointShadows:-1,numSpotShadows:-1,numSpotMaps:-1,numLightProbes:-1},ambient:[0,0,0],probe:[],sun:[],sunShadow:[],sunShadowMap:[],sunShadowMatrix:[],sunShadowCascade:[],directional:[],directionalShadow:[],directionalShadowMap:[],directionalShadowMatrix:[],spot:[],spotLightMap:[],spotShadow:[],spotShadowMap:[],spotLightMatrix:[],rectArea:[],rectAreaLTC1:null,rectAreaLTC2:null,point:[],pointShadow:[],pointShadowMap:[],pointShadowMatrix:[],hemi:[],numSpotLightShadowsWithMaps:0,numLightProbes:0};for(let c=0;c<9;c++)n.probe.push(new F);const s=new F,a=new je,r=new je;function o(c){let h=0,d=0,u=0;for(let I=0;I<9;I++)n.probe[I].set(0,0,0);let f=0,g=0,v=0,m=0,p=0,_=0,M=0,x=0,E=0,T=0,b=0,S=0,D=0,R=0;c.sort(ny);for(let I=0,O=c.length;I<O;I++){const P=c[I],z=P.color,G=P.intensity,B=P.distance;let ne=null;if(P.shadow&&P.shadow.map&&(P.shadow.map.texture.format===Ls?ne=P.shadow.map.texture:ne=P.shadow.map.depthTexture||P.shadow.map.texture),P.isAmbientLight)h+=z.r*G,d+=z.g*G,u+=z.b*G;else if(P.isLightProbe){for(let W=0;W<9;W++)n.probe[W].addScaledVector(P.sh.coefficients[W],G);R++}else if(P.isSunLight){const W=e.get(P);if(W.color.copy(P.color).multiplyScalar(P.intensity),P.castShadow){const j=P.shadow,ee=t.get(P);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize.copy(j.mapSize).multiply(j.getFrameExtents()),n.sunShadow[g]=ee,n.sunShadowMap[g]=ne;const de=j.getViewportCount();for(let Ae=0;Ae<de;Ae++)n.sunShadowMatrix[v+Ae]=j.getMatrix(Ae),n.sunShadowCascade[v+Ae]=j._cascadeData[Ae];v+=de,g++}n.sun[f]=W,f++}else if(P.isDirectionalLight){const W=e.get(P);if(W.color.copy(P.color).multiplyScalar(P.intensity),P.castShadow){const j=P.shadow,ee=t.get(P);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize=j.mapSize,n.directionalShadow[m]=ee,n.directionalShadowMap[m]=ne,n.directionalShadowMatrix[m]=P.shadow.matrix,E++}n.directional[m]=W,m++}else if(P.isSpotLight){const W=e.get(P);W.position.setFromMatrixPosition(P.matrixWorld),W.color.copy(z).multiplyScalar(G),W.distance=B,W.coneCos=Math.cos(P.angle),W.penumbraCos=Math.cos(P.angle*(1-P.penumbra)),W.decay=P.decay,n.spot[_]=W;const j=P.shadow;if(P.map&&(n.spotLightMap[S]=P.map,S++,j.updateMatrices(P),P.castShadow&&D++),n.spotLightMatrix[_]=j.matrix,P.castShadow){const ee=t.get(P);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize=j.mapSize,n.spotShadow[_]=ee,n.spotShadowMap[_]=ne,b++}_++}else if(P.isRectAreaLight){const W=e.get(P);W.color.copy(z).multiplyScalar(G),W.halfWidth.set(P.width*.5,0,0),W.halfHeight.set(0,P.height*.5,0),n.rectArea[M]=W,M++}else if(P.isPointLight){const W=e.get(P);if(W.color.copy(P.color).multiplyScalar(P.intensity),W.distance=P.distance,W.decay=P.decay,P.castShadow){const j=P.shadow,ee=t.get(P);ee.shadowIntensity=j.intensity,ee.shadowBias=j.bias,ee.shadowNormalBias=j.normalBias,ee.shadowRadius=j.radius,ee.shadowMapSize=j.mapSize,ee.shadowCameraNear=j.camera.near,ee.shadowCameraFar=j.camera.far,n.pointShadow[p]=ee,n.pointShadowMap[p]=ne,n.pointShadowMatrix[p]=P.shadow.matrix,T++}n.point[p]=W,p++}else if(P.isHemisphereLight){const W=e.get(P);W.skyColor.copy(P.color).multiplyScalar(G),W.groundColor.copy(P.groundColor).multiplyScalar(G),n.hemi[x]=W,x++}}M>0&&(i.has("OES_texture_float_linear")===!0?(n.rectAreaLTC1=ve.LTC_FLOAT_1,n.rectAreaLTC2=ve.LTC_FLOAT_2):(n.rectAreaLTC1=ve.LTC_HALF_1,n.rectAreaLTC2=ve.LTC_HALF_2)),n.ambient[0]=h,n.ambient[1]=d,n.ambient[2]=u;const C=n.hash;(C.sunLength!==f||C.directionalLength!==m||C.pointLength!==p||C.spotLength!==_||C.rectAreaLength!==M||C.hemiLength!==x||C.numSunShadows!==g||C.numDirectionalShadows!==E||C.numPointShadows!==T||C.numSpotShadows!==b||C.numSpotMaps!==S||C.numLightProbes!==R)&&(n.sun.length=f,n.directional.length=m,n.spot.length=_,n.rectArea.length=M,n.point.length=p,n.hemi.length=x,n.sunShadow.length=g,n.sunShadowMap.length=g,n.sunShadowMatrix.length=v,n.sunShadowCascade.length=v,n.directionalShadow.length=E,n.directionalShadowMap.length=E,n.directionalShadowMatrix.length=E,n.pointShadow.length=T,n.pointShadowMap.length=T,n.pointShadowMatrix.length=T,n.spotShadow.length=b,n.spotShadowMap.length=b,n.spotLightMatrix.length=b+S-D,n.spotLightMap.length=S,n.numSpotLightShadowsWithMaps=D,n.numLightProbes=R,C.sunLength=f,C.directionalLength=m,C.pointLength=p,C.spotLength=_,C.rectAreaLength=M,C.hemiLength=x,C.numSunShadows=g,C.numDirectionalShadows=E,C.numPointShadows=T,C.numSpotShadows=b,C.numSpotMaps=S,C.numLightProbes=R,n.version=ty++)}function l(c,h){let d=0,u=0,f=0,g=0,v=0,m=0;const p=h.matrixWorldInverse;for(let _=0,M=c.length;_<M;_++){const x=c[_];if(x.isSunLight){const E=n.sun[d];E.direction.setFromMatrixPosition(x.matrixWorld),E.direction.transformDirection(p),d++}else if(x.isDirectionalLight){const E=n.directional[u];E.direction.setFromMatrixPosition(x.matrixWorld),s.setFromMatrixPosition(x.target.matrixWorld),E.direction.sub(s),E.direction.transformDirection(p),u++}else if(x.isSpotLight){const E=n.spot[g];E.position.setFromMatrixPosition(x.matrixWorld),E.position.applyMatrix4(p),E.direction.setFromMatrixPosition(x.matrixWorld),s.setFromMatrixPosition(x.target.matrixWorld),E.direction.sub(s),E.direction.transformDirection(p),g++}else if(x.isRectAreaLight){const E=n.rectArea[v];E.position.setFromMatrixPosition(x.matrixWorld),E.position.applyMatrix4(p),r.identity(),a.copy(x.matrixWorld),a.premultiply(p),r.extractRotation(a),E.halfWidth.set(x.width*.5,0,0),E.halfHeight.set(0,x.height*.5,0),E.halfWidth.applyMatrix4(r),E.halfHeight.applyMatrix4(r),v++}else if(x.isPointLight){const E=n.point[f];E.position.setFromMatrixPosition(x.matrixWorld),E.position.applyMatrix4(p),f++}else if(x.isHemisphereLight){const E=n.hemi[m];E.direction.setFromMatrixPosition(x.matrixWorld),E.direction.transformDirection(p),m++}}}return{setup:o,setupView:l,state:n}}function Tf(i){const e=new iy(i),t=[],n=[],s=[];function a(d){h.camera=d,t.length=0,n.length=0,s.length=0}function r(d){d.isLightProbeGrid?s.push(d):t.push(d)}function o(d){n.push(d)}function l(){e.setup(t),s.sort((d,u)=>d.priority-u.priority||d.id-u.id)}function c(d){e.setupView(t,d)}const h={lightsArray:t,shadowsArray:n,lightProbeGridArray:s,camera:null,lights:e,transmissionRenderTarget:{},textureUnits:0};return{init:a,state:h,setupLights:l,setupLightsView:c,pushLight:r,pushShadow:o}}function sy(i){let e=new WeakMap;function t(s,a=0){const r=e.get(s);let o;return r===void 0?(o=new Tf(i),e.set(s,[o])):a>=r.length?(o=new Tf(i),r.push(o)):o=r[a],o}function n(){e=new WeakMap}return{get:t,dispose:n}}const ay=`void main() {
	gl_Position = vec4( position, 1.0 );
}`,ry=`uniform sampler2D shadow_pass;
uniform vec2 resolution;
uniform float radius;
void main() {
	const float samples = float( VSM_SAMPLES );
	float mean = 0.0;
	float squared_mean = 0.0;
	float uvStride = samples <= 1.0 ? 0.0 : 2.0 / ( samples - 1.0 );
	float uvStart = samples <= 1.0 ? 0.0 : - 1.0;
	for ( float i = 0.0; i < samples; i ++ ) {
		float uvOffset = uvStart + i * uvStride;
		#ifdef HORIZONTAL_PASS
			vec2 distribution = texture2D( shadow_pass, ( gl_FragCoord.xy + vec2( uvOffset, 0.0 ) * radius ) / resolution ).rg;
			mean += distribution.x;
			squared_mean += distribution.y * distribution.y + distribution.x * distribution.x;
		#else
			float depth = texture2D( shadow_pass, ( gl_FragCoord.xy + vec2( 0.0, uvOffset ) * radius ) / resolution ).r;
			mean += depth;
			squared_mean += depth * depth;
		#endif
	}
	mean = mean / samples;
	squared_mean = squared_mean / samples;
	float std_dev = sqrt( max( 0.0, squared_mean - mean * mean ) );
	gl_FragColor = vec4( mean, std_dev, 0.0, 1.0 );
}`,oy=[new F(1,0,0),new F(-1,0,0),new F(0,1,0),new F(0,-1,0),new F(0,0,1),new F(0,0,-1)],ly=[new F(0,-1,0),new F(0,-1,0),new F(0,0,1),new F(0,0,-1),new F(0,-1,0),new F(0,-1,0)],Ef=new je,Wa=new F,sc=new F;function cy(i,e,t){let n=new Er;const s=new ye,a=new ye,r=new Ct,o=new jb,l=new Kb,c={},h=t.maxTextureSize,d={[as]:yn,[yn]:as,[In]:In},u=new Ft({defines:{VSM_SAMPLES:8},uniforms:{shadow_pass:{value:null},resolution:{value:new ye},radius:{value:4}},vertexShader:ay,fragmentShader:ry}),f=u.clone();f.defines.HORIZONTAL_PASS=1;const g=new nn;g.setAttribute("position",new wn(new Float32Array([-1,-1,.5,3,-1,.5,-1,3,.5]),3));const v=new Tt(g,u),m=this;this.enabled=!1,this.autoUpdate=!0,this.needsUpdate=!1,this.type=rr;let p=this.type;this.render=function(T,b,S){if(m.enabled===!1||m.autoUpdate===!1&&m.needsUpdate===!1||T.length===0)return;this.type===m1&&(Oe("WebGLShadowMap: PCFSoftShadowMap has been removed. Using PCFShadowMap instead."),this.type=rr);const D=i.getRenderTarget(),R=i.getActiveCubeFace(),C=i.getActiveMipmapLevel(),I=i.state;I.setBlending(_n),I.buffers.depth.getReversed()===!0?I.buffers.color.setClear(0,0,0,0):I.buffers.color.setClear(1,1,1,1),I.buffers.depth.setTest(!0),I.setScissorTest(!1);const O=p!==this.type;O&&b.traverse(function(P){P.material&&(Array.isArray(P.material)?P.material.forEach(z=>z.needsUpdate=!0):P.material.needsUpdate=!0)});for(let P=0,z=T.length;P<z;P++){const G=T[P],B=G.shadow;if(B===void 0){Oe("WebGLShadowMap:",G,"has no shadow.");continue}if(B.autoUpdate===!1&&B.needsUpdate===!1)continue;s.copy(B.mapSize);const ne=B.getFrameExtents();s.multiply(ne),a.copy(B.mapSize),(s.x>h||s.y>h)&&(s.x>h&&(a.x=Math.floor(h/ne.x),s.x=a.x*ne.x,B.mapSize.x=a.x),s.y>h&&(a.y=Math.floor(h/ne.y),s.y=a.y*ne.y,B.mapSize.y=a.y));const W=i.state.buffers.depth.getReversed();if(B.camera._reversedDepth=W,B.map===null||O===!0){if(B.map!==null&&(B.map.depthTexture!==null&&(B.map.depthTexture.dispose(),B.map.depthTexture=null),B.map.dispose()),this.type===Ja){if(G.isPointLight){Oe("WebGLShadowMap: VSM shadow maps are not supported for PointLights. Use PCF or BasicShadowMap instead.");continue}B.map=new gn(s.x,s.y,{format:Ls,type:Xt,minFilter:Nt,magFilter:Nt,generateMipmaps:!1}),B.map.texture.name=G.name+".shadowMap",B.map.depthTexture=new Ns(s.x,s.y,Mn),B.map.depthTexture.name=G.name+".shadowMapDepth",B.map.depthTexture.format=rs,B.map.depthTexture.compareFunction=null,B.map.depthTexture.minFilter=Ut,B.map.depthTexture.magFilter=Ut}else G.isPointLight?(B.map=new _d(s.x),B.map.depthTexture=new om(s.x,Mi)):(B.map=new gn(s.x,s.y),B.map.depthTexture=new Ns(s.x,s.y,Mi)),B.map.depthTexture.name=G.name+".shadowMap",B.map.depthTexture.format=rs,this.type===rr?(B.map.depthTexture.compareFunction=W?Wp:Vp,B.map.depthTexture.minFilter=Nt,B.map.depthTexture.magFilter=Nt):(B.map.depthTexture.compareFunction=null,B.map.depthTexture.minFilter=Ut,B.map.depthTexture.magFilter=Ut);B.camera.updateProjectionMatrix()}B.map.isWebGLCubeRenderTarget!==!0&&(B.map.width!==s.x||B.map.height!==s.y)&&B.map.setSize(s.x,s.y);const j=B.map.isWebGLCubeRenderTarget?6:B.getViewportCount();G.isPointLight!==!0&&B.updateMatrices(G,S);const ee=(B.camera.layers.mask&4294967294)!==0?B.camera.layers:S.layers;for(let de=0;de<j;de++){const Ae=B.getCamera(de);if(G.isPointLight){const K=B.camera,fe=B.matrix,Se=G.distance||K.far;Se!==K.far&&(K.far=Se,K.updateProjectionMatrix()),Wa.setFromMatrixPosition(G.matrixWorld),K.position.copy(Wa),sc.copy(K.position),sc.add(oy[de]),K.up.copy(ly[de]),K.lookAt(sc),K.updateMatrixWorld(),fe.makeTranslation(-Wa.x,-Wa.y,-Wa.z),Ef.multiplyMatrices(K.projectionMatrix,K.matrixWorldInverse),B._frustum.setFromProjectionMatrix(Ef,K.coordinateSystem,K.reversedDepth)}if(B.map.isWebGLCubeRenderTarget)i.setRenderTarget(B.map,de),i.clear();else{de===0&&(i.setRenderTarget(B.map),i.clear());const K=B.getViewport(de);r.set(a.x*K.x,a.y*K.y,a.x*K.z,a.y*K.w),I.viewport(r)}n=B.getFrustum(de),x(b,S,Ae,G,ee,this.type)}B.isPointLightShadow!==!0&&this.type===Ja&&_(B,S),B.needsUpdate=!1}p=this.type,m.needsUpdate=!1,i.setRenderTarget(D,R,C)};function _(T,b){const S=e.update(v);u.defines.VSM_SAMPLES!==T.blurSamples&&(u.defines.VSM_SAMPLES=T.blurSamples,f.defines.VSM_SAMPLES=T.blurSamples,u.needsUpdate=!0,f.needsUpdate=!0),T.mapPass===null?T.mapPass=new gn(s.x,s.y,{format:Ls,type:Xt}):(T.mapPass.width!==T.map.width||T.mapPass.height!==T.map.height)&&T.mapPass.setSize(T.map.width,T.map.height),u.uniforms.shadow_pass.value=T.map.depthTexture,u.uniforms.resolution.value.set(T.map.width,T.map.height),u.uniforms.radius.value=T.radius,i.setRenderTarget(T.mapPass),i.clear(),i.renderBufferDirect(b,null,S,u,v,null),f.uniforms.shadow_pass.value=T.mapPass.texture,f.uniforms.resolution.value.set(T.map.width,T.map.height),f.uniforms.radius.value=T.radius,i.setRenderTarget(T.map),i.clear(),i.renderBufferDirect(b,null,S,f,v,null)}function M(T,b,S,D){let R=null;const C=S.isPointLight===!0?T.customDistanceMaterial:T.customDepthMaterial;if(C!==void 0)R=C;else if(R=S.isPointLight===!0?l:o,i.localClippingEnabled&&b.clipShadows===!0&&Array.isArray(b.clippingPlanes)&&b.clippingPlanes.length!==0||b.displacementMap&&b.displacementScale!==0||b.alphaMap&&b.alphaTest>0||b.map&&b.alphaTest>0||b.alphaToCoverage===!0){const I=R.uuid,O=b.uuid;let P=c[I];P===void 0&&(P={},c[I]=P);let z=P[O];z===void 0&&(z=R.clone(),P[O]=z,b.addEventListener("dispose",E)),R=z}if(R.visible=b.visible,R.wireframe=b.wireframe,D===Ja?R.side=b.shadowSide!==null?b.shadowSide:b.side:R.side=b.shadowSide!==null?b.shadowSide:d[b.side],R.alphaMap=b.alphaMap,R.alphaTest=b.alphaToCoverage===!0?.5:b.alphaTest,R.map=b.map,R.clipShadows=b.clipShadows,R.clippingPlanes=b.clippingPlanes,R.clipIntersection=b.clipIntersection,R.displacementMap=b.displacementMap,R.displacementScale=b.displacementScale,R.displacementBias=b.displacementBias,R.wireframeLinewidth=b.wireframeLinewidth,R.linewidth=b.linewidth,S.isPointLight===!0&&R.isMeshDistanceMaterial===!0){const I=i.properties.get(R);I.light=S}return R}function x(T,b,S,D,R,C){if(T.visible===!1)return;if(T.layers.test(R)&&(T.isMesh||T.isLine||T.isPoints)&&(T.castShadow||T.receiveShadow&&C===Ja)&&(!T.frustumCulled||T.intersectsFrustum(n))){T.modelViewMatrix.multiplyMatrices(S.matrixWorldInverse,T.matrixWorld);const P=e.update(T),z=T.material;if(Array.isArray(z)){const G=P.groups;for(let B=0,ne=G.length;B<ne;B++){const W=G[B],j=z[W.materialIndex];if(j&&j.visible){const ee=M(T,j,D,C);T.onBeforeShadow(i,T,b,S,P,ee,W),i.renderBufferDirect(S,null,P,ee,T,W),T.onAfterShadow(i,T,b,S,P,ee,W)}}}else if(z.visible){const G=M(T,z,D,C);T.onBeforeShadow(i,T,b,S,P,G,null),i.renderBufferDirect(S,null,P,G,T,null),T.onAfterShadow(i,T,b,S,P,G,null)}}const O=T.children;for(let P=0,z=O.length;P<z;P++)x(O[P],b,S,D,R,C)}function E(T){T.target.removeEventListener("dispose",E);for(const S in c){const D=c[S],R=T.target.uuid;R in D&&(D[R].dispose(),delete D[R])}}}function hy(i,e){function t(){let N=!1;const Z=new Ct;let J=null;const me=new Ct(0,0,0,0);return{setMask:function(he){J!==he&&!N&&(i.colorMask(he,he,he,he),J=he)},setLocked:function(he){N=he},setClear:function(he,pe,Be,et,re){re===!0&&(he*=et,pe*=et,Be*=et),Z.set(he,pe,Be,et),me.equals(Z)===!1&&(i.clearColor(he,pe,Be,et),me.copy(Z))},reset:function(){N=!1,J=null,me.set(-1,0,0,0)}}}function n(){let N=!1,Z=!1,J=null,me=null,he=null;return{setReversed:function(pe){if(Z!==pe){const Be=e.get("EXT_clip_control");pe?Be.clipControlEXT(Be.LOWER_LEFT_EXT,Be.ZERO_TO_ONE_EXT):Be.clipControlEXT(Be.LOWER_LEFT_EXT,Be.NEGATIVE_ONE_TO_ONE_EXT),Z=pe;const et=he;he=null,this.setClear(et)}},getReversed:function(){return Z},setTest:function(pe){pe?le(i.DEPTH_TEST):Ue(i.DEPTH_TEST)},setMask:function(pe){J!==pe&&!N&&(i.depthMask(pe),J=pe)},setFunc:function(pe){if(Z&&(pe=j1[pe]),me!==pe){switch(pe){case Uc:i.depthFunc(i.NEVER);break;case Oc:i.depthFunc(i.ALWAYS);break;case kc:i.depthFunc(i.LESS);break;case gr:i.depthFunc(i.LEQUAL);break;case Bc:i.depthFunc(i.EQUAL);break;case zc:i.depthFunc(i.GEQUAL);break;case Gc:i.depthFunc(i.GREATER);break;case Hc:i.depthFunc(i.NOTEQUAL);break;default:i.depthFunc(i.LEQUAL)}me=pe}},setLocked:function(pe){N=pe},setClear:function(pe){he!==pe&&(he=pe,Z&&(pe=1-pe),i.clearDepth(pe))},reset:function(){N=!1,J=null,me=null,he=null,Z=!1}}}function s(){let N=!1,Z=null,J=null,me=null,he=null,pe=null,Be=null,et=null,re=null;return{setTest:function(We){N||(We?le(i.STENCIL_TEST):Ue(i.STENCIL_TEST))},setMask:function(We){Z!==We&&!N&&(i.stencilMask(We),Z=We)},setFunc:function(We,Qe,_e){(J!==We||me!==Qe||he!==_e)&&(i.stencilFunc(We,Qe,_e),J=We,me=Qe,he=_e)},setOp:function(We,Qe,_e){(pe!==We||Be!==Qe||et!==_e)&&(i.stencilOp(We,Qe,_e),pe=We,Be=Qe,et=_e)},setLocked:function(We){N=We},setClear:function(We){re!==We&&(i.clearStencil(We),re=We)},reset:function(){N=!1,Z=null,J=null,me=null,he=null,pe=null,Be=null,et=null,re=null}}}const a=new t,r=new n,o=new s;let l={};const c=new WeakMap;let h={},d={},u={},f=new WeakMap,g=[],v=null,m=!1,p=null,_=null,M=null,x=null,E=null,T=null,b=null,S=new He(0,0,0),D=0,R=!1,C=null,I=null,O=null,P=null,z=null;const G=i.getParameter(i.MAX_COMBINED_TEXTURE_IMAGE_UNITS);let B=!1,ne=0;const W=i.getParameter(i.VERSION);W.indexOf("WebGL")!==-1?(ne=parseFloat(/^WebGL (\d)/.exec(W)[1]),B=ne>=1):W.indexOf("OpenGL ES")!==-1&&(ne=parseFloat(/^OpenGL ES (\d)/.exec(W)[1]),B=ne>=2);let j=null,ee={};const de=i.getParameter(i.SCISSOR_BOX),Ae=i.getParameter(i.VIEWPORT),K=new Ct().fromArray(de),fe=new Ct().fromArray(Ae);function Se(N,Z,J,me){const he=new Uint8Array(4),pe=i.createTexture();i.bindTexture(N,pe),i.texParameteri(N,i.TEXTURE_MIN_FILTER,i.NEAREST),i.texParameteri(N,i.TEXTURE_MAG_FILTER,i.NEAREST);for(let Be=0;Be<J;Be++)N===i.TEXTURE_3D||N===i.TEXTURE_2D_ARRAY?i.texImage3D(Z,0,i.RGBA,1,1,me,0,i.RGBA,i.UNSIGNED_BYTE,he):i.texImage2D(Z+Be,0,i.RGBA,1,1,0,i.RGBA,i.UNSIGNED_BYTE,he);return pe}const Re={};Re[i.TEXTURE_2D]=Se(i.TEXTURE_2D,i.TEXTURE_2D,1),Re[i.TEXTURE_CUBE_MAP]=Se(i.TEXTURE_CUBE_MAP,i.TEXTURE_CUBE_MAP_POSITIVE_X,6),Re[i.TEXTURE_2D_ARRAY]=Se(i.TEXTURE_2D_ARRAY,i.TEXTURE_2D_ARRAY,1,1),Re[i.TEXTURE_3D]=Se(i.TEXTURE_3D,i.TEXTURE_3D,1,1),a.setClear(0,0,0,1),r.setClear(1),o.setClear(0),le(i.DEPTH_TEST),r.setFunc(gr),Ze(!1),Ke(su),le(i.CULL_FACE),we(_n);function le(N){h[N]!==!0&&(i.enable(N),h[N]=!0)}function Ue(N){h[N]!==!1&&(i.disable(N),h[N]=!1)}function ft(N,Z){return u[N]!==Z?(i.bindFramebuffer(N,Z),u[N]=Z,N===i.DRAW_FRAMEBUFFER&&(u[i.FRAMEBUFFER]=Z),N===i.FRAMEBUFFER&&(u[i.DRAW_FRAMEBUFFER]=Z),!0):!1}function ke(N,Z){let J=g,me=!1;if(N){J=f.get(Z),J===void 0&&(J=[],f.set(Z,J));const he=N.textures;if(J.length!==he.length||J[0]!==i.COLOR_ATTACHMENT0){for(let pe=0,Be=he.length;pe<Be;pe++)J[pe]=i.COLOR_ATTACHMENT0+pe;J.length=he.length,me=!0}}else J[0]!==i.BACK&&(J[0]=i.BACK,me=!0);me&&i.drawBuffers(J)}function at(N){return v!==N?(i.useProgram(N),v=N,!0):!1}const ot={[ui]:i.FUNC_ADD,[g1]:i.FUNC_SUBTRACT,[b1]:i.FUNC_REVERSE_SUBTRACT};ot[_1]=i.MIN,ot[v1]=i.MAX;const ie={[$a]:i.ZERO,[x1]:i.ONE,[S1]:i.SRC_COLOR,[Ep]:i.SRC_ALPHA,[T1]:i.SRC_ALPHA_SATURATE,[Fc]:i.DST_COLOR,[Nc]:i.DST_ALPHA,[M1]:i.ONE_MINUS_SRC_COLOR,[Ap]:i.ONE_MINUS_SRC_ALPHA,[w1]:i.ONE_MINUS_DST_COLOR,[y1]:i.ONE_MINUS_DST_ALPHA,[E1]:i.CONSTANT_COLOR,[A1]:i.ONE_MINUS_CONSTANT_COLOR,[R1]:i.CONSTANT_ALPHA,[C1]:i.ONE_MINUS_CONSTANT_ALPHA};function we(N,Z,J,me,he,pe,Be,et,re,We){if(N===_n){m===!0&&(Ue(i.BLEND),m=!1);return}if(m===!1&&(le(i.BLEND),m=!0),N!==Tp){if(N!==p||We!==R){if((_!==ui||E!==ui)&&(i.blendEquation(i.FUNC_ADD),_=ui,E=ui),We)switch(N){case or:i.blendFuncSeparate(i.ONE,i.ONE_MINUS_SRC_ALPHA,i.ONE,i.ONE_MINUS_SRC_ALPHA);break;case mr:i.blendFunc(i.ONE,i.ONE);break;case au:i.blendFuncSeparate(i.ZERO,i.ONE_MINUS_SRC_COLOR,i.ZERO,i.ONE);break;case ru:i.blendFuncSeparate(i.DST_COLOR,i.ONE_MINUS_SRC_ALPHA,i.ZERO,i.ONE);break;default:qe("WebGLState: Invalid blending: ",N);break}else switch(N){case or:i.blendFuncSeparate(i.SRC_ALPHA,i.ONE_MINUS_SRC_ALPHA,i.ONE,i.ONE_MINUS_SRC_ALPHA);break;case mr:i.blendFuncSeparate(i.SRC_ALPHA,i.ONE,i.ONE,i.ONE);break;case au:qe("WebGLState: SubtractiveBlending requires material.premultipliedAlpha = true");break;case ru:qe("WebGLState: MultiplyBlending requires material.premultipliedAlpha = true");break;default:qe("WebGLState: Invalid blending: ",N);break}M=null,x=null,T=null,b=null,S.set(0,0,0),D=0,p=N,R=We}return}he=he||Z,pe=pe||J,Be=Be||me,(Z!==_||he!==E)&&(i.blendEquationSeparate(ot[Z],ot[he]),_=Z,E=he),(J!==M||me!==x||pe!==T||Be!==b)&&(i.blendFuncSeparate(ie[J],ie[me],ie[pe],ie[Be]),M=J,x=me,T=pe,b=Be),(et.equals(S)===!1||re!==D)&&(i.blendColor(et.r,et.g,et.b,re),S.copy(et),D=re),p=N,R=!1}function Me(N,Z){N.side===In?Ue(i.CULL_FACE):le(i.CULL_FACE);let J=N.side===yn;Z&&(J=!J),Ze(J),N.blending===or&&N.transparent===!1?we(_n):we(N.blending,N.blendEquation,N.blendSrc,N.blendDst,N.blendEquationAlpha,N.blendSrcAlpha,N.blendDstAlpha,N.blendColor,N.blendAlpha,N.premultipliedAlpha),r.setFunc(N.depthFunc),r.setTest(N.depthTest),r.setMask(N.depthWrite),a.setMask(N.colorWrite);const me=N.stencilWrite;o.setTest(me),me&&(o.setMask(N.stencilWriteMask),o.setFunc(N.stencilFunc,N.stencilRef,N.stencilFuncMask),o.setOp(N.stencilFail,N.stencilZFail,N.stencilZPass)),Ye(N.polygonOffset,N.polygonOffsetFactor,N.polygonOffsetUnits),N.alphaToCoverage===!0?le(i.SAMPLE_ALPHA_TO_COVERAGE):Ue(i.SAMPLE_ALPHA_TO_COVERAGE)}function Ze(N){C!==N&&(N?i.frontFace(i.CW):i.frontFace(i.CCW),C=N)}function Ke(N){N!==f1?(le(i.CULL_FACE),N!==I&&(N===su?i.cullFace(i.BACK):N===p1?i.cullFace(i.FRONT):i.cullFace(i.FRONT_AND_BACK))):Ue(i.CULL_FACE),I=N}function wt(N){N!==O&&(B&&i.lineWidth(N),O=N)}function Ye(N,Z,J){N?(le(i.POLYGON_OFFSET_FILL),(P!==Z||z!==J)&&(P=Z,z=J,r.getReversed()&&(Z=-Z,J=-J),i.polygonOffset(Z,J))):Ue(i.POLYGON_OFFSET_FILL)}function pt(N){N?le(i.SCISSOR_TEST):Ue(i.SCISSOR_TEST)}function lt(N){N===void 0&&(N=i.TEXTURE0+G-1),j!==N&&(i.activeTexture(N),j=N)}function te(N,Z,J){J===void 0&&(j===null?J=i.TEXTURE0+G-1:J=j);let me=ee[J];me===void 0&&(me={type:void 0,texture:void 0},ee[J]=me),(me.type!==N||me.texture!==Z)&&(j!==J&&(i.activeTexture(J),j=J),i.bindTexture(N,Z||Re[N]),me.type=N,me.texture=Z)}function L(){const N=ee[j];N!==void 0&&N.type!==void 0&&(i.bindTexture(N.type,null),N.type=void 0,N.texture=void 0)}function Ee(){try{i.compressedTexImage2D(...arguments)}catch(N){qe("WebGLState:",N)}}function ze(){try{i.compressedTexImage3D(...arguments)}catch(N){qe("WebGLState:",N)}}function Ne(){try{i.texSubImage2D(...arguments)}catch(N){qe("WebGLState:",N)}}function se(){try{i.texSubImage3D(...arguments)}catch(N){qe("WebGLState:",N)}}function mt(){try{i.compressedTexSubImage2D(...arguments)}catch(N){qe("WebGLState:",N)}}function Fe(){try{i.compressedTexSubImage3D(...arguments)}catch(N){qe("WebGLState:",N)}}function Pe(){try{i.texStorage2D(...arguments)}catch(N){qe("WebGLState:",N)}}function A(){try{i.texStorage3D(...arguments)}catch(N){qe("WebGLState:",N)}}function y(){try{i.texImage2D(...arguments)}catch(N){qe("WebGLState:",N)}}function H(){try{i.texImage3D(...arguments)}catch(N){qe("WebGLState:",N)}}function ae(N){return d[N]!==void 0?d[N]:i.getParameter(N)}function Q(N,Z){d[N]!==Z&&(i.pixelStorei(N,Z),d[N]=Z)}function oe(N){K.equals(N)===!1&&(i.scissor(N.x,N.y,N.z,N.w),K.copy(N))}function ue(N){fe.equals(N)===!1&&(i.viewport(N.x,N.y,N.z,N.w),fe.copy(N))}function Y(N,Z){let J=c.get(Z);J===void 0&&(J=new WeakMap,c.set(Z,J));let me=J.get(N);me===void 0&&(me=i.getUniformBlockIndex(Z,N.name),i.uniformBlockBinding(Z,me,me),J.set(N,me))}function $(N,Z,J){const he=c.get(Z).get(N);l[he]!==J&&(i.bindBufferBase(i.UNIFORM_BUFFER,he,J),l[he]=J)}function ce(){i.disable(i.BLEND),i.disable(i.CULL_FACE),i.disable(i.DEPTH_TEST),i.disable(i.POLYGON_OFFSET_FILL),i.disable(i.SCISSOR_TEST),i.disable(i.STENCIL_TEST),i.disable(i.SAMPLE_ALPHA_TO_COVERAGE),i.blendEquation(i.FUNC_ADD),i.blendFunc(i.ONE,i.ZERO),i.blendFuncSeparate(i.ONE,i.ZERO,i.ONE,i.ZERO),i.blendColor(0,0,0,0),i.colorMask(!0,!0,!0,!0),i.clearColor(0,0,0,0),i.depthMask(!0),i.depthFunc(i.LESS),r.setReversed(!1),i.clearDepth(1),i.stencilMask(4294967295),i.stencilFunc(i.ALWAYS,0,4294967295),i.stencilOp(i.KEEP,i.KEEP,i.KEEP),i.clearStencil(0),i.cullFace(i.BACK),i.frontFace(i.CCW),i.polygonOffset(0,0),i.activeTexture(i.TEXTURE0),i.bindFramebuffer(i.FRAMEBUFFER,null),i.bindFramebuffer(i.DRAW_FRAMEBUFFER,null),i.bindFramebuffer(i.READ_FRAMEBUFFER,null),i.useProgram(null),i.lineWidth(1),i.scissor(0,0,i.canvas.width,i.canvas.height),i.viewport(0,0,i.canvas.width,i.canvas.height),i.pixelStorei(i.PACK_ALIGNMENT,4),i.pixelStorei(i.UNPACK_ALIGNMENT,4),i.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,!1),i.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,!1),i.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,i.BROWSER_DEFAULT_WEBGL),i.pixelStorei(i.PACK_ROW_LENGTH,0),i.pixelStorei(i.PACK_SKIP_PIXELS,0),i.pixelStorei(i.PACK_SKIP_ROWS,0),i.pixelStorei(i.UNPACK_ROW_LENGTH,0),i.pixelStorei(i.UNPACK_IMAGE_HEIGHT,0),i.pixelStorei(i.UNPACK_SKIP_PIXELS,0),i.pixelStorei(i.UNPACK_SKIP_ROWS,0),i.pixelStorei(i.UNPACK_SKIP_IMAGES,0),h={},d={},j=null,ee={},u={},l={},f=new WeakMap,g=[],v=null,m=!1,p=null,_=null,M=null,x=null,E=null,T=null,b=null,S=new He(0,0,0),D=0,R=!1,C=null,I=null,O=null,P=null,z=null,K.set(0,0,i.canvas.width,i.canvas.height),fe.set(0,0,i.canvas.width,i.canvas.height),a.reset(),r.reset(),o.reset()}return{buffers:{color:a,depth:r,stencil:o},enable:le,disable:Ue,bindFramebuffer:ft,drawBuffers:ke,useProgram:at,setBlending:we,setMaterial:Me,setFlipSided:Ze,setCullFace:Ke,setLineWidth:wt,setPolygonOffset:Ye,setScissorTest:pt,activeTexture:lt,bindTexture:te,unbindTexture:L,compressedTexImage2D:Ee,compressedTexImage3D:ze,texImage2D:y,texImage3D:H,pixelStorei:Q,getParameter:ae,updateUBOMapping:Y,uniformBlockBinding:$,texStorage2D:Pe,texStorage3D:A,texSubImage2D:Ne,texSubImage3D:se,compressedTexSubImage2D:mt,compressedTexSubImage3D:Fe,scissor:oe,viewport:ue,reset:ce}}function dy(i,e,t,n,s,a,r){const o=e.has("WEBGL_multisampled_render_to_texture")?e.get("WEBGL_multisampled_render_to_texture"):null,l=typeof navigator>"u"?!1:/OculusBrowser/g.test(navigator.userAgent),c=new ye,h=new WeakMap,d=new Set;let u;const f=new WeakMap,g=new Set,v=new FinalizationRegistry(A=>g.delete(A));let m=!1;try{m=typeof OffscreenCanvas<"u"&&new OffscreenCanvas(1,1).getContext("2d")!==null}catch{}function p(A,y){return m?new OffscreenCanvas(A,y):yr("canvas")}function _(A,y,H){let ae=1;const Q=Pe(A);if((Q.width>H||Q.height>H)&&(ae=H/Math.max(Q.width,Q.height)),ae<1)if(typeof HTMLImageElement<"u"&&A instanceof HTMLImageElement||typeof HTMLCanvasElement<"u"&&A instanceof HTMLCanvasElement||typeof ImageBitmap<"u"&&A instanceof ImageBitmap||typeof VideoFrame<"u"&&A instanceof VideoFrame){const oe=Math.floor(ae*Q.width),ue=Math.floor(ae*Q.height);u===void 0&&(u=p(oe,ue));const Y=y?p(oe,ue):u;return Y.width=oe,Y.height=ue,Y.getContext("2d").drawImage(A,0,0,oe,ue),Oe("WebGLRenderer: Texture has been resized from ("+Q.width+"x"+Q.height+") to ("+oe+"x"+ue+")."),Y}else return"data"in A&&Oe("WebGLRenderer: Image in DataTexture is too big ("+Q.width+"x"+Q.height+")."),A;return A}function M(A){return A.generateMipmaps}function x(A){i.generateMipmap(A)}function E(A){return A.isWebGLCubeRenderTarget?i.TEXTURE_CUBE_MAP:A.isWebGL3DRenderTarget?i.TEXTURE_3D:A.isWebGLArrayRenderTarget||A.isCompressedArrayTexture?i.TEXTURE_2D_ARRAY:i.TEXTURE_2D}function T(A,y,H,ae,Q,oe=!1){if(A!==null){if(i[A]!==void 0)return i[A];Oe("WebGLRenderer: Attempt to use non-existing WebGL internal format '"+A+"'")}let ue;ae&&(ue=e.get("EXT_texture_norm16"),ue||Oe("WebGLRenderer: Unable to use normalized textures without EXT_texture_norm16 extension"));let Y=y;if(y===i.RED&&(H===i.FLOAT&&(Y=i.R32F),H===i.HALF_FLOAT&&(Y=i.R16F),H===i.UNSIGNED_BYTE&&(Y=i.R8),H===i.UNSIGNED_SHORT&&ue&&(Y=ue.R16_EXT),H===i.SHORT&&ue&&(Y=ue.R16_SNORM_EXT)),y===i.RED_INTEGER&&(H===i.UNSIGNED_BYTE&&(Y=i.R8UI),H===i.UNSIGNED_SHORT&&(Y=i.R16UI),H===i.UNSIGNED_INT&&(Y=i.R32UI),H===i.BYTE&&(Y=i.R8I),H===i.SHORT&&(Y=i.R16I),H===i.INT&&(Y=i.R32I)),y===i.RG&&(H===i.FLOAT&&(Y=i.RG32F),H===i.HALF_FLOAT&&(Y=i.RG16F),H===i.UNSIGNED_BYTE&&(Y=i.RG8),H===i.UNSIGNED_SHORT&&ue&&(Y=ue.RG16_EXT),H===i.SHORT&&ue&&(Y=ue.RG16_SNORM_EXT)),y===i.RG_INTEGER&&(H===i.UNSIGNED_BYTE&&(Y=i.RG8UI),H===i.UNSIGNED_SHORT&&(Y=i.RG16UI),H===i.UNSIGNED_INT&&(Y=i.RG32UI),H===i.BYTE&&(Y=i.RG8I),H===i.SHORT&&(Y=i.RG16I),H===i.INT&&(Y=i.RG32I)),y===i.RGB_INTEGER&&(H===i.UNSIGNED_BYTE&&(Y=i.RGB8UI),H===i.UNSIGNED_SHORT&&(Y=i.RGB16UI),H===i.UNSIGNED_INT&&(Y=i.RGB32UI),H===i.BYTE&&(Y=i.RGB8I),H===i.SHORT&&(Y=i.RGB16I),H===i.INT&&(Y=i.RGB32I)),y===i.RGBA_INTEGER&&(H===i.UNSIGNED_BYTE&&(Y=i.RGBA8UI),H===i.UNSIGNED_SHORT&&(Y=i.RGBA16UI),H===i.UNSIGNED_INT&&(Y=i.RGBA32UI),H===i.BYTE&&(Y=i.RGBA8I),H===i.SHORT&&(Y=i.RGBA16I),H===i.INT&&(Y=i.RGBA32I)),y===i.RGB&&(H===i.UNSIGNED_SHORT&&ue&&(Y=ue.RGB16_EXT),H===i.SHORT&&ue&&(Y=ue.RGB16_SNORM_EXT),H===i.UNSIGNED_INT_5_9_9_9_REV&&(Y=i.RGB9_E5),H===i.UNSIGNED_INT_10F_11F_11F_REV&&(Y=i.R11F_G11F_B10F)),y===i.RGBA){const $=oe?Yo:ct.getTransfer(Q);H===i.FLOAT&&(Y=i.RGBA32F),H===i.HALF_FLOAT&&(Y=i.RGBA16F),H===i.UNSIGNED_BYTE&&(Y=$===Mt?i.SRGB8_ALPHA8:i.RGBA8),H===i.UNSIGNED_SHORT&&ue&&(Y=ue.RGBA16_EXT),H===i.SHORT&&ue&&(Y=ue.RGBA16_SNORM_EXT),H===i.UNSIGNED_SHORT_4_4_4_4&&(Y=i.RGBA4),H===i.UNSIGNED_SHORT_5_5_5_1&&(Y=i.RGB5_A1)}return(Y===i.R16F||Y===i.R32F||Y===i.RG16F||Y===i.RG32F||Y===i.RGBA16F||Y===i.RGBA32F)&&e.get("EXT_color_buffer_float"),Y}function b(A,y){let H;return A?y===null||y===Mi||y===Ds?H=i.DEPTH24_STENCIL8:y===Mn?H=i.DEPTH32F_STENCIL8:y===vr&&(H=i.DEPTH24_STENCIL8,Oe("DepthTexture: 16 bit depth attachment is not supported with stencil. Using 24-bit attachment.")):y===null||y===Mi||y===Ds?H=i.DEPTH_COMPONENT24:y===Mn?H=i.DEPTH_COMPONENT32F:y===vr&&(H=i.DEPTH_COMPONENT16),H}function S(A,y){return M(A)===!0||A.isFramebufferTexture&&A.minFilter!==Ut&&A.minFilter!==Nt?Math.log2(Math.max(y.width,y.height))+1:A.mipmaps.length>0?A.mipmaps.length:A.isCompressedTexture&&Array.isArray(A.image)?y.mipmaps.length:1}function D(A){const y=new WeakRef(A);n.get(A).__ref=y,g.add(y),v.register(A,y,y)}function R(A){const y=n.get(A).__ref;y!==void 0&&(g.delete(y),v.unregister(y))}function C(A){O(A.target)}function I(A){P(A.target)}function O(A){A.removeEventListener("dispose",C),R(A),G(A),A.isVideoTexture&&h.delete(A),A.isHTMLTexture&&d.delete(A)}function P(A){A.removeEventListener("dispose",I),R(A),ne(A)}function z(){for(const A of g){const y=A.deref();y!==void 0&&(y.isRenderTarget===!0?P(y):O(y))}g.clear(),d.clear()}function G(A){const y=n.get(A);if(y.__webglInit===void 0)return;const H=A.source,ae=f.get(H);if(ae){const Q=ae[y.__cacheKey];Q.usedTimes--,Q.usedTimes===0&&B(A),Object.keys(ae).length===0&&f.delete(H)}n.remove(A)}function B(A){const y=n.get(A);i.deleteTexture(y.__webglTexture);const H=A.source,ae=f.get(H);delete ae[y.__cacheKey],r.memory.textures--}function ne(A){const y=n.get(A);y.__depthDisposeCallback&&y.__depthDisposeCallback();const H=A.depthTexture;if(H&&H.renderTarget===A&&O(H),A.isWebGLCubeRenderTarget)for(let Q=0;Q<6;Q++){if(Array.isArray(y.__webglFramebuffer[Q]))for(let oe=0;oe<y.__webglFramebuffer[Q].length;oe++)i.deleteFramebuffer(y.__webglFramebuffer[Q][oe]);else i.deleteFramebuffer(y.__webglFramebuffer[Q]);y.__webglDepthbuffer&&i.deleteRenderbuffer(y.__webglDepthbuffer[Q])}else{if(Array.isArray(y.__webglFramebuffer))for(let Q=0;Q<y.__webglFramebuffer.length;Q++)i.deleteFramebuffer(y.__webglFramebuffer[Q]);else i.deleteFramebuffer(y.__webglFramebuffer);if(y.__webglDepthbuffer&&i.deleteRenderbuffer(y.__webglDepthbuffer),y.__webglMultisampledFramebuffer&&i.deleteFramebuffer(y.__webglMultisampledFramebuffer),y.__webglColorRenderbuffer)for(let Q=0;Q<y.__webglColorRenderbuffer.length;Q++)y.__webglColorRenderbuffer[Q]&&i.deleteRenderbuffer(y.__webglColorRenderbuffer[Q]);y.__webglDepthRenderbuffer&&i.deleteRenderbuffer(y.__webglDepthRenderbuffer)}const ae=A.textures;for(let Q=0,oe=ae.length;Q<oe;Q++){const ue=n.get(ae[Q]);ue.__webglTexture&&(i.deleteTexture(ue.__webglTexture),r.memory.textures--),n.remove(ae[Q])}n.remove(A)}let W=0;function j(){W=0}function ee(){return W}function de(A){W=A}function Ae(){const A=W;return A>=s.maxTextures&&Oe("WebGLTextures: Trying to use "+(A+1)+" texture units while this GPU supports only "+s.maxTextures),W+=1,A}function K(A){const y=[];return y.push(A.wrapS),y.push(A.wrapT),y.push(A.wrapR||0),y.push(A.magFilter),y.push(A.minFilter),y.push(A.anisotropy),y.push(A.internalFormat),y.push(A.format),y.push(A.type),y.push(A.generateMipmaps),y.push(A.mipmapsAutoUpdate),y.push(A.premultiplyAlpha),y.push(A.flipY),y.push(A.unpackAlignment),y.push(A.colorSpace),y.join()}function fe(A,y){const H=n.get(A);if(A.isVideoTexture&&mt(A),A.isRenderTargetTexture===!1&&A.isExternalTexture!==!0&&A.version>0&&H.__version!==A.version){const ae=A.image;if(ae===null)Oe("WebGLRenderer: Texture marked for update but no image data found.");else if(ae.complete===!1)Oe("WebGLRenderer: Texture marked for update but image is incomplete");else{Me(H,A,y);return}}else A.isExternalTexture&&(H.__webglTexture=A.sourceTexture?A.sourceTexture:null);t.bindTexture(i.TEXTURE_2D,H.__webglTexture,i.TEXTURE0+y)}function Se(A,y){const H=n.get(A);if(A.isRenderTargetTexture===!1&&A.version>0&&H.__version!==A.version){Me(H,A,y);return}else A.isExternalTexture&&(H.__webglTexture=A.sourceTexture?A.sourceTexture:null);t.bindTexture(i.TEXTURE_2D_ARRAY,H.__webglTexture,i.TEXTURE0+y)}function Re(A,y){const H=n.get(A);if(A.isRenderTargetTexture===!1&&A.version>0&&H.__version!==A.version){Me(H,A,y);return}t.bindTexture(i.TEXTURE_3D,H.__webglTexture,i.TEXTURE0+y)}function le(A,y){const H=n.get(A);if(A.version>0&&H.__version!==A.version){Ze(H,A,y);return}t.bindTexture(i.TEXTURE_CUBE_MAP,H.__webglTexture,i.TEXTURE0+y)}const Ue={[Si]:i.REPEAT,[Vn]:i.CLAMP_TO_EDGE,[_r]:i.MIRRORED_REPEAT},ft={[Ut]:i.NEAREST,[Fp]:i.NEAREST_MIPMAP_NEAREST,[Za]:i.NEAREST_MIPMAP_LINEAR,[Nt]:i.LINEAR,[Lo]:i.LINEAR_MIPMAP_NEAREST,[Qn]:i.LINEAR_MIPMAP_LINEAR},ke={[k1]:i.NEVER,[qp]:i.ALWAYS,[B1]:i.LESS,[Vp]:i.LEQUAL,[z1]:i.EQUAL,[Wp]:i.GEQUAL,[G1]:i.GREATER,[H1]:i.NOTEQUAL};function at(A,y){if(y.type===Mn&&e.has("OES_texture_float_linear")===!1&&(y.magFilter===Nt||y.magFilter===Lo||y.magFilter===Za||y.magFilter===Qn||y.minFilter===Nt||y.minFilter===Lo||y.minFilter===Za||y.minFilter===Qn)&&Oe("WebGLRenderer: Unable to use linear filtering with floating point textures. OES_texture_float_linear not supported on this device."),i.texParameteri(A,i.TEXTURE_WRAP_S,Ue[y.wrapS]),i.texParameteri(A,i.TEXTURE_WRAP_T,Ue[y.wrapT]),(A===i.TEXTURE_3D||A===i.TEXTURE_2D_ARRAY)&&i.texParameteri(A,i.TEXTURE_WRAP_R,Ue[y.wrapR]),i.texParameteri(A,i.TEXTURE_MAG_FILTER,ft[y.magFilter]),i.texParameteri(A,i.TEXTURE_MIN_FILTER,ft[y.minFilter]),y.compareFunction&&(i.texParameteri(A,i.TEXTURE_COMPARE_MODE,i.COMPARE_REF_TO_TEXTURE),i.texParameteri(A,i.TEXTURE_COMPARE_FUNC,ke[y.compareFunction])),e.has("EXT_texture_filter_anisotropic")===!0){if(y.magFilter===Ut||y.minFilter!==Za&&y.minFilter!==Qn||y.type===Mn&&e.has("OES_texture_float_linear")===!1)return;if(y.anisotropy>1||n.get(y).__currentAnisotropy){const H=e.get("EXT_texture_filter_anisotropic");i.texParameterf(A,H.TEXTURE_MAX_ANISOTROPY_EXT,Math.min(y.anisotropy,s.getMaxAnisotropy())),n.get(y).__currentAnisotropy=y.anisotropy}}}function ot(A,y){let H=!1;A.__webglInit===void 0&&(A.__webglInit=!0,y.addEventListener("dispose",C),D(y));const ae=y.source;let Q=f.get(ae);Q===void 0&&(Q={},f.set(ae,Q));const oe=K(y);if(oe!==A.__cacheKey){Q[oe]===void 0&&(Q[oe]={texture:i.createTexture(),usedTimes:0},r.memory.textures++,H=!0),Q[oe].usedTimes++;const ue=Q[A.__cacheKey];ue!==void 0&&(Q[A.__cacheKey].usedTimes--,ue.usedTimes===0&&B(y)),A.__cacheKey=oe,A.__webglTexture=Q[oe].texture}return H}function ie(A,y,H){return Math.floor(Math.floor(A/H)/y)}function we(A,y,H,ae){const oe=A.updateRanges;if(oe.length===0)t.texSubImage2D(i.TEXTURE_2D,0,0,0,y.width,y.height,H,ae,y.data);else{oe.sort((N,Z)=>N.start-Z.start);let ue=0;for(let N=1;N<oe.length;N++){const Z=oe[ue],J=oe[N],me=Z.start+Z.count,he=ie(J.start,y.width,4),pe=ie(Z.start,y.width,4);J.start<=me+1&&he===pe&&ie(J.start+J.count-1,y.width,4)===he?Z.count=Math.max(Z.count,J.start+J.count-Z.start):(++ue,oe[ue]=J)}oe.length=ue+1;const Y=t.getParameter(i.UNPACK_ROW_LENGTH),$=t.getParameter(i.UNPACK_SKIP_PIXELS),ce=t.getParameter(i.UNPACK_SKIP_ROWS);t.pixelStorei(i.UNPACK_ROW_LENGTH,y.width);for(let N=0,Z=oe.length;N<Z;N++){const J=oe[N],me=Math.floor(J.start/4),he=Math.ceil(J.count/4),pe=me%y.width,Be=Math.floor(me/y.width),et=he,re=1;t.pixelStorei(i.UNPACK_SKIP_PIXELS,pe),t.pixelStorei(i.UNPACK_SKIP_ROWS,Be),t.texSubImage2D(i.TEXTURE_2D,0,pe,Be,et,re,H,ae,y.data)}A.clearUpdateRanges(),t.pixelStorei(i.UNPACK_ROW_LENGTH,Y),t.pixelStorei(i.UNPACK_SKIP_PIXELS,$),t.pixelStorei(i.UNPACK_SKIP_ROWS,ce)}}function Me(A,y,H){let ae=i.TEXTURE_2D;(y.isDataArrayTexture||y.isCompressedArrayTexture)&&(ae=i.TEXTURE_2D_ARRAY),y.isData3DTexture&&(ae=i.TEXTURE_3D);const Q=ot(A,y),oe=y.source;t.bindTexture(ae,A.__webglTexture,i.TEXTURE0+H);const ue=n.get(oe);if(oe.version!==ue.__version||Q===!0){if(t.activeTexture(i.TEXTURE0+H),(typeof ImageBitmap<"u"&&y.image instanceof ImageBitmap)===!1){const re=ct.getPrimaries(ct.workingColorSpace),We=y.colorSpace===ss?null:ct.getPrimaries(y.colorSpace),Qe=y.colorSpace===ss||re===We?i.NONE:i.BROWSER_DEFAULT_WEBGL;t.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,y.flipY),t.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,y.premultiplyAlpha),t.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,Qe)}t.pixelStorei(i.UNPACK_ALIGNMENT,y.unpackAlignment);let $=_(y.image,!1,s.maxTextureSize);$=Fe(y,$);const ce=a.convert(y.format,y.colorSpace),N=a.convert(y.type);let Z=T(y.internalFormat,ce,N,y.normalized,y.colorSpace,y.isVideoTexture);at(ae,y);let J;const me=y.mipmaps,he=y.isVideoTexture!==!0,pe=ue.__version===void 0||Q===!0,Be=oe.dataReady,et=S(y,$);if(y.isDepthTexture)Z=b(y.format===Gi,y.type),pe&&(he?t.texStorage2D(i.TEXTURE_2D,1,Z,$.width,$.height):t.texImage2D(i.TEXTURE_2D,0,Z,$.width,$.height,0,ce,N,null));else if(y.isDataTexture)if(me.length>0){he&&pe&&t.texStorage2D(i.TEXTURE_2D,et,Z,me[0].width,me[0].height);for(let re=0,We=me.length;re<We;re++)J=me[re],he?Be&&t.texSubImage2D(i.TEXTURE_2D,re,0,0,J.width,J.height,ce,N,J.data):t.texImage2D(i.TEXTURE_2D,re,Z,J.width,J.height,0,ce,N,J.data);y.generateMipmaps=!1}else he?(pe&&t.texStorage2D(i.TEXTURE_2D,et,Z,$.width,$.height),Be&&we(y,$,ce,N)):t.texImage2D(i.TEXTURE_2D,0,Z,$.width,$.height,0,ce,N,$.data);else if(y.isCompressedTexture)if(y.isCompressedArrayTexture){he&&pe&&t.texStorage3D(i.TEXTURE_2D_ARRAY,et,Z,me[0].width,me[0].height,$.depth);for(let re=0,We=me.length;re<We;re++)if(J=me[re],y.format!==Wn)if(ce!==null)if(he){if(Be)if(y.layerUpdates.size>0){const Qe=af(J.width,J.height,y.format,y.type);for(const _e of y.layerUpdates){const St=J.data.subarray(_e*Qe/J.data.BYTES_PER_ELEMENT,(_e+1)*Qe/J.data.BYTES_PER_ELEMENT);t.compressedTexSubImage3D(i.TEXTURE_2D_ARRAY,re,0,0,_e,J.width,J.height,1,ce,St)}}else t.compressedTexSubImage3D(i.TEXTURE_2D_ARRAY,re,0,0,0,J.width,J.height,$.depth,ce,J.data)}else t.compressedTexImage3D(i.TEXTURE_2D_ARRAY,re,Z,J.width,J.height,$.depth,0,J.data,0,0);else Oe("WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()");else he?Be&&t.texSubImage3D(i.TEXTURE_2D_ARRAY,re,0,0,0,J.width,J.height,$.depth,ce,N,J.data):t.texImage3D(i.TEXTURE_2D_ARRAY,re,Z,J.width,J.height,$.depth,0,ce,N,J.data);y.layerUpdates.size>0&&y.clearLayerUpdates()}else{he&&pe&&t.texStorage2D(i.TEXTURE_2D,et,Z,me[0].width,me[0].height);for(let re=0,We=me.length;re<We;re++)J=me[re],y.format!==Wn?ce!==null?he?Be&&t.compressedTexSubImage2D(i.TEXTURE_2D,re,0,0,J.width,J.height,ce,J.data):t.compressedTexImage2D(i.TEXTURE_2D,re,Z,J.width,J.height,0,J.data):Oe("WebGLRenderer: Attempt to load unsupported compressed texture format in .uploadTexture()"):he?Be&&t.texSubImage2D(i.TEXTURE_2D,re,0,0,J.width,J.height,ce,N,J.data):t.texImage2D(i.TEXTURE_2D,re,Z,J.width,J.height,0,ce,N,J.data)}else if(y.isDataArrayTexture)if(he){if(pe&&t.texStorage3D(i.TEXTURE_2D_ARRAY,et,Z,$.width,$.height,$.depth),Be)if(y.layerUpdates.size>0){const re=af($.width,$.height,y.format,y.type);for(const We of y.layerUpdates){const Qe=$.data.subarray(We*re/$.data.BYTES_PER_ELEMENT,(We+1)*re/$.data.BYTES_PER_ELEMENT);t.texSubImage3D(i.TEXTURE_2D_ARRAY,0,0,0,We,$.width,$.height,1,ce,N,Qe)}y.clearLayerUpdates()}else t.texSubImage3D(i.TEXTURE_2D_ARRAY,0,0,0,0,$.width,$.height,$.depth,ce,N,$.data)}else t.texImage3D(i.TEXTURE_2D_ARRAY,0,Z,$.width,$.height,$.depth,0,ce,N,$.data);else if(y.isData3DTexture)he?(pe&&t.texStorage3D(i.TEXTURE_3D,et,Z,$.width,$.height,$.depth),Be&&t.texSubImage3D(i.TEXTURE_3D,0,0,0,0,$.width,$.height,$.depth,ce,N,$.data)):t.texImage3D(i.TEXTURE_3D,0,Z,$.width,$.height,$.depth,0,ce,N,$.data);else if(y.isFramebufferTexture){if(pe)if(he)t.texStorage2D(i.TEXTURE_2D,et,Z,$.width,$.height);else{let re=$.width,We=$.height;for(let Qe=0;Qe<et;Qe++)t.texImage2D(i.TEXTURE_2D,Qe,Z,re,We,0,ce,N,null),re>>=1,We>>=1}}else if(y.isHTMLTexture){if("texElementImage2D"in i){const re=i.canvas;if(re.hasAttribute("layoutsubtree")||re.setAttribute("layoutsubtree","true"),$.parentNode!==re){re.appendChild($),d.add(y),re.onpaint=We=>{const Qe=We.changedElements;for(const _e of d)Qe.includes(_e.image)&&(_e.needsUpdate=!0)},re.requestPaint();return}if(i.texElementImage2D.length===3)i.texElementImage2D(i.TEXTURE_2D,i.RGBA8,$);else{const Qe=i.RGBA,_e=i.RGBA,St=i.UNSIGNED_BYTE;i.texElementImage2D(i.TEXTURE_2D,0,Qe,_e,St,$)}i.texParameteri(i.TEXTURE_2D,i.TEXTURE_MIN_FILTER,i.LINEAR),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_S,i.CLAMP_TO_EDGE),i.texParameteri(i.TEXTURE_2D,i.TEXTURE_WRAP_T,i.CLAMP_TO_EDGE)}}else if(me.length>0){if(he&&pe){const re=Pe(me[0]);t.texStorage2D(i.TEXTURE_2D,et,Z,re.width,re.height)}for(let re=0,We=me.length;re<We;re++)J=me[re],he?Be&&t.texSubImage2D(i.TEXTURE_2D,re,0,0,ce,N,J):t.texImage2D(i.TEXTURE_2D,re,Z,ce,N,J);y.generateMipmaps=!1}else if(he){if(pe){const re=Pe($);t.texStorage2D(i.TEXTURE_2D,et,Z,re.width,re.height)}Be&&t.texSubImage2D(i.TEXTURE_2D,0,0,0,ce,N,$)}else t.texImage2D(i.TEXTURE_2D,0,Z,ce,N,$);M(y)&&y.mipmapsAutoUpdate===!0&&x(ae),ue.__version=oe.version,y.onUpdate&&y.onUpdate(y)}A.__version=y.version}function Ze(A,y,H){if(y.image.length!==6)return;const ae=ot(A,y),Q=y.source;t.bindTexture(i.TEXTURE_CUBE_MAP,A.__webglTexture,i.TEXTURE0+H);const oe=n.get(Q);if(Q.version!==oe.__version||ae===!0){t.activeTexture(i.TEXTURE0+H);const ue=ct.getPrimaries(ct.workingColorSpace),Y=y.colorSpace===ss?null:ct.getPrimaries(y.colorSpace),$=y.colorSpace===ss||ue===Y?i.NONE:i.BROWSER_DEFAULT_WEBGL;t.pixelStorei(i.UNPACK_FLIP_Y_WEBGL,y.flipY),t.pixelStorei(i.UNPACK_PREMULTIPLY_ALPHA_WEBGL,y.premultiplyAlpha),t.pixelStorei(i.UNPACK_ALIGNMENT,y.unpackAlignment),t.pixelStorei(i.UNPACK_COLORSPACE_CONVERSION_WEBGL,$);const ce=y.isCompressedTexture||y.image[0].isCompressedTexture,N=y.image[0]&&y.image[0].isDataTexture,Z=[];for(let _e=0;_e<6;_e++)!ce&&!N?Z[_e]=_(y.image[_e],!0,s.maxCubemapSize):Z[_e]=N?y.image[_e].image:y.image[_e],Z[_e]=Fe(y,Z[_e]);const J=Z[0],me=a.convert(y.format,y.colorSpace),he=a.convert(y.type);let pe=T(y.internalFormat,me,he,y.normalized,y.colorSpace);const Be=y.isVideoTexture!==!0,et=oe.__version===void 0||ae===!0,re=Q.dataReady;let We=S(y,J);at(i.TEXTURE_CUBE_MAP,y);let Qe;if(y.isDepthTexture){if(pe=b(y.format===Gi,y.type),et)if(Be)t.texStorage2D(i.TEXTURE_CUBE_MAP,1,pe,J.width,J.height);else for(let _e=0;_e<6;_e++)t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,0,pe,J.width,J.height,0,me,he,null)}else if(ce){Be&&et&&t.texStorage2D(i.TEXTURE_CUBE_MAP,We,pe,J.width,J.height);for(let _e=0;_e<6;_e++){Qe=Z[_e].mipmaps;for(let St=0;St<Qe.length;St++){const Jt=Qe[St];y.format!==Wn?me!==null?Be?re&&t.compressedTexSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St,0,0,Jt.width,Jt.height,me,Jt.data):t.compressedTexImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St,pe,Jt.width,Jt.height,0,Jt.data):Oe("WebGLRenderer: Attempt to load unsupported compressed texture format in .setTextureCube()"):Be?re&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St,0,0,Jt.width,Jt.height,me,he,Jt.data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St,pe,Jt.width,Jt.height,0,me,he,Jt.data)}}}else{if(Qe=y.mipmaps,Be&&et){Qe.length>0&&We++;const _e=Pe(Z[0]);t.texStorage2D(i.TEXTURE_CUBE_MAP,We,pe,_e.width,_e.height)}for(let _e=0;_e<6;_e++)if(N){Be?re&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,0,0,0,Z[_e].width,Z[_e].height,me,he,Z[_e].data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,0,pe,Z[_e].width,Z[_e].height,0,me,he,Z[_e].data);for(let St=0;St<Qe.length;St++){const Xi=Qe[St].image[_e].image;Be?re&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St+1,0,0,Xi.width,Xi.height,me,he,Xi.data):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St+1,pe,Xi.width,Xi.height,0,me,he,Xi.data)}}else{Be?re&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,0,0,0,me,he,Z[_e]):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,0,pe,me,he,Z[_e]);for(let St=0;St<Qe.length;St++){const Jt=Qe[St];Be?re&&t.texSubImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St+1,0,0,me,he,Jt.image[_e]):t.texImage2D(i.TEXTURE_CUBE_MAP_POSITIVE_X+_e,St+1,pe,me,he,Jt.image[_e])}}}M(y)&&y.mipmapsAutoUpdate===!0&&x(i.TEXTURE_CUBE_MAP),oe.__version=Q.version,y.onUpdate&&y.onUpdate(y)}A.__version=y.version}function Ke(A,y,H,ae,Q,oe){const ue=a.convert(H.format,H.colorSpace),Y=a.convert(H.type),$=T(H.internalFormat,ue,Y,H.normalized,H.colorSpace),ce=n.get(y),N=n.get(H);if(N.__renderTarget=y,!ce.__hasExternalTextures){const Z=Math.max(1,y.width>>oe),J=Math.max(1,y.height>>oe);Q===i.TEXTURE_3D||Q===i.TEXTURE_2D_ARRAY?t.texImage3D(Q,oe,$,Z,J,y.depth,0,ue,Y,null):t.texImage2D(Q,oe,$,Z,J,0,ue,Y,null)}t.bindFramebuffer(i.FRAMEBUFFER,A),se(y)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ae,Q,N.__webglTexture,0,Ne(y)):(Q===i.TEXTURE_2D||Q>=i.TEXTURE_CUBE_MAP_POSITIVE_X&&Q<=i.TEXTURE_CUBE_MAP_NEGATIVE_Z)&&i.framebufferTexture2D(i.FRAMEBUFFER,ae,Q,N.__webglTexture,oe),t.bindFramebuffer(i.FRAMEBUFFER,null)}function wt(A,y,H){if(i.bindRenderbuffer(i.RENDERBUFFER,A),y.depthBuffer){const ae=y.depthTexture,Q=ae&&ae.isDepthTexture?ae.type:null,oe=b(y.stencilBuffer,Q),ue=y.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;se(y)?o.renderbufferStorageMultisampleEXT(i.RENDERBUFFER,Ne(y),oe,y.width,y.height):H?i.renderbufferStorageMultisample(i.RENDERBUFFER,Ne(y),oe,y.width,y.height):i.renderbufferStorage(i.RENDERBUFFER,oe,y.width,y.height),i.framebufferRenderbuffer(i.FRAMEBUFFER,ue,i.RENDERBUFFER,A)}else{const ae=y.textures;for(let Q=0;Q<ae.length;Q++){const oe=ae[Q],ue=a.convert(oe.format,oe.colorSpace),Y=a.convert(oe.type),$=T(oe.internalFormat,ue,Y,oe.normalized,oe.colorSpace);se(y)?o.renderbufferStorageMultisampleEXT(i.RENDERBUFFER,Ne(y),$,y.width,y.height):H?i.renderbufferStorageMultisample(i.RENDERBUFFER,Ne(y),$,y.width,y.height):i.renderbufferStorage(i.RENDERBUFFER,$,y.width,y.height)}}i.bindRenderbuffer(i.RENDERBUFFER,null)}function Ye(A,y,H){const ae=y.isWebGLCubeRenderTarget===!0;if(t.bindFramebuffer(i.FRAMEBUFFER,A),!(y.depthTexture&&y.depthTexture.isDepthTexture))throw new Error("THREE.WebGLTextures: renderTarget.depthTexture must be an instance of THREE.DepthTexture.");const Q=n.get(y.depthTexture);Q.__renderTarget=y;const oe=ae?y.depthTexture.image[0]:y.depthTexture.image;(!Q.__webglTexture||oe.width!==y.width||oe.height!==y.height)&&(oe.width=y.width,oe.height=y.height,y.depthTexture.needsUpdate=!0),ae?le(y.depthTexture,0):fe(y.depthTexture,0);const ue=Q.__webglTexture,Y=Ne(y),$=ae?i.TEXTURE_CUBE_MAP_POSITIVE_X+H:i.TEXTURE_2D,ce=y.depthTexture.format===Gi?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;if(y.depthTexture.format===rs)se(y)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ce,$,ue,0,Y):i.framebufferTexture2D(i.FRAMEBUFFER,ce,$,ue,0);else if(y.depthTexture.format===Gi)se(y)?o.framebufferTexture2DMultisampleEXT(i.FRAMEBUFFER,ce,$,ue,0,Y):i.framebufferTexture2D(i.FRAMEBUFFER,ce,$,ue,0);else throw new Error("THREE.WebGLTextures: Unknown depthTexture format.")}function pt(A){const y=n.get(A),H=A.isWebGLCubeRenderTarget===!0;if(y.__boundDepthTexture!==A.depthTexture){const ae=A.depthTexture;if(y.__depthDisposeCallback&&y.__depthDisposeCallback(),ae){const Q=()=>{delete y.__boundDepthTexture,delete y.__depthDisposeCallback,ae.removeEventListener("dispose",Q)};ae.addEventListener("dispose",Q),y.__depthDisposeCallback=Q}y.__boundDepthTexture=ae}if(A.depthTexture&&!y.__autoAllocateDepthBuffer)if(H)for(let ae=0;ae<6;ae++)Ye(y.__webglFramebuffer[ae],A,ae);else A.texture.mipmaps.length>0?Ye(y.__webglFramebuffer[0],A,0):Ye(y.__webglFramebuffer,A,0);else if(H){y.__webglDepthbuffer=[];for(let ae=0;ae<6;ae++)if(t.bindFramebuffer(i.FRAMEBUFFER,y.__webglFramebuffer[ae]),y.__webglDepthbuffer[ae]===void 0)y.__webglDepthbuffer[ae]=i.createRenderbuffer(),wt(y.__webglDepthbuffer[ae],A,!1);else{const Q=A.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,oe=y.__webglDepthbuffer[ae];i.bindRenderbuffer(i.RENDERBUFFER,oe),i.framebufferRenderbuffer(i.FRAMEBUFFER,Q,i.RENDERBUFFER,oe)}}else if(A.texture.mipmaps.length>0?t.bindFramebuffer(i.FRAMEBUFFER,y.__webglFramebuffer[0]):t.bindFramebuffer(i.FRAMEBUFFER,y.__webglFramebuffer),y.__webglDepthbuffer===void 0)y.__webglDepthbuffer=i.createRenderbuffer(),wt(y.__webglDepthbuffer,A,!1);else{const Q=A.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,oe=y.__webglDepthbuffer;i.bindRenderbuffer(i.RENDERBUFFER,oe),i.framebufferRenderbuffer(i.FRAMEBUFFER,Q,i.RENDERBUFFER,oe)}t.bindFramebuffer(i.FRAMEBUFFER,null)}function lt(A,y,H){const ae=n.get(A);y!==void 0&&Ke(ae.__webglFramebuffer,A,A.texture,i.COLOR_ATTACHMENT0,i.TEXTURE_2D,0),H!==void 0&&pt(A)}function te(A){const y=A.texture,H=n.get(A),ae=n.get(y);A.addEventListener("dispose",I),D(A);const Q=A.textures,oe=A.isWebGLCubeRenderTarget===!0,ue=Q.length>1;if(ue||(ae.__webglTexture===void 0&&(ae.__webglTexture=i.createTexture()),ae.__version=y.version,r.memory.textures++),oe){H.__webglFramebuffer=[];for(let Y=0;Y<6;Y++)if(y.mipmaps.length>0){H.__webglFramebuffer[Y]=[];for(let $=0;$<y.mipmaps.length;$++)H.__webglFramebuffer[Y][$]=i.createFramebuffer()}else H.__webglFramebuffer[Y]=i.createFramebuffer()}else{if(y.mipmaps.length>0){H.__webglFramebuffer=[];for(let Y=0;Y<y.mipmaps.length;Y++)H.__webglFramebuffer[Y]=i.createFramebuffer()}else H.__webglFramebuffer=i.createFramebuffer();if(ue)for(let Y=0,$=Q.length;Y<$;Y++){const ce=n.get(Q[Y]);ce.__webglTexture===void 0&&(ce.__webglTexture=i.createTexture(),r.memory.textures++)}if(A.samples>0&&se(A)===!1){H.__webglMultisampledFramebuffer=i.createFramebuffer(),H.__webglColorRenderbuffer=[],t.bindFramebuffer(i.FRAMEBUFFER,H.__webglMultisampledFramebuffer);for(let Y=0;Y<Q.length;Y++){const $=Q[Y];H.__webglColorRenderbuffer[Y]=i.createRenderbuffer(),i.bindRenderbuffer(i.RENDERBUFFER,H.__webglColorRenderbuffer[Y]);const ce=a.convert($.format,$.colorSpace),N=a.convert($.type),Z=T($.internalFormat,ce,N,$.normalized,$.colorSpace,A.isXRRenderTarget===!0),J=Ne(A);i.renderbufferStorageMultisample(i.RENDERBUFFER,J,Z,A.width,A.height),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+Y,i.RENDERBUFFER,H.__webglColorRenderbuffer[Y])}i.bindRenderbuffer(i.RENDERBUFFER,null),A.depthBuffer&&(H.__webglDepthRenderbuffer=i.createRenderbuffer(),wt(H.__webglDepthRenderbuffer,A,!0)),t.bindFramebuffer(i.FRAMEBUFFER,null)}}if(oe){t.bindTexture(i.TEXTURE_CUBE_MAP,ae.__webglTexture),at(i.TEXTURE_CUBE_MAP,y);for(let Y=0;Y<6;Y++)if(y.mipmaps.length>0)for(let $=0;$<y.mipmaps.length;$++)Ke(H.__webglFramebuffer[Y][$],A,y,i.COLOR_ATTACHMENT0,i.TEXTURE_CUBE_MAP_POSITIVE_X+Y,$);else Ke(H.__webglFramebuffer[Y],A,y,i.COLOR_ATTACHMENT0,i.TEXTURE_CUBE_MAP_POSITIVE_X+Y,0);M(y)?x(i.TEXTURE_CUBE_MAP):y.mipmaps.length>0&&i.texParameteri(i.TEXTURE_CUBE_MAP,i.TEXTURE_MAX_LEVEL,y.mipmaps.length-1),t.unbindTexture()}else if(ue){for(let Y=0,$=Q.length;Y<$;Y++){const ce=Q[Y],N=n.get(ce);let Z=i.TEXTURE_2D;(A.isWebGL3DRenderTarget||A.isWebGLArrayRenderTarget)&&(Z=A.isWebGL3DRenderTarget?i.TEXTURE_3D:i.TEXTURE_2D_ARRAY),t.bindTexture(Z,N.__webglTexture),at(Z,ce),Ke(H.__webglFramebuffer,A,ce,i.COLOR_ATTACHMENT0+Y,Z,0),M(ce)&&x(Z)}t.unbindTexture()}else{let Y=i.TEXTURE_2D;if((A.isWebGL3DRenderTarget||A.isWebGLArrayRenderTarget)&&(Y=A.isWebGL3DRenderTarget?i.TEXTURE_3D:i.TEXTURE_2D_ARRAY),t.bindTexture(Y,ae.__webglTexture),at(Y,y),y.mipmaps.length>0)for(let $=0;$<y.mipmaps.length;$++)Ke(H.__webglFramebuffer[$],A,y,i.COLOR_ATTACHMENT0,Y,$);else Ke(H.__webglFramebuffer,A,y,i.COLOR_ATTACHMENT0,Y,0);M(y)?x(Y):y.mipmaps.length>0&&i.texParameteri(Y,i.TEXTURE_MAX_LEVEL,y.mipmaps.length-1),t.unbindTexture()}A.depthBuffer&&pt(A)}function L(A){const y=A.textures;for(let H=0,ae=y.length;H<ae;H++){const Q=y[H];if(M(Q)&&Q.mipmapsAutoUpdate===!0){const oe=E(A),ue=n.get(Q).__webglTexture;t.bindTexture(oe,ue),x(oe),t.unbindTexture()}}}const Ee=[];function ze(A){if(A.samples>0){if(se(A)===!1){const y=A.textures,H=A.width,ae=A.height;let Q=i.COLOR_BUFFER_BIT;const oe=A.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT,ue=n.get(A),Y=y.length>1;if(Y)for(let ce=0;ce<y.length;ce++)t.bindFramebuffer(i.FRAMEBUFFER,ue.__webglMultisampledFramebuffer),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+ce,i.RENDERBUFFER,null),t.bindFramebuffer(i.FRAMEBUFFER,ue.__webglFramebuffer),i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0+ce,i.TEXTURE_2D,null,0);t.bindFramebuffer(i.READ_FRAMEBUFFER,ue.__webglMultisampledFramebuffer),A.texture.mipmaps.length>0?t.bindFramebuffer(i.DRAW_FRAMEBUFFER,ue.__webglFramebuffer[0]):t.bindFramebuffer(i.DRAW_FRAMEBUFFER,ue.__webglFramebuffer);for(let ce=0;ce<y.length;ce++){if(A.resolveDepthBuffer&&(A.depthBuffer&&(Q|=i.DEPTH_BUFFER_BIT),A.stencilBuffer&&A.resolveStencilBuffer&&(Q|=i.STENCIL_BUFFER_BIT)),Y){i.framebufferRenderbuffer(i.READ_FRAMEBUFFER,i.COLOR_ATTACHMENT0,i.RENDERBUFFER,ue.__webglColorRenderbuffer[ce]);const N=n.get(y[ce]).__webglTexture;i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0,i.TEXTURE_2D,N,0)}i.blitFramebuffer(0,0,H,ae,0,0,H,ae,Q,i.NEAREST),l===!0&&(Ee.length=0,Ee.push(i.COLOR_ATTACHMENT0+ce),A.depthBuffer&&A.storeMultisampledDepthBuffer===!1&&Ee.push(oe),i.invalidateFramebuffer(i.READ_FRAMEBUFFER,Ee))}if(t.bindFramebuffer(i.READ_FRAMEBUFFER,null),t.bindFramebuffer(i.DRAW_FRAMEBUFFER,null),Y)for(let ce=0;ce<y.length;ce++){t.bindFramebuffer(i.FRAMEBUFFER,ue.__webglMultisampledFramebuffer),i.framebufferRenderbuffer(i.FRAMEBUFFER,i.COLOR_ATTACHMENT0+ce,i.RENDERBUFFER,ue.__webglColorRenderbuffer[ce]);const N=n.get(y[ce]).__webglTexture;t.bindFramebuffer(i.FRAMEBUFFER,ue.__webglFramebuffer),i.framebufferTexture2D(i.DRAW_FRAMEBUFFER,i.COLOR_ATTACHMENT0+ce,i.TEXTURE_2D,N,0)}t.bindFramebuffer(i.DRAW_FRAMEBUFFER,ue.__webglMultisampledFramebuffer)}else if(A.depthBuffer&&A.storeMultisampledDepthBuffer===!1&&l){const y=A.stencilBuffer?i.DEPTH_STENCIL_ATTACHMENT:i.DEPTH_ATTACHMENT;i.invalidateFramebuffer(i.DRAW_FRAMEBUFFER,[y])}}}function Ne(A){return Math.min(s.maxSamples,A.samples)}function se(A){const y=n.get(A);return A.samples>0&&e.has("WEBGL_multisampled_render_to_texture")===!0&&y.__useRenderToTexture!==!1}function mt(A){const y=r.render.frame;h.get(A)!==y&&(h.set(A,y),A.update())}function Fe(A,y){const H=A.colorSpace,ae=A.format,Q=A.type;return A.isCompressedTexture===!0||A.isVideoTexture===!0||H!==Tn&&H!==ss&&(ct.getTransfer(H)===Mt?(ae!==Wn||Q!==Sn)&&Oe("WebGLTextures: sRGB encoded textures have to use RGBAFormat and UnsignedByteType."):qe("WebGLTextures: Unsupported texture color space:",H)),y}function Pe(A){return typeof HTMLImageElement<"u"&&A instanceof HTMLImageElement?(c.width=A.naturalWidth||A.width,c.height=A.naturalHeight||A.height):typeof VideoFrame<"u"&&A instanceof VideoFrame?(c.width=A.displayWidth,c.height=A.displayHeight):(c.width=A.width,c.height=A.height),c}this.allocateTextureUnit=Ae,this.resetTextureUnits=j,this.getTextureUnits=ee,this.setTextureUnits=de,this.setTexture2D=fe,this.setTexture2DArray=Se,this.setTexture3D=Re,this.setTextureCube=le,this.rebindTextures=lt,this.setupRenderTarget=te,this.updateRenderTargetMipmap=L,this.updateMultisampleRenderTarget=ze,this.setupDepthRenderbuffer=pt,this.setupFrameBufferTexture=Ke,this.useMultisampledRTT=se,this.dispose=z}function uy(i,e){function t(n,s=ss){let a;const r=ct.getTransfer(s);if(n===Sn)return i.UNSIGNED_BYTE;if(n===Jh)return i.UNSIGNED_SHORT_4_4_4_4;if(n===$h)return i.UNSIGNED_SHORT_5_5_5_1;if(n===kp)return i.UNSIGNED_INT_5_9_9_9_REV;if(n===Bp)return i.UNSIGNED_INT_10F_11F_11F_REV;if(n===Up)return i.BYTE;if(n===Op)return i.SHORT;if(n===vr)return i.UNSIGNED_SHORT;if(n===Yh)return i.INT;if(n===Mi)return i.UNSIGNED_INT;if(n===Mn)return i.FLOAT;if(n===Xt)return i.HALF_FLOAT;if(n===zp)return i.ALPHA;if(n===Gp)return i.RGB;if(n===Wn)return i.RGBA;if(n===rs)return i.DEPTH_COMPONENT;if(n===Gi)return i.DEPTH_STENCIL;if(n===Zh)return i.RED;if(n===Qh)return i.RED_INTEGER;if(n===Ls)return i.RG;if(n===ed)return i.RG_INTEGER;if(n===td)return i.RGBA_INTEGER;if(n===Io||n===No||n===Fo||n===Uo)if(r===Mt)if(a=e.get("WEBGL_compressed_texture_s3tc_srgb"),a!==null){if(n===Io)return a.COMPRESSED_SRGB_S3TC_DXT1_EXT;if(n===No)return a.COMPRESSED_SRGB_ALPHA_S3TC_DXT1_EXT;if(n===Fo)return a.COMPRESSED_SRGB_ALPHA_S3TC_DXT3_EXT;if(n===Uo)return a.COMPRESSED_SRGB_ALPHA_S3TC_DXT5_EXT}else return null;else if(a=e.get("WEBGL_compressed_texture_s3tc"),a!==null){if(n===Io)return a.COMPRESSED_RGB_S3TC_DXT1_EXT;if(n===No)return a.COMPRESSED_RGBA_S3TC_DXT1_EXT;if(n===Fo)return a.COMPRESSED_RGBA_S3TC_DXT3_EXT;if(n===Uo)return a.COMPRESSED_RGBA_S3TC_DXT5_EXT}else return null;if(n===Vc||n===Wc||n===qc||n===Xc)if(a=e.get("WEBGL_compressed_texture_pvrtc"),a!==null){if(n===Vc)return a.COMPRESSED_RGB_PVRTC_4BPPV1_IMG;if(n===Wc)return a.COMPRESSED_RGB_PVRTC_2BPPV1_IMG;if(n===qc)return a.COMPRESSED_RGBA_PVRTC_4BPPV1_IMG;if(n===Xc)return a.COMPRESSED_RGBA_PVRTC_2BPPV1_IMG}else return null;if(n===jc||n===Kc||n===Yc||n===Jc||n===$c||n===Xo||n===Zc)if(a=e.get("WEBGL_compressed_texture_etc"),a!==null){if(n===jc||n===Kc)return r===Mt?a.COMPRESSED_SRGB8_ETC2:a.COMPRESSED_RGB8_ETC2;if(n===Yc)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ETC2_EAC:a.COMPRESSED_RGBA8_ETC2_EAC;if(n===Jc)return a.COMPRESSED_R11_EAC;if(n===$c)return a.COMPRESSED_SIGNED_R11_EAC;if(n===Xo)return a.COMPRESSED_RG11_EAC;if(n===Zc)return a.COMPRESSED_SIGNED_RG11_EAC}else return null;if(n===Qc||n===eh||n===th||n===nh||n===ih||n===sh||n===ah||n===rh||n===oh||n===lh||n===ch||n===hh||n===dh||n===uh)if(a=e.get("WEBGL_compressed_texture_astc"),a!==null){if(n===Qc)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_4x4_KHR:a.COMPRESSED_RGBA_ASTC_4x4_KHR;if(n===eh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_5x4_KHR:a.COMPRESSED_RGBA_ASTC_5x4_KHR;if(n===th)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_5x5_KHR:a.COMPRESSED_RGBA_ASTC_5x5_KHR;if(n===nh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_6x5_KHR:a.COMPRESSED_RGBA_ASTC_6x5_KHR;if(n===ih)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_6x6_KHR:a.COMPRESSED_RGBA_ASTC_6x6_KHR;if(n===sh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_8x5_KHR:a.COMPRESSED_RGBA_ASTC_8x5_KHR;if(n===ah)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_8x6_KHR:a.COMPRESSED_RGBA_ASTC_8x6_KHR;if(n===rh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_8x8_KHR:a.COMPRESSED_RGBA_ASTC_8x8_KHR;if(n===oh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x5_KHR:a.COMPRESSED_RGBA_ASTC_10x5_KHR;if(n===lh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x6_KHR:a.COMPRESSED_RGBA_ASTC_10x6_KHR;if(n===ch)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x8_KHR:a.COMPRESSED_RGBA_ASTC_10x8_KHR;if(n===hh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_10x10_KHR:a.COMPRESSED_RGBA_ASTC_10x10_KHR;if(n===dh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_12x10_KHR:a.COMPRESSED_RGBA_ASTC_12x10_KHR;if(n===uh)return r===Mt?a.COMPRESSED_SRGB8_ALPHA8_ASTC_12x12_KHR:a.COMPRESSED_RGBA_ASTC_12x12_KHR}else return null;if(n===fh||n===ph||n===mh)if(a=e.get("EXT_texture_compression_bptc"),a!==null){if(n===fh)return r===Mt?a.COMPRESSED_SRGB_ALPHA_BPTC_UNORM_EXT:a.COMPRESSED_RGBA_BPTC_UNORM_EXT;if(n===ph)return a.COMPRESSED_RGB_BPTC_SIGNED_FLOAT_EXT;if(n===mh)return a.COMPRESSED_RGB_BPTC_UNSIGNED_FLOAT_EXT}else return null;if(n===gh||n===bh||n===jo||n===_h)if(a=e.get("EXT_texture_compression_rgtc"),a!==null){if(n===gh)return a.COMPRESSED_RED_RGTC1_EXT;if(n===bh)return a.COMPRESSED_SIGNED_RED_RGTC1_EXT;if(n===jo)return a.COMPRESSED_RED_GREEN_RGTC2_EXT;if(n===_h)return a.COMPRESSED_SIGNED_RED_GREEN_RGTC2_EXT}else return null;return n===Ds?i.UNSIGNED_INT_24_8:i[n]!==void 0?i[n]:null}return{convert:t}}const fy=`
void main() {

	gl_Position = vec4( position, 1.0 );

}`,py=`
uniform sampler2DArray depthColor;
uniform float depthWidth;
uniform float depthHeight;

void main() {

	vec2 coord = vec2( gl_FragCoord.x / depthWidth, gl_FragCoord.y / depthHeight );

	if ( coord.x >= 1.0 ) {

		gl_FragDepth = texture( depthColor, vec3( coord.x - 1.0, coord.y, 1 ) ).r;

	} else {

		gl_FragDepth = texture( depthColor, vec3( coord.x, coord.y, 0 ) ).r;

	}

}`;class my{constructor(){this.texture=null,this.mesh=null,this.depthNear=0,this.depthFar=0}init(e,t){if(this.texture===null){const n=new lm(e.texture);(e.depthNear!==t.depthNear||e.depthFar!==t.depthFar)&&(this.depthNear=e.depthNear,this.depthFar=e.depthFar),this.texture=n}}getMesh(e){if(this.texture!==null&&this.mesh===null){const t=e.cameras[0].viewport,n=new Ft({vertexShader:fy,fragmentShader:py,uniforms:{depthColor:{value:this.texture},depthWidth:{value:t.z},depthHeight:{value:t.w}}});this.mesh=new Tt(new _i(20,20),n)}return this.mesh}reset(){this.texture=null,this.mesh=null}getDepthTexture(){return this.texture}}class gy extends cs{constructor(e,t){super();const n=this;let s=null,a=1,r=null,o="local-floor",l=1,c=null,h=null,d=null,u=null,f=null,g=null;const v=typeof XRWebGLBinding<"u",m=new my,p={},_=t.getContextAttributes();let M=null,x=null;const E=[],T=[],b=new ye;let S=null,D=null;const R=new xn;R.viewport=new Ct;const C=new xn;C.viewport=new Ct;const I=[R,C],O=new b_;let P=null,z=null;this.cameraAutoUpdate=!0,this.enabled=!1,this.isPresenting=!1,this.getController=function(K){let fe=E[K];return fe===void 0&&(fe=new Ul,E[K]=fe),fe.getTargetRaySpace()},this.getControllerGrip=function(K){let fe=E[K];return fe===void 0&&(fe=new Ul,E[K]=fe),fe.getGripSpace()},this.getHand=function(K){let fe=E[K];return fe===void 0&&(fe=new Ul,E[K]=fe),fe.getHandSpace()};function G(K){const fe=T.indexOf(K.inputSource);if(fe===-1)return;const Se=E[fe];Se!==void 0&&(Se.update(K.inputSource,K.frame,c||r),Se.dispatchEvent({type:K.type,data:K.inputSource}))}function B(){s.removeEventListener("select",G),s.removeEventListener("selectstart",G),s.removeEventListener("selectend",G),s.removeEventListener("squeeze",G),s.removeEventListener("squeezestart",G),s.removeEventListener("squeezeend",G),s.removeEventListener("end",B),s.removeEventListener("inputsourceschange",ne);for(let K=0;K<E.length;K++){const fe=T[K];fe!==null&&(T[K]=null,E[K].disconnect(fe))}P=null,z=null,m.reset();for(const K in p)delete p[K];if(e.setRenderTarget(M),f=null,u=null,d=null,s=null,x=null,Ae.stop(),n.isPresenting=!1,e.setPixelRatio(S),e.setSize(b.width,b.height,!1),D!==null){const K=D.camera;K.fov=D.fov,K.zoom=D.zoom,K.updateProjectionMatrix(),D=null}n.dispatchEvent({type:"sessionend"})}this.setFramebufferScaleFactor=function(K){a=K,n.isPresenting===!0&&Oe("WebXRManager: Cannot change framebuffer scale while presenting.")},this.setReferenceSpaceType=function(K){o=K,n.isPresenting===!0&&Oe("WebXRManager: Cannot change reference space type while presenting.")},this.getReferenceSpace=function(){return c||r},this.setReferenceSpace=function(K){c=K},this.getBaseLayer=function(){return u!==null?u:f},this.getBinding=function(){return d===null&&v&&(d=new XRWebGLBinding(s,t)),d},this.getFrame=function(){return g},this.getSession=function(){return s},this.setSession=async function(K){if(s=K,s!==null){if(M=e.getRenderTarget(),s.addEventListener("select",G),s.addEventListener("selectstart",G),s.addEventListener("selectend",G),s.addEventListener("squeeze",G),s.addEventListener("squeezestart",G),s.addEventListener("squeezeend",G),s.addEventListener("end",B),s.addEventListener("inputsourceschange",ne),_.xrCompatible!==!0&&await t.makeXRCompatible(),S=e.getPixelRatio(),e.getSize(b),v&&"createProjectionLayer"in XRWebGLBinding.prototype){let Se=null,Re=null,le=null;_.depth&&(le=_.stencil?t.DEPTH24_STENCIL8:t.DEPTH_COMPONENT24,Se=_.stencil?Gi:rs,Re=_.stencil?Ds:Mi);const Ue={colorFormat:t.RGBA8,depthFormat:le,scaleFactor:a};d=this.getBinding(),u=d.createProjectionLayer(Ue),s.updateRenderState({layers:[u]}),e.setPixelRatio(1),e.setSize(u.textureWidth,u.textureHeight,!1),x=new gn(u.textureWidth,u.textureHeight,{format:Wn,type:Sn,depthTexture:new Ns(u.textureWidth,u.textureHeight,Re,void 0,void 0,void 0,void 0,void 0,void 0,Se),stencilBuffer:_.stencil,colorSpace:e.outputColorSpace,samples:_.antialias?4:0,resolveDepthBuffer:u.ignoreDepthValues===!1,resolveStencilBuffer:u.ignoreDepthValues===!1,storeMultisampledDepthBuffer:u.ignoreDepthValues===!1,storeMultisampledStencilBuffer:u.ignoreDepthValues===!1})}else{const Se={antialias:_.antialias,alpha:!0,depth:_.depth,stencil:_.stencil,framebufferScaleFactor:a};f=new XRWebGLLayer(s,t,Se),s.updateRenderState({baseLayer:f}),e.setPixelRatio(1),e.setSize(f.framebufferWidth,f.framebufferHeight,!1),x=new gn(f.framebufferWidth,f.framebufferHeight,{format:Wn,type:Sn,colorSpace:e.outputColorSpace,stencilBuffer:_.stencil,resolveDepthBuffer:f.ignoreDepthValues===!1,resolveStencilBuffer:f.ignoreDepthValues===!1,storeMultisampledDepthBuffer:f.ignoreDepthValues===!1,storeMultisampledStencilBuffer:f.ignoreDepthValues===!1})}x.isXRRenderTarget=!0,this.setFoveation(l),c=null,r=await s.requestReferenceSpace(o),Ae.setContext(s),Ae.start(),n.isPresenting=!0,n.dispatchEvent({type:"sessionstart"})}},this.getEnvironmentBlendMode=function(){if(s!==null)return s.environmentBlendMode},this.getDepthTexture=function(){return m.getDepthTexture()};function ne(K){for(let fe=0;fe<K.removed.length;fe++){const Se=K.removed[fe],Re=T.indexOf(Se);Re>=0&&(T[Re]=null,E[Re].disconnect(Se))}for(let fe=0;fe<K.added.length;fe++){const Se=K.added[fe];let Re=T.indexOf(Se);if(Re===-1){for(let Ue=0;Ue<E.length;Ue++)if(Ue>=T.length){T.push(Se),Re=Ue;break}else if(T[Ue]===null){T[Ue]=Se,Re=Ue;break}if(Re===-1)break}const le=E[Re];le&&le.connect(Se)}}function W(K,fe){fe===null?K.matrixWorld.copy(K.matrix):K.matrixWorld.multiplyMatrices(fe.matrixWorld,K.matrix),K.matrixWorldInverse.copy(K.matrixWorld).invert()}this.updateCamera=function(K){if(s===null)return;let fe=K.near,Se=K.far;m.texture!==null&&(m.depthNear>0&&(fe=m.depthNear),m.depthFar>0&&(Se=m.depthFar)),O.near=C.near=R.near=fe,O.far=C.far=R.far=Se,(P!==O.near||z!==O.far)&&(s.updateRenderState({depthNear:O.near,depthFar:O.far}),P=O.near,z=O.far),O.layers.mask=K.layers.mask|6,R.layers.mask=O.layers.mask&-5,C.layers.mask=O.layers.mask&-3;const Re=K.parent,le=O.cameras;W(O,Re);for(let Ue=0;Ue<le.length;Ue++)W(le[Ue],Re);O.projectionMatrix.copy(R.projectionMatrix),O.projectionMatrixInverse.copy(R.projectionMatrixInverse),D===null&&K.isPerspectiveCamera&&(D={camera:K,fov:K.fov,zoom:K.zoom}),j(K,O,Re)};function j(K,fe,Se){Se===null?K.matrix.copy(fe.matrixWorld):(K.matrix.copy(Se.matrixWorld),K.matrix.invert(),K.matrix.multiply(fe.matrixWorld)),K.matrix.decompose(K.position,K.quaternion,K.scale),K.updateMatrixWorld(!0),K.projectionMatrix.copy(fe.projectionMatrix),K.projectionMatrixInverse.copy(fe.projectionMatrixInverse),K.isPerspectiveCamera&&(K.fov=Sa*2*Math.atan(1/K.projectionMatrix.elements[5]),K.zoom=1)}this.getCamera=function(){return O},this.getFoveation=function(){if(!(u===null&&f===null))return l},this.setFoveation=function(K){l=K,u!==null&&(u.fixedFoveation=K),f!==null&&f.fixedFoveation!==void 0&&(f.fixedFoveation=K)},this.hasDepthSensing=function(){return m.texture!==null},this.getDepthSensingMesh=function(){return m.getMesh(O)},this.getCameraTexture=function(K){return p[K]};let ee=null;function de(K,fe){if(h=fe.getViewerPose(c||r),g=fe,h!==null){const Se=h.views;f!==null&&(e.setRenderTargetFramebuffer(x,f.framebuffer),e.setRenderTarget(x));let Re=!1;Se.length!==O.cameras.length&&(O.cameras.length=0,Re=!0);for(let ke=0;ke<Se.length;ke++){const at=Se[ke];let ot=null;if(f!==null)ot=f.getViewport(at);else{const we=d.getViewSubImage(u,at);ot=we.viewport,ke===0&&(e.setRenderTargetTextures(x,we.colorTexture,we.depthStencilTexture),e.setRenderTarget(x))}let ie=I[ke];ie===void 0&&(ie=new xn,ie.layers.enable(ke),ie.viewport=new Ct,I[ke]=ie),ie.matrix.fromArray(at.transform.matrix),ie.matrix.decompose(ie.position,ie.quaternion,ie.scale),ie.projectionMatrix.fromArray(at.projectionMatrix),ie.projectionMatrixInverse.copy(ie.projectionMatrix).invert(),ie.viewport.set(ot.x,ot.y,ot.width,ot.height),ke===0&&(O.matrix.copy(ie.matrix),O.matrix.decompose(O.position,O.quaternion,O.scale)),Re===!0&&O.cameras.push(ie)}const le=s.enabledFeatures;if(le&&le.includes("depth-sensing")&&s.depthUsage=="gpu-optimized"&&v){d=n.getBinding();const ke=d.getDepthInformation(Se[0]);ke&&ke.isValid&&ke.texture&&m.init(ke,s.renderState)}if(le&&le.includes("camera-access")&&v){e.state.unbindTexture(),d=n.getBinding();for(let ke=0;ke<Se.length;ke++){const at=Se[ke].camera;if(at){let ot=p[at];ot||(ot=new lm,p[at]=ot);const ie=d.getCameraImage(at);ot.sourceTexture=ie}}}}for(let Se=0;Se<E.length;Se++){const Re=T[Se],le=E[Se];Re!==null&&le!==void 0&&le.update(Re,fe,c||r)}ee&&ee(K,fe),fe.detectedPlanes&&n.dispatchEvent({type:"planesdetected",data:fe}),g=null}const Ae=new mm;Ae.setAnimationLoop(de),this.setAnimationLoop=function(K){ee=K},this.dispose=function(){}}}const by=new je,Tm=new $e;Tm.set(-1,0,0,0,1,0,0,0,1);function _y(i,e){function t(m,p){m.matrixAutoUpdate===!0&&m.updateMatrix(),p.value.copy(m.matrix)}function n(m,p){p.color.getRGB(m.fogColor.value,cm(i)),p.isFog?(m.fogNear.value=p.near,m.fogFar.value=p.far):p.isFogExp2&&(m.fogDensity.value=p.density)}function s(m,p,_,M,x){p.isNodeMaterial?p.uniformsNeedUpdate=!1:p.isMeshBasicMaterial?a(m,p):p.isMeshLambertMaterial?(a(m,p),p.envMap&&(m.envMapIntensity.value=p.envMapIntensity)):p.isMeshToonMaterial?(a(m,p),d(m,p)):p.isMeshPhongMaterial?(a(m,p),h(m,p),p.envMap&&(m.envMapIntensity.value=p.envMapIntensity)):p.isMeshStandardMaterial?(a(m,p),u(m,p),p.isMeshPhysicalMaterial&&f(m,p,x)):p.isMeshMatcapMaterial?(a(m,p),g(m,p)):p.isMeshDepthMaterial?a(m,p):p.isMeshDistanceMaterial?(a(m,p),v(m,p)):p.isMeshNormalMaterial?a(m,p):p.isLineBasicMaterial?(r(m,p),p.isLineDashedMaterial&&o(m,p)):p.isPointsMaterial?l(m,p,_,M):p.isSpriteMaterial?c(m,p):p.isShadowMaterial?(m.color.value.copy(p.color),m.opacity.value=p.opacity):p.isShaderMaterial&&(p.uniformsNeedUpdate=!1)}function a(m,p){m.opacity.value=p.opacity,p.color&&m.diffuse.value.copy(p.color),p.emissive&&m.emissive.value.copy(p.emissive).multiplyScalar(p.emissiveIntensity),p.map&&(m.map.value=p.map,t(p.map,m.mapTransform)),p.alphaMap&&(m.alphaMap.value=p.alphaMap,t(p.alphaMap,m.alphaMapTransform)),p.bumpMap&&(m.bumpMap.value=p.bumpMap,t(p.bumpMap,m.bumpMapTransform),m.bumpScale.value=p.bumpScale,p.side===yn&&(m.bumpScale.value*=-1)),p.normalMap&&(m.normalMap.value=p.normalMap,t(p.normalMap,m.normalMapTransform),m.normalScale.value.copy(p.normalScale),p.side===yn&&m.normalScale.value.negate()),p.displacementMap&&(m.displacementMap.value=p.displacementMap,t(p.displacementMap,m.displacementMapTransform),m.displacementScale.value=p.displacementScale,m.displacementBias.value=p.displacementBias),p.emissiveMap&&(m.emissiveMap.value=p.emissiveMap,t(p.emissiveMap,m.emissiveMapTransform)),p.specularMap&&(m.specularMap.value=p.specularMap,t(p.specularMap,m.specularMapTransform)),p.alphaTest>0&&(m.alphaTest.value=p.alphaTest);const _=e.get(p),M=_.envMap,x=_.envMapRotation;M&&(m.envMap.value=M,m.envMapRotation.value.setFromMatrix4(by.makeRotationFromEuler(x)).transpose(),M.isCubeTexture&&M.isRenderTargetTexture===!1&&m.envMapRotation.value.premultiply(Tm),m.reflectivity.value=p.reflectivity,m.ior.value=p.ior,m.refractionRatio.value=p.refractionRatio),p.lightMap&&(m.lightMap.value=p.lightMap,m.lightMapIntensity.value=p.lightMapIntensity,t(p.lightMap,m.lightMapTransform)),p.aoMap&&(m.aoMap.value=p.aoMap,m.aoMapIntensity.value=p.aoMapIntensity,t(p.aoMap,m.aoMapTransform))}function r(m,p){m.diffuse.value.copy(p.color),m.opacity.value=p.opacity,p.map&&(m.map.value=p.map,t(p.map,m.mapTransform))}function o(m,p){m.dashSize.value=p.dashSize,m.totalSize.value=p.dashSize+p.gapSize,m.scale.value=p.scale}function l(m,p,_,M){m.diffuse.value.copy(p.color),m.opacity.value=p.opacity,m.size.value=p.size*_,m.scale.value=M*.5,p.map&&(m.map.value=p.map,t(p.map,m.uvTransform)),p.alphaMap&&(m.alphaMap.value=p.alphaMap,t(p.alphaMap,m.alphaMapTransform)),p.alphaTest>0&&(m.alphaTest.value=p.alphaTest)}function c(m,p){m.diffuse.value.copy(p.color),m.opacity.value=p.opacity,m.rotation.value=p.rotation,p.map&&(m.map.value=p.map,t(p.map,m.mapTransform)),p.alphaMap&&(m.alphaMap.value=p.alphaMap,t(p.alphaMap,m.alphaMapTransform)),p.alphaTest>0&&(m.alphaTest.value=p.alphaTest)}function h(m,p){m.specular.value.copy(p.specular),m.shininess.value=Math.max(p.shininess,1e-4)}function d(m,p){p.gradientMap&&(m.gradientMap.value=p.gradientMap)}function u(m,p){m.metalness.value=p.metalness,p.metalnessMap&&(m.metalnessMap.value=p.metalnessMap,t(p.metalnessMap,m.metalnessMapTransform)),m.roughness.value=p.roughness,p.roughnessMap&&(m.roughnessMap.value=p.roughnessMap,t(p.roughnessMap,m.roughnessMapTransform)),p.envMap&&(m.envMapIntensity.value=p.envMapIntensity)}function f(m,p,_){m.ior.value=p.ior,p.diffuseRoughness>0&&(m.diffuseRoughness.value=p.diffuseRoughness,p.diffuseRoughnessMap&&(m.diffuseRoughnessMap.value=p.diffuseRoughnessMap,t(p.diffuseRoughnessMap,m.diffuseRoughnessMapTransform))),p.sheen>0&&(m.sheenColor.value.copy(p.sheenColor).multiplyScalar(p.sheen),m.sheenRoughness.value=p.sheenRoughness,p.sheenColorMap&&(m.sheenColorMap.value=p.sheenColorMap,t(p.sheenColorMap,m.sheenColorMapTransform)),p.sheenRoughnessMap&&(m.sheenRoughnessMap.value=p.sheenRoughnessMap,t(p.sheenRoughnessMap,m.sheenRoughnessMapTransform))),p.clearcoat>0&&(m.clearcoat.value=p.clearcoat,m.clearcoatRoughness.value=p.clearcoatRoughness,p.clearcoatMap&&(m.clearcoatMap.value=p.clearcoatMap,t(p.clearcoatMap,m.clearcoatMapTransform)),p.clearcoatRoughnessMap&&(m.clearcoatRoughnessMap.value=p.clearcoatRoughnessMap,t(p.clearcoatRoughnessMap,m.clearcoatRoughnessMapTransform)),p.clearcoatNormalMap&&(m.clearcoatNormalMap.value=p.clearcoatNormalMap,t(p.clearcoatNormalMap,m.clearcoatNormalMapTransform),m.clearcoatNormalScale.value.copy(p.clearcoatNormalScale),p.side===yn&&m.clearcoatNormalScale.value.negate())),p.dispersion>0&&(m.dispersion.value=p.dispersion),p.retroreflectivity>0&&(m.retroreflectivity.value=p.retroreflectivity),p.iridescence>0&&(m.iridescence.value=p.iridescence,m.iridescenceIOR.value=p.iridescenceIOR,m.iridescenceThicknessMinimum.value=p.iridescenceThicknessMinimum,m.iridescenceThicknessMaximum.value=p.iridescenceThicknessMaximum,p.iridescenceMap&&(m.iridescenceMap.value=p.iridescenceMap,t(p.iridescenceMap,m.iridescenceMapTransform)),p.iridescenceThicknessMap&&(m.iridescenceThicknessMap.value=p.iridescenceThicknessMap,t(p.iridescenceThicknessMap,m.iridescenceThicknessMapTransform))),p.transmission>0&&(m.transmission.value=p.transmission,m.transmissionSamplerMap.value=_.texture,m.transmissionSamplerSize.value.set(_.width,_.height),p.transmissionMap&&(m.transmissionMap.value=p.transmissionMap,t(p.transmissionMap,m.transmissionMapTransform)),m.thickness.value=p.thickness,p.thicknessMap&&(m.thicknessMap.value=p.thicknessMap,t(p.thicknessMap,m.thicknessMapTransform)),m.attenuationDistance.value=p.attenuationDistance,m.attenuationColor.value.copy(p.attenuationColor)),p.anisotropy>0&&(m.anisotropyVector.value.set(p.anisotropy*Math.cos(p.anisotropyRotation),p.anisotropy*Math.sin(p.anisotropyRotation)),p.anisotropyMap&&(m.anisotropyMap.value=p.anisotropyMap,t(p.anisotropyMap,m.anisotropyMapTransform))),m.specularIntensity.value=p.specularIntensity,m.specularColor.value.copy(p.specularColor),p.specularColorMap&&(m.specularColorMap.value=p.specularColorMap,t(p.specularColorMap,m.specularColorMapTransform)),p.specularIntensityMap&&(m.specularIntensityMap.value=p.specularIntensityMap,t(p.specularIntensityMap,m.specularIntensityMapTransform))}function g(m,p){p.matcap&&(m.matcap.value=p.matcap)}function v(m,p){const _=e.get(p).light;m.referencePosition.value.setFromMatrixPosition(_.matrixWorld),m.nearDistance.value=_.shadow.camera.near,m.farDistance.value=_.shadow.camera.far}return{refreshFogUniforms:n,refreshMaterialUniforms:s}}function vy(i,e,t,n){let s={},a={};function r(_,M){const x=M.program;n.uniformBlockBinding(_,x,s[_.id])}function o(_,M){let x=s[_.id];x===void 0&&(g(_),x=l(_),s[_.id]=x,_.addEventListener("dispose",m));const E=M.program;n.updateUBOMapping(_,E);const T=e.render.frame;a[_.id]!==T&&(c(_),a[_.id]=T)}function l(_){const M=i.createBuffer(),x=_.__size,E=_.usage;return i.bindBuffer(i.UNIFORM_BUFFER,M),i.bufferData(i.UNIFORM_BUFFER,x,E),i.bindBuffer(i.UNIFORM_BUFFER,null),M}function c(_){const M=s[_.id],x=_.uniforms,E=_.__cache;i.bindBuffer(i.UNIFORM_BUFFER,M);for(let T=0,b=x.length;T<b;T++){const S=x[T];if(Array.isArray(S))for(let D=0,R=S.length;D<R;D++)h(S[D],T,D,E);else h(S,T,0,E)}i.bindBuffer(i.UNIFORM_BUFFER,null)}function h(_,M,x,E){if(u(_,M,x,E)===!0){const T=_.__offset,b=_.value;if(Array.isArray(b)){let S=0;for(let D=0;D<b.length;D++){const R=b[D],C=v(R,!0);d(R,_.__data,S),S+=C.storage/Float32Array.BYTES_PER_ELEMENT}}else d(b,_.__data,0);i.bufferSubData(i.UNIFORM_BUFFER,T,_.__data)}}function d(_,M,x){typeof _=="number"||typeof _=="boolean"?M[x]=_:_.isMatrix3?(M[x]=_.elements[0],M[x+1]=_.elements[1],M[x+2]=_.elements[2],M[x+3]=0,M[x+4]=_.elements[3],M[x+5]=_.elements[4],M[x+6]=_.elements[5],M[x+7]=0,M[x+8]=_.elements[6],M[x+9]=_.elements[7],M[x+10]=_.elements[8],M[x+11]=0):ArrayBuffer.isView(_)?M.set(_.subarray(0,M.length-x),x):_.toArray(M,x)}function u(_,M,x,E){const T=_.value,b=M+"_"+x;if(Array.isArray(T)){E[b]===void 0&&(E[b]=[]);const S=E[b];let D=!1;for(let R=0;R<T.length;R++)f(T[R],S,R)===!0&&(D=!0);return D}return f(T,E,b)}function f(_,M,x){if(M[x]===void 0)return typeof _=="number"||typeof _=="boolean"?M[x]=_:ArrayBuffer.isView(_)?M[x]=_.slice():M[x]=_.clone(),!0;{const E=M[x];if(typeof _=="number"||typeof _=="boolean"){if(E!==_)return M[x]=_,!0}else{if(ArrayBuffer.isView(_))return!0;if(E.equals(_)===!1)return E.copy(_),!0}}return!1}function g(_){const M=_.uniforms;let x=0;const E=16;for(let b=0,S=M.length;b<S;b++){const D=Array.isArray(M[b])?M[b]:[M[b]];for(let R=0,C=D.length;R<C;R++){const I=D[R],O=Array.isArray(I.value)?I.value:[I.value],P=Array.isArray(M[b])||Array.isArray(I.value);let z=x;for(let B=0,ne=O.length;B<ne;B++){const W=O[B],j=v(W,P),ee=x%E,de=ee%j.boundary,Ae=ee+de;x+=de,Ae!==0&&E-Ae<j.storage&&(x+=E-Ae),B===0&&(z=x),x+=j.storage}const G=I.type==="int"?Int32Array:I.type==="uint"?Uint32Array:Float32Array;I.__data=new G((x-z)/Float32Array.BYTES_PER_ELEMENT),I.__offset=z}}const T=x%E;return T>0&&(x+=E-T),_.__size=x,_.__cache={},this}function v(_,M){const x={boundary:0,storage:0};return typeof _=="number"||typeof _=="boolean"?(x.boundary=4,x.storage=4):_.isVector2?(x.boundary=8,x.storage=8):_.isVector3||_.isColor?(x.boundary=16,x.storage=12):_.isVector4?(x.boundary=16,x.storage=16):_.isMatrix3?(x.boundary=16,x.storage=48):_.isMatrix4?(x.boundary=16,x.storage=64):_.isTexture?Oe("WebGLRenderer: Texture samplers can not be part of an uniforms group."):ArrayBuffer.isView(_)?(x.boundary=16,x.storage=_.byteLength):Oe("WebGLRenderer: Unsupported uniform value type.",_),M===!0&&(x.boundary=16,x.storage=Math.ceil(x.storage/16)*16),x}function m(_){const M=_.target;M.removeEventListener("dispose",m),i.deleteBuffer(s[M.id]),delete s[M.id],delete a[M.id]}function p(){for(const _ in s)i.deleteBuffer(s[_]);s={},a={}}return{bind:r,update:o,dispose:p}}const xy=new Uint16Array([12469,15057,12620,14925,13266,14620,13807,14376,14323,13990,14545,13625,14713,13328,14840,12882,14931,12528,14996,12233,15039,11829,15066,11525,15080,11295,15085,10976,15082,10705,15073,10495,13880,14564,13898,14542,13977,14430,14158,14124,14393,13732,14556,13410,14702,12996,14814,12596,14891,12291,14937,11834,14957,11489,14958,11194,14943,10803,14921,10506,14893,10278,14858,9960,14484,14039,14487,14025,14499,13941,14524,13740,14574,13468,14654,13106,14743,12678,14818,12344,14867,11893,14889,11509,14893,11180,14881,10751,14852,10428,14812,10128,14765,9754,14712,9466,14764,13480,14764,13475,14766,13440,14766,13347,14769,13070,14786,12713,14816,12387,14844,11957,14860,11549,14868,11215,14855,10751,14825,10403,14782,10044,14729,9651,14666,9352,14599,9029,14967,12835,14966,12831,14963,12804,14954,12723,14936,12564,14917,12347,14900,11958,14886,11569,14878,11247,14859,10765,14828,10401,14784,10011,14727,9600,14660,9289,14586,8893,14508,8533,15111,12234,15110,12234,15104,12216,15092,12156,15067,12010,15028,11776,14981,11500,14942,11205,14902,10752,14861,10393,14812,9991,14752,9570,14682,9252,14603,8808,14519,8445,14431,8145,15209,11449,15208,11451,15202,11451,15190,11438,15163,11384,15117,11274,15055,10979,14994,10648,14932,10343,14871,9936,14803,9532,14729,9218,14645,8742,14556,8381,14461,8020,14365,7603,15273,10603,15272,10607,15267,10619,15256,10631,15231,10614,15182,10535,15118,10389,15042,10167,14963,9787,14883,9447,14800,9115,14710,8665,14615,8318,14514,7911,14411,7507,14279,7198,15314,9675,15313,9683,15309,9712,15298,9759,15277,9797,15229,9773,15166,9668,15084,9487,14995,9274,14898,8910,14800,8539,14697,8234,14590,7790,14479,7409,14367,7067,14178,6621,15337,8619,15337,8631,15333,8677,15325,8769,15305,8871,15264,8940,15202,8909,15119,8775,15022,8565,14916,8328,14804,8009,14688,7614,14569,7287,14448,6888,14321,6483,14088,6171,15350,7402,15350,7419,15347,7480,15340,7613,15322,7804,15287,7973,15229,8057,15148,8012,15046,7846,14933,7611,14810,7357,14682,7069,14552,6656,14421,6316,14251,5948,14007,5528,15356,5942,15356,5977,15353,6119,15348,6294,15332,6551,15302,6824,15249,7044,15171,7122,15070,7050,14949,6861,14818,6611,14679,6349,14538,6067,14398,5651,14189,5311,13935,4958,15359,4123,15359,4153,15356,4296,15353,4646,15338,5160,15311,5508,15263,5829,15188,6042,15088,6094,14966,6001,14826,5796,14678,5543,14527,5287,14377,4985,14133,4586,13869,4257,15360,1563,15360,1642,15358,2076,15354,2636,15341,3350,15317,4019,15273,4429,15203,4732,15105,4911,14981,4932,14836,4818,14679,4621,14517,4386,14359,4156,14083,3795,13808,3437,15360,122,15360,137,15358,285,15355,636,15344,1274,15322,2177,15281,2765,15215,3223,15120,3451,14995,3569,14846,3567,14681,3466,14511,3305,14344,3121,14037,2800,13753,2467,15360,0,15360,1,15359,21,15355,89,15346,253,15325,479,15287,796,15225,1148,15133,1492,15008,1749,14856,1882,14685,1886,14506,1783,14324,1608,13996,1398,13702,1183]);let ai=null;function Sy(){return ai===null&&(ai=new Is(xy,16,16,Ls,Xt),ai.name="DFG_LUT",ai.minFilter=Nt,ai.magFilter=Nt,ai.wrapS=Vn,ai.wrapT=Vn,ai.generateMipmaps=!1,ai.needsUpdate=!0),ai}class My{constructor(e={}){const{canvas:t=q1(),context:n=null,depth:s=!0,stencil:a=!1,alpha:r=!1,antialias:o=!1,premultipliedAlpha:l=!0,preserveDrawingBuffer:c=!1,powerPreference:h="default",failIfMajorPerformanceCaveat:d=!1,reversedDepthBuffer:u=!1,outputBufferType:f=Sn}=e;this.isWebGLRenderer=!0;let g;if(n!==null){if(typeof WebGLRenderingContext<"u"&&n instanceof WebGLRenderingContext)throw new Error("THREE.WebGLRenderer: WebGL 1 is not supported since r163.");g=n.getContextAttributes().alpha}else g=r;const v=f,m=new Set([td,ed,Qh]),p=new Set([Sn,Mi,vr,Ds,Jh,$h]),_=new Uint32Array(4),M=new Int32Array(4),x={textures:[],min:[],max:[],resolution:[]};let E=null,T=null;const b=[],S=[];let D=null;this.domElement=t,this.debug={checkShaderErrors:!0,diagnostics:{keywords:!1},onShaderError:null},this.autoClear=!0,this.autoClearColor=!0,this.autoClearDepth=!0,this.autoClearStencil=!0,this.sortObjects=!0,this.clippingPlanes=[],this.localClippingEnabled=!1,this.toneMapping=Wi,this.toneMappingExposure=1,this.transmissionResolutionScale=1;const R=this;let C=!1,I=null,O=null,P=null,z=null;this._outputColorSpace=zt;let G=0,B=0,ne=null,W=-1,j=null;const ee=new Ct,de=new Ct;let Ae=null;const K=new He(0);let fe=0,Se=t.width,Re=t.height,le=1,Ue=null,ft=null;const ke=new Ct(0,0,Se,Re),at=new Ct(0,0,Se,Re);let ot=!1;const ie=new Er,we=new cd;let Me=!1,Ze=!1;const Ke=new je,wt=new F,Ye=new Ct,pt={background:null,fog:null,environment:null,overrideMaterial:null,isScene:!0};let lt=!1;function te(){return ne===null?le:1}let L=n;function Ee(w,U){return t.getContext(w,U)}let ze,Ne,se,mt,Fe,Pe,A,y,H,ae,Q,oe,ue,Y,$,ce,N,Z,J,me,he,pe,Be;try{const w={alpha:!0,depth:s,stencil:a,antialias:o,premultipliedAlpha:l,preserveDrawingBuffer:c,powerPreference:h,failIfMajorPerformanceCaveat:d};if("setAttribute"in t&&t.setAttribute("data-engine",`three.js r${jh}`),t.addEventListener("webglcontextlost",We,!1),t.addEventListener("webglcontextrestored",Qe,!1),t.addEventListener("webglcontextcreationerror",_e,!1),L===null){const U="webgl2";if(L=Ee(U,w),L===null)throw Ee(U)?new Error("THREE.WebGLRenderer: Error creating WebGL context with your selected attributes."):new Error("THREE.WebGLRenderer: Error creating WebGL context.")}et()}catch(w){throw t.removeEventListener("webglcontextlost",We,!1),t.removeEventListener("webglcontextrestored",Qe,!1),t.removeEventListener("webglcontextcreationerror",_e,!1),qe("WebGLRenderer: "+w.message),w}function et(){ze=new TS(L),ze.init(),he=new uy(L,ze),Ne=new pS(L,ze,e,he),se=new hy(L,ze),Ne.reversedDepthBuffer&&u&&se.buffers.depth.setReversed(!0),O=L.createFramebuffer(),P=L.createFramebuffer(),z=L.createFramebuffer(),mt=new RS(L),Fe=new JM,Pe=new dy(L,ze,se,Fe,Ne,he,mt),A=new wS(R),y=new P_(L),pe=new uS(L,y),H=new ES(L,y,mt,pe),ae=new PS(L,H,y,pe,mt),Z=new CS(L,Ne,Pe),$=new mS(Fe),Q=new YM(R,A,ze,Ne,pe,$),oe=new _y(R,Fe),ue=new ZM,Y=new sy(ze),N=new dS(R,A,se,ae,g,l),ce=new cy(R,ae,Ne),Be=new vy(L,mt,Ne,se),J=new fS(L,ze,mt),me=new AS(L,ze,mt),mt.programs=Q.programs,R.capabilities=Ne,R.extensions=ze,R.properties=Fe,R.renderLists=ue,R.shadowMap=ce,R.state=se,R.info=mt}v!==Sn&&(D=new LS(v,t.width,t.height,o,s,a));const re=new gy(R,L);this.xr=re,this.getContext=function(){return L},this.getContextAttributes=function(){return L.getContextAttributes()},this.forceContextLoss=function(){const w=ze.get("WEBGL_lose_context");w&&w.loseContext()},this.forceContextRestore=function(){const w=ze.get("WEBGL_lose_context");w&&w.restoreContext()},this.getPixelRatio=function(){return le},this.setPixelRatio=function(w){w!==void 0&&(le=w,this.setSize(Se,Re,!1))},this.getSize=function(w){return w.set(Se,Re)},this.setSize=function(w,U,X=!0){if(re.isPresenting){Oe("WebGLRenderer: Can't change size while VR device is presenting.");return}Se=w,Re=U,t.width=Math.floor(w*le),t.height=Math.floor(U*le),X===!0&&(t.style.width=w+"px",t.style.height=U+"px"),D!==null&&D.setSize(t.width,t.height),this.setViewport(0,0,w,U)},this.getDrawingBufferSize=function(w){return w.set(Se*le,Re*le).floor()},this.setDrawingBufferSize=function(w,U,X){Se=w,Re=U,le=X,t.width=Math.floor(w*X),t.height=Math.floor(U*X),this.setViewport(0,0,w,U)},this.setEffects=function(w){if(v===Sn){qe("WebGLRenderer: setEffects() requires outputBufferType set to HalfFloatType or FloatType.");return}if(w){for(let U=0;U<w.length;U++)if(w[U].isOutputPass===!0){Oe("WebGLRenderer: OutputPass is not needed in setEffects(). Tone mapping and color space conversion are applied automatically.");break}}D.setEffects(w||[])},this.getCurrentViewport=function(w){return w.copy(ee)},this.getViewport=function(w){return w.copy(ke)},this.setViewport=function(w,U,X,V){w.isVector4?ke.set(w.x,w.y,w.z,w.w):ke.set(w,U,X,V),se.viewport(ee.copy(ke).multiplyScalar(te()).round())},this.getScissor=function(w){return w.copy(at)},this.setScissor=function(w,U,X,V){w.isVector4?at.set(w.x,w.y,w.z,w.w):at.set(w,U,X,V),se.scissor(de.copy(at).multiplyScalar(te()).round())},this.getScissorTest=function(){return ot},this.setScissorTest=function(w){se.setScissorTest(ot=w)},this.setOpaqueSort=function(w){Ue=w},this.setTransparentSort=function(w){ft=w},this.getClearColor=function(w){return w.copy(N.getClearColor())},this.setClearColor=function(){N.setClearColor(...arguments)},this.getClearAlpha=function(){return N.getClearAlpha()},this.setClearAlpha=function(){N.setClearAlpha(...arguments)},this.clear=function(w=!0,U=!0,X=!0){let V=0;if(w){let q=!1;if(ne!==null){const be=ne.texture.format;q=m.has(be)}if(q){const be=ne.texture.type,Ce=p.has(be),ge=N.getClearColor(),xe=N.getClearAlpha(),Ie=ge.r,Je=ge.g,ht=ge.b;Ce?(_[0]=Ie,_[1]=Je,_[2]=ht,_[3]=xe,L.clearBufferuiv(L.COLOR,0,_)):(M[0]=Ie,M[1]=Je,M[2]=ht,M[3]=xe,L.clearBufferiv(L.COLOR,0,M))}else V|=L.COLOR_BUFFER_BIT}U&&(V|=L.DEPTH_BUFFER_BIT,this.state.buffers.depth.setMask(!0)),X&&(V|=L.STENCIL_BUFFER_BIT,this.state.buffers.stencil.setMask(4294967295)),V!==0&&L.clear(V)},this.clearColor=function(){this.clear(!0,!1,!1)},this.clearDepth=function(){this.clear(!1,!0,!1)},this.clearStencil=function(){this.clear(!1,!1,!0)},this.setNodesHandler=function(w){w.setRenderer(this),I=w},this.dispose=function(){t.removeEventListener("webglcontextlost",We,!1),t.removeEventListener("webglcontextrestored",Qe,!1),t.removeEventListener("webglcontextcreationerror",_e,!1),N.dispose(),ue.dispose(),Y.dispose(),Pe.dispose(),Fe.dispose(),A.dispose(),ae.dispose(),H.dispose(),pe.dispose(),Be.dispose(),Q.dispose(),re.dispose(),re.removeEventListener("sessionstart",Ld),re.removeEventListener("sessionend",Id),hs.stop()};function We(w){w.preventDefault(),Jo("WebGLRenderer: Context Lost."),C=!0}function Qe(){Jo("WebGLRenderer: Context Restored."),C=!1;const w=mt.autoReset,U=ce.enabled,X=ce.autoUpdate,V=ce.needsUpdate,q=ce.type;et(),mt.autoReset=w,ce.enabled=U,ce.autoUpdate=X,ce.needsUpdate=V,ce.type=q}function _e(w){qe("WebGLRenderer: A WebGL context could not be created. Reason: ",w.statusMessage)}function St(w){const U=w.target;U.removeEventListener("dispose",St),Jt(U)}function Jt(w){Xi(w),Fe.remove(w)}function Xi(w){const U=Fe.get(w).programs;U!==void 0&&(U.forEach(function(X){Q.releaseProgram(X)}),w.isShaderMaterial&&Q.releaseShaderCache(w))}this.renderBufferDirect=function(w,U,X,V,q,be){U===null&&(U=pt);const Ce=q.isMesh&&q.matrixWorld.determinantAffine()<0,ge=d0(w,U,X,V,q);se.setMaterial(V,Ce);let xe=X.index,Ie=1;if(V.wireframe===!0){if(xe=H.getWireframeAttribute(X),xe===void 0)return;Ie=2}const Je=X.drawRange,ht=X.attributes.position;let De=Je.start*Ie,dt=(Je.start+Je.count)*Ie;be!==null&&(De=Math.max(De,be.start*Ie),dt=Math.min(dt,(be.start+be.count)*Ie)),xe!==null?(De=Math.max(De,0),dt=Math.min(dt,xe.count)):ht!=null&&(De=Math.max(De,0),dt=Math.min(dt,ht.count));const kt=dt-De;if(kt<0||kt===1/0)return;pe.setup(q,V,ge,X,xe);let Rt,Et=J;if(xe!==null&&(Rt=y.get(xe),Et=me,Et.setIndex(Rt)),q.isMesh)V.wireframe===!0?(se.setLineWidth(V.wireframeLinewidth*te()),Et.setMode(L.LINES)):Et.setMode(L.TRIANGLES);else if(q.isLine){let ln=V.linewidth;ln===void 0&&(ln=1),se.setLineWidth(ln*te()),q.isLineSegments?Et.setMode(L.LINES):q.isLineLoop?Et.setMode(L.LINE_LOOP):Et.setMode(L.LINE_STRIP)}else q.isPoints?Et.setMode(L.POINTS):q.isSprite&&Et.setMode(L.TRIANGLES);if(q.isBatchedMesh)if(ze.get("WEBGL_multi_draw"))Et.renderMultiDraw(q._multiDrawStarts,q._multiDrawCounts,q._multiDrawCount);else{const ln=q._multiDrawStarts,Le=q._multiDrawCounts,un=q._multiDrawCount,_t=xe?y.get(xe).bytesPerElement:1,ds=Fe.get(V).currentProgram.getUniforms();for(let cn=0;cn<un;cn++)ds.setValue(L,"_gl_DrawID",cn),Et.render(ln[cn]/_t,Le[cn])}else if(q.isInstancedMesh)Et.renderInstances(De,kt,q.count);else if(X.isInstancedBufferGeometry){const ln=X._maxInstanceCount!==void 0?X._maxInstanceCount:1/0,Le=Math.min(X.instanceCount,ln);Et.renderInstances(De,kt,Le)}else Et.render(De,kt)};function Dd(w,U,X,V){I!==null&&w.isNodeMaterial&&I.setObject(V,w),Me===!0&&$.setState(w,X,!1),w.transparent===!0&&w.side===In&&w.forceSinglePass===!1?(w.side=yn,w.needsUpdate=!0,Da(w,U,V),w.side=as,w.needsUpdate=!0,Da(w,U,V),w.side=In):Da(w,U,V)}this.compile=function(w,U,X=null){X===null&&(X=w),I!==null&&I.renderStart(w,U,X),T=Y.get(X),T.init(U),S.push(T),X.traverseVisible(function(q){q.isLight&&q.layers.test(U.layers)&&(T.pushLight(q),q.castShadow&&T.pushShadow(q))}),w!==X&&w.traverseVisible(function(q){q.isLight&&q.layers.test(U.layers)&&(T.pushLight(q),q.castShadow&&T.pushShadow(q))}),T.setupLights(),I!==null&&I.updateLights(T.state.lightsArray),Ze=this.localClippingEnabled,Me=$.init(this.clippingPlanes,Ze),Me===!0&&$.setGlobalState(this.clippingPlanes,U),I!==null&&ce.render(T.state.shadowsArray,X,U);const V=new Set;return w.traverse(function(q){if(!(q.isMesh||q.isPoints||q.isLine||q.isSprite))return;const be=q.material;if(be)if(Array.isArray(be))for(let Ce=0;Ce<be.length;Ce++){const ge=be[Ce];Dd(ge,X,U,q),V.add(ge)}else Dd(be,X,U,q),V.add(be)}),T=S.pop(),I!==null&&I.renderEnd(),V},this.compileAsync=function(w,U,X=null){const V=this.compile(w,U,X);return new Promise(q=>{function be(){if(V.forEach(function(Ce){const xe=Fe.get(Ce).currentProgram;(xe===void 0||xe.isReady())&&V.delete(Ce)}),V.size===0){q(w);return}setTimeout(be,10)}ze.get("KHR_parallel_shader_compile")!==null?be():setTimeout(be,10)})};let _l=null;function c0(w){_l&&_l(w)}function Ld(){hs.stop()}function Id(){hs.start()}const hs=new mm;hs.setAnimationLoop(c0),typeof self<"u"&&hs.setContext(self),this.setAnimationLoop=function(w){_l=w,re.setAnimationLoop(w),w===null?hs.stop():hs.start()},re.addEventListener("sessionstart",Ld),re.addEventListener("sessionend",Id),this.render=function(w,U){if(U!==void 0&&U.isCamera!==!0){qe("WebGLRenderer.render: camera is not an instance of THREE.Camera.");return}if(C===!0)return;I!==null&&I.renderStart(w,U);const X=re.enabled===!0&&re.isPresenting===!0,V=D!==null&&(ne===null||X)&&D.begin(R,ne);if(w.matrixWorldAutoUpdate===!0&&w.updateMatrixWorld(),U.parent===null&&U.matrixWorldAutoUpdate===!0&&U.updateMatrixWorld(),re.enabled===!0&&re.isPresenting===!0&&(D===null||D.isCompositing()===!1)&&(re.cameraAutoUpdate===!0&&re.updateCamera(U),U=re.getCamera()),w.isScene===!0&&w.onBeforeRender(R,w,U,ne),T=Y.get(w,S.length),T.init(U),T.state.textureUnits=Pe.getTextureUnits(),S.push(T),Ke.multiplyMatrices(U.projectionMatrix,U.matrixWorldInverse),U.isArrayCamera?we.setFromArrayCamera(U):ie.setFromProjectionMatrix(Ke,ei,U.reversedDepth),Ze=this.localClippingEnabled,Me=$.init(this.clippingPlanes,Ze),E=ue.get(w,b.length),E.init(),b.push(E),this.info.render.frame++,re.enabled===!0&&re.isPresenting===!0){const Ce=R.xr.getDepthSensingMesh();Ce!==null&&vl(Ce,U,-1/0,R.sortObjects)}vl(w,U,0,R.sortObjects),E.finish(),I!==null&&I.updateLights(T.state.lightsArray),R.sortObjects===!0&&E.sort(Ue,ft),lt=re.enabled===!1||re.isPresenting===!1||re.hasDepthSensing()===!1,lt&&N.addToRenderList(E,w),this.info.autoReset===!0&&this.info.reset(),Me===!0&&$.beginShadows();const q=T.state.shadowsArray;if(ce.render(q,w,U),Me===!0&&$.endShadows(),(V&&D.hasRenderPass())===!1){const Ce=E.opaque,ge=E.transmissive;if(T.setupLights(),U.isArrayCamera){const xe=U.cameras;if(ge.length>0)for(let Ie=0,Je=xe.length;Ie<Je;Ie++){const ht=xe[Ie];Fd(Ce,ge,w,ht)}lt&&N.render(w);for(let Ie=0,Je=xe.length;Ie<Je;Ie++){const ht=xe[Ie];Nd(E,w,ht,ht.viewport)}}else ge.length>0&&Fd(Ce,ge,w,U),lt&&N.render(w),Nd(E,w,U)}ne!==null&&B===0&&(Pe.updateMultisampleRenderTarget(ne),Pe.updateRenderTargetMipmap(ne)),V&&D.end(R),w.isScene===!0&&w.onAfterRender(R,w,U),pe.resetDefaultState(),W=-1,j=null,S.pop(),S.length>0?(T=S[S.length-1],Pe.setTextureUnits(T.state.textureUnits),Me===!0&&$.setGlobalState(R.clippingPlanes,T.state.camera)):T=null,b.pop(),b.length>0?E=b[b.length-1]:E=null,I!==null&&I.renderEnd()};function vl(w,U,X,V){if(w.visible===!1)return;if(w.layers.test(U.layers)){if(w.isGroup)X=w.renderOrder;else if(w.isLOD)w.autoUpdate===!0&&w.update(U);else if(w.isLight)T.pushLight(w),w.castShadow&&T.pushShadow(w);else if(w.isSprite){const Ce=U.isArrayCamera?we:ie;if(!w.frustumCulled||w.intersectsFrustum(Ce)){V&&Ye.setFromMatrixPosition(w.matrixWorld).applyMatrix4(Ke);const ge=ae.update(w),xe=w.material;xe.visible&&E.push(w,ge,xe,X,Ye.z,null,U)}}else if(w.isMesh||w.isLine||w.isPoints){const Ce=U.isArrayCamera?we:ie;if(!w.frustumCulled||w.intersectsFrustum(Ce)){const ge=ae.update(w),xe=w.material;if(V&&(w.boundingSphere!==void 0?(w.boundingSphere===null&&w.computeBoundingSphere(),Ye.copy(w.boundingSphere.center)):(ge.boundingSphere===null&&ge.computeBoundingSphere(),Ye.copy(ge.boundingSphere.center)),Ye.applyMatrix4(w.matrixWorld).applyMatrix4(Ke)),Array.isArray(xe)){const Ie=ge.groups;for(let Je=0,ht=Ie.length;Je<ht;Je++){const De=Ie[Je],dt=xe[De.materialIndex];dt&&dt.visible&&E.push(w,ge,dt,X,Ye.z,De,U)}}else xe.visible&&E.push(w,ge,xe,X,Ye.z,null,U)}}}const be=w.children;for(let Ce=0,ge=be.length;Ce<ge;Ce++)vl(be[Ce],U,X,V)}function Nd(w,U,X,V){const{opaque:q,transmissive:be,transparent:Ce}=w;T.setupLightsView(X),Me===!0&&$.setGlobalState(R.clippingPlanes,X),V&&se.viewport(ee.copy(V)),q.length>0&&Ur(q,U,X),be.length>0&&Ur(be,U,X),Ce.length>0&&Ur(Ce,U,X),se.buffers.depth.setTest(!0),se.buffers.depth.setMask(!0),se.buffers.color.setMask(!0),se.setPolygonOffset(!1)}function Fd(w,U,X,V){if((X.isScene===!0?X.overrideMaterial:null)!==null)return;if(T.state.transmissionRenderTarget[V.id]===void 0){const De=ze.has("EXT_color_buffer_half_float")||ze.has("EXT_color_buffer_float");T.state.transmissionRenderTarget[V.id]=new gn(1,1,{generateMipmaps:!0,type:De?Xt:Sn,minFilter:Qn,samples:Math.max(4,Ne.samples),stencilBuffer:a,resolveDepthBuffer:!1,resolveStencilBuffer:!1,storeMultisampledDepthBuffer:!1,storeMultisampledStencilBuffer:!1,colorSpace:ct.workingColorSpace})}const be=T.state.transmissionRenderTarget[V.id],Ce=V.viewport||ee;be.setSize(Ce.z*R.transmissionResolutionScale,Ce.w*R.transmissionResolutionScale);const ge=R.getRenderTarget(),xe=R.getActiveCubeFace(),Ie=R.getActiveMipmapLevel();R.setRenderTarget(be),R.getClearColor(K),fe=R.getClearAlpha(),fe<1&&R.setClearColor(16777215,.5),R.clear(),lt&&N.render(X);const Je=R.toneMapping;R.toneMapping=Wi;const ht=V.viewport;if(V.viewport!==void 0&&(V.viewport=void 0),T.setupLightsView(V),Me===!0&&$.setGlobalState(R.clippingPlanes,V),Ur(w,X,V),Pe.updateMultisampleRenderTarget(be),Pe.updateRenderTargetMipmap(be),ze.has("WEBGL_multisampled_render_to_texture")===!1){let De=!1;for(let dt=0,kt=U.length;dt<kt;dt++){const Rt=U[dt],{object:Et,geometry:ln,material:Le,group:un}=Rt;if(Le.side===In&&Et.layers.test(V.layers)){const _t=Le.side;Le.side=yn,Le.needsUpdate=!0,Ud(Et,X,V,ln,Le,un),Le.side=_t,Le.needsUpdate=!0,De=!0}}De===!0&&(Pe.updateMultisampleRenderTarget(be),Pe.updateRenderTargetMipmap(be))}R.setRenderTarget(ge,xe,Ie),R.setClearColor(K,fe),ht!==void 0&&(V.viewport=ht),R.toneMapping=Je}function Ur(w,U,X){const V=U.isScene===!0?U.overrideMaterial:null;for(let q=0,be=w.length;q<be;q++){const Ce=w[q],{object:ge,geometry:xe,group:Ie}=Ce;let Je=Ce.material;Je.allowOverride===!0&&V!==null&&(Je=V),ge.layers.test(X.layers)&&Ud(ge,U,X,xe,Je,Ie)}}function Ud(w,U,X,V,q,be){I!==null&&q.isNodeMaterial&&I.setObject(w,q),w.onBeforeRender(R,U,X,V,q,be),w.modelViewMatrix.multiplyMatrices(X.matrixWorldInverse,w.matrixWorld),w.normalMatrix.getNormalMatrix(w.modelViewMatrix),q.onBeforeRender(R,U,X,V,w,be),q.transparent===!0&&q.side===In&&q.forceSinglePass===!1?(q.side=yn,q.needsUpdate=!0,R.renderBufferDirect(X,U,V,q,w,be),q.side=as,q.needsUpdate=!0,R.renderBufferDirect(X,U,V,q,w,be),q.side=In):R.renderBufferDirect(X,U,V,q,w,be),w.onAfterRender(R,U,X,V,q,be)}function Od(w){let U=0;for(const X of w)X.texture!==null&&U++;return U}function Da(w,U,X){U.isScene!==!0&&(U=pt);const V=Fe.get(w),q=T.state.lights,be=T.state.shadowsArray,Ce=q.state.version,ge=Q.getParameters(w,q.state,be,U,X,T.state.lightProbeGridArray),xe=Q.getProgramCacheKey(ge);let Ie=V.programs;V.environment=w.isMeshStandardMaterial||w.isMeshLambertMaterial||w.isMeshPhongMaterial?U.environment:null,V.fog=U.fog;const Je=w.isMeshStandardMaterial||w.isMeshLambertMaterial&&!w.envMap||w.isMeshPhongMaterial&&!w.envMap;V.envMap=A.get(w.envMap||V.environment,Je),V.envMapRotation=V.environment!==null&&w.envMap===null?U.environmentRotation:w.envMapRotation,Ie===void 0&&(w.addEventListener("dispose",St),Ie=new Map,V.programs=Ie,V.programVariants=new Map);let ht=Ie.get(xe);if(ht!==void 0){if(V.currentProgram===ht&&V.lightsStateVersion===Ce)return Bd(w,ge),ht}else ge.uniforms=Q.getUniforms(w),I!==null&&w.isNodeMaterial&&I.build(w,X,ge),w.onBeforeCompile(ge,R),ht=Q.acquireProgram(ge,xe),Ie.set(xe,ht),V.uniforms=ge.uniforms;const De=V.uniforms;return(!w.isShaderMaterial&&!w.isRawShaderMaterial||w.clipping===!0)&&(De.clippingPlanes=$.uniform),Bd(w,ge),V.needsLights=f0(w),V.lightsStateVersion=Ce,V.needsLights&&(De.ambientLightColor.value=q.state.ambient,De.lightProbe.value=q.state.probe,De.sunLights.value=q.state.sun,De.sunLightShadows.value=q.state.sunShadow,De.directionalLights.value=q.state.directional,De.directionalLightShadows.value=q.state.directionalShadow,De.spotLights.value=q.state.spot,De.spotLightShadows.value=q.state.spotShadow,De.rectAreaLights.value=q.state.rectArea,De.ltc_1.value=q.state.rectAreaLTC1,De.ltc_2.value=q.state.rectAreaLTC2,De.pointLights.value=q.state.point,De.pointLightShadows.value=q.state.pointShadow,De.hemisphereLights.value=q.state.hemi,De.sunShadowMatrix.value=q.state.sunShadowMatrix,De.sunShadowCascade.value=q.state.sunShadowCascade,De.directionalShadowMatrix.value=q.state.directionalShadowMatrix,De.spotLightMatrix.value=q.state.spotLightMatrix,De.spotLightMap.value=q.state.spotLightMap,De.pointShadowMatrix.value=q.state.pointShadowMatrix),V.numLightProbeGrids=Od(T.state.lightProbeGridArray),V.currentProgram=ht,V.uniformsList=null,ht}function h0(w,U,X,V,q){const be=Fe.get(w),Ce=be.currentProgram.id+","+V+","+q;let ge=be.programVariants.get(Ce);return ge===void 0?(ge=Da(w,U,X),be.programVariants.set(Ce,ge)):(be.currentProgram=ge,be.uniformsList=null,be.outputColorSpace=V,be.toneMapping=q),ge}function kd(w){if(w.uniformsList===null){const U=w.currentProgram.getUniforms();w.uniformsList=Oo.seqWithValue(U.seq,w.uniforms)}return w.uniformsList}function Bd(w,U){const X=Fe.get(w);X.outputColorSpace=U.outputColorSpace,X.batching=U.batching,X.batchingColor=U.batchingColor,X.instancing=U.instancing,X.instancingColor=U.instancingColor,X.instancingMorph=U.instancingMorph,X.skinning=U.skinning,X.morphTargets=U.morphTargets,X.morphNormals=U.morphNormals,X.morphColors=U.morphColors,X.morphTargetsCount=U.morphTargetsCount,X.numClippingPlanes=U.numClippingPlanes,X.numIntersection=U.numClipIntersection,X.vertexAlphas=U.vertexAlphas,X.vertexTangents=U.vertexTangents,X.toneMapping=U.toneMapping}function d0(w,U,X,V,q){U.isScene!==!0&&(U=pt),Pe.resetTextureUnits();const be=U.fog,Ce=V.isMeshStandardMaterial||V.isMeshLambertMaterial||V.isMeshPhongMaterial?U.environment:null,ge=ne===null?R.outputColorSpace:ne.isXRRenderTarget===!0?ne.texture.colorSpace:ct.workingColorSpace,xe=V.isMeshStandardMaterial||V.isMeshLambertMaterial&&!V.envMap||V.isMeshPhongMaterial&&!V.envMap,Ie=A.get(V.envMap||Ce,xe),Je=V.vertexColors===!0&&!!X.attributes.color&&X.attributes.color.itemSize===4,ht=!!X.attributes.tangent&&(!!V.normalMap||V.anisotropy>0),De=!!X.morphAttributes.position,dt=!!X.morphAttributes.normal,kt=!!X.morphAttributes.color;let Rt=Wi;V.toneMapped&&(ne===null||ne.isXRRenderTarget===!0)&&(Rt=R.toneMapping);const Et=X.morphAttributes.position||X.morphAttributes.normal||X.morphAttributes.color,ln=Et!==void 0?Et.length:0,Le=Fe.get(V),un=T.state.lights;if(Me===!0&&(Ze===!0||w!==j)){const Lt=w===j&&V.id===W;$.setState(V,w,Lt)}let _t=!1,ds=!1;V.version===Le.__version?Le.needsLights&&Le.lightsStateVersion!==un.state.version||q.isBatchedMesh&&Le.batching===!1||!q.isBatchedMesh&&Le.batching===!0||q.isBatchedMesh&&Le.batchingColor===!0&&q._colorsTexture===null||q.isBatchedMesh&&Le.batchingColor===!1&&q._colorsTexture!==null||q.isInstancedMesh&&Le.instancing===!1||!q.isInstancedMesh&&Le.instancing===!0||q.isSkinnedMesh&&Le.skinning===!1||!q.isSkinnedMesh&&Le.skinning===!0||q.isInstancedMesh&&Le.instancingColor===!0&&q.instanceColor===null||q.isInstancedMesh&&Le.instancingColor===!1&&q.instanceColor!==null||q.isInstancedMesh&&Le.instancingMorph===!0&&q.morphTexture===null||q.isInstancedMesh&&Le.instancingMorph===!1&&q.morphTexture!==null||Le.envMap!==Ie||V.fog===!0&&Le.fog!==be||Le.numClippingPlanes!==void 0&&(Le.numClippingPlanes!==$.numPlanes||Le.numIntersection!==$.numIntersection)||Le.vertexAlphas!==Je||Le.vertexTangents!==ht||Le.morphTargets!==De||Le.morphNormals!==dt||Le.morphColors!==kt||Le.morphTargetsCount!==ln||Le.numLightProbeGrids!==Od(T.state.lightProbeGridArray)?_t=!0:(Le.outputColorSpace!==ge||Le.toneMapping!==Rt)&&(ds=!0):(_t=!0,Le.__version=V.version);let cn=Le.currentProgram;(_t===!0||ds===!0)&&(cn=ds===!0?h0(V,U,q,ge,Rt):Da(V,U,q),I&&V.isNodeMaterial&&I.onUpdateProgram(V,cn,Le));let Or=!1,ji=!1,us=!1;const bt=cn.getUniforms(),sn=Le.uniforms;if(se.useProgram(cn.program)&&(Or=!0,ji=!0,us=!0),V.id!==W&&(W=V.id,ji=!0),Or||j!==w){se.buffers.depth.getReversed()&&w.reversedDepth!==!0&&(w._reversedDepth=!0,w.updateProjectionMatrix()),bt.setValue(L,"projectionMatrix",w.projectionMatrix),bt.setValue(L,"viewMatrix",w.matrixWorldInverse);const $t=bt.map.cameraPosition;$t!==void 0&&$t.setValue(L,wt.setFromMatrixPosition(w.matrixWorld)),Ne.logarithmicDepthBuffer&&bt.setValue(L,"logDepthBufFC",2/(Math.log(w.far+1)/Math.LN2)),(V.isMeshPhongMaterial||V.isMeshToonMaterial||V.isMeshLambertMaterial||V.isMeshBasicMaterial||V.isMeshStandardMaterial||V.isShaderMaterial)&&bt.setValue(L,"isOrthographic",w.isOrthographicCamera===!0),j!==w&&(j=w,ji=!0,us=!0)}if(Le.needsLights&&(un.state.sunShadowMap.length>0&&bt.setValue(L,"sunShadowMap",un.state.sunShadowMap,Pe),un.state.directionalShadowMap.length>0&&bt.setValue(L,"directionalShadowMap",un.state.directionalShadowMap,Pe),un.state.spotShadowMap.length>0&&bt.setValue(L,"spotShadowMap",un.state.spotShadowMap,Pe),un.state.pointShadowMap.length>0&&bt.setValue(L,"pointShadowMap",un.state.pointShadowMap,Pe)),q.isSkinnedMesh){bt.setOptional(L,q,"bindMatrix"),bt.setOptional(L,q,"bindMatrixInverse");const Lt=q.skeleton;Lt&&(Lt.boneTexture===null&&Lt.computeBoneTexture(),bt.setValue(L,"boneTexture",Lt.boneTexture,Pe))}q.isBatchedMesh&&(bt.setOptional(L,q,"batchingTexture"),bt.setValue(L,"batchingTexture",q._matricesTexture,Pe),bt.setOptional(L,q,"batchingIdTexture"),bt.setValue(L,"batchingIdTexture",q._indirectTexture,Pe),bt.setOptional(L,q,"batchingColorTexture"),q._colorsTexture!==null&&bt.setValue(L,"batchingColorTexture",q._colorsTexture,Pe));const Kn=X.morphAttributes;if((Kn.position!==void 0||Kn.normal!==void 0||Kn.color!==void 0)&&Z.update(q,X,cn),(ji||Le.receiveShadow!==q.receiveShadow)&&(Le.receiveShadow=q.receiveShadow,bt.setValue(L,"receiveShadow",q.receiveShadow)),(V.isMeshStandardMaterial||V.isMeshLambertMaterial||V.isMeshPhongMaterial)&&V.envMap===null&&U.environment!==null&&(sn.envMapIntensity.value=U.environmentIntensity),sn.dfgLUT!==void 0&&(sn.dfgLUT.value=Sy()),ji){if(bt.setValue(L,"toneMappingExposure",R.toneMappingExposure),Le.needsLights&&u0(sn,us),be&&V.fog===!0&&oe.refreshFogUniforms(sn,be),oe.refreshMaterialUniforms(sn,V,le,Re,T.state.transmissionRenderTarget[w.id]),Le.needsLights&&Le.numLightProbeGrids>0){const Lt=x;let $t=0;for(const Ti of T.state.lightProbeGridArray)Ti.texture!==null&&(Lt.textures[$t]=Ti.texture,Lt.min[$t]=Ti.boundingBox.min,Lt.max[$t]=Ti.boundingBox.max,Lt.resolution[$t]=Ti.resolution,$t++);for(const Ti in Lt)Lt[Ti].length=$t;sn.probesSH.value=Lt.textures,sn.probesMin.value=Lt.min,sn.probesMax.value=Lt.max,sn.probesResolution.value=Lt.resolution}Oo.upload(L,kd(Le),sn,Pe)}if(V.isShaderMaterial&&V.uniformsNeedUpdate===!0&&(Oo.upload(L,kd(Le),sn,Pe),V.uniformsNeedUpdate=!1),V.isSpriteMaterial&&bt.setValue(L,"center",q.center),bt.setValue(L,"modelViewMatrix",q.modelViewMatrix),bt.setValue(L,"normalMatrix",q.normalMatrix),bt.setValue(L,"modelMatrix",q.matrixWorld),V.uniformsGroups!==void 0){const Lt=V.uniformsGroups;for(let $t=0,Ti=Lt.length;$t<Ti;$t++){const Gd=Lt[$t];Be.update(Gd,cn),Be.bind(Gd,cn)}}return cn}function u0(w,U){w.ambientLightColor.needsUpdate=U,w.lightProbe.needsUpdate=U,w.sunLights.needsUpdate=U,w.sunLightShadows.needsUpdate=U,w.directionalLights.needsUpdate=U,w.directionalLightShadows.needsUpdate=U,w.pointLights.needsUpdate=U,w.pointLightShadows.needsUpdate=U,w.spotLights.needsUpdate=U,w.spotLightShadows.needsUpdate=U,w.rectAreaLights.needsUpdate=U,w.hemisphereLights.needsUpdate=U}function f0(w){return w.isMeshLambertMaterial||w.isMeshToonMaterial||w.isMeshPhongMaterial||w.isMeshStandardMaterial||w.isShadowMaterial||w.isShaderMaterial&&w.lights===!0}this.getActiveCubeFace=function(){return G},this.getActiveMipmapLevel=function(){return B},this.getRenderTarget=function(){return ne},this.setRenderTargetTextures=function(w,U,X){const V=Fe.get(w);V.__autoAllocateDepthBuffer=w.resolveDepthBuffer===!1,V.__autoAllocateDepthBuffer===!1&&(V.__useRenderToTexture=!1),Fe.get(w.texture).__webglTexture=U,Fe.get(w.depthTexture).__webglTexture=V.__autoAllocateDepthBuffer?void 0:X,V.__hasExternalTextures=!0},this.setRenderTargetFramebuffer=function(w,U){const X=Fe.get(w);X.__webglFramebuffer=U,X.__useDefaultFramebuffer=U===void 0},this.setRenderTarget=function(w,U=0,X=0){ne=w,G=U,B=X;let V=null,q=!1,be=!1;if(w){const ge=Fe.get(w);if(ge.__useDefaultFramebuffer!==void 0){se.bindFramebuffer(L.FRAMEBUFFER,ge.__webglFramebuffer),ee.copy(w.viewport),de.copy(w.scissor),Ae=w.scissorTest,se.viewport(ee),se.scissor(de),se.setScissorTest(Ae),W=-1;return}else if(ge.__webglFramebuffer===void 0)Pe.setupRenderTarget(w);else if(ge.__hasExternalTextures)Pe.rebindTextures(w,Fe.get(w.texture).__webglTexture,Fe.get(w.depthTexture).__webglTexture);else if(w.depthBuffer){const Je=w.depthTexture;if(ge.__boundDepthTexture!==Je){if(Je!==null&&Fe.has(Je)&&(w.width!==Je.image.width||w.height!==Je.image.height))throw new Error("THREE.WebGLRenderer: Attached DepthTexture is initialized to the incorrect size.");Pe.setupDepthRenderbuffer(w)}}const xe=w.texture;(xe.isData3DTexture||xe.isDataArrayTexture||xe.isCompressedArrayTexture)&&(be=!0);const Ie=Fe.get(w).__webglFramebuffer;w.isWebGLCubeRenderTarget?(Array.isArray(Ie[U])?V=Ie[U][X]:V=Ie[U],q=!0):w.samples>0&&Pe.useMultisampledRTT(w)===!1?V=Fe.get(w).__webglMultisampledFramebuffer:Array.isArray(Ie)?V=Ie[X]:V=Ie,ee.copy(w.viewport),de.copy(w.scissor),Ae=w.scissorTest}else ee.copy(ke).multiplyScalar(le).floor(),de.copy(at).multiplyScalar(le).floor(),Ae=ot;if(X!==0&&(V=O),se.bindFramebuffer(L.FRAMEBUFFER,V)&&se.drawBuffers(w,V),se.viewport(ee),se.scissor(de),se.setScissorTest(Ae),q){const ge=Fe.get(w.texture);L.framebufferTexture2D(L.FRAMEBUFFER,L.COLOR_ATTACHMENT0,L.TEXTURE_CUBE_MAP_POSITIVE_X+U,ge.__webglTexture,X)}else if(be){const ge=U;for(let xe=0;xe<w.textures.length;xe++){const Ie=Fe.get(w.textures[xe]);L.framebufferTextureLayer(L.FRAMEBUFFER,L.COLOR_ATTACHMENT0+xe,Ie.__webglTexture,X,ge)}}else if(w!==null&&X!==0){const ge=Fe.get(w.texture);L.framebufferTexture2D(L.FRAMEBUFFER,L.COLOR_ATTACHMENT0,L.TEXTURE_2D,ge.__webglTexture,X)}W=-1};function zd(w){const U=Fe.get(w);return(U.__readFormat!==w.format||U.__readType!==w.type)&&(U.__readFormat=w.format,U.__readType=w.type,U.__formatReadable=Ne.textureFormatReadable(w.format),U.__typeReadable=Ne.textureTypeReadable(w.type)),U}this.readRenderTargetPixels=function(w,U,X,V,q,be,Ce,ge=0){if(!(w&&w.isWebGLRenderTarget)){qe("WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");return}let xe=Fe.get(w).__webglFramebuffer;if(w.isWebGLCubeRenderTarget&&Ce!==void 0&&(xe=xe[Ce],Array.isArray(xe)&&(xe=xe[0])),xe){se.bindFramebuffer(L.FRAMEBUFFER,xe);try{const Ie=w.textures[ge],Je=Ie.format,ht=Ie.type;w.textures.length>1&&L.readBuffer(L.COLOR_ATTACHMENT0+ge);const De=zd(Ie);if(De.__formatReadable===!1){qe("WebGLRenderer.readRenderTargetPixels: renderTarget is not in RGBA or implementation defined format.");return}if(De.__typeReadable===!1){qe("WebGLRenderer.readRenderTargetPixels: renderTarget is not in UnsignedByteType or implementation defined type.");return}U>=0&&U<=w.width-V&&X>=0&&X<=w.height-q&&L.readPixels(U,X,V,q,he.convert(Je),he.convert(ht),be)}finally{const Ie=ne!==null?Fe.get(ne).__webglFramebuffer:null;se.bindFramebuffer(L.FRAMEBUFFER,Ie)}}},this.readRenderTargetPixelsAsync=async function(w,U,X,V,q,be,Ce,ge=0){if(!(w&&w.isWebGLRenderTarget))throw new Error("THREE.WebGLRenderer.readRenderTargetPixels: renderTarget is not THREE.WebGLRenderTarget.");let xe=Fe.get(w).__webglFramebuffer;if(w.isWebGLCubeRenderTarget&&Ce!==void 0&&(xe=xe[Ce],Array.isArray(xe)&&(xe=xe[0])),xe)if(U>=0&&U<=w.width-V&&X>=0&&X<=w.height-q){se.bindFramebuffer(L.FRAMEBUFFER,xe);const Ie=w.textures[ge],Je=Ie.format,ht=Ie.type;w.textures.length>1&&L.readBuffer(L.COLOR_ATTACHMENT0+ge);const De=zd(Ie);if(De.__formatReadable===!1)throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in RGBA or implementation defined format.");if(De.__typeReadable===!1)throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: renderTarget is not in UnsignedByteType or implementation defined type.");const dt=L.createBuffer();L.bindBuffer(L.PIXEL_PACK_BUFFER,dt),L.bufferData(L.PIXEL_PACK_BUFFER,be.byteLength,L.STREAM_READ),L.readPixels(U,X,V,q,he.convert(Je),he.convert(ht),0),L.bindBuffer(L.PIXEL_PACK_BUFFER,null);const kt=ne!==null?Fe.get(ne).__webglFramebuffer:null;se.bindFramebuffer(L.FRAMEBUFFER,kt);const Rt=L.fenceSync(L.SYNC_GPU_COMMANDS_COMPLETE,0);return L.flush(),await X1(L,Rt,4),L.bindBuffer(L.PIXEL_PACK_BUFFER,dt),L.getBufferSubData(L.PIXEL_PACK_BUFFER,0,be),L.bindBuffer(L.PIXEL_PACK_BUFFER,null),L.deleteBuffer(dt),L.deleteSync(Rt),be}else throw new Error("THREE.WebGLRenderer.readRenderTargetPixelsAsync: requested read bounds are out of range.")},this.copyFramebufferToTexture=function(w,U=null,X=0){const V=Math.pow(2,-X),q=Math.floor(w.image.width*V),be=Math.floor(w.image.height*V),Ce=U!==null?U.x:0,ge=U!==null?U.y:0;Pe.setTexture2D(w,0),L.copyTexSubImage2D(L.TEXTURE_2D,X,0,0,Ce,ge,q,be),se.unbindTexture()},this.copyTextureToTexture=function(w,U,X=null,V=null,q=0,be=0){let Ce,ge,xe,Ie,Je,ht,De,dt,kt;const Rt=w.isCompressedTexture?w.mipmaps[be]:w.image;if(X!==null)Ce=X.max.x-X.min.x,ge=X.max.y-X.min.y,xe=X.isBox3?X.max.z-X.min.z:1,Ie=X.min.x,Je=X.min.y,ht=X.isBox3?X.min.z:0;else{const bt=Math.pow(2,-q);Ce=Math.floor(Rt.width*bt),ge=Math.floor(Rt.height*bt),w.isDataArrayTexture?xe=Rt.depth:w.isData3DTexture?xe=Math.floor(Rt.depth*bt):xe=1,Ie=0,Je=0,ht=0}V!==null?(De=V.x,dt=V.y,kt=V.z):(De=0,dt=0,kt=0);const Et=he.convert(U.format),ln=he.convert(U.type);let Le;U.isData3DTexture?(Pe.setTexture3D(U,0),Le=L.TEXTURE_3D):U.isDataArrayTexture||U.isCompressedArrayTexture?(Pe.setTexture2DArray(U,0),Le=L.TEXTURE_2D_ARRAY):(Pe.setTexture2D(U,0),Le=L.TEXTURE_2D),se.activeTexture(L.TEXTURE0),se.pixelStorei(L.UNPACK_FLIP_Y_WEBGL,U.flipY),se.pixelStorei(L.UNPACK_PREMULTIPLY_ALPHA_WEBGL,U.premultiplyAlpha),se.pixelStorei(L.UNPACK_ALIGNMENT,U.unpackAlignment);const un=se.getParameter(L.UNPACK_ROW_LENGTH),_t=se.getParameter(L.UNPACK_IMAGE_HEIGHT),ds=se.getParameter(L.UNPACK_SKIP_PIXELS),cn=se.getParameter(L.UNPACK_SKIP_ROWS),Or=se.getParameter(L.UNPACK_SKIP_IMAGES);se.pixelStorei(L.UNPACK_ROW_LENGTH,Rt.width),se.pixelStorei(L.UNPACK_IMAGE_HEIGHT,Rt.height),se.pixelStorei(L.UNPACK_SKIP_PIXELS,Ie),se.pixelStorei(L.UNPACK_SKIP_ROWS,Je),se.pixelStorei(L.UNPACK_SKIP_IMAGES,ht);const ji=w.isDataArrayTexture||w.isData3DTexture,us=U.isDataArrayTexture||U.isData3DTexture;if(w.isDepthTexture){const bt=Fe.get(w),sn=Fe.get(U),Kn=Fe.get(bt.__renderTarget),Lt=Fe.get(sn.__renderTarget);se.bindFramebuffer(L.READ_FRAMEBUFFER,Kn.__webglFramebuffer),se.bindFramebuffer(L.DRAW_FRAMEBUFFER,Lt.__webglFramebuffer);for(let $t=0;$t<xe;$t++)ji&&(L.framebufferTextureLayer(L.READ_FRAMEBUFFER,L.COLOR_ATTACHMENT0,Fe.get(w).__webglTexture,q,ht+$t),L.framebufferTextureLayer(L.DRAW_FRAMEBUFFER,L.COLOR_ATTACHMENT0,Fe.get(U).__webglTexture,be,kt+$t)),L.blitFramebuffer(Ie,Je,Ie+Ce,Je+ge,De,dt,De+Ce,dt+ge,L.DEPTH_BUFFER_BIT,L.NEAREST);se.bindFramebuffer(L.READ_FRAMEBUFFER,null),se.bindFramebuffer(L.DRAW_FRAMEBUFFER,null)}else if(q!==0||w.isRenderTargetTexture||Fe.has(w)){const bt=Fe.get(w),sn=Fe.get(U);se.bindFramebuffer(L.READ_FRAMEBUFFER,P),se.bindFramebuffer(L.DRAW_FRAMEBUFFER,z);for(let Kn=0;Kn<xe;Kn++)ji?L.framebufferTextureLayer(L.READ_FRAMEBUFFER,L.COLOR_ATTACHMENT0,bt.__webglTexture,q,ht+Kn):L.framebufferTexture2D(L.READ_FRAMEBUFFER,L.COLOR_ATTACHMENT0,L.TEXTURE_2D,bt.__webglTexture,q),us?L.framebufferTextureLayer(L.DRAW_FRAMEBUFFER,L.COLOR_ATTACHMENT0,sn.__webglTexture,be,kt+Kn):L.framebufferTexture2D(L.DRAW_FRAMEBUFFER,L.COLOR_ATTACHMENT0,L.TEXTURE_2D,sn.__webglTexture,be),q!==0?L.blitFramebuffer(Ie,Je,Ie+Ce,Je+ge,De,dt,De+Ce,dt+ge,L.COLOR_BUFFER_BIT,L.NEAREST):us?L.copyTexSubImage3D(Le,be,De,dt,kt+Kn,Ie,Je,Ce,ge):L.copyTexSubImage2D(Le,be,De,dt,Ie,Je,Ce,ge);se.bindFramebuffer(L.READ_FRAMEBUFFER,null),se.bindFramebuffer(L.DRAW_FRAMEBUFFER,null)}else us?w.isDataTexture||w.isData3DTexture?L.texSubImage3D(Le,be,De,dt,kt,Ce,ge,xe,Et,ln,Rt.data):U.isCompressedArrayTexture?L.compressedTexSubImage3D(Le,be,De,dt,kt,Ce,ge,xe,Et,Rt.data):L.texSubImage3D(Le,be,De,dt,kt,Ce,ge,xe,Et,ln,Rt):w.isDataTexture?L.texSubImage2D(L.TEXTURE_2D,be,De,dt,Ce,ge,Et,ln,Rt.data):w.isCompressedTexture?L.compressedTexSubImage2D(L.TEXTURE_2D,be,De,dt,Rt.width,Rt.height,Et,Rt.data):L.texSubImage2D(L.TEXTURE_2D,be,De,dt,Ce,ge,Et,ln,Rt);se.pixelStorei(L.UNPACK_ROW_LENGTH,un),se.pixelStorei(L.UNPACK_IMAGE_HEIGHT,_t),se.pixelStorei(L.UNPACK_SKIP_PIXELS,ds),se.pixelStorei(L.UNPACK_SKIP_ROWS,cn),se.pixelStorei(L.UNPACK_SKIP_IMAGES,Or),be===0&&U.generateMipmaps===!0&&U.mipmapsAutoUpdate===!0&&L.generateMipmap(Le),se.unbindTexture()},this.initRenderTarget=function(w){Fe.get(w).__webglFramebuffer===void 0&&Pe.setupRenderTarget(w)},this.initTexture=function(w){w.isCubeTexture?Pe.setTextureCube(w,0):w.isData3DTexture?Pe.setTexture3D(w,0):w.isDataArrayTexture||w.isCompressedArrayTexture?Pe.setTexture2DArray(w,0):Pe.setTexture2D(w,0),se.unbindTexture()},this.resetState=function(){G=0,B=0,ne=null,se.reset(),pe.reset()},typeof __THREE_DEVTOOLS__<"u"&&__THREE_DEVTOOLS__.dispatchEvent(new CustomEvent("observe",{detail:this}))}get coordinateSystem(){return ei}get outputColorSpace(){return this._outputColorSpace}set outputColorSpace(e){this._outputColorSpace=e;const t=this.getContext();t.drawingBufferColorSpace=ct._getDrawingBufferColorSpace(e),t.unpackColorSpace=ct._getUnpackColorSpace()}}class vd{constructor(){this.isPass=!0,this.enabled=!0,this.needsSwap=!0,this.clear=!1,this.renderToScreen=!1}setSize(){}render(){console.error("THREE.Pass: .render() must be implemented in derived pass.")}dispose(){}}const yy=new pl(-1,1,1,-1,0,1);class wy extends nn{constructor(){super(),this.setAttribute("position",new Pt([-1,3,0,-1,-1,0,3,-1,0],3)),this.setAttribute("uv",new Pt([0,2,0,0,2,0],2))}}const Ty=new wy;class xd{constructor(e){this._mesh=new Tt(Ty,e)}dispose(){this._mesh.geometry.dispose()}render(e){e.render(this._mesh,yy)}get material(){return this._mesh.material}set material(e){this._mesh.material=e}}class Ey extends vd{constructor(e,t="tDiffuse"){super(),this.textureID=t,this.uniforms=null,this.material=null,e instanceof Ft?(this.uniforms=e.uniforms,this.material=e):e&&(this.uniforms=zi.clone(e.uniforms),this.material=new Ft({name:e.name!==void 0?e.name:"unspecified",defines:Object.assign({},e.defines),uniforms:this.uniforms,vertexShader:e.vertexShader,fragmentShader:e.fragmentShader})),this._fsQuad=new xd(this.material)}render(e,t,n){this.uniforms[this.textureID]&&(this.uniforms[this.textureID].value=n.texture),this._fsQuad.material=this.material,this.renderToScreen?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(t),this.clear&&e.clear(e.autoClearColor,e.autoClearDepth,e.autoClearStencil),this._fsQuad.render(e))}dispose(){this.material.dispose(),this._fsQuad.dispose()}}const Em=`
  float sun(vec3 p) {
    float z = p.z + .36;
    vec2 q = p.xy + vec2(-1.28, .79) * z;
    vec2 edge = abs(q - vec2(-1.21,.89));
    float frame = smoothstep(.0, .065, edge.x) * smoothstep(.0, .07, abs(q.y - .65));
    return frame * (1. - smoothstep(.575, .68, edge.x)) *
      (1. - smoothstep(.66, .745, edge.y)) * smoothstep(0., .08, z) *
      (1. - smoothstep(.25, .85, z));
  }`;class Ay extends Ey{needsDepthTexture=!0;lamp=new F;focus(e,t,n,s){this.uniforms.sunScale.value=s,this.uniforms.steps.value=t?12:8,n?n.getWorldPosition(this.lamp):this.lamp.set(-.42,.2,-.1),this.uniforms.focalDistance.value=t?-this.lamp.applyMatrix4(e.matrixWorldInverse).z:0}setDepthTexture(e){this.uniforms.depthMap.value=e}constructor(e){super({uniforms:{steps:{value:12},sunScale:{value:1},focalDistance:{value:0},tDiffuse:{value:null},depthMap:{value:null},unproject:{value:null},world:{value:null}},vertexShader:`
        varying vec2 at;
        void main(){ at = uv; gl_Position = vec4(position.xy,0.,1.); }`,fragmentShader:`
        varying vec2 at;
        uniform sampler2D tDiffuse, depthMap;
        uniform mat4 unproject, world;
        uniform float focalDistance, sunScale;
        uniform int steps;
        ${Em}
        void main(){
          vec4 ray = unproject * (vec4(at,texture2D(depthMap,at).r,1.) * 2. - 1.);
          vec3 delta = mat3(world) * (ray.xyz / ray.w);
          vec3 stepRay = delta / float(steps);
          vec3 p = world[3].xyz + stepRay * .5;
          float haze = 0.;
          for(int i=0;i<steps;i++){ haze += sun(p); p += stepRay; }
          vec3 light = texture2D(tDiffuse, at).rgb;
          if(focalDistance > 0.){
            float distanceZ = -ray.z / ray.w;
            float blur = smoothstep(.08,.54,abs(1. - focalDistance / distanceZ));
            if(blur > .01){
              vec2 stepUV = 2.4 * blur / vec2(textureSize(tDiffuse,0));
              for(int i=0;i<8;i++){
                float a = float(i) * .785398;
                light += texture2D(tDiffuse, at + vec2(cos(a),sin(a)) * stepUV).rgb;
              }
              light /= 9.;
            }
          }
          light += vec3(1.,.78,.46) * haze * length(stepRay) * .18 * sunScale;
          light = .18 * pow(max(light,vec3(0.)) / .18,vec3(1.15));
          float luma = dot(light,vec3(.2126,.7152,.0722));
          light = mix(vec3(luma),light,1.15);
          // Cool shade, warm highlights. Leave the final display transform to Three.
          light *= mix(vec3(.96,1.,1.05), vec3(1.04,1.,.95),smoothstep(.08,.84,luma));
          vec2 centre = at - .5;
          float grain = fract(52.982 * fract(dot(gl_FragCoord.xy,vec2(.06711,.00584))));
          light *= 1. - .5 * dot(centre,centre) + .03 * (grain - .5);
          gl_FragColor = vec4(max(light,vec3(0.)),1.);
        }`}),this.uniforms.unproject.value=e.projectionMatrixInverse,this.uniforms.world.value=e.matrixWorld}}function Ry(){const i=new nn,e=new Float32Array(750);for(let s=0;s<e.length;s++)e[s]=wr.seededRandom(s+53);i.setAttribute("position",new wn(e,3));const t=new Ft({transparent:!0,depthWrite:!1,blending:mr,uniforms:{seconds:{value:0}},vertexShader:`
      uniform float seconds;
      varying float opacity;
      ${Em}
      void main(){
        vec3 p = position * vec3(.95,.62,.8) - vec3(.88,-.01,.32);
        p.x += .04 * sin(seconds*.12 + position.y * 36.);
        p.y += .024 * cos(seconds*.21 + position.z * 40.);
        opacity = sun(p) * (.42 + .20 * sin(seconds*1.6 + position.x*54.));
        vec4 v = modelViewMatrix * vec4(p,1.);
        gl_Position = projectionMatrix * v;
        gl_PointSize = clamp(2.1 / -v.z, 1., 4.);
      }`,fragmentShader:`
      varying float opacity;
      void main(){
        float mask = 1. - smoothstep(.0,.5,length(gl_PointCoord - .5));
        gl_FragColor = vec4(1.,.87,.63,opacity * mask);
      }`}),n=new am(i,t);return n.frustumCulled=!1,n}function Cy(){const i=new Ft({transparent:!0,depthWrite:!1,side:In,uniforms:{seconds:{value:0}},vertexShader:`
      varying vec2 at;
      void main(){
        at = uv;
        vec4 centre = modelViewMatrix * vec4(0.,0.,0.,1.);
        gl_Position = projectionMatrix * (centre + vec4(position.xy,0.,0.));
      }`,fragmentShader:`
      uniform float seconds;
      varying vec2 at;
      void main(){
        float alpha = 0.;
        for(int i=0;i<3;i++){
          float phase = float(i)*2.1;
          float h = at.y - .22 * seconds;
          float x = at.x - .5 + .14*sin(phase+h*6.)*(at.y+.3) + .055*cos(phase+h*13.);
          float w = .035 + at.y*.12;
          alpha += exp(-x*x/(w*w)) * (.12+.055*sin(phase+h*11.));
        }
        gl_FragColor = vec4(1.,.96,.91, alpha*smoothstep(0.,.09,at.y)*(1.-smoothstep(.14,1.,at.y)));
      }`}),e=new Tt(new _i(.135,.16),i);return e.position.set(-.205,.165,.127),e}var Py=(function(){var i="b9H79Tebbbe8Fv9Gbb9Gvuuuuueu9Giuuub9Geueu9Giuuueuixkbeeeddddillviebeoweuecj:Gdkr;Neqo9TW9T9VV95dbH9F9F939H79T9F9J9H229F9Jt9VV7bb8A9TW79O9V9Wt9F9KW9J9V9KW9wWVtW949c919M9MWVbeY9TW79O9V9Wt9F9KW9J9V9KW69U9KW949c919M9MWVbdE9TW79O9V9Wt9F9KW9J9V9KW69U9KW949tWG91W9U9JWbiL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9p9JtblK9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9r919HtbvL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVT949WboY9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVJ9V29VVbrl79IV9Rbwq:VZkdbk:XYi5ud9:du8Jjjjjbcj;kb9Rgv8Kjjjjbc9:hodnalTmbcuhoaiRbbgrc;WeGc:Ge9hmbarcsGgwce0mbc9:hoalcufadcd4cbawEgDadfgrcKcaawEgqaraq0Egk6mbaicefhxcj;abad9Uc;WFbGcjdadca0EhmaialfgPar9Rgoadfhsavaoadz:jjjjbgzceVhHcbhOdndninaeaO9nmeaPax9RaD6mdamaeaO9RaOamfgoae6EgAcsfglc9WGhCabaOad2fhXaAcethQaxaDfhiaOaeaoaeao6E9RhLalcl4cifcd4hKazcj;cbfaAfhYcbh8AazcjdfhEaHh3incbh5dnawTmbaxa8Acd4fRbbh5kcbh8Eazcj;cbfhqinaih8Fdndndndna5a8Ecet4ciGgoc9:fPdebdkaPa8F9RaA6mrazcj;cbfa8EaA2fa8FaAz:jjjjb8Aa8FaAfhixdkazcj;cbfa8EaA2fcbaAz:kjjjb8Aa8FhixekaPa8F9RaK6mva8FaKfhidnaCTmbaPai9RcK6mbaocdtc:q:G:cjbfcj:G:cjbawEhaczhrcbhlinargoc9Wfghaqfhrdndndndndndnaaa8Fahco4fRbbalcoG4ciGcdtfydbPDbedvivvvlvkar9cb83bwar9cb83bbxlkarcbaiRbdai8Xbb9c:c:qj:bw9:9c:q;c1:I1e:d9c:b:c:e1z9:gg9cjjjjjz:dg8J9qE86bbaqaofgrcGfcbaicdfa8J9c8N1:NfghRbbag9cjjjjjw:dg8J9qE86bbarcVfcbaha8J9c8M1:NfghRbbag9cjjjjjl:dg8J9qE86bbarc7fcbaha8J9c8L1:NfghRbbag9cjjjjjd:dg8J9qE86bbarctfcbaha8J9c8K1:NfghRbbag9cjjjjje:dg8J9qE86bbarc91fcbaha8J9c8J1:NfghRbbag9cjjjj;ab:dg8J9qE86bbarc4fcbaha8J9cg1:NfghRbbag9cjjjja:dg8J9qE86bbarc93fcbaha8J9ch1:NfghRbbag9cjjjjz:dgg9qE86bbarc94fcbahag9ca1:NfghRbbai8Xbe9c:c:qj:bw9:9c:q;c1:I1e:d9c:b:c:e1z9:gg9cjjjjjz:dg8J9qE86bbarc95fcbaha8J9c8N1:NfgiRbbag9cjjjjjw:dg8J9qE86bbarc96fcbaia8J9c8M1:NfgiRbbag9cjjjjjl:dg8J9qE86bbarc97fcbaia8J9c8L1:NfgiRbbag9cjjjjjd:dg8J9qE86bbarc98fcbaia8J9c8K1:NfgiRbbag9cjjjjje:dg8J9qE86bbarc99fcbaia8J9c8J1:NfgiRbbag9cjjjj;ab:dg8J9qE86bbarc9:fcbaia8J9cg1:NfgiRbbag9cjjjja:dg8J9qE86bbarcufcbaia8J9ch1:NfgiRbbag9cjjjjz:dgg9qE86bbaiag9ca1:NfhixikaraiRblaiRbbghco4g8Ka8KciSg8KE86bbaqaofgrcGfaiclfa8Kfg8KRbbahcl4ciGg8La8LciSg8LE86bbarcVfa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc7fa8Ka8Lfg8KRbbahciGghahciSghE86bbarctfa8Kahfg8KRbbaiRbeghco4g8La8LciSg8LE86bbarc91fa8Ka8Lfg8KRbbahcl4ciGg8La8LciSg8LE86bbarc4fa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc93fa8Ka8Lfg8KRbbahciGghahciSghE86bbarc94fa8Kahfg8KRbbaiRbdghco4g8La8LciSg8LE86bbarc95fa8Ka8Lfg8KRbbahcl4ciGg8La8LciSg8LE86bbarc96fa8Ka8Lfg8KRbbahcd4ciGg8La8LciSg8LE86bbarc97fa8Ka8Lfg8KRbbahciGghahciSghE86bbarc98fa8KahfghRbbaiRbigico4g8Ka8KciSg8KE86bbarc99faha8KfghRbbaicl4ciGg8Ka8KciSg8KE86bbarc9:faha8KfghRbbaicd4ciGg8Ka8KciSg8KE86bbarcufaha8KfgrRbbaiciGgiaiciSgiE86bbaraifhixdkaraiRbwaiRbbghcl4g8Ka8KcsSg8KE86bbaqaofgrcGfaicwfa8Kfg8KRbbahcsGghahcsSghE86bbarcVfa8KahfghRbbaiRbeg8Kcl4g8La8LcsSg8LE86bbarc7faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarctfaha8KfghRbbaiRbdg8Kcl4g8La8LcsSg8LE86bbarc91faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc4faha8KfghRbbaiRbig8Kcl4g8La8LcsSg8LE86bbarc93faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc94faha8KfghRbbaiRblg8Kcl4g8La8LcsSg8LE86bbarc95faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc96faha8KfghRbbaiRbvg8Kcl4g8La8LcsSg8LE86bbarc97faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc98faha8KfghRbbaiRbog8Kcl4g8La8LcsSg8LE86bbarc99faha8LfghRbba8KcsGg8Ka8KcsSg8KE86bbarc9:faha8KfghRbbaiRbrgicl4g8Ka8KcsSg8KE86bbarcufaha8KfgrRbbaicsGgiaicsSgiE86bbaraifhixekarai8Pbw83bwarai8Pbb83bbaiczfhikdnaoaC9pmbalcdfhlaoczfhraPai9RcL0mekkaoaC6moaimexokaCmva8FTmvkaqaAfhqa8Ecefg8Ecl9hmbkdndndndnawTmbasa8Acd4fRbbgociGPlbedrbkaATmdaza8Afh8Fazcj;cbfhhcbh8EaEhaina8FRbbhraahocbhlinaoahalfRbbgqce4cbaqceG9R7arfgr86bbaoadfhoaAalcefgl9hmbkaacefhaa8Fcefh8FahaAfhha8Ecefg8Ecl9hmbxikkaATmeaza8Afhaazcj;cbfhhcbhoceh8EaYh8FinaEaofhlaa8Vbbhrcbhoinala8FaofRbbcwtahaofRbbgqVc;:FiGce4cbaqceG9R7arfgr87bbaladfhlaLaocefgofmbka8FaQfh8FcdhoaacdfhaahaQfhha8EceGhlcbh8EalmbxdkkaATmbaocl4h8Eaza8AfRbbhqcwhoa3hlinalRbbaotaqVhqalcefhlaocwfgoca9hmbkcbhhaEh8FaYhainazcj;cbfahfRbbhrcwhoaahlinalRbbaotarVhralaAfhlaocwfgoca9hmbkara8E94aq7hqcbhoa8Fhlinalaqao486bbalcefhlaocwfgoca9hmbka8Fadfh8FaacefhaahcefghaA9hmbkkaEclfhEa3clfh3a8Aclfg8Aad6mbkaXazcjdfaAad2z:jjjjb8AazazcjdfaAcufad2fadz:jjjjb8AaAaOfhOaihxaimbkc9:hoxdkcbc99aPax9RakSEhoxekc9:hokavcj;kbf8Kjjjjbaok:ysezu8Jjjjjbc;ae9Rgv8Kjjjjbc9:hodnalaeci9UgrcHf6mbcuhoaiRbbgwc;WeGc;Ge9hmbawcsGgDce0mbavc;abfcFecjez:kjjjb8Aav9cu83iUav9cu83i8Wav9cu83iyav9cu83iaav9cu83iKav9cu83izav9cu83iwav9cu83ibaialfc9WfhqaicefgwarfhldnaeTmbcmcsaDceSEhkcbhxcbhmcbhrcbhicbhoindnalaq9nmbc9:hoxikdndnawRbbgDc;Ve0mbavc;abfaoaDcu7gPcl4fcsGcitfgsydlhzasydbhHdndnaDcsGgsak9pmbavaiaPfcsGcdtfydbaxasEhDaxasTgOfhxxekdndnascsSmbcehOasc987asamffcefhDxekalcefhDal8SbbgscFeGhPdndnascu9mmbaDhlxekalcvfhlaPcFbGhPcrhsdninaD8SbbgOcFbGastaPVhPaOcu9kmeaDcefhDascrfgsc8J9hmbxdkkaDcefhlkcehOaPce4cbaPceG9R7amfhDkaDhmkavc;abfaocitfgsaDBdbasazBdlavaicdtfaDBdbavc;abfaocefcsGcitfgsaHBdbasaDBdlaocdfhoaOaifhidnadcd9hmbabarcetfgsaH87ebasclfaD87ebascdfaz87ebxdkabarcdtfgsaHBdbascwfaDBdbasclfazBdbxekdnaDcpe0mbavaiaqaDcsGfRbbgscl4gP9RcsGcdtfydbaxcefgOaPEhDavaias9RcsGcdtfydbaOaPTgzfgOascsGgPEhsaPThPdndnadcd9hmbabarcetfgHax87ebaHclfas87ebaHcdfaD87ebxekabarcdtfgHaxBdbaHcwfasBdbaHclfaDBdbkavaicdtfaxBdbavc;abfaocitfgHaDBdbaHaxBdlavaicefgicsGcdtfaDBdbavc;abfaocefcsGcitfgHasBdbaHaDBdlavaiazfgicsGcdtfasBdbavc;abfaocdfcsGcitfgDaxBdbaDasBdlaocifhoaiaPfhiaOaPfhxxekaxcbalRbbgsEgHaDc;:eSgDfhOascsGhAdndnascl4gCmbaOcefhzxekaOhzavaiaC9RcsGcdtfydbhOkdndnaAmbazcefhxxekazhxavaias9RcsGcdtfydbhzkdndnaDTmbalcefhDxekalcdfhDal8SbegPcFeGhsdnaPcu9kmbalcofhHascFbGhscrhldninaD8SbbgPcFbGaltasVhsaPcu9kmeaDcefhDalcrfglc8J9hmbkaHhDxekaDcefhDkasce4cbasceG9R7amfgmhHkdndnaCcsSmbaDhsxekaDcefhsaD8SbbglcFeGhPdnalcu9kmbaDcvfhOaPcFbGhPcrhldninas8SbbgDcFbGaltaPVhPaDcu9kmeascefhsalcrfglc8J9hmbkaOhsxekascefhskaPce4cbaPceG9R7amfgmhOkdndnaAcsSmbashlxekascefhlas8SbbgDcFeGhPdnaDcu9kmbascvfhzaPcFbGhPcrhDdninal8SbbgscFbGaDtaPVhPascu9kmealcefhlaDcrfgDc8J9hmbkazhlxekalcefhlkaPce4cbaPceG9R7amfgmhzkdndnadcd9hmbabarcetfgDaH87ebaDclfaz87ebaDcdfaO87ebxekabarcdtfgDaHBdbaDcwfazBdbaDclfaOBdbkavc;abfaocitfgDaOBdbaDaHBdlavaicdtfaHBdbavc;abfaocefcsGcitfgDazBdbaDaOBdlavaicefgicsGcdtfaOBdbavc;abfaocdfcsGcitfgDaHBdbaDazBdlavaiaCTaCcsSVfgicsGcdtfazBdbaiaATaAcsSVfhiaocifhokawcefhwaocsGhoaicsGhiarcifgrae6mbkkcbc99alaqSEhokavc;aef8Kjjjjbaok:clevu8Jjjjjbcz9Rhvdnalaecvf9pmbc9:skdnaiRbbc;:eGc;qeSmbcuskav9cb83iwaicefhoaialfc98fhrdnaeTmbdnadcdSmbcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcdtfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgiBdbalaiBdbawcefgwae9hmbxdkkcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcetfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgi87ebalaiBdbawcefgwae9hmbkkcbc99aoarSEk:Lvoeue99dud99eud99dndnadcl9hmbaeTmeindndnabcdfgd8Sbb:Yab8Sbbgi:Ygl:l:tabcefgv8Sbbgo:Ygr:l:tgwJbb;:9cawawNJbbbbawawJbbbb9GgDEgq:mgkaqaicb9iEalMgwawNakaqaocb9iEarMgqaqNMM:r:vglNJbbbZJbbb:;aDEMgr:lJbbb9p9DTmbar:Ohixekcjjjj94hikadai86bbdndnaqalNJbbbZJbbb:;aqJbbbb9GEMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkavad86bbdndnawalNJbbbZJbbb:;awJbbbb9GEMgw:lJbbb9p9DTmbaw:Ohdxekcjjjj94hdkabad86bbabclfhbaecufgembxdkkaeTmbindndnabclfgd8Ueb:Yab8Uebgi:Ygl:l:tabcdfgv8Uebgo:Ygr:l:tgwJb;:FSawawNJbbbbawawJbbbb9GgDEgq:mgkaqaicb9iEalMgwawNakaqaocb9iEarMgqaqNMM:r:vglNJbbbZJbbb:;aDEMgr:lJbbb9p9DTmbar:Ohixekcjjjj94hikadai87ebdndnaqalNJbbbZJbbb:;aqJbbbb9GEMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkavad87ebdndnawalNJbbbZJbbb:;awJbbbb9GEMgw:lJbbb9p9DTmbaw:Ohdxekcjjjj94hdkabad87ebabcwfhbaecufgembkkk:4ioiue99dud99dud99dnaeTmbcbhiabhlindndnal8Uebgv:YgoJ:ji:1Salcof8UebgrciVgw:Y:vgDNJbbbZJbbb:;avcu9kEMgq:lJbbb9p9DTmbaq:Ohkxekcjjjj94hkkalclf8Uebhvalcdf8UebhxalarcefciGcetfak87ebdndnax:YgqaDNJbbbZJbbb:;axcu9kEMgm:lJbbb9p9DTmbam:Ohxxekcjjjj94hxkabaiarciGgkfcd7cetfax87ebdndnav:YgmaDNJbbbZJbbb:;avcu9kEMgP:lJbbb9p9DTmbaP:Ohvxekcjjjj94hvkalarcufciGcetfav87ebdndnawaw2:ZgPaPMaoaoN:taqaqN:tamamN:tgoJbbbbaoJbbbb9GE:raDNJbbbZMgD:lJbbb9p9DTmbaD:Ohrxekcjjjj94hrkalakcetfar87ebalcwfhlaiclfhiaecufgembkkk9mbdnadcd4ae2gdTmbinababydbgecwtcw91:Yaece91cjjj98Gcjjj;8if::NUdbabclfhbadcufgdmbkkk:Tvirud99eudndnadcl9hmbaeTmeindndnabRbbgiabcefgl8Sbbgvabcdfgo8Sbbgrf9R:YJbbuJabcifgwRbbgdce4adVgDcd4aDVgDcl4aDVgD:Z:vgqNJbbbZMgk:lJbbb9p9DTmbak:Ohxxekcjjjj94hxkaoax86bbdndnaraif:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohoxekcjjjj94hokalao86bbdndnavaifar9R:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohixekcjjjj94hikabai86bbdndnaDadcetGadceGV:ZaqNJbbbZMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkawad86bbabclfhbaecufgembxdkkaeTmbindndnab8Vebgiabcdfgl8Uebgvabclfgo8Uebgrf9R:YJbFu9habcofgw8Vebgdce4adVgDcd4aDVgDcl4aDVgDcw4aDVgD:Z:vgqNJbbbZMgk:lJbbb9p9DTmbak:Ohxxekcjjjj94hxkaoax87ebdndnaraif:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohoxekcjjjj94hokalao87ebdndnavaifar9R:YaqNJbbbZMgk:lJbbb9p9DTmbak:Ohixekcjjjj94hikabai87ebdndnaDadcetGadceGV:ZaqNJbbbZMgq:lJbbb9p9DTmbaq:Ohdxekcjjjj94hdkawad87ebabcwfhbaecufgembkkk9teiucbcbyd:K:G:cjbgeabcifc98GfgbBd:K:G:cjbdndnabZbcztgd9nmbcuhiabad9RcFFifcz4nbcuSmekaehikaik;LeeeudndnaeabVciGTmbabhixekdndnadcz9pmbabhixekabhiinaiaeydbBdbaiclfaeclfydbBdbaicwfaecwfydbBdbaicxfaecxfydbBdbaeczfheaiczfhiadc9Wfgdcs0mbkkadcl6mbinaiaeydbBdbaeclfheaiclfhiadc98fgdci0mbkkdnadTmbinaiaeRbb86bbaicefhiaecefheadcufgdmbkkabk;aeedudndnabciGTmbabhixekaecFeGc:b:c:ew2hldndnadcz9pmbabhixekabhiinaialBdbaicxfalBdbaicwfalBdbaiclfalBdbaiczfhiadc9Wfgdcs0mbkkadcl6mbinaialBdbaiclfhiadc98fgdci0mbkkdnadTmbinaiae86bbaicefhiadcufgdmbkkabkk83dbcj:Gdk8Kbbbbdbbblbbbwbbbbbbbebbbdbbblbbbwbbbbc:K:Gdkl8W:qbb",e="b9H79TebbbeKl9Gbb9Gvuuuuueu9Giuuub9Geueuixkbbebeeddddilve9Weeeviebeoweuecj:Gdkr;Neqo9TW9T9VV95dbH9F9F939H79T9F9J9H229F9Jt9VV7bb8A9TW79O9V9Wt9F9KW9J9V9KW9wWVtW949c919M9MWVbdY9TW79O9V9Wt9F9KW9J9V9KW69U9KW949c919M9MWVblE9TW79O9V9Wt9F9KW9J9V9KW69U9KW949tWG91W9U9JWbvL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9p9JtboK9TW79O9V9Wt9F9KW9J9V9KWS9P2tWV9r919HtbrL9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVT949WbwY9TW79O9V9Wt9F9KW9J9V9KWS9P2tWVJ9V29VVbDl79IV9Rbqq:W9Dklbzik94evu8Jjjjjbcz9Rhbcbheincbhdcbhiinabcwfadfaicjuaead4ceGglE86bbaialfhiadcefgdcw9hmbkaeai86b:q:W:cjbaecitab8Piw83i:q:G:cjbaecefgecjd9hmbkk:JBl8Aud97dur978Jjjjjbcj;kb9Rgv8Kjjjjbc9:hodnalTmbcuhoaiRbbgrc;WeGc:Ge9hmbarcsGgwce0mbc9:hoalcufadcd4cbawEgDadfgrcKcaawEgqaraq0Egk6mbaialfgxar9RhodnadTgmmbavaoad;8qbbkaicefhPcj;abad9Uc;WFbGcjdadca0EhsdndndnadTmbaoadfhzcbhHinaeaH9nmdaxaP9RaD6miabaHad2fhOaPaDfhAasaeaH9RaHasfae6EgCcsfgocl4cifcd4hXavcj;cbfaoc9WGgQcetfhLavcj;cbfaQci2fhKavcj;cbfaQfhYcbh8Aaoc;ab6hEincbh3dnawTmbaPa8Acd4fRbbh3kcbh5avcj;cbfh8Eindndndndna3a5cet4ciGgoc9:fPdebdkaxaA9RaQ6mwdnaQTmbavcj;cbfa5aQ2faAaQ;8qbbkaAaCfhAxdkaQTmeavcj;cbfa5aQ2fcbaQ;8kbxekaxaA9RaX6moaoclVcbawEhraAaXfhocbhidnaEmbaxao9Rc;Gb6mbcbhlina8EalfhidndndndndndnaAalco4fRbbgqciGarfPDbedibledibkaipxbbbbbbbbbbbbbbbbpklbxlkaiaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaiaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaiaopbbbpklbaoczfhoxekaiaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqcd4ciGarfPDbedibledibkaiczfpxbbbbbbbbbbbbbbbbpklbxlkaiczfaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaiczfaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaiczfaopbbbpklbaoczfhoxekaiczfaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqcl4ciGarfPDbedibledibkaicafpxbbbbbbbbbbbbbbbbpklbxlkaicafaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaoclffagRb:q:W:cjbfhoxikaicafaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbahaocwffagRb:q:W:cjbfhoxdkaicafaopbbbpklbaoczfhoxekaicafaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbahaocdffagRb:q:W:cjbfhokdndndndndndnaqco4arfPDbedibledibkaic8Wfpxbbbbbbbbbbbbbbbbpklbxlkaic8Wfaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Ngicitpbi:q:G:cjbaiRb:q:W:cjbgipsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Ngqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbaiaoclffaqRb:q:W:cjbfhoxikaic8Wfaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Ngicitpbi:q:G:cjbaiRb:q:W:cjbgipsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Ngqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spklbaiaocwffaqRb:q:W:cjbfhoxdkaic8Wfaopbbbpklbaoczfhoxekaic8WfaopbbdaoRbbgicitpbi:q:G:cjbaiRb:q:W:cjbgipsaoRbegqcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpklbaiaocdffaqRb:q:W:cjbfhokalc;abfhialcjefaQ0meaihlaxao9Rc;Fb0mbkkdnaiaQ9pmbaici4hlinaxao9RcK6mwa8EaifhqdndndndndndnaAaico4fRbbalcoG4ciGarfPDbedibledibkaqpxbbbbbbbbbbbbbbbbpkbbxlkaqaopbblaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLg8Fcdp:mea8FpmbzeHdOiAlCvXoQrLpxiiiiiiiiiiiiiiiip9ogapxiiiiiiiiiiiiiiiip8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spkbbahaoclffagRb:q:W:cjbfhoxikaqaopbbwaopbbbg8Fclp:mea8FpmbzeHdOiAlCvXoQrLpxssssssssssssssssp9ogapxssssssssssssssssp8Jg8Fp5b9cjF;8;4;W;G;ab9:9cU1:Nghcitpbi:q:G:cjbahRb:q:W:cjbghpsa8Fp5e9cjF;8;4;W;G;ab9:9cU1:Nggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPaaa8Fp9spkbbahaocwffagRb:q:W:cjbfhoxdkaqaopbbbpkbbaoczfhoxekaqaopbbdaoRbbghcitpbi:q:G:cjbahRb:q:W:cjbghpsaoRbeggcitpbi:q:G:cjbp9UpmbedilvorzHOACXQLpPpkbbahaocdffagRb:q:W:cjbfhokalcdfhlaiczfgiaQ6mbkkaohAaoTmoka8EaQfh8Ea5cefg5cl9hmbkdndndndnawTmbaza8Acd4fRbbglciGPlbedwbkaQTmdavcjdfa8Afhlava8Afpbdbh8Jcbhoinalavcj;cbfaofpblbg8KaYaofpblbg8LpmbzeHdOiAlCvXoQrLg8MaLaofpblbg8NaKaofpblbgypmbzeHdOiAlCvXoQrLg8PpmbezHdiOAlvCXorQLg8Fcep9Ta8Fpxeeeeeeeeeeeeeeeegap9op9Hp9rg8Fa8Jp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ma8PpmwDKYqk8AExm35Ps8E8Fg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ka8LpmwKDYq8AkEx3m5P8Es8Fg8Ka8NaypmwKDYq8AkEx3m5P8Es8Fg8LpmbezHdiOAlvCXorQLg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ug8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp9Ug8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9Abbbaladfgla8Ja8Ka8LpmwDKYqk8AExm35Ps8E8Fg8Fcep9Ta8Faap9op9Hp9rg8Fp9Ugap9Abbbaladfglaaa8Fa8Fpmlvorlvorlvorlvorp9Ugap9Abbbaladfglaaa8Fa8FpmwDqkwDqkwDqkwDqkp9Ugap9Abbbaladfglaaa8Fa8FpmxmPsxmPsxmPsxmPsp9Ug8Jp9AbbbaladfhlaoczfgoaQ6mbxikkaQTmeavcjdfa8Afhlava8Afpbdbh8Jcbhoinalavcj;cbfaofpblbg8KaYaofpblbg8LpmbzeHdOiAlCvXoQrLg8MaLaofpblbg8NaKaofpblbgypmbzeHdOiAlCvXoQrLg8PpmbezHdiOAlvCXorQLg8Fcep:nea8Fpxebebebebebebebebgap9op:bep9rg8Fa8Jp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ma8PpmwDKYqk8AExm35Ps8E8Fg8Fcep:nea8Faap9op:bep9rg8Fp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ka8LpmwKDYq8AkEx3m5P8Es8Fg8Ka8NaypmwKDYq8AkEx3m5P8Es8Fg8LpmbezHdiOAlvCXorQLg8Fcep:nea8Faap9op:bep9rg8Fp:oeg8Jp9Abbbaladfgla8Ja8Fa8Fpmlvorlvorlvorlvorp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmwDqkwDqkwDqkwDqkp:oeg8Jp9Abbbaladfgla8Ja8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9Abbbaladfgla8Ja8Ka8LpmwDKYqk8AExm35Ps8E8Fg8Fcep:nea8Faap9op:bep9rg8Fp:oegap9Abbbaladfglaaa8Fa8Fpmlvorlvorlvorlvorp:oegap9Abbbaladfglaaa8Fa8FpmwDqkwDqkwDqkwDqkp:oegap9Abbbaladfglaaa8Fa8FpmxmPsxmPsxmPsxmPsp:oeg8Jp9AbbbaladfhlaoczfgoaQ6mbxdkkaQTmbcbhocbalcl4gl9Rc8FGhiavcjdfa8Afhrava8Afpbdbhainaravcj;cbfaofpblbg8JaYaofpblbg8KpmbzeHdOiAlCvXoQrLg8LaLaofpblbg8MaKaofpblbg8NpmbzeHdOiAlCvXoQrLgypmbezHdiOAlvCXorQLg8Faip:Rea8Falp:Tep9qg8Faap9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8LaypmwDKYqk8AExm35Ps8E8Fg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8Ja8KpmwKDYq8AkEx3m5P8Es8Fg8Ja8Ma8NpmwKDYq8AkEx3m5P8Es8Fg8KpmbezHdiOAlvCXorQLg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9Abbbaradfgraaa8Ja8KpmwDKYqk8AExm35Ps8E8Fg8Faip:Rea8Falp:Tep9qg8Fp9rgap9Abbbaradfgraaa8Fa8Fpmlvorlvorlvorlvorp9rgap9Abbbaradfgraaa8Fa8FpmwDqkwDqkwDqkwDqkp9rgap9Abbbaradfgraaa8Fa8FpmxmPsxmPsxmPsxmPsp9rgap9AbbbaradfhraoczfgoaQ6mbkka8Aclfg8Aad6mbkdnaCad2goTmbaOavcjdfao;8qbbkdnammbavavcjdfaCcufad2fad;8qbbkaCaHfhHc9:hoaAhPaAmbxlkkaeTmbaDalfhrcbhocuhlinaralaD9RglfaD6mdasaeao9Raoasfae6Eaofgoae6mbkaial9RhPkcbc99axaP9RakSEhoxekc9:hokavcj;kbf8Kjjjjbaokwbz:bjjjbkNsezu8Jjjjjbc;ae9Rgv8Kjjjjbc9:hodnalaeci9UgrcHf6mbcuhoaiRbbgwc;WeGc;Ge9hmbawcsGgDce0mbavc;abfcFecje;8kbav9cu83iUav9cu83i8Wav9cu83iyav9cu83iaav9cu83iKav9cu83izav9cu83iwav9cu83ibaialfc9WfhqaicefgwarfhldnaeTmbcmcsaDceSEhkcbhxcbhmcbhrcbhicbhoindnalaq9nmbc9:hoxikdndnawRbbgDc;Ve0mbavc;abfaoaDcu7gPcl4fcsGcitfgsydlhzasydbhHdndnaDcsGgsak9pmbavaiaPfcsGcdtfydbaxasEhDaxasTgOfhxxekdndnascsSmbcehOasc987asamffcefhDxekalcefhDal8SbbgscFeGhPdndnascu9mmbaDhlxekalcvfhlaPcFbGhPcrhsdninaD8SbbgOcFbGastaPVhPaOcu9kmeaDcefhDascrfgsc8J9hmbxdkkaDcefhlkcehOaPce4cbaPceG9R7amfhDkaDhmkavc;abfaocitfgsaDBdbasazBdlavaicdtfaDBdbavc;abfaocefcsGcitfgsaHBdbasaDBdlaocdfhoaOaifhidnadcd9hmbabarcetfgsaH87ebasclfaD87ebascdfaz87ebxdkabarcdtfgsaHBdbascwfaDBdbasclfazBdbxekdnaDcpe0mbavaiaqaDcsGfRbbgscl4gP9RcsGcdtfydbaxcefgOaPEhDavaias9RcsGcdtfydbaOaPTgzfgOascsGgPEhsaPThPdndnadcd9hmbabarcetfgHax87ebaHclfas87ebaHcdfaD87ebxekabarcdtfgHaxBdbaHcwfasBdbaHclfaDBdbkavaicdtfaxBdbavc;abfaocitfgHaDBdbaHaxBdlavaicefgicsGcdtfaDBdbavc;abfaocefcsGcitfgHasBdbaHaDBdlavaiazfgicsGcdtfasBdbavc;abfaocdfcsGcitfgDaxBdbaDasBdlaocifhoaiaPfhiaOaPfhxxekaxcbalRbbgsEgHaDc;:eSgDfhOascsGhAdndnascl4gCmbaOcefhzxekaOhzavaiaC9RcsGcdtfydbhOkdndnaAmbazcefhxxekazhxavaias9RcsGcdtfydbhzkdndnaDTmbalcefhDxekalcdfhDal8SbegPcFeGhsdnaPcu9kmbalcofhHascFbGhscrhldninaD8SbbgPcFbGaltasVhsaPcu9kmeaDcefhDalcrfglc8J9hmbkaHhDxekaDcefhDkasce4cbasceG9R7amfgmhHkdndnaCcsSmbaDhsxekaDcefhsaD8SbbglcFeGhPdnalcu9kmbaDcvfhOaPcFbGhPcrhldninas8SbbgDcFbGaltaPVhPaDcu9kmeascefhsalcrfglc8J9hmbkaOhsxekascefhskaPce4cbaPceG9R7amfgmhOkdndnaAcsSmbashlxekascefhlas8SbbgDcFeGhPdnaDcu9kmbascvfhzaPcFbGhPcrhDdninal8SbbgscFbGaDtaPVhPascu9kmealcefhlaDcrfgDc8J9hmbkazhlxekalcefhlkaPce4cbaPceG9R7amfgmhzkdndnadcd9hmbabarcetfgDaH87ebaDclfaz87ebaDcdfaO87ebxekabarcdtfgDaHBdbaDcwfazBdbaDclfaOBdbkavc;abfaocitfgDaOBdbaDaHBdlavaicdtfaHBdbavc;abfaocefcsGcitfgDazBdbaDaOBdlavaicefgicsGcdtfaOBdbavc;abfaocdfcsGcitfgDaHBdbaDazBdlavaiaCTaCcsSVfgicsGcdtfazBdbaiaATaAcsSVfhiaocifhokawcefhwaocsGhoaicsGhiarcifgrae6mbkkcbc99alaqSEhokavc;aef8Kjjjjbaok:clevu8Jjjjjbcz9Rhvdnalaecvf9pmbc9:skdnaiRbbc;:eGc;qeSmbcuskav9cb83iwaicefhoaialfc98fhrdnaeTmbdnadcdSmbcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcdtfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgiBdbalaiBdbawcefgwae9hmbxdkkcbhwindnaoar6mbc9:skaocefhlao8SbbgicFeGhddndnaicu9mmbalhoxekaocvfhoadcFbGhdcrhidninal8SbbgDcFbGaitadVhdaDcu9kmealcefhlaicrfgic8J9hmbxdkkalcefhokabawcetfadc8Etc8F91adcd47avcwfadceGcdtVglydbfgi87ebalaiBdbawcefgwae9hmbkkcbc99aoarSEk;Toio97eue97aec98Ghedndnadcl9hmbaeTmecbhdinababpbbbgicKp:RecKp:Sep;6eglaicwp:RecKp:Sep;6ealp;Geaiczp:RecKp:Sep;6egvp;Gep;Kep;Legopxbbbbbbbbbbbbbbbbp:2egralpxbbbjbbbjbbbjbbbjgwp9op9rp;Keglpxbb;:9cbb;:9cbb;:9cbb;:9calalp;Meaoaop;Meavaravawp9op9rp;Keglalp;Mep;Kep;Kep;Jep;Negvp;Mepxbbn0bbn0bbn0bbn0grp;KepxFbbbFbbbFbbbFbbbp9oaipxbbbFbbbFbbbFbbbFp9op9qalavp;Mearp;Kecwp:RepxbFbbbFbbbFbbbFbbp9op9qaoavp;Mearp;Keczp:RepxbbFbbbFbbbFbbbFbp9op9qpkbbabczfhbadclfgdae6mbxdkkaeTmbcbhdinabczfgDaDpbbbgipxbbbbbbFFbbbbbbFFgwp9oabpbbbgoaipmbediwDqkzHOAKY8AEgvczp:Reczp:Sep;6eglaoaipmlvorxmPsCXQL358E8FpxFubbFubbFubbFubbp9op;6eavczp:Sep;6egvp;Gealp;Gep;Kep;Legipxbbbbbbbbbbbbbbbbp:2egralpxbbbjbbbjbbbjbbbjgqp9op9rp;Keglpxb;:FSb;:FSb;:FSb;:FSalalp;Meaiaip;Meavaravaqp9op9rp;Keglalp;Mep;Kep;Kep;Jep;Negvp;Mepxbbn0bbn0bbn0bbn0grp;KepxFFbbFFbbFFbbFFbbp9oaiavp;Mearp;Keczp:Rep9qgialavp;Mearp;KepxFFbbFFbbFFbbFFbbp9oglpmwDKYqk8AExm35Ps8E8Fp9qpkbbabaoawp9oaialpmbezHdiOAlvCXorQLp9qpkbbabcafhbadclfgdae6mbkkk;2ileue97euo97dnaec98GgiTmbcbheinabcKfpx:ji:1S:ji:1S:ji:1S:ji:1SabpbbbglabczfgvpbbbgopmlvorxmPsCXQL358E8Fgrczp:Segwpxibbbibbbibbbibbbp9qp;6egDp;NegqaDaDp;MegDaDp;KealaopmbediwDqkzHOAKY8AEgDczp:Reczp:Sep;6eglalp;MeaDczp:Sep;6egoaop;Mearczp:Reczp:Sep;6egrarp;Mep;Kep;Kep;Lepxbbbbbbbbbbbbbbbbp:4ep;Jep;Mepxbbn0bbn0bbn0bbn0gDp;KepxFFbbFFbbFFbbFFbbgkp9oaqaop;MeaDp;Keczp:Rep9qgoaqalp;MeaDp;Keakp9oaqarp;MeaDp;Keczp:Rep9qgDpmwDKYqk8AExm35Ps8E8Fglp5eawclp:RegqpEi:T:j83ibavalp5baqpEd:T:j83ibabcwfaoaDpmbezHdiOAlvCXorQLgDp5eaqpEe:T:j83ibabaDp5baqpEb:T:j83ibabcafhbaeclfgeai6mbkkkuee97dnadcd4ae2c98GgeTmbcbhdinababpbbbgicwp:Recwp:Sep;6eaicep:SepxbbjFbbjFbbjFbbjFp9opxbbjZbbjZbbjZbbjZp:Uep;Mepkbbabczfhbadclfgdae6mbkkk:Sodw97euaec98Ghedndnadcl9hmbaeTmecbhdinabpxbbuJbbuJbbuJbbuJabpbbbgicKp:TeglaicYp:Tep9qgvcdp:Teavp9qgvclp:Teavp9qgop;6ep;Negvaicwp:RecKp:SegraipxFbbbFbbbFbbbFbbbgwp9ogDp:Uep;6ep;Mepxbbn0bbn0bbn0bbn0gqp;Kecwp:RepxbFbbbFbbbFbbbFbbp9oavaDarp:Xeaiczp:RecKp:Segip:Uep;6ep;Meaqp;Keawp9op9qavaDaraip:Uep:Xep;6ep;Meaqp;Keczp:RepxbbFbbbFbbbFbbbFbp9op9qavaoalcep:Rep9oalpxebbbebbbebbbebbbp9op9qp;6ep;Meaqp;KecKp:Rep9qpkbbabczfhbadclfgdae6mbxdkkaeTmbcbhdinabczfgkpxbFu9hbFu9hbFu9hbFu9habpbbbglakpbbbgrpmlvorxmPsCXQL358E8Fgvczp:TegqavcHp:Tep9qgicdp:Teaip9qgiclp:Teaip9qgicwp:Teaip9qgop;6ep;NegialarpmbediwDqkzHOAKY8AEgDpxFFbbFFbbFFbbFFbbglp9ograDczp:Segwp:Ueavczp:Reczp:SegDp:Xep;6ep;Mepxbbn0bbn0bbn0bbn0gvp;Kealp9oaiarawaDp:Uep:Xep;6ep;Meavp;Keczp:Rep9qgwaiaoaqcep:Rep9oaqpxebbbebbbebbbebbbp9op9qp;6ep;Meavp;Keczp:ReaiaDarp:Uep;6ep;Meavp;Kealp9op9qgipmwDKYqk8AExm35Ps8E8FpkbbabawaipmbezHdiOAlvCXorQLpkbbabcafhbadclfgdae6mbkkk9teiucbcbydj:G:cjbgeabcifc98GfgbBdj:G:cjbdndnabZbcztgd9nmbcuhiabad9RcFFifcz4nbcuSmekaehikaikkxebcj:Gdklz:zbb",t=new Uint8Array([0,97,115,109,1,0,0,0,1,4,1,96,0,0,3,3,2,0,0,5,3,1,0,1,12,1,0,10,22,2,12,0,65,0,65,0,65,0,252,10,0,0,11,7,0,65,0,253,15,26,11]),n=new Uint8Array([32,0,65,2,1,106,34,33,3,128,11,4,13,64,6,253,10,7,15,116,127,5,8,12,40,16,19,54,20,9,27,255,113,17,42,67,24,23,146,148,18,14,22,45,70,69,56,114,101,21,25,63,75,136,108,28,118,29,73,115]);if(typeof WebAssembly!="object")return{supported:!1};var s=WebAssembly.validate(t)?o(e):o(i),a,r=WebAssembly.instantiate(s,{}).then(function(p){a=p.instance,a.exports.__wasm_call_ctors()});function o(p){for(var _=new Uint8Array(p.length),M=0;M<p.length;++M){var x=p.charCodeAt(M);_[M]=x>96?x-97:x>64?x-39:x+4}for(var E=0,M=0;M<p.length;++M)_[E++]=_[M]<60?n[_[M]]:(_[M]-60)*64+_[++M];return _.buffer.slice(0,E)}function l(p,_,M,x,E,T,b){var S=p.exports.sbrk,D=x+3&-4,R=S(D*E),C=S(T.length),I=new Uint8Array(p.exports.memory.buffer);I.set(T,C);var O=_(R,x,E,C,T.length);if(O==0&&b&&b(R,D,E),M.set(I.subarray(R,R+x*E)),S(R-S(0)),O!=0)throw new Error("Malformed buffer data: "+O)}var c={NONE:"",OCTAHEDRAL:"meshopt_decodeFilterOct",QUATERNION:"meshopt_decodeFilterQuat",EXPONENTIAL:"meshopt_decodeFilterExp",COLOR:"meshopt_decodeFilterColor"},h={ATTRIBUTES:"meshopt_decodeVertexBuffer",TRIANGLES:"meshopt_decodeIndexBuffer",INDICES:"meshopt_decodeIndexSequence"},d=[],u=0;function f(p){var _={object:new Worker(p),pending:0,requests:{}};return _.object.onmessage=function(M){var x=M.data;_.pending-=x.count,_.requests[x.id][x.action](x.value),delete _.requests[x.id]},_}function g(p){for(var _="self.ready = WebAssembly.instantiate(new Uint8Array(["+new Uint8Array(s)+"]), {}).then(function(result) { result.instance.exports.__wasm_call_ctors(); return result.instance; });self.onmessage = "+m.name+";"+l.toString()+m.toString(),M=new Blob([_],{type:"text/javascript"}),x=URL.createObjectURL(M),E=d.length;E<p;++E)d[E]=f(x);for(var E=p;E<d.length;++E)d[E].object.postMessage({});d.length=p,URL.revokeObjectURL(x)}function v(p,_,M,x,E){for(var T=d[0],b=1;b<d.length;++b)d[b].pending<T.pending&&(T=d[b]);return new Promise(function(S,D){var R=new Uint8Array(M),C=++u;T.pending+=p,T.requests[C]={resolve:S,reject:D},T.object.postMessage({id:C,count:p,size:_,source:R,mode:x,filter:E},[R.buffer])})}function m(p){var _=p.data;self.ready.then(function(M){if(!_.id)return self.close();try{var x=new Uint8Array(_.count*_.size);l(M,M.exports[_.mode],x,_.count,_.size,_.source,M.exports[_.filter]),self.postMessage({id:_.id,count:_.count,action:"resolve",value:x},[x.buffer])}catch(E){self.postMessage({id:_.id,count:_.count,action:"reject",value:E})}})}return{ready:r,supported:!0,useWorkers:function(p){g(p)},decodeVertexBuffer:function(p,_,M,x,E){l(a,a.exports.meshopt_decodeVertexBuffer,p,_,M,x,a.exports[c[E]])},decodeIndexBuffer:function(p,_,M,x){l(a,a.exports.meshopt_decodeIndexBuffer,p,_,M,x)},decodeIndexSequence:function(p,_,M,x){l(a,a.exports.meshopt_decodeIndexSequence,p,_,M,x)},decodeGltfBuffer:function(p,_,M,x,E,T){l(a,a.exports[h[E]],p,_,M,x,a.exports[c[T]])},decodeGltfBufferAsync:function(p,_,M,x,E){return d.length>0?v(p,_,M,h[x],c[E]):r.then(function(){var T=new Uint8Array(p*_);return l(a,a.exports[h[x]],T,p,_,M,a.exports[c[E]]),T})}}})();function Af(i,e){if(e===N1)return console.warn("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Geometry already defined as triangles."),i;if(e===vh||e===Hp){let t=i.getIndex();if(t===null){const a=[],r=i.getAttribute("position");if(r!==void 0){for(let o=0;o<r.count;o++)a.push(o);i.setIndex(a),t=i.getIndex()}else return console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Undefined position attribute. Processing not possible."),i}const n=t.count-2,s=[];if(e===vh)for(let a=1;a<=n;a++)s.push(t.getX(0)),s.push(t.getX(a)),s.push(t.getX(a+1));else for(let a=0;a<n;a++)a%2===0?(s.push(t.getX(a)),s.push(t.getX(a+1)),s.push(t.getX(a+2))):(s.push(t.getX(a+2)),s.push(t.getX(a+1)),s.push(t.getX(a)));return s.length/3!==n&&console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Unable to generate correct amount of triangles."),i.setIndex(s),i.clearGroups(),i}else return console.error("THREE.BufferGeometryUtils.toTrianglesDrawMode(): Unknown draw mode:",e),i}function Dy(i){const e=new Map,t=new Map,n=i.clone();return Am(i,n,function(s,a){e.set(a,s),t.set(s,a)}),n.traverse(function(s){if(!s.isSkinnedMesh)return;const a=s,r=e.get(s),o=r.skeleton.bones;a.skeleton=r.skeleton.clone(),a.bindMatrix.copy(r.bindMatrix),a.skeleton.bones=o.map(function(l){return t.get(l)}),a.bind(a.skeleton,a.bindMatrix)}),n}function Am(i,e,t){t(i,e);for(let n=0;n<i.children.length;n++)Am(i.children[n],e.children[n],t)}class Rm extends Fs{constructor(e){super(e),this.dracoLoader=null,this.ktx2Loader=null,this.meshoptDecoder=null,this.pluginCallbacks=[],this.register(function(t){return new Uy(t)}),this.register(function(t){return new Oy(t)}),this.register(function(t){return new ky(t)}),this.register(function(t){return new jy(t)}),this.register(function(t){return new Ky(t)}),this.register(function(t){return new Yy(t)}),this.register(function(t){return new zy(t)}),this.register(function(t){return new Gy(t)}),this.register(function(t){return new Hy(t)}),this.register(function(t){return new Vy(t)}),this.register(function(t){return new Fy(t)}),this.register(function(t){return new Wy(t)}),this.register(function(t){return new By(t)}),this.register(function(t){return new Xy(t)}),this.register(function(t){return new qy(t)}),this.register(function(t){return new Iy(t)}),this.register(function(t){return new Rf(t,rt.EXT_MESHOPT_COMPRESSION)}),this.register(function(t){return new Rf(t,rt.KHR_MESHOPT_COMPRESSION)}),this.register(function(t){return new Jy(t)})}load(e,t,n,s){const a=this;let r;if(this.resourcePath!=="")r=this.resourcePath;else if(this.path!==""){const c=hr.extractUrlBase(e);r=hr.resolveURL(c,this.path)}else r=hr.extractUrlBase(e);this.manager.itemStart(e);const o=function(c){s?s(c):console.error(c),a.manager.itemError(e),a.manager.itemEnd(e)},l=new fd(this.manager);l.setPriority(this.priority),l.setCache(this.cache),l.setPath(this.path),l.setResponseType("arraybuffer"),l.setRequestHeader(this.requestHeader),l.setWithCredentials(this.withCredentials),l.load(e,function(c){try{a.parse(c,r,function(h){t(h),a.manager.itemEnd(e)},o)}catch(h){o(h)}},n,o)}setDRACOLoader(e){return this.dracoLoader=e,this}setKTX2Loader(e){return this.ktx2Loader=e,this}setMeshoptDecoder(e){return this.meshoptDecoder=e,this}register(e){return this.pluginCallbacks.indexOf(e)===-1&&this.pluginCallbacks.push(e),this}unregister(e){return this.pluginCallbacks.indexOf(e)!==-1&&this.pluginCallbacks.splice(this.pluginCallbacks.indexOf(e),1),this}parse(e,t,n,s){let a;const r={},o={},l=new TextDecoder;if(typeof e=="string")a=JSON.parse(e);else if(e instanceof ArrayBuffer)if(l.decode(new Uint8Array(e,0,4))===Cm){try{r[rt.KHR_BINARY_GLTF]=new $y(e)}catch(d){s&&s(d);return}a=JSON.parse(r[rt.KHR_BINARY_GLTF].content)}else a=JSON.parse(l.decode(e));else a=e;if(a.asset===void 0||a.asset.version[0]<2){s&&s(new Error("THREE.GLTFLoader: Unsupported asset. glTF versions >=2.0 are supported."));return}const c=new h2(a,{path:t||this.resourcePath||"",crossOrigin:this.crossOrigin,priority:this.priority,cache:this.cache,withCredentials:this.withCredentials,requestHeader:this.requestHeader,manager:this.manager,ktx2Loader:this.ktx2Loader,meshoptDecoder:this.meshoptDecoder});c.fileLoader.setRequestHeader(this.requestHeader);for(let h=0;h<this.pluginCallbacks.length;h++){const d=this.pluginCallbacks[h](c);d.name||console.error("THREE.GLTFLoader: Invalid plugin found: missing name"),o[d.name]=d,r[d.name]=!0}if(a.extensionsUsed)for(let h=0;h<a.extensionsUsed.length;++h){const d=a.extensionsUsed[h],u=a.extensionsRequired||[];switch(d){case rt.KHR_MATERIALS_UNLIT:r[d]=new Ny;break;case rt.KHR_DRACO_MESH_COMPRESSION:r[d]=new Zy(a,this.dracoLoader);break;case rt.KHR_TEXTURE_TRANSFORM:r[d]=new Qy;break;case rt.KHR_MESH_QUANTIZATION:r[d]=new e2;break;default:u.indexOf(d)>=0&&o[d]===void 0&&console.warn('THREE.GLTFLoader: Unknown extension "'+d+'".')}}c.setExtensions(r),c.setPlugins(o),c.parse(n,s)}parseAsync(e,t){const n=this;return new Promise(function(s,a){n.parse(e,t,s,a)})}}function Ly(){let i={};return{get:function(e){return i[e]},add:function(e,t){i[e]=t},remove:function(e){delete i[e]},removeAll:function(){i={}}}}function It(i,e,t){const n=i.json.materials[e];return n.extensions&&n.extensions[t]?n.extensions[t]:null}const rt={KHR_BINARY_GLTF:"KHR_binary_glTF",KHR_DRACO_MESH_COMPRESSION:"KHR_draco_mesh_compression",KHR_LIGHTS_PUNCTUAL:"KHR_lights_punctual",KHR_MATERIALS_CLEARCOAT:"KHR_materials_clearcoat",KHR_MATERIALS_DIFFUSE_ROUGHNESS:"KHR_materials_diffuse_roughness",KHR_MATERIALS_DISPERSION:"KHR_materials_dispersion",KHR_MATERIALS_IOR:"KHR_materials_ior",KHR_MATERIALS_SHEEN:"KHR_materials_sheen",KHR_MATERIALS_SPECULAR:"KHR_materials_specular",KHR_MATERIALS_TRANSMISSION:"KHR_materials_transmission",KHR_MATERIALS_IRIDESCENCE:"KHR_materials_iridescence",KHR_MATERIALS_ANISOTROPY:"KHR_materials_anisotropy",KHR_MATERIALS_UNLIT:"KHR_materials_unlit",KHR_MATERIALS_VOLUME:"KHR_materials_volume",KHR_TEXTURE_BASISU:"KHR_texture_basisu",KHR_TEXTURE_TRANSFORM:"KHR_texture_transform",KHR_MESH_QUANTIZATION:"KHR_mesh_quantization",KHR_MATERIALS_EMISSIVE_STRENGTH:"KHR_materials_emissive_strength",EXT_MATERIALS_BUMP:"EXT_materials_bump",EXT_TEXTURE_WEBP:"EXT_texture_webp",EXT_TEXTURE_AVIF:"EXT_texture_avif",EXT_MESHOPT_COMPRESSION:"EXT_meshopt_compression",KHR_MESHOPT_COMPRESSION:"KHR_meshopt_compression",EXT_MESH_GPU_INSTANCING:"EXT_mesh_gpu_instancing"};class Iy{constructor(e){this.parser=e,this.name=rt.KHR_LIGHTS_PUNCTUAL,this.cache={refs:{},uses:{}}}_markDefs(){const e=this.parser,t=this.parser.json.nodes||[];for(let n=0,s=t.length;n<s;n++){const a=t[n];a.extensions&&a.extensions[this.name]&&a.extensions[this.name].light!==void 0&&e._addNodeRef(this.cache,a.extensions[this.name].light)}}_loadLight(e){const t=this.parser,n="light:"+e;let s=t.cache.get(n);if(s)return s;const a=t.json,l=((a.extensions&&a.extensions[this.name]||{}).lights||[])[e];let c;const h=new He(16777215);l.color!==void 0&&h.setRGB(l.color[0],l.color[1],l.color[2],Tn);const d=l.range!==void 0?l.range:0;switch(l.type){case"directional":c=new Sh(h),c.target.position.set(0,0,-1),c.add(c.target);break;case"point":c=new pm(h),c.distance=d;break;case"spot":c=new md(h),c.distance=d,l.spot=l.spot||{},l.spot.innerConeAngle=l.spot.innerConeAngle!==void 0?l.spot.innerConeAngle:0,l.spot.outerConeAngle=l.spot.outerConeAngle!==void 0?l.spot.outerConeAngle:Math.PI/4,c.angle=l.spot.outerConeAngle,c.penumbra=1-l.spot.innerConeAngle/l.spot.outerConeAngle,c.target.position.set(0,0,-1),c.add(c.target);break;default:throw new Error("THREE.GLTFLoader: Unexpected light type: "+l.type)}return c.position.set(0,0,0),oi(c,l),l.intensity!==void 0&&(c.intensity=l.intensity),c.name=t.createUniqueName(l.name||"light_"+e),s=Promise.resolve(c),t.cache.add(n,s),s}getDependency(e,t){if(e==="light")return this._loadLight(t)}createNodeAttachment(e){const t=this,n=this.parser,a=n.json.nodes[e],o=(a.extensions&&a.extensions[this.name]||{}).light;return o===void 0?null:this._loadLight(o).then(function(l){return n._getNodeRef(t.cache,o,l)})}}class Ny{constructor(){this.name=rt.KHR_MATERIALS_UNLIT}getMaterialType(){return gi}extendParams(e,t,n){const s=[];e.color=new He(1,1,1),e.opacity=1;const a=t.pbrMetallicRoughness;if(a){if(Array.isArray(a.baseColorFactor)){const r=a.baseColorFactor;e.color.setRGB(r[0],r[1],r[2],Tn),e.opacity=r[3]}a.baseColorTexture!==void 0&&s.push(n.assignTexture(e,"map",a.baseColorTexture,zt))}return Promise.all(s)}}class Fy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_EMISSIVE_STRENGTH}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);return n===null||n.emissiveStrength!==void 0&&(t.emissiveIntensity=n.emissiveStrength),Promise.resolve()}}class Uy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_CLEARCOAT}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];if(n.clearcoatFactor!==void 0&&(t.clearcoat=n.clearcoatFactor),n.clearcoatTexture!==void 0&&s.push(this.parser.assignTexture(t,"clearcoatMap",n.clearcoatTexture)),n.clearcoatRoughnessFactor!==void 0&&(t.clearcoatRoughness=n.clearcoatRoughnessFactor),n.clearcoatRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"clearcoatRoughnessMap",n.clearcoatRoughnessTexture)),n.clearcoatNormalTexture!==void 0&&(s.push(this.parser.assignTexture(t,"clearcoatNormalMap",n.clearcoatNormalTexture)),n.clearcoatNormalTexture.scale!==void 0)){const a=n.clearcoatNormalTexture.scale;t.clearcoatNormalScale=new ye(a,a)}return Promise.all(s)}}class Oy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_DIFFUSE_ROUGHNESS}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return t.diffuseRoughness=n.diffuseRoughnessFactor!==void 0?n.diffuseRoughnessFactor:0,n.diffuseRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"diffuseRoughnessMap",n.diffuseRoughnessTexture)),Promise.all(s)}}class ky{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_DISPERSION}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);return n===null||(t.dispersion=n.dispersion!==void 0?n.dispersion:0),Promise.resolve()}}class By{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_IRIDESCENCE}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.iridescenceFactor!==void 0&&(t.iridescence=n.iridescenceFactor),n.iridescenceTexture!==void 0&&s.push(this.parser.assignTexture(t,"iridescenceMap",n.iridescenceTexture)),n.iridescenceIor!==void 0&&(t.iridescenceIOR=n.iridescenceIor),n.iridescenceThicknessMinimum!==void 0&&(t.iridescenceThicknessMinimum=n.iridescenceThicknessMinimum),n.iridescenceThicknessMaximum!==void 0&&(t.iridescenceThicknessMaximum=n.iridescenceThicknessMaximum),n.iridescenceThicknessTexture!==void 0&&s.push(this.parser.assignTexture(t,"iridescenceThicknessMap",n.iridescenceThicknessTexture)),Promise.all(s)}}class zy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_SHEEN}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];if(t.sheenColor=new He(0,0,0),t.sheenRoughness=0,t.sheen=1,n.sheenColorFactor!==void 0){const a=n.sheenColorFactor;t.sheenColor.setRGB(a[0],a[1],a[2],Tn)}return n.sheenRoughnessFactor!==void 0&&(t.sheenRoughness=n.sheenRoughnessFactor),n.sheenColorTexture!==void 0&&s.push(this.parser.assignTexture(t,"sheenColorMap",n.sheenColorTexture,zt)),n.sheenRoughnessTexture!==void 0&&s.push(this.parser.assignTexture(t,"sheenRoughnessMap",n.sheenRoughnessTexture)),Promise.all(s)}}class Gy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_TRANSMISSION}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.transmissionFactor!==void 0&&(t.transmission=n.transmissionFactor),n.transmissionTexture!==void 0&&s.push(this.parser.assignTexture(t,"transmissionMap",n.transmissionTexture)),Promise.all(s)}}class Hy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_VOLUME}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];t.thickness=n.thicknessFactor!==void 0?n.thicknessFactor:0,n.thicknessTexture!==void 0&&s.push(this.parser.assignTexture(t,"thicknessMap",n.thicknessTexture)),t.attenuationDistance=n.attenuationDistance||1/0;const a=n.attenuationColor||[1,1,1];return t.attenuationColor=new He().setRGB(a[0],a[1],a[2],Tn),Promise.all(s)}}class Vy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_IOR}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);return n===null||(t.ior=n.ior!==void 0?n.ior:1.5,t.ior===0&&(t.ior=1e3)),Promise.resolve()}}class Wy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_SPECULAR}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];t.specularIntensity=n.specularFactor!==void 0?n.specularFactor:1,n.specularTexture!==void 0&&s.push(this.parser.assignTexture(t,"specularIntensityMap",n.specularTexture));const a=n.specularColorFactor||[1,1,1];return t.specularColor=new He().setRGB(a[0],a[1],a[2],Tn),n.specularColorTexture!==void 0&&s.push(this.parser.assignTexture(t,"specularColorMap",n.specularColorTexture,zt)),Promise.all(s)}}class qy{constructor(e){this.parser=e,this.name=rt.EXT_MATERIALS_BUMP}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return t.bumpScale=n.bumpFactor!==void 0?n.bumpFactor:1,n.bumpTexture!==void 0&&s.push(this.parser.assignTexture(t,"bumpMap",n.bumpTexture)),Promise.all(s)}}class Xy{constructor(e){this.parser=e,this.name=rt.KHR_MATERIALS_ANISOTROPY}getMaterialType(e){return It(this.parser,e,this.name)!==null?En:null}extendMaterialParams(e,t){const n=It(this.parser,e,this.name);if(n===null)return Promise.resolve();const s=[];return n.anisotropyStrength!==void 0&&(t.anisotropy=n.anisotropyStrength),n.anisotropyRotation!==void 0&&(t.anisotropyRotation=n.anisotropyRotation),n.anisotropyTexture!==void 0&&s.push(this.parser.assignTexture(t,"anisotropyMap",n.anisotropyTexture)),Promise.all(s)}}class jy{constructor(e){this.parser=e,this.name=rt.KHR_TEXTURE_BASISU}loadTexture(e){const t=this.parser,n=t.json,s=n.textures[e];if(!s.extensions||!s.extensions[this.name])return null;const a=s.extensions[this.name],r=t.options.ktx2Loader;if(!r){if(n.extensionsRequired&&n.extensionsRequired.indexOf(this.name)>=0)throw new Error("THREE.GLTFLoader: setKTX2Loader must be called before loading KTX2 textures");return null}return t.loadTextureImage(e,a.source,r)}}class Ky{constructor(e){this.parser=e,this.name=rt.EXT_TEXTURE_WEBP}loadTexture(e){const t=this.name,n=this.parser,s=n.json,a=s.textures[e];if(!a.extensions||!a.extensions[t])return null;const r=a.extensions[t],o=s.images[r.source];let l=n.textureLoader;if(o.uri){const c=n.options.manager.getHandler(o.uri);c!==null&&(l=c)}return n.loadTextureImage(e,r.source,l)}}class Yy{constructor(e){this.parser=e,this.name=rt.EXT_TEXTURE_AVIF}loadTexture(e){const t=this.name,n=this.parser,s=n.json,a=s.textures[e];if(!a.extensions||!a.extensions[t])return null;const r=a.extensions[t],o=s.images[r.source];let l=n.textureLoader;if(o.uri){const c=n.options.manager.getHandler(o.uri);c!==null&&(l=c)}return n.loadTextureImage(e,r.source,l)}}class Rf{constructor(e,t){this.name=t,this.parser=e}loadBufferView(e){const t=this.parser.json,n=t.bufferViews[e];if(n.extensions&&n.extensions[this.name]){const s=n.extensions[this.name],a=this.parser.getDependency("buffer",s.buffer),r=this.parser.options.meshoptDecoder;if(!r||!r.supported){if(t.extensionsRequired&&t.extensionsRequired.indexOf(this.name)>=0)throw new Error("THREE.GLTFLoader: setMeshoptDecoder must be called before loading compressed files");return null}return a.then(function(o){const l=s.byteOffset||0,c=s.byteLength||0,h=s.count,d=s.byteStride,u=new Uint8Array(o,l,c);return r.decodeGltfBufferAsync?r.decodeGltfBufferAsync(h,d,u,s.mode,s.filter).then(function(f){return f.buffer}):r.ready.then(function(){const f=new ArrayBuffer(h*d);return r.decodeGltfBuffer(new Uint8Array(f),h,d,u,s.mode,s.filter),f})})}else return null}}class Jy{constructor(e){this.name=rt.EXT_MESH_GPU_INSTANCING,this.parser=e}createNodeMesh(e){const t=this.parser.json,n=t.nodes[e];if(!n.extensions||!n.extensions[this.name]||n.mesh===void 0)return null;const s=t.meshes[n.mesh];for(const c of s.primitives)if(c.mode!==Bn.TRIANGLES&&c.mode!==Bn.TRIANGLE_STRIP&&c.mode!==Bn.TRIANGLE_FAN&&c.mode!==void 0)return null;const r=n.extensions[this.name].attributes,o=[],l={};for(const c in r)o.push(this.parser.getDependency("accessor",r[c]).then(h=>(l[c]=h,l[c])));return o.length<1?null:(o.push(this.parser.createNodeMesh(e)),Promise.all(o).then(c=>{const h=c.pop(),d=h.isGroup?h.children:[h],u=c[0].count,f=[];for(const g of d){const v=new je,m=new F,p=new Xn,_=new F(1,1,1),M=new kb(g.geometry,g.material,u);for(let E=0;E<u;E++)l.TRANSLATION&&m.fromBufferAttribute(l.TRANSLATION,E),l.ROTATION&&p.fromBufferAttribute(l.ROTATION,E),l.SCALE&&_.fromBufferAttribute(l.SCALE,E),M.setMatrixAt(E,v.compose(m,p,_));let x=null;for(const E in l)if(E==="_COLOR_0"){const T=l[E];M.instanceColor=new $o(T.array,T.itemSize,T.normalized)}else if(E!=="TRANSLATION"&&E!=="ROTATION"&&E!=="SCALE"){if(x===null){const b=M.geometry;x=new nn,x.name=b.name;for(const S in b.attributes)x.setAttribute(S,b.attributes[S]);for(const S in b.morphAttributes)x.morphAttributes[S]=b.morphAttributes[S];b.index!==null&&x.setIndex(b.index),x.morphTargetsRelative=b.morphTargetsRelative;for(const S of b.groups)x.addGroup(S.start,S.count,S.materialIndex);b.boundingBox!==null&&(x.boundingBox=b.boundingBox.clone()),b.boundingSphere!==null&&(x.boundingSphere=b.boundingSphere.clone()),x.drawRange.start=b.drawRange.start,x.drawRange.count=b.drawRange.count,x.userData=Object.assign({},b.userData),M.geometry=x}const T=l[E];x.setAttribute(E,new $o(T.array,T.itemSize,T.normalized))}At.prototype.copy.call(M,g),this.parser.assignFinalMaterial(M),f.push(M)}return h.isGroup?(h.clear(),h.add(...f),h):f[0]}))}}const Cm="glTF",qa=12,Cf={JSON:1313821514,BIN:5130562};class $y{constructor(e){this.name=rt.KHR_BINARY_GLTF,this.content=null,this.body=null;const t=new DataView(e,0,qa),n=new TextDecoder;if(this.header={magic:n.decode(new Uint8Array(e.slice(0,4))),version:t.getUint32(4,!0),length:t.getUint32(8,!0)},this.header.magic!==Cm)throw new Error("THREE.GLTFLoader: Unsupported glTF-Binary header.");if(this.header.version<2)throw new Error("THREE.GLTFLoader: Legacy binary file detected.");const s=this.header.length-qa,a=new DataView(e,qa);let r=0;for(;r<s;){const o=a.getUint32(r,!0);r+=4;const l=a.getUint32(r,!0);if(r+=4,l===Cf.JSON){const c=new Uint8Array(e,qa+r,o);this.content=n.decode(c)}else if(l===Cf.BIN){const c=qa+r;this.body=e.slice(c,c+o)}r+=o}if(this.content===null)throw new Error("THREE.GLTFLoader: JSON content not found.")}}class Zy{constructor(e,t){if(!t)throw new Error("THREE.GLTFLoader: No DRACOLoader instance provided.");this.name=rt.KHR_DRACO_MESH_COMPRESSION,this.json=e,this.dracoLoader=t,this.dracoLoader.preload()}decodePrimitive(e,t){const n=this.json,s=this.dracoLoader,a=e.extensions[this.name].bufferView,r=e.extensions[this.name].attributes,o={},l={},c={};for(const h in r){const d=Th[h]||h.toLowerCase();o[d]=r[h]}for(const h in e.attributes){const d=Th[h]||h.toLowerCase();if(r[h]!==void 0){const u=n.accessors[e.attributes[h]],f=pa[u.componentType];c[d]=f.name,l[d]=u.normalized===!0}}return t.getDependency("bufferView",a).then(function(h){return new Promise(function(d,u){s.decodeDracoFile(h,function(f){for(const g in f.attributes){const v=f.attributes[g],m=l[g];m!==void 0&&(v.normalized=m)}d(f)},o,c,Tn,u)})})}}class Qy{constructor(){this.name=rt.KHR_TEXTURE_TRANSFORM}extendTexture(e,t){if((t.texCoord===void 0||t.texCoord===e.channel)&&t.offset===void 0&&t.rotation===void 0&&t.scale===void 0)return e;if(e=e.clone(),t.texCoord!==void 0&&(e.channel=t.texCoord),t.offset!==void 0&&e.offset.fromArray(t.offset),t.rotation!==void 0&&(e.rotation=t.rotation),t.scale!==void 0&&e.repeat.fromArray(t.scale),t.rotation!==void 0){const n=Math.cos(e.rotation),s=Math.sin(e.rotation);e.matrix.set(e.repeat.x*n,e.repeat.y*s,e.offset.x,-e.repeat.x*s,e.repeat.y*n,e.offset.y,0,0,1),e.matrixAutoUpdate=!1}return e.needsUpdate=!0,e}}class e2{constructor(){this.name=rt.KHR_MESH_QUANTIZATION}}class Pm extends Ea{constructor(e,t,n,s){super(e,t,n,s)}copySampleValue_(e){const t=this.resultBuffer,n=this.sampleValues,s=this.valueSize,a=e*s*3+s;for(let r=0;r!==s;r++)t[r]=n[a+r];return t}interpolate_(e,t,n,s){const a=this.resultBuffer,r=this.sampleValues,o=this.valueSize,l=o*2,c=o*3,h=s-t,d=(n-t)/h,u=d*d,f=u*d,g=e*c,v=g-c,m=-2*f+3*u,p=f-u,_=1-m,M=p-u+d;for(let x=0;x!==o;x++){const E=r[v+x+o],T=r[v+x+l]*h,b=r[g+x+o],S=r[g+x]*h;a[x]=_*E+M*T+m*b+p*S}return a}}const t2=new Xn;class n2 extends Pm{interpolate_(e,t,n,s){const a=super.interpolate_(e,t,n,s);return t2.fromArray(a).normalize().toArray(a),a}}const Bn={POINTS:0,LINES:1,LINE_LOOP:2,LINE_STRIP:3,TRIANGLES:4,TRIANGLE_STRIP:5,TRIANGLE_FAN:6},pa={5120:Int8Array,5121:Uint8Array,5122:Int16Array,5123:Uint16Array,5125:Uint32Array,5126:Float32Array},Pf={9728:Ut,9729:Nt,9984:Fp,9985:Lo,9986:Za,9987:Qn},Df={33071:Vn,33648:_r,10497:Si},ac={SCALAR:1,VEC2:2,VEC3:3,VEC4:4,MAT2:4,MAT3:9,MAT4:16},Th={POSITION:"position",NORMAL:"normal",TANGENT:"tangent",TEXCOORD_0:"uv",TEXCOORD_1:"uv1",TEXCOORD_2:"uv2",TEXCOORD_3:"uv3",COLOR_0:"color",WEIGHTS_0:"skinWeight",JOINTS_0:"skinIndex"},es={scale:"scale",translation:"position",rotation:"quaternion",weights:"morphTargetInfluences"},i2={CUBICSPLINE:void 0,LINEAR:Sr,STEP:xr},rc={OPAQUE:"OPAQUE",MASK:"MASK",BLEND:"BLEND"};function s2(i){return i.DefaultMaterial===void 0&&(i.DefaultMaterial=new kn({color:16777215,emissive:0,metalness:1,roughness:1,transparent:!1,depthTest:!0,side:as})),i.DefaultMaterial}function bs(i,e,t){for(const n in t.extensions)i[n]===void 0&&(e.userData.gltfExtensions=e.userData.gltfExtensions||{},e.userData.gltfExtensions[n]=t.extensions[n])}function oi(i,e){e.extras!==void 0&&(typeof e.extras=="object"?Object.assign(i.userData,e.extras):console.warn("THREE.GLTFLoader: Ignoring primitive type .extras, "+e.extras))}function a2(i,e,t){let n=!1,s=!1,a=!1;for(let c=0,h=e.length;c<h;c++){const d=e[c];if(d.POSITION!==void 0&&(n=!0),d.NORMAL!==void 0&&(s=!0),d.COLOR_0!==void 0&&(a=!0),n&&s&&a)break}if(!n&&!s&&!a)return Promise.resolve(i);const r=[],o=[],l=[];for(let c=0,h=e.length;c<h;c++){const d=e[c];if(n){const u=d.POSITION!==void 0?t.getDependency("accessor",d.POSITION):i.attributes.position;r.push(u)}if(s){const u=d.NORMAL!==void 0?t.getDependency("accessor",d.NORMAL):i.attributes.normal;o.push(u)}if(a){const u=d.COLOR_0!==void 0?t.getDependency("accessor",d.COLOR_0):i.attributes.color;l.push(u)}}return Promise.all([Promise.all(r),Promise.all(o),Promise.all(l)]).then(function(c){const h=c[0],d=c[1],u=c[2];return n&&(i.morphAttributes.position=h),s&&(i.morphAttributes.normal=d),a&&(i.morphAttributes.color=u),i.morphTargetsRelative=!0,i})}function r2(i,e){if(i.updateMorphTargets(),e.weights!==void 0)for(let t=0,n=e.weights.length;t<n;t++)i.morphTargetInfluences[t]=e.weights[t];if(e.extras&&Array.isArray(e.extras.targetNames)){const t=e.extras.targetNames;if(i.morphTargetInfluences.length===t.length){i.morphTargetDictionary={};for(let n=0,s=t.length;n<s;n++)i.morphTargetDictionary[t[n]]=n}else console.warn("THREE.GLTFLoader: Invalid extras.targetNames length. Ignoring names.")}}function o2(i){let e;const t=i.extensions&&i.extensions[rt.KHR_DRACO_MESH_COMPRESSION];if(t?e="draco:"+t.bufferView+":"+t.indices+":"+oc(t.attributes):e=i.indices+":"+oc(i.attributes)+":"+i.mode,i.targets!==void 0)for(let n=0,s=i.targets.length;n<s;n++)e+=":"+oc(i.targets[n]);return e}function oc(i){let e="";const t=Object.keys(i).sort();for(let n=0,s=t.length;n<s;n++)e+=t[n]+":"+i[t[n]]+";";return e}function Eh(i){switch(i){case Int8Array:return 1/127;case Uint8Array:return 1/255;case Int16Array:return 1/32767;case Uint16Array:return 1/65535;default:throw new Error("THREE.GLTFLoader: Unsupported normalized accessor component type.")}}function l2(i){return i.search(/\.jpe?g($|\?)/i)>0||i.search(/^data\:image\/jpeg/)===0?"image/jpeg":i.search(/\.webp($|\?)/i)>0||i.search(/^data\:image\/webp/)===0?"image/webp":i.search(/\.ktx2($|\?)/i)>0||i.search(/^data\:image\/ktx2/)===0?"image/ktx2":"image/png"}const c2=new je;class h2{constructor(e={},t={}){this.json=e,this.extensions={},this.plugins={},this.options=t,this.cache=new Ly,this.associations=new Map,this.primitiveCache={},this.nodeCache={},this.meshCache={refs:{},uses:{}},this.cameraCache={refs:{},uses:{}},this.lightCache={refs:{},uses:{}},this.sourceCache={},this.textureCache={},this.nodeNamesUsed={};let n=!1,s=-1,a=!1,r=-1;if(typeof navigator<"u"&&typeof navigator.userAgent<"u"){const o=navigator.userAgent;n=/^((?!chrome|android).)*safari/i.test(o)===!0;const l=o.match(/Version\/(\d+)/);s=n&&l?parseInt(l[1],10):-1,a=o.indexOf("Firefox")>-1,r=a?o.match(/Firefox\/([0-9]+)\./)[1]:-1}typeof createImageBitmap>"u"||n&&s<17||a&&r<98?(this.textureLoader=new u_(this.options.manager),this.textureLoader.setPriority(this.options.priority),this.textureLoader.setCache(this.options.cache)):(this.textureLoader=new g_(this.options.manager),this.textureLoader.setPriority(this.options.priority),this.textureLoader.setCache(this.options.cache)),this.textureLoader.setCrossOrigin(this.options.crossOrigin),this.textureLoader.setWithCredentials(this.options.withCredentials),this.textureLoader.setRequestHeader(this.options.requestHeader),this.fileLoader=new fd(this.options.manager),this.fileLoader.setPriority(this.options.priority),this.fileLoader.setCache(this.options.cache),this.fileLoader.setResponseType("arraybuffer"),(this.options.withCredentials||this.options.crossOrigin==="use-credentials")&&this.fileLoader.setWithCredentials(!0)}setExtensions(e){this.extensions=e}setPlugins(e){this.plugins=e}parse(e,t){const n=this,s=this.json,a=this.extensions;this.cache.removeAll(),this.nodeCache={},this._invokeAll(function(r){return r._markDefs&&r._markDefs()}),Promise.all(this._invokeAll(function(r){return r.beforeRoot&&r.beforeRoot()})).then(function(){return Promise.all([n.getDependencies("scene"),n.getDependencies("animation"),n.getDependencies("camera")])}).then(function(r){const o={scene:r[0][s.scene||0],scenes:r[0],animations:r[1],cameras:r[2],asset:s.asset,parser:n,userData:{}};return bs(a,o,s),oi(o,s),Promise.all(n._invokeAll(function(l){return l.afterRoot&&l.afterRoot(o)})).then(function(){for(const l of o.scenes)l.updateMatrixWorld();e(o)})}).catch(t)}_markDefs(){const e=this.json.nodes||[],t=this.json.skins||[],n=this.json.meshes||[];for(let s=0,a=t.length;s<a;s++){const r=t[s].joints;for(let o=0,l=r.length;o<l;o++)e[r[o]].isBone=!0}for(let s=0,a=e.length;s<a;s++){const r=e[s];r.mesh!==void 0&&(this._addNodeRef(this.meshCache,r.mesh),r.skin!==void 0&&(n[r.mesh].isSkinnedMesh=!0)),r.camera!==void 0&&this._addNodeRef(this.cameraCache,r.camera)}}_addNodeRef(e,t){t!==void 0&&(e.refs[t]===void 0&&(e.refs[t]=e.uses[t]=0),e.refs[t]++)}_getNodeRef(e,t,n){if(e.refs[t]<=1)return n;const s=n.clone(),a=(r,o)=>{const l=this.associations.get(r);l!=null&&this.associations.set(o,l);for(const[c,h]of r.children.entries())a(h,o.children[c])};return a(n,s),s.name+="_instance_"+e.uses[t]++,s}_invokeOne(e){const t=Object.values(this.plugins);t.push(this);for(let n=0;n<t.length;n++){const s=e(t[n]);if(s)return s}return null}_invokeAll(e){const t=Object.values(this.plugins);t.unshift(this);const n=[];for(let s=0;s<t.length;s++){const a=e(t[s]);a&&n.push(a)}return n}getDependency(e,t){const n=e+":"+t;let s=this.cache.get(n);if(!s){switch(e){case"scene":s=this.loadScene(t);break;case"node":s=this._invokeOne(function(a){return a.loadNode&&a.loadNode(t)});break;case"mesh":s=this._invokeOne(function(a){return a.loadMesh&&a.loadMesh(t)});break;case"accessor":s=this.loadAccessor(t);break;case"bufferView":s=this._invokeOne(function(a){return a.loadBufferView&&a.loadBufferView(t)});break;case"buffer":s=this.loadBuffer(t);break;case"material":s=this._invokeOne(function(a){return a.loadMaterial&&a.loadMaterial(t)});break;case"texture":s=this._invokeOne(function(a){return a.loadTexture&&a.loadTexture(t)});break;case"skin":s=this.loadSkin(t);break;case"animation":s=this._invokeOne(function(a){return a.loadAnimation&&a.loadAnimation(t)});break;case"camera":s=this.loadCamera(t);break;default:if(s=this._invokeOne(function(a){return a!=this&&a.getDependency&&a.getDependency(e,t)}),!s)throw new Error("Unknown type: "+e);break}this.cache.add(n,s)}return s}getDependencies(e){let t=this.cache.get(e);if(!t){const n=this,s=this.json[e+(e==="mesh"?"es":"s")]||[];t=Promise.all(s.map(function(a,r){return n.getDependency(e,r)})),this.cache.add(e,t)}return t}loadBuffer(e){const t=this.json.buffers[e],n=this.fileLoader;if(t.type&&t.type!=="arraybuffer")throw new Error("THREE.GLTFLoader: "+t.type+" buffer type is not supported.");if(t.uri===void 0&&e===0)return Promise.resolve(this.extensions[rt.KHR_BINARY_GLTF].body);const s=this.options;return new Promise(function(a,r){n.load(hr.resolveURL(t.uri,s.path),a,void 0,function(){r(new Error('THREE.GLTFLoader: Failed to load buffer "'+t.uri+'".'))})})}loadBufferView(e){const t=this.json.bufferViews[e];return this.getDependency("buffer",t.buffer).then(function(n){const s=t.byteLength||0,a=t.byteOffset||0;return n.slice(a,a+s)})}loadAccessor(e){const t=this,n=this.json,s=this.json.accessors[e];if(s.bufferView===void 0&&s.sparse===void 0){const r=ac[s.type],o=pa[s.componentType],l=s.normalized===!0,c=new o(s.count*r);return Promise.resolve(new wn(c,r,l))}const a=[];return s.bufferView!==void 0?a.push(this.getDependency("bufferView",s.bufferView)):a.push(null),s.sparse!==void 0&&(a.push(this.getDependency("bufferView",s.sparse.indices.bufferView)),a.push(this.getDependency("bufferView",s.sparse.values.bufferView))),Promise.all(a).then(function(r){const o=r[0],l=ac[s.type],c=pa[s.componentType],h=c.BYTES_PER_ELEMENT,d=h*l,u=s.byteOffset||0,f=s.bufferView!==void 0?n.bufferViews[s.bufferView].byteStride:void 0,g=s.normalized===!0;let v,m;if(f&&f!==d){const p=Math.floor(u/f),_="InterleavedBuffer:"+s.bufferView+":"+s.componentType+":"+p+":"+s.count;let M=t.cache.get(_);M||(v=new c(o,p*f,s.count*f/h),M=new Qp(v,f/h),t.cache.add(_,M)),m=new Tr(M,l,u%f/h,g)}else o===null?v=new c(s.count*l):v=new c(o,u,s.count*l),m=new wn(v,l,g);if(s.sparse!==void 0){const p=ac.SCALAR,_=pa[s.sparse.indices.componentType],M=s.sparse.indices.byteOffset||0,x=s.sparse.values.byteOffset||0,E=new _(r[1],M,s.sparse.count*p),T=new c(r[2],x,s.sparse.count*l);o!==null&&(m=new wn(m.array.slice(),m.itemSize,m.normalized)),m.normalized=!1;for(let b=0,S=E.length;b<S;b++){const D=E[b];if(m.setX(D,T[b*l]),l>=2&&m.setY(D,T[b*l+1]),l>=3&&m.setZ(D,T[b*l+2]),l>=4&&m.setW(D,T[b*l+3]),l>=5)throw new Error("THREE.GLTFLoader: Unsupported itemSize in sparse BufferAttribute.")}m.normalized=g}return m})}loadTexture(e){const t=this.json,n=this.options,a=t.textures[e].source,r=t.images[a];let o=this.textureLoader;if(r.uri){const l=n.manager.getHandler(r.uri);l!==null&&(o=l)}return this.loadTextureImage(e,a,o)}loadTextureImage(e,t,n){const s=this,a=this.json,r=a.textures[e],o=a.images[t],l=(o.uri||o.bufferView)+":"+r.sampler;if(this.textureCache[l])return this.textureCache[l];const c=this.loadImageSource(t,n).then(function(h){h.flipY=!1,h.name=r.name||o.name||"",h.name===""&&typeof o.uri=="string"&&o.uri.startsWith("data:image/")===!1&&(h.name=o.uri);const u=(a.samplers||{})[r.sampler]||{};return h.magFilter=Pf[u.magFilter]||Nt,h.minFilter=Pf[u.minFilter]||Qn,h.wrapS=Df[u.wrapS]||Si,h.wrapT=Df[u.wrapT]||Si,h.generateMipmaps=!h.isCompressedTexture&&h.minFilter!==Ut&&h.minFilter!==Nt,s.associations.set(h,{textures:e}),h}).catch(function(){return null});return this.textureCache[l]=c,c}loadImageSource(e,t){const n=this,s=this.json,a=this.options;if(this.sourceCache[e]!==void 0)return this.sourceCache[e].then(u=>u.clone());const r=s.images[e],o=self.URL||self.webkitURL;let l=r.uri||"",c=!1,h;if(t.isKTX2Loader===!0&&r.bufferView!==void 0)h=n.getDependency("bufferView",r.bufferView).then(function(u){return new Promise(function(f,g){t.parse(u,f,g)})});else{if(r.bufferView!==void 0)l=n.getDependency("bufferView",r.bufferView).then(function(u){c=!0;const f=new Blob([u],{type:r.mimeType});return l=o.createObjectURL(f),l});else if(r.uri===void 0)throw new Error("THREE.GLTFLoader: Image "+e+" is missing URI and bufferView");h=Promise.resolve(l).then(function(u){return new Promise(function(f,g){let v=f;t.isImageBitmapLoader===!0&&(v=function(m){const p=new jt(m);p.needsUpdate=!0,f(p)}),t.load(hr.resolveURL(u,a.path),v,void 0,g)})})}const d=h.then(function(u){return c===!0&&o.revokeObjectURL(l),oi(u,r),u.userData.mimeType=r.mimeType||l2(r.uri),u}).catch(function(u){throw console.error("THREE.GLTFLoader: Couldn't load texture",l),u});return this.sourceCache[e]=d,d}assignTexture(e,t,n,s){const a=this;return this.getDependency("texture",n.index).then(function(r){if(!r)return null;if(n.texCoord!==void 0&&n.texCoord>0&&(r=r.clone(),r.channel=n.texCoord),a.extensions[rt.KHR_TEXTURE_TRANSFORM]){const o=n.extensions!==void 0?n.extensions[rt.KHR_TEXTURE_TRANSFORM]:void 0;if(o){const l=a.associations.get(r);r=a.extensions[rt.KHR_TEXTURE_TRANSFORM].extendTexture(r,o),a.associations.set(r,l)}}return s!==void 0&&(r.colorSpace=s),e[t]=r,r})}assignFinalMaterial(e){const t=e.geometry;let n=e.material;const s=t.attributes.tangent===void 0,a=t.attributes.color!==void 0,r=t.attributes.normal===void 0;if(e.isPoints){const o="PointsMaterial:"+n.uuid;let l=this.cache.get(o);l||(l=new sm,qn.prototype.copy.call(l,n),l.color.copy(n.color),l.map=n.map,l.sizeAttenuation=!1,this.cache.add(o,l)),n=l}else if(e.isLine){const o="LineBasicMaterial:"+n.uuid;let l=this.cache.get(o);l||(l=new im,qn.prototype.copy.call(l,n),l.color.copy(n.color),l.map=n.map,this.cache.add(o,l)),n=l}if(s||a||r){let o="ClonedMaterial:"+n.uuid+":";s&&(o+="derivative-tangents:"),a&&(o+="vertex-colors:"),r&&(o+="flat-shading:");let l=this.cache.get(o);l||(l=n.clone(),a&&(l.vertexColors=!0),r&&(l.flatShading=!0),s&&(l.normalScale&&(l.normalScale.y*=-1),l.clearcoatNormalScale&&(l.clearcoatNormalScale.y*=-1)),this.cache.add(o,l),this.associations.set(l,this.associations.get(n))),n=l}e.material=n}getMaterialType(){return kn}loadMaterial(e){const t=this,n=this.json,s=this.extensions,a=n.materials[e];let r;const o={},l=a.extensions||{},c=[];if(l[rt.KHR_MATERIALS_UNLIT]){const d=s[rt.KHR_MATERIALS_UNLIT];r=d.getMaterialType(),c.push(d.extendParams(o,a,t))}else{const d=a.pbrMetallicRoughness||{};if(o.color=new He(1,1,1),o.opacity=1,Array.isArray(d.baseColorFactor)){const u=d.baseColorFactor;o.color.setRGB(u[0],u[1],u[2],Tn),o.opacity=u[3]}d.baseColorTexture!==void 0&&c.push(t.assignTexture(o,"map",d.baseColorTexture,zt)),o.metalness=d.metallicFactor!==void 0?d.metallicFactor:1,o.roughness=d.roughnessFactor!==void 0?d.roughnessFactor:1,d.metallicRoughnessTexture!==void 0&&(c.push(t.assignTexture(o,"metalnessMap",d.metallicRoughnessTexture)),c.push(t.assignTexture(o,"roughnessMap",d.metallicRoughnessTexture))),r=this._invokeOne(function(u){return u.getMaterialType&&u.getMaterialType(e)}),c.push(Promise.all(this._invokeAll(function(u){return u.extendMaterialParams&&u.extendMaterialParams(e,o)})))}a.doubleSided===!0&&(o.side=In);const h=a.alphaMode||rc.OPAQUE;if(h===rc.BLEND?(o.transparent=!0,o.depthWrite=!1):(o.transparent=!1,h===rc.MASK&&(o.alphaTest=a.alphaCutoff!==void 0?a.alphaCutoff:.5)),a.normalTexture!==void 0&&r!==gi&&(c.push(t.assignTexture(o,"normalMap",a.normalTexture)),o.normalScale=new ye(1,1),a.normalTexture.scale!==void 0)){const d=a.normalTexture.scale;o.normalScale.set(d,d)}if(a.occlusionTexture!==void 0&&r!==gi&&(c.push(t.assignTexture(o,"aoMap",a.occlusionTexture)),a.occlusionTexture.strength!==void 0&&(o.aoMapIntensity=a.occlusionTexture.strength)),a.emissiveFactor!==void 0&&r!==gi){const d=a.emissiveFactor;o.emissive=new He().setRGB(d[0],d[1],d[2],Tn)}return a.emissiveTexture!==void 0&&r!==gi&&c.push(t.assignTexture(o,"emissiveMap",a.emissiveTexture,zt)),Promise.all(c).then(function(){const d=new r(o);return a.name&&(d.name=a.name),oi(d,a),t.associations.set(d,{materials:e}),a.extensions&&bs(s,d,a),d})}createUniqueName(e){const t=yt.sanitizeNodeName(e||"");return t in this.nodeNamesUsed?t+"_"+ ++this.nodeNamesUsed[t]:(this.nodeNamesUsed[t]=0,t)}loadGeometries(e){const t=this,n=this.extensions,s=this.primitiveCache;function a(o){return n[rt.KHR_DRACO_MESH_COMPRESSION].decodePrimitive(o,t).then(function(l){return Lf(l,o,t)})}const r=[];for(let o=0,l=e.length;o<l;o++){const c=e[o],h=o2(c),d=s[h];if(d)r.push(d.promise);else{let u;c.extensions&&c.extensions[rt.KHR_DRACO_MESH_COMPRESSION]?u=a(c):u=Lf(new nn,c,t),c.mode===Bn.TRIANGLE_STRIP?u=u.then(f=>Af(f,Hp)):c.mode===Bn.TRIANGLE_FAN&&(u=u.then(f=>Af(f,vh))),s[h]={primitive:c,promise:u},r.push(u)}}return Promise.all(r)}loadMesh(e){const t=this,n=this.json,s=this.extensions,a=n.meshes[e],r=a.primitives,o=[];for(let l=0,c=r.length;l<c;l++){const h=r[l].material===void 0?s2(this.cache):this.getDependency("material",r[l].material);o.push(h)}return o.push(t.loadGeometries(r)),Promise.all(o).then(async function(l){const c=l.slice(0,l.length-1),h=l[l.length-1],d=[];for(let f=0,g=h.length;f<g;f++){const v=h[f],m=r[f];let p;const _=c[f];if(m.mode===Bn.TRIANGLES||m.mode===Bn.TRIANGLE_STRIP||m.mode===Bn.TRIANGLE_FAN||m.mode===void 0){const M=a.isSkinnedMesh===!0,x=v.hasAttribute("skinIndex")&&v.hasAttribute("skinWeight");M&&x===!1&&console.warn("THREE.GLTFLoader: Missing skinIndex or skinWeight attributes. Skinning disabled."),p=M&&x?new Fb(v,_):new Tt(v,_),p.isSkinnedMesh===!0&&p.normalizeSkinWeights()}else if(m.mode===Bn.LINES)p=new zb(v,_);else if(m.mode===Bn.LINE_STRIP)p=new hd(v,_);else if(m.mode===Bn.LINE_LOOP)p=new Gb(v,_);else if(m.mode===Bn.POINTS)p=new am(v,_);else throw new Error("THREE.GLTFLoader: Primitive mode unsupported: "+m.mode);Object.keys(p.geometry.morphAttributes).length>0&&r2(p,a),p.name=t.createUniqueName(a.name||"mesh_"+e),oi(p,a),m.extensions&&bs(s,p,m),t.assignFinalMaterial(p),d.push(p)}for(let f=0,g=d.length;f<g;f++)t.associations.set(d[f],{meshes:e,primitives:f});if(d.length===1)return a.extensions&&bs(s,d[0],a),d[0];const u=new mi;a.extensions&&bs(s,u,a),t.associations.set(u,{meshes:e});for(let f=0,g=d.length;f<g;f++)u.add(d[f]);return u})}loadCamera(e){let t;const n=this.json.cameras[e],s=n[n.type];if(!s){console.warn("THREE.GLTFLoader: Missing camera parameters.");return}return n.type==="perspective"?t=new xn(wr.radToDeg(s.yfov),s.aspectRatio||1,s.znear||1,s.zfar||2e6):n.type==="orthographic"&&(t=new pl(-s.xmag,s.xmag,s.ymag,-s.ymag,s.znear,s.zfar)),n.name&&(t.name=this.createUniqueName(n.name)),oi(t,n),Promise.resolve(t)}loadSkin(e){const t=this.json.skins[e],n=[];for(let s=0,a=t.joints.length;s<a;s++)n.push(this._loadNodeShallow(t.joints[s]));return t.inverseBindMatrices!==void 0?n.push(this.getDependency("accessor",t.inverseBindMatrices)):n.push(null),Promise.all(n).then(function(s){const a=s.pop(),r=s,o=[],l=[];for(let c=0,h=r.length;c<h;c++){const d=r[c];if(d){o.push(d);const u=new je;a!==null&&u.fromArray(a.array,c*16),l.push(u)}else console.warn('THREE.GLTFLoader: Joint "%s" could not be found.',t.joints[c])}return new ld(o,l)})}loadAnimation(e){const t=this.json,n=this,s=t.animations[e],a=s.name?s.name:"animation_"+e,r=[],o=[],l=[],c=[],h=[];for(let d=0,u=s.channels.length;d<u;d++){const f=s.channels[d],g=s.samplers[f.sampler],v=f.target,m=v.node,p=s.parameters!==void 0?s.parameters[g.input]:g.input,_=s.parameters!==void 0?s.parameters[g.output]:g.output;v.node!==void 0&&(r.push(this.getDependency("node",m)),o.push(this.getDependency("accessor",p)),l.push(this.getDependency("accessor",_)),c.push(g),h.push(v))}return Promise.all([Promise.all(r),Promise.all(o),Promise.all(l),Promise.all(c),Promise.all(h)]).then(function(d){const u=d[0],f=d[1],g=d[2],v=d[3],m=d[4],p=[];for(let M=0,x=u.length;M<x;M++){const E=u[M],T=f[M],b=g[M],S=v[M],D=m[M];if(E===void 0)continue;E.updateMatrix&&E.updateMatrix();const R=n._createAnimationTracks(E,T,b,S,D);if(R)for(let C=0;C<R.length;C++)p.push(R[C])}const _=new s_(a,void 0,p);return oi(_,s),_})}createNodeMesh(e){const t=this.json,n=this,s=t.nodes[e];return s.mesh===void 0?null:n.getDependency("mesh",s.mesh).then(function(a){const r=n._getNodeRef(n.meshCache,s.mesh,a);return s.weights!==void 0&&r.traverse(function(o){if(o.isMesh)for(let l=0,c=s.weights.length;l<c;l++)o.morphTargetInfluences[l]=s.weights[l]}),r})}loadNode(e){const t=this.json,n=this,s=t.nodes[e],a=n._loadNodeShallow(e),r=[],o=s.children||[];for(let c=0,h=o.length;c<h;c++)r.push(n.getDependency("node",o[c]));const l=s.skin===void 0?Promise.resolve(null):n.getDependency("skin",s.skin);return Promise.all([a,Promise.all(r),l]).then(function(c){const h=c[0],d=c[1],u=c[2];u!==null&&h.traverse(function(f){f.isSkinnedMesh&&f.bind(u,c2)});for(let f=0,g=d.length;f<g;f++)h.add(d[f]);if(h.userData.pivot!==void 0&&d.length>0){const f=h.userData.pivot,g=d[0];h.pivot=new F().fromArray(f),h.position.x-=f[0],h.position.y-=f[1],h.position.z-=f[2],g.position.set(0,0,0),delete h.userData.pivot}return h})}_loadNodeShallow(e){const t=this.json,n=this.extensions,s=this;if(this.nodeCache[e]!==void 0)return this.nodeCache[e];const a=t.nodes[e],r=a.name?s.createUniqueName(a.name):"",o=[],l=s._invokeOne(function(c){return c.createNodeMesh&&c.createNodeMesh(e)});return l&&o.push(l),a.camera!==void 0&&o.push(s.getDependency("camera",a.camera).then(function(c){return s._getNodeRef(s.cameraCache,a.camera,c)})),s._invokeAll(function(c){return c.createNodeAttachment&&c.createNodeAttachment(e)}).forEach(function(c){o.push(c)}),this.nodeCache[e]=Promise.all(o).then(function(c){let h;if(a.isBone===!0?h=new nm:c.length>1?h=new mi:c.length===1?h=c[0]:h=new At,h!==c[0])for(let d=0,u=c.length;d<u;d++)h.add(c[d]);if(a.name&&(h.userData.name=a.name,h.name=r),oi(h,a),a.extensions&&bs(n,h,a),a.matrix!==void 0){const d=new je;d.fromArray(a.matrix),h.applyMatrix4(d)}else a.translation!==void 0&&h.position.fromArray(a.translation),a.rotation!==void 0&&h.quaternion.fromArray(a.rotation),a.scale!==void 0&&h.scale.fromArray(a.scale);if(!s.associations.has(h))s.associations.set(h,{});else if(a.mesh!==void 0&&s.meshCache.refs[a.mesh]>1){const d=s.associations.get(h);s.associations.set(h,{...d})}return s.associations.get(h).nodes=e,h}),this.nodeCache[e]}loadScene(e){const t=this.extensions,n=this.json.scenes[e],s=this,a=new mi;n.name&&(a.name=s.createUniqueName(n.name)),oi(a,n),n.extensions&&bs(t,a,n);const r=n.nodes||[],o=[];for(let l=0,c=r.length;l<c;l++)o.push(s.getDependency("node",r[l]));return Promise.all(o).then(function(l){for(let h=0,d=l.length;h<d;h++){const u=l[h];u.parent!==null?a.add(Dy(u)):a.add(u)}const c=h=>{const d=new Map;for(const[u,f]of s.associations)(u instanceof qn||u instanceof jt)&&d.set(u,f);return h.traverse(u=>{const f=s.associations.get(u);f!=null&&d.set(u,f)}),d};return s.associations=c(a),a})}_createAnimationTracks(e,t,n,s,a){const r=[],o=e.name?e.name:e.uuid,l=[];function c(f){f.morphTargetInfluences&&l.push(f.name?f.name:f.uuid)}es[a.path]===es.weights?(c(e),e.isGroup&&e.children.forEach(c)):l.push(o);let h;switch(es[a.path]){case es.weights:h=Rr;break;case es.rotation:h=Cr;break;case es.translation:case es.scale:h=el;break;default:switch(n.itemSize){case 1:h=Rr;break;case 2:case 3:default:h=el;break}break}const d=s.interpolation!==void 0?i2[s.interpolation]:Sr,u=this._getArrayFromAccessor(n);for(let f=0,g=l.length;f<g;f++){const v=new h(l[f]+"."+es[a.path],t.array,u,d);s.interpolation==="CUBICSPLINE"&&this._createCubicSplineTrackInterpolant(v),r.push(v)}return r}_getArrayFromAccessor(e){let t=e.array;if(e.normalized){const n=Eh(t.constructor),s=new Float32Array(t.length);for(let a=0,r=t.length;a<r;a++)s[a]=t[a]*n;t=s}return t}_createCubicSplineTrackInterpolant(e){e.createInterpolant=function(n){const s=this instanceof Cr?n2:Pm;return new s(this.times,this.values,this.getValueSize()/3,n)},e.createInterpolant.isInterpolantFactoryMethodGLTFCubicSpline=!0}}function d2(i,e,t){const n=e.attributes,s=new jn;if(n.POSITION!==void 0){const o=t.json.accessors[n.POSITION],l=o.min,c=o.max;if(l!==void 0&&c!==void 0){if(s.set(new F(l[0],l[1],l[2]),new F(c[0],c[1],c[2])),o.normalized){const h=Eh(pa[o.componentType]);s.min.multiplyScalar(h),s.max.multiplyScalar(h)}}else{console.warn("THREE.GLTFLoader: Missing min/max properties for accessor POSITION.");return}}else return;const a=e.targets;if(a!==void 0){const o=new F,l=new F;for(let c=0,h=a.length;c<h;c++){const d=a[c];if(d.POSITION!==void 0){const u=t.json.accessors[d.POSITION],f=u.min,g=u.max;if(f!==void 0&&g!==void 0){if(l.setX(Math.max(Math.abs(f[0]),Math.abs(g[0]))),l.setY(Math.max(Math.abs(f[1]),Math.abs(g[1]))),l.setZ(Math.max(Math.abs(f[2]),Math.abs(g[2]))),u.normalized){const v=Eh(pa[u.componentType]);l.multiplyScalar(v)}o.max(l)}else console.warn("THREE.GLTFLoader: Missing min/max properties for accessor POSITION.")}}s.expandByVector(o)}i.boundingBox=s;const r=new wi;s.getCenter(r.center),r.radius=s.min.distanceTo(s.max)/2,i.boundingSphere=r}function Lf(i,e,t){const n=e.attributes,s=[];function a(r,o){return t.getDependency("accessor",r).then(function(l){i.setAttribute(o,l)})}for(const r in n){const o=Th[r]||r.toLowerCase();o in i.attributes||s.push(a(n[r],o))}if(e.indices!==void 0&&!i.index){const r=t.getDependency("accessor",e.indices).then(function(o){i.setIndex(o)});s.push(r)}return ct.workingColorSpace!==Tn&&"COLOR_0"in n&&console.warn(`THREE.GLTFLoader: Converting vertex colors from "srgb-linear" to "${ct.workingColorSpace}" not supported.`),oi(i,e),d2(i,e,t),Promise.all(s).then(function(){return e.targets!==void 0?a2(i,e.targets,t):i})}class u2 extends d_{constructor(e){super(e),this.type=Xt}parse(e){const r=function(S,D){switch(S){case 1:throw new Error("THREE.HDRLoader: Read Error: "+(D||""));case 2:throw new Error("THREE.HDRLoader: Write Error: "+(D||""));case 3:throw new Error("THREE.HDRLoader: Bad File Format: "+(D||""));default:case 4:throw new Error("THREE.HDRLoader: Memory Error: "+(D||""))}},d=function(S,D,R){D=D||1024;let I=S.pos,O=-1,P=0,z="",G=String.fromCharCode.apply(null,new Uint16Array(S.subarray(I,I+128)));for(;0>(O=G.indexOf(`
`))&&P<D&&I<S.byteLength;)z+=G,P+=G.length,I+=128,G=String.fromCharCode.apply(null,new Uint16Array(S.subarray(I,I+128)));return-1<O?(S.pos+=P+O+1,z+G.slice(0,O)):!1},u=function(S){const D=/^#\?(\S+)/,R=/^\s*GAMMA\s*=\s*(\d+(\.\d+)?)\s*$/,C=/^\s*EXPOSURE\s*=\s*(\d+(\.\d+)?)\s*$/,I=/^\s*FORMAT=(\S+)\s*$/,O=/^\s*\-Y\s+(\d+)\s+\+X\s+(\d+)\s*$/,P={valid:0,string:"",comments:"",programtype:"RGBE",format:"",gamma:1,exposure:1,width:0,height:0};let z,G;for((S.pos>=S.byteLength||!(z=d(S)))&&r(1,"no header found"),(G=z.match(D))||r(3,"bad initial token"),P.valid|=1,P.programtype=G[1],P.string+=z+`
`;z=d(S),z!==!1;){if(P.string+=z+`
`,z.charAt(0)==="#"){P.comments+=z+`
`;continue}if((G=z.match(R))&&(P.gamma=parseFloat(G[1])),(G=z.match(C))&&(P.exposure=parseFloat(G[1])),(G=z.match(I))&&(P.valid|=2,P.format=G[1]),(G=z.match(O))&&(P.valid|=4,P.height=parseInt(G[1],10),P.width=parseInt(G[2],10)),P.valid&2&&P.valid&4)break}return P.valid&2||r(3,"missing format specifier"),P.valid&4||r(3,"missing image size specifier"),P},f=function(S,D,R){const C=D;if(C<8||C>32767||S[0]!==2||S[1]!==2||S[2]&128)return new Uint8Array(S);C!==(S[2]<<8|S[3])&&r(3,"wrong scanline width");const I=new Uint8Array(4*D*R);I.length||r(4,"unable to allocate buffer space");let O=0,P=0;const z=4*C,G=new Uint8Array(4),B=new Uint8Array(z);let ne=R;for(;ne>0&&P<S.byteLength;){P+4>S.byteLength&&r(1),G[0]=S[P++],G[1]=S[P++],G[2]=S[P++],G[3]=S[P++],(G[0]!=2||G[1]!=2||(G[2]<<8|G[3])!=C)&&r(3,"bad rgbe scanline format");let W=0,j;for(;W<z&&P<S.byteLength;){j=S[P++];const de=j>128;if(de&&(j-=128),(j===0||W+j>z)&&r(3,"bad scanline data"),de){const Ae=S[P++];for(let K=0;K<j;K++)B[W++]=Ae}else B.set(S.subarray(P,P+j),W),W+=j,P+=j}const ee=C;for(let de=0;de<ee;de++){let Ae=0;I[O]=B[de+Ae],Ae+=C,I[O+1]=B[de+Ae],Ae+=C,I[O+2]=B[de+Ae],Ae+=C,I[O+3]=B[de+Ae],O+=4}ne--}return I},g=function(S,D,R,C){const I=S[D+3],O=Math.pow(2,I-128)/255;R[C+0]=S[D+0]*O,R[C+1]=S[D+1]*O,R[C+2]=S[D+2]*O,R[C+3]=1},v=function(S,D,R,C){const I=S[D+3],O=Math.pow(2,I-128)/255;R[C+0]=qr.toHalfFloat(Math.min(S[D+0]*O,65504)),R[C+1]=qr.toHalfFloat(Math.min(S[D+1]*O,65504)),R[C+2]=qr.toHalfFloat(Math.min(S[D+2]*O,65504)),R[C+3]=qr.toHalfFloat(1)},m=new Uint8Array(e);m.pos=0;const p=u(m),_=p.width,M=p.height,x=f(m.subarray(m.pos),_,M);let E,T,b;switch(this.type){case Mn:b=x.length/4;const S=new Float32Array(b*4);for(let R=0;R<b;R++)g(x,R*4,S,R*4);E=S,T=Mn;break;case Xt:b=x.length/4;const D=new Uint16Array(b*4);for(let R=0;R<b;R++)v(x,R*4,D,R*4);E=D,T=Xt;break;default:throw new Error("THREE.HDRLoader: Unsupported type: "+this.type)}return{width:_,height:M,data:E,header:p.string,gamma:p.gamma,exposure:p.exposure,type:T,colorSpace:Tn,minFilter:Nt,magFilter:Nt,generateMipmaps:!1,flipY:!0}}setDataType(e){return this.type=e,this}}class f2{previous=0;slow=0;fast=0;sample(e,t,n){const s=e-this.previous;return this.previous=e,s<=0||s>500?(this.fast=this.slow=0,n):(this.slow=t>24||s>24?this.slow+s:0,this.fast=t<9&&s<24?this.fast+s:0,this.slow>=2e3?(this.slow=0,n==="high"?"medium":"low"):this.fast>=5e3?(this.fast=0,n==="low"?"medium":"high"):n)}}const ma={uniforms:{tDiffuse:{value:null},opacity:{value:1}},vertexShader:`

		varying vec2 vUv;

		void main() {

			vUv = uv;
			gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );

		}`,fragmentShader:`

		uniform float opacity;

		uniform sampler2D tDiffuse;

		varying vec2 vUv;

		void main() {

			vec4 texel = texture2D( tDiffuse, vUv );
			gl_FragColor = opacity * texel;


		}`},p2={uniforms:{tDiffuse:{value:null},luminosityThreshold:{value:1},smoothWidth:{value:1},defaultColor:{value:new He(0)},defaultOpacity:{value:0}},vertexShader:`

		varying vec2 vUv;

		void main() {

			vUv = uv;

			gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );

		}`,fragmentShader:`

		uniform sampler2D tDiffuse;
		uniform vec3 defaultColor;
		uniform float defaultOpacity;
		uniform float luminosityThreshold;
		uniform float smoothWidth;

		varying vec2 vUv;

		void main() {

			vec4 texel = texture2D( tDiffuse, vUv );

			float v = luminance( texel.xyz );

			vec4 outputColor = vec4( defaultColor.rgb, defaultOpacity );

			float alpha = smoothstep( luminosityThreshold, luminosityThreshold + smoothWidth, v );

			gl_FragColor = mix( outputColor, texel, alpha );

		}`};class ya extends vd{constructor(e,t=1,n,s){super(),this.strength=t,this.radius=n,this.threshold=s,this.resolution=e!==void 0?new ye(e.x,e.y):new ye(256,256),this.clearColor=new He(0,0,0),this.needsSwap=!1,this.renderTargetsHorizontal=[],this.renderTargetsVertical=[],this.nMips=5;let a=Math.round(this.resolution.x/2),r=Math.round(this.resolution.y/2);this.renderTargetBright=new gn(a,r,{type:Xt,depthBuffer:!1}),this.renderTargetBright.texture.name="UnrealBloomPass.bright",this.renderTargetBright.texture.generateMipmaps=!1;for(let h=0;h<this.nMips;h++){const d=new gn(a,r,{type:Xt,depthBuffer:!1});d.texture.name="UnrealBloomPass.h"+h,d.texture.generateMipmaps=!1,this.renderTargetsHorizontal.push(d);const u=new gn(a,r,{type:Xt,depthBuffer:!1});u.texture.name="UnrealBloomPass.v"+h,u.texture.generateMipmaps=!1,this.renderTargetsVertical.push(u),a=Math.round(a/2),r=Math.round(r/2)}const o=p2;this.highPassUniforms=zi.clone(o.uniforms),this.highPassUniforms.luminosityThreshold.value=s,this.highPassUniforms.smoothWidth.value=.01,this.materialHighPassFilter=new Ft({uniforms:this.highPassUniforms,vertexShader:o.vertexShader,fragmentShader:o.fragmentShader}),this.separableBlurMaterials=[];const l=[6,10,14,18,22];a=Math.round(this.resolution.x/2),r=Math.round(this.resolution.y/2);for(let h=0;h<this.nMips;h++)this.separableBlurMaterials.push(this._getSeparableBlurMaterial(l[h])),this.separableBlurMaterials[h].uniforms.invSize.value=new ye(1/a,1/r),a=Math.round(a/2),r=Math.round(r/2);this.compositeMaterial=this._getCompositeMaterial(this.nMips),this.compositeMaterial.uniforms.blurTexture1.value=this.renderTargetsVertical[0].texture,this.compositeMaterial.uniforms.blurTexture2.value=this.renderTargetsVertical[1].texture,this.compositeMaterial.uniforms.blurTexture3.value=this.renderTargetsVertical[2].texture,this.compositeMaterial.uniforms.blurTexture4.value=this.renderTargetsVertical[3].texture,this.compositeMaterial.uniforms.blurTexture5.value=this.renderTargetsVertical[4].texture,this.compositeMaterial.uniforms.bloomStrength.value=t,this.compositeMaterial.uniforms.bloomRadius.value=.1;const c=[1,.8,.6,.4,.2];this.compositeMaterial.uniforms.bloomFactors.value=c,this.bloomTintColors=[new F(1,1,1),new F(1,1,1),new F(1,1,1),new F(1,1,1),new F(1,1,1)],this.compositeMaterial.uniforms.bloomTintColors.value=this.bloomTintColors,this.copyUniforms=zi.clone(ma.uniforms),this.blendMaterial=new Ft({uniforms:this.copyUniforms,vertexShader:ma.vertexShader,fragmentShader:ma.fragmentShader,premultipliedAlpha:!0,blending:mr,depthTest:!1,depthWrite:!1,transparent:!0}),this._oldClearColor=new He,this._oldClearAlpha=1,this._basic=new gi,this._fsQuad=new xd(null)}dispose(){for(let e=0;e<this.renderTargetsHorizontal.length;e++)this.renderTargetsHorizontal[e].dispose();for(let e=0;e<this.renderTargetsVertical.length;e++)this.renderTargetsVertical[e].dispose();this.renderTargetBright.dispose();for(let e=0;e<this.separableBlurMaterials.length;e++)this.separableBlurMaterials[e].dispose();this.compositeMaterial.dispose(),this.blendMaterial.dispose(),this._basic.dispose(),this._fsQuad.dispose()}setSize(e,t){let n=Math.round(e/2),s=Math.round(t/2);this.renderTargetBright.setSize(n,s);for(let a=0;a<this.nMips;a++)this.renderTargetsHorizontal[a].setSize(n,s),this.renderTargetsVertical[a].setSize(n,s),this.separableBlurMaterials[a].uniforms.invSize.value=new ye(1/n,1/s),n=Math.round(n/2),s=Math.round(s/2)}render(e,t,n,s,a){e.getClearColor(this._oldClearColor),this._oldClearAlpha=e.getClearAlpha();const r=e.autoClear;e.autoClear=!1,e.setClearColor(this.clearColor,0),a&&e.state.buffers.stencil.setTest(!1),this.renderToScreen&&(this._fsQuad.material=this._basic,this._basic.map=n.texture,e.setRenderTarget(null),e.clear(),this._fsQuad.render(e)),this.highPassUniforms.tDiffuse.value=n.texture,this.highPassUniforms.luminosityThreshold.value=this.threshold,this._fsQuad.material=this.materialHighPassFilter,e.setRenderTarget(this.renderTargetBright),e.clear(),this._fsQuad.render(e);let o=this.renderTargetBright;for(let l=0;l<this.nMips;l++)this._fsQuad.material=this.separableBlurMaterials[l],this.separableBlurMaterials[l].uniforms.colorTexture.value=o.texture,this.separableBlurMaterials[l].uniforms.direction.value=ya.BlurDirectionX,e.setRenderTarget(this.renderTargetsHorizontal[l]),e.clear(),this._fsQuad.render(e),this.separableBlurMaterials[l].uniforms.colorTexture.value=this.renderTargetsHorizontal[l].texture,this.separableBlurMaterials[l].uniforms.direction.value=ya.BlurDirectionY,e.setRenderTarget(this.renderTargetsVertical[l]),e.clear(),this._fsQuad.render(e),o=this.renderTargetsVertical[l];this._fsQuad.material=this.compositeMaterial,this.compositeMaterial.uniforms.bloomStrength.value=this.strength,this.compositeMaterial.uniforms.bloomRadius.value=this.radius,this.compositeMaterial.uniforms.bloomTintColors.value=this.bloomTintColors,e.setRenderTarget(this.renderTargetsHorizontal[0]),e.clear(),this._fsQuad.render(e),this._fsQuad.material=this.blendMaterial,this.copyUniforms.tDiffuse.value=this.renderTargetsHorizontal[0].texture,a&&e.state.buffers.stencil.setTest(!0),this.renderToScreen?(e.setRenderTarget(null),this._fsQuad.render(e)):(e.setRenderTarget(n),this._fsQuad.render(e)),e.setClearColor(this._oldClearColor,this._oldClearAlpha),e.autoClear=r}_getSeparableBlurMaterial(e){const t=[],n=e/3;for(let r=0;r<e;r++)t.push(.39894*Math.exp(-.5*r*r/(n*n))/n);const s=[],a=[];for(let r=1;r<e;r+=2){const o=t[r],l=r+1<e?t[r+1]:0,c=o+l;s.push((r*o+(r+1)*l)/c),a.push(c)}return new Ft({defines:{KERNEL_PAIRS:s.length},uniforms:{colorTexture:{value:null},invSize:{value:new ye(.5,.5)},direction:{value:new ye(.5,.5)},centerWeight:{value:t[0]},gaussianOffsets:{value:s},gaussianWeights:{value:a}},vertexShader:`

				varying vec2 vUv;

				void main() {

					vUv = uv;
					gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );

				}`,fragmentShader:`

				#include <common>

				varying vec2 vUv;

				uniform sampler2D colorTexture;
				uniform vec2 invSize;
				uniform vec2 direction;
				uniform float centerWeight;
				uniform float gaussianOffsets[KERNEL_PAIRS];
				uniform float gaussianWeights[KERNEL_PAIRS];

				void main() {

					vec3 diffuseSum = texture2D( colorTexture, vUv ).rgb * centerWeight;

					for ( int i = 0; i < KERNEL_PAIRS; i ++ ) {

						vec2 uvOffset = direction * invSize * gaussianOffsets[ i ];
						vec3 sample1 = texture2D( colorTexture, vUv + uvOffset ).rgb;
						vec3 sample2 = texture2D( colorTexture, vUv - uvOffset ).rgb;
						diffuseSum += ( sample1 + sample2 ) * gaussianWeights[ i ];

					}

					gl_FragColor = vec4( diffuseSum, 1.0 );

				}`})}_getCompositeMaterial(e){return new Ft({defines:{NUM_MIPS:e},uniforms:{blurTexture1:{value:null},blurTexture2:{value:null},blurTexture3:{value:null},blurTexture4:{value:null},blurTexture5:{value:null},bloomStrength:{value:1},bloomFactors:{value:null},bloomTintColors:{value:null},bloomRadius:{value:0}},vertexShader:`

				varying vec2 vUv;

				void main() {

					vUv = uv;
					gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );

				}`,fragmentShader:`

				varying vec2 vUv;

				uniform sampler2D blurTexture1;
				uniform sampler2D blurTexture2;
				uniform sampler2D blurTexture3;
				uniform sampler2D blurTexture4;
				uniform sampler2D blurTexture5;
				uniform float bloomStrength;
				uniform float bloomRadius;
				uniform float bloomFactors[NUM_MIPS];
				uniform vec3 bloomTintColors[NUM_MIPS];

				float lerpBloomFactor( const in float factor ) {

					float mirrorFactor = 1.2 - factor;
					return mix( factor, mirrorFactor, bloomRadius );

				}

				void main() {

					// 3.0 for backwards compatibility with previous alpha-based intensity
					vec3 bloom = 3.0 * bloomStrength * (
						lerpBloomFactor( bloomFactors[ 0 ] ) * bloomTintColors[ 0 ] * texture2D( blurTexture1, vUv ).rgb +
						lerpBloomFactor( bloomFactors[ 1 ] ) * bloomTintColors[ 1 ] * texture2D( blurTexture2, vUv ).rgb +
						lerpBloomFactor( bloomFactors[ 2 ] ) * bloomTintColors[ 2 ] * texture2D( blurTexture3, vUv ).rgb +
						lerpBloomFactor( bloomFactors[ 3 ] ) * bloomTintColors[ 3 ] * texture2D( blurTexture4, vUv ).rgb +
						lerpBloomFactor( bloomFactors[ 4 ] ) * bloomTintColors[ 4 ] * texture2D( blurTexture5, vUv ).rgb
					);

					float bloomAlpha = max( bloom.r, max( bloom.g, bloom.b ) );
					gl_FragColor = vec4( bloom, bloomAlpha );

				}`})}}ya.BlurDirectionX=new ye(1,0);ya.BlurDirectionY=new ye(0,1);const bo={defines:{PERSPECTIVE_CAMERA:1,SAMPLES:16,NORMAL_VECTOR_TYPE:1,SCREEN_SPACE_RADIUS:0,SCREEN_SPACE_RADIUS_SCALE:100,SCENE_CLIP_BOX:0},uniforms:{tNormal:{value:null},tDepth:{value:null},tNoise:{value:null},resolution:{value:new ye},cameraNear:{value:null},cameraFar:{value:null},cameraProjectionMatrix:{value:new je},cameraProjectionMatrixInverse:{value:new je},cameraWorldMatrix:{value:new je},radius:{value:.25},distanceExponent:{value:1},thickness:{value:1},distanceFallOff:{value:1},scale:{value:1},sceneBoxMin:{value:new F(-1,-1,-1)},sceneBoxMax:{value:new F(1,1,1)}},vertexShader:`

		varying vec2 vUv;

		void main() {
			vUv = uv;
			gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
		}`,fragmentShader:`
		varying vec2 vUv;
		uniform highp sampler2D tNormal;
		uniform highp sampler2D tDepth;
		uniform sampler2D tNoise;
		uniform vec2 resolution;
		uniform float cameraNear;
		uniform float cameraFar;
		uniform mat4 cameraProjectionMatrix;
		uniform mat4 cameraProjectionMatrixInverse;
		uniform mat4 cameraWorldMatrix;
		uniform float radius;
		uniform float distanceExponent;
		uniform float thickness;
		uniform float distanceFallOff;
		uniform float scale;
		#if SCENE_CLIP_BOX == 1
			uniform vec3 sceneBoxMin;
			uniform vec3 sceneBoxMax;
		#endif

		#include <common>
		#include <packing>

		#ifndef FRAGMENT_OUTPUT
		#define FRAGMENT_OUTPUT vec4(vec3(ao), 1.)
		#endif

		vec3 getViewPosition( const in vec2 screenPosition, const in float depth ) {
			#ifdef USE_REVERSED_DEPTH_BUFFER
				vec4 clipSpacePosition = vec4( vec2( screenPosition ) * 2.0 - 1.0, depth, 1.0 );
			#else
				vec4 clipSpacePosition = vec4( vec3( screenPosition, depth ) * 2.0 - 1.0, 1.0 );
			#endif
			vec4 viewSpacePosition = cameraProjectionMatrixInverse * clipSpacePosition;
			return viewSpacePosition.xyz / viewSpacePosition.w;
		}

		float getDepth(const vec2 uv) {
			return textureLod(tDepth, uv.xy, 0.0).r;
		}

		float fetchDepth(const ivec2 uv) {
			return texelFetch(tDepth, uv.xy, 0).r;
		}

		float getViewZ(const in float depth) {
			#if PERSPECTIVE_CAMERA == 1
				return perspectiveDepthToViewZ(depth, cameraNear, cameraFar);
			#else
				return orthographicDepthToViewZ(depth, cameraNear, cameraFar);
			#endif
		}

		vec3 computeNormalFromDepth(const vec2 uv) {
			vec2 size = vec2(textureSize(tDepth, 0));
			ivec2 p = ivec2(uv * size);
			float c0 = fetchDepth(p);
			float l2 = fetchDepth(p - ivec2(2, 0));
			float l1 = fetchDepth(p - ivec2(1, 0));
			float r1 = fetchDepth(p + ivec2(1, 0));
			float r2 = fetchDepth(p + ivec2(2, 0));
			float b2 = fetchDepth(p - ivec2(0, 2));
			float b1 = fetchDepth(p - ivec2(0, 1));
			float t1 = fetchDepth(p + ivec2(0, 1));
			float t2 = fetchDepth(p + ivec2(0, 2));
			float dl = abs((2.0 * l1 - l2) - c0);
			float dr = abs((2.0 * r1 - r2) - c0);
			float db = abs((2.0 * b1 - b2) - c0);
			float dt = abs((2.0 * t1 - t2) - c0);
			vec3 ce = getViewPosition(uv, c0).xyz;
			vec3 dpdx = (dl < dr) ? ce - getViewPosition((uv - vec2(1.0 / size.x, 0.0)), l1).xyz : -ce + getViewPosition((uv + vec2(1.0 / size.x, 0.0)), r1).xyz;
			vec3 dpdy = (db < dt) ? ce - getViewPosition((uv - vec2(0.0, 1.0 / size.y)), b1).xyz : -ce + getViewPosition((uv + vec2(0.0, 1.0 / size.y)), t1).xyz;
			return normalize(cross(dpdx, dpdy));
		}

		vec3 getViewNormal(const vec2 uv) {
			#if NORMAL_VECTOR_TYPE == 2
				return normalize(textureLod(tNormal, uv, 0.).rgb);
			#elif NORMAL_VECTOR_TYPE == 1
				return unpackRGBToNormal(textureLod(tNormal, uv, 0.).rgb);
			#else
				return computeNormalFromDepth(uv);
			#endif
		}

		vec3 getSceneUvAndDepth(vec3 sampleViewPos) {
			vec4 sampleClipPos = cameraProjectionMatrix * vec4(sampleViewPos, 1.);
			vec2 sampleUv = sampleClipPos.xy / sampleClipPos.w * 0.5 + 0.5;
			float sampleSceneDepth = getDepth(sampleUv);
			return vec3(sampleUv, sampleSceneDepth);
		}

		void main() {
			float depth = getDepth(vUv.xy);

			#ifdef USE_REVERSED_DEPTH_BUFFER
				if (depth <= 0.0) {
					discard;
					return;
				}
			#else
				if (depth >= 1.0) {
					discard;
					return;
				}
			#endif
			
			vec3 viewPos = getViewPosition(vUv, depth);
			vec3 viewNormal = getViewNormal(vUv);

			float radiusToUse = radius;
			float distanceFalloffToUse = thickness;
			#if SCREEN_SPACE_RADIUS == 1
				float radiusScale = getViewPosition(vec2(0.5 + float(SCREEN_SPACE_RADIUS_SCALE) / resolution.x, 0.0), depth).x;
				radiusToUse *= radiusScale;
				distanceFalloffToUse *= radiusScale;
			#endif

			#if SCENE_CLIP_BOX == 1
				vec3 worldPos = (cameraWorldMatrix * vec4(viewPos, 1.0)).xyz;
				float boxDistance = length(max(vec3(0.0), max(sceneBoxMin - worldPos, worldPos - sceneBoxMax)));
				if (boxDistance > radiusToUse) {
					discard;
					return;
				}
			#endif

			vec2 noiseResolution = vec2(textureSize(tNoise, 0));
			vec2 noiseUv = vUv * resolution / noiseResolution;
			vec4 noiseTexel = textureLod(tNoise, noiseUv, 0.0);
			vec3 randomVec = noiseTexel.xyz * 2.0 - 1.0;
			vec3 tangent = normalize(vec3(randomVec.xy, 0.));
			vec3 bitangent = vec3(-tangent.y, tangent.x, 0.);
			mat3 kernelMatrix = mat3(tangent, bitangent, vec3(0., 0., 1.));

			const int DIRECTIONS = SAMPLES < 30 ? 3 : 5;
			const int STEPS = (SAMPLES + DIRECTIONS - 1) / DIRECTIONS;
			float ao = 0.0;
			for (int i = 0; i < DIRECTIONS; ++i) {

				float angle = float(i) / float(DIRECTIONS) * PI;
				vec4 sampleDir = vec4(cos(angle), sin(angle), 0., 0.5 + 0.5 * noiseTexel.w);
				sampleDir.xyz = normalize(kernelMatrix * sampleDir.xyz);

				#if PERSPECTIVE_CAMERA == 1
					vec3 viewDir = normalize(-viewPos.xyz);
				#else
					vec3 viewDir = vec3(0., 0., 1.);
				#endif
				vec3 sliceBitangent = normalize(cross(sampleDir.xyz, viewDir));
				vec3 sliceTangent = cross(sliceBitangent, viewDir);
				vec3 normalInSlice = normalize(viewNormal - sliceBitangent * dot(viewNormal, sliceBitangent));

				vec3 tangentToNormalInSlice = cross(normalInSlice, sliceBitangent);
				vec2 cosHorizons = vec2(dot(viewDir, tangentToNormalInSlice), dot(viewDir, -tangentToNormalInSlice));

				for (int j = 0; j < STEPS; ++j) {
					vec3 sampleViewOffset = sampleDir.xyz * radiusToUse * sampleDir.w * pow(float(j + 1) / float(STEPS), distanceExponent);

					vec3 sampleSceneUvDepth = getSceneUvAndDepth(viewPos + sampleViewOffset);
					vec3 sampleSceneViewPos = getViewPosition(sampleSceneUvDepth.xy, sampleSceneUvDepth.z);
					vec3 viewDelta = sampleSceneViewPos - viewPos;
					if (abs(viewDelta.z) < thickness) {
						float sampleCosHorizon = dot(viewDir, normalize(viewDelta));
						cosHorizons.x += max(0., (sampleCosHorizon - cosHorizons.x) * mix(1., 2. / float(j + 2), distanceFallOff));
					}

					sampleSceneUvDepth = getSceneUvAndDepth(viewPos - sampleViewOffset);
					sampleSceneViewPos = getViewPosition(sampleSceneUvDepth.xy, sampleSceneUvDepth.z);
					viewDelta = sampleSceneViewPos - viewPos;
					if (abs(viewDelta.z) < thickness) {
						float sampleCosHorizon = dot(viewDir, normalize(viewDelta));
						cosHorizons.y += max(0., (sampleCosHorizon - cosHorizons.y) * mix(1., 2. / float(j + 2), distanceFallOff));
					}
				}

				vec2 sinHorizons = sqrt(1. - cosHorizons * cosHorizons);
				float nx = dot(normalInSlice, sliceTangent);
				float ny = dot(normalInSlice, viewDir);
				float nxb = 1. / 2. * (acos(cosHorizons.y) - acos(cosHorizons.x) + sinHorizons.x * cosHorizons.x - sinHorizons.y * cosHorizons.y);
				float nyb = 1. / 2. * (2. - cosHorizons.x * cosHorizons.x - cosHorizons.y * cosHorizons.y);
				float occlusion = nx * nxb + ny * nyb;
				ao += occlusion;
			}

			ao = clamp(ao / float(DIRECTIONS), 0., 1.);
		#if SCENE_CLIP_BOX == 1
			ao = mix(ao, 1., smoothstep(0., radiusToUse, boxDistance));
		#endif
			ao = pow(ao, scale);

			gl_FragColor = FRAGMENT_OUTPUT;
		}`},_o={defines:{PERSPECTIVE_CAMERA:1},uniforms:{tDepth:{value:null},cameraNear:{value:null},cameraFar:{value:null}},vertexShader:`
		varying vec2 vUv;

		void main() {
			vUv = uv;
			gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
		}`,fragmentShader:`
		uniform sampler2D tDepth;
		uniform float cameraNear;
		uniform float cameraFar;
		varying vec2 vUv;

		#include <packing>

		float getLinearDepth( const in vec2 screenPosition ) {
			#if PERSPECTIVE_CAMERA == 1
				float fragCoordZ = texture2D( tDepth, screenPosition ).x;
				float viewZ = perspectiveDepthToViewZ( fragCoordZ, cameraNear, cameraFar );
				return viewZToOrthographicDepth( viewZ, cameraNear, cameraFar );
			#else
				return texture2D( tDepth, screenPosition ).x;
			#endif
		}

		void main() {
			float depth = getLinearDepth( vUv );
			gl_FragColor = vec4( vec3( 1.0 - depth ), 1.0 );

		}`},lc={uniforms:{tDiffuse:{value:null},intensity:{value:1}},vertexShader:`
		varying vec2 vUv;

		void main() {
			vUv = uv;
			gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
		}`,fragmentShader:`
		uniform float intensity;
		uniform sampler2D tDiffuse;
		varying vec2 vUv;

		void main() {
			vec4 texel = texture2D( tDiffuse, vUv );
			gl_FragColor = vec4(mix(vec3(1.), texel.rgb, intensity), texel.a);
		}`};function m2(i=5){const e=Math.floor(i)%2===0?Math.floor(i)+1:Math.floor(i),t=g2(e),n=t.length,s=new Uint8Array(n*4);for(let r=0;r<n;++r){const o=t[r],l=2*Math.PI*o/n,c=new F(Math.cos(l),Math.sin(l),0).normalize();s[r*4]=(c.x*.5+.5)*255,s[r*4+1]=(c.y*.5+.5)*255,s[r*4+2]=127,s[r*4+3]=255}const a=new Is(s,e,e);return a.wrapS=Si,a.wrapT=Si,a.needsUpdate=!0,a}function g2(i){const e=Math.floor(i)%2===0?Math.floor(i)+1:Math.floor(i),t=e*e,n=Array(t).fill(0);let s=Math.floor(e/2),a=e-1;for(let r=1;r<=t;){if(s===-1&&a===e?(a=e-2,s=0):(a===e&&(a=0),s<0&&(s=e-1)),n[s*e+a]!==0){a-=2,s++;continue}else n[s*e+a]=r++;a++,s--}return n}const vo={defines:{SAMPLES:16,SAMPLE_VECTORS:Dm(16,2,1),NORMAL_VECTOR_TYPE:1},uniforms:{tDiffuse:{value:null},tNormal:{value:null},tDepth:{value:null},tNoise:{value:null},resolution:{value:new ye},cameraProjectionMatrixInverse:{value:new je},lumaPhi:{value:5},depthPhi:{value:5},normalPhi:{value:5},radius:{value:4},index:{value:0}},vertexShader:`

		varying vec2 vUv;

		void main() {
			vUv = uv;
			gl_Position = projectionMatrix * modelViewMatrix * vec4( position, 1.0 );
		}`,fragmentShader:`

		varying vec2 vUv;

		uniform sampler2D tDiffuse;
		uniform sampler2D tNormal;
		uniform sampler2D tDepth;
		uniform sampler2D tNoise;
		uniform vec2 resolution;
		uniform mat4 cameraProjectionMatrixInverse;
		uniform float lumaPhi;
		uniform float depthPhi;
		uniform float normalPhi;
		uniform float radius;
		uniform int index;

		#include <common>
		#include <packing>

		#ifndef SAMPLE_LUMINANCE
		#define SAMPLE_LUMINANCE dot(vec3(0.2125, 0.7154, 0.0721), a)
		#endif

		#ifndef FRAGMENT_OUTPUT
		#define FRAGMENT_OUTPUT vec4(denoised, 1.)
		#endif

		float getLuminance(const in vec3 a) {
			return SAMPLE_LUMINANCE;
		}

		const vec3 poissonDisk[SAMPLES] = SAMPLE_VECTORS;

		vec3 getViewPosition( const in vec2 screenPosition, const in float depth ) {
			#ifdef USE_REVERSED_DEPTH_BUFFER
				vec4 clipSpacePosition = vec4( vec2( screenPosition ) * 2.0 - 1.0, depth, 1.0 );
			#else
				vec4 clipSpacePosition = vec4( vec3( screenPosition, depth ) * 2.0 - 1.0, 1.0 );
			#endif
			vec4 viewSpacePosition = cameraProjectionMatrixInverse * clipSpacePosition;
			return viewSpacePosition.xyz / viewSpacePosition.w;
		}

		float getDepth(const vec2 uv) {
			return textureLod(tDepth, uv.xy, 0.0).r;
		}

		float fetchDepth(const ivec2 uv) {
			return texelFetch(tDepth, uv.xy, 0).r;
		}

		vec3 computeNormalFromDepth(const vec2 uv) {
			vec2 size = vec2(textureSize(tDepth, 0));
			ivec2 p = ivec2(uv * size);
			float c0 = fetchDepth(p);
			float l2 = fetchDepth(p - ivec2(2, 0));
			float l1 = fetchDepth(p - ivec2(1, 0));
			float r1 = fetchDepth(p + ivec2(1, 0));
			float r2 = fetchDepth(p + ivec2(2, 0));
			float b2 = fetchDepth(p - ivec2(0, 2));
			float b1 = fetchDepth(p - ivec2(0, 1));
			float t1 = fetchDepth(p + ivec2(0, 1));
			float t2 = fetchDepth(p + ivec2(0, 2));
			float dl = abs((2.0 * l1 - l2) - c0);
			float dr = abs((2.0 * r1 - r2) - c0);
			float db = abs((2.0 * b1 - b2) - c0);
			float dt = abs((2.0 * t1 - t2) - c0);
			vec3 ce = getViewPosition(uv, c0).xyz;
			vec3 dpdx = (dl < dr) ?  ce - getViewPosition((uv - vec2(1.0 / size.x, 0.0)), l1).xyz
									: -ce + getViewPosition((uv + vec2(1.0 / size.x, 0.0)), r1).xyz;
			vec3 dpdy = (db < dt) ?  ce - getViewPosition((uv - vec2(0.0, 1.0 / size.y)), b1).xyz
									: -ce + getViewPosition((uv + vec2(0.0, 1.0 / size.y)), t1).xyz;
			return normalize(cross(dpdx, dpdy));
		}

		vec3 getViewNormal(const vec2 uv) {
		#if NORMAL_VECTOR_TYPE == 2
			return normalize(textureLod(tNormal, uv, 0.).rgb);
		#elif NORMAL_VECTOR_TYPE == 1
			return unpackRGBToNormal(textureLod(tNormal, uv, 0.).rgb);
		#else
			return computeNormalFromDepth(uv);
		#endif
		}

		void denoiseSample(in vec3 center, in vec3 viewNormal, in vec3 viewPos, in vec2 sampleUv, inout vec3 denoised, inout float totalWeight) {
			vec4 sampleTexel = textureLod(tDiffuse, sampleUv, 0.0);
			float sampleDepth = getDepth(sampleUv);
			vec3 sampleNormal = getViewNormal(sampleUv);
			vec3 neighborColor = sampleTexel.rgb;
			vec3 viewPosSample = getViewPosition(sampleUv, sampleDepth);

			float normalDiff = dot(viewNormal, sampleNormal);
			float normalSimilarity = pow(max(normalDiff, 0.), normalPhi);
			float lumaDiff = abs(getLuminance(neighborColor) - getLuminance(center));
			float lumaSimilarity = max(1.0 - lumaDiff / lumaPhi, 0.0);
			float depthDiff = abs(dot(viewPos - viewPosSample, viewNormal));
			float depthSimilarity = max(1. - depthDiff / depthPhi, 0.);
			float w = lumaSimilarity * depthSimilarity * normalSimilarity;

			denoised += w * neighborColor;
			totalWeight += w;
		}

		void main() {
			float depth = getDepth(vUv.xy);
			vec3 viewNormal = getViewNormal(vUv);
			if (depth == 1. || dot(viewNormal, viewNormal) == 0.) {
				discard;
				return;
			}
			vec4 texel = textureLod(tDiffuse, vUv, 0.0);
			vec3 center = texel.rgb;
			vec3 viewPos = getViewPosition(vUv, depth);

			vec2 noiseResolution = vec2(textureSize(tNoise, 0));
			vec2 noiseUv = vUv * resolution / noiseResolution;
			vec4 noiseTexel = textureLod(tNoise, noiseUv, 0.0);
      		vec2 noiseVec = vec2(sin(noiseTexel[index % 4] * 2. * PI), cos(noiseTexel[index % 4] * 2. * PI));
    		mat2 rotationMatrix = mat2(noiseVec.x, -noiseVec.y, noiseVec.x, noiseVec.y);

			float totalWeight = 1.0;
			vec3 denoised = texel.rgb;
			for (int i = 0; i < SAMPLES; i++) {
				vec3 sampleDir = poissonDisk[i];
				vec2 offset = rotationMatrix * (sampleDir.xy * (1. + sampleDir.z * (radius - 1.)) / resolution);
				vec2 sampleUv = vUv + offset;
				denoiseSample(center, viewNormal, viewPos, sampleUv, denoised, totalWeight);
			}

			if (totalWeight > 0.) {
				denoised /= totalWeight;
			}
			gl_FragColor = FRAGMENT_OUTPUT;
		}`};function Dm(i,e,t){const n=b2(i,e,t);let s="vec3[SAMPLES](";for(let a=0;a<i;a++){const r=n[a];s+=`vec3(${r.x}, ${r.y}, ${r.z})${a<i-1?",":")"}`}return s}function b2(i,e,t){const n=[];for(let s=0;s<i;s++){const a=2*Math.PI*e*s/i,r=Math.pow(s/(i-1),t);n.push(new F(Math.cos(a),Math.sin(a),r))}return n}class _2{constructor(e=Math){this.grad3=[[1,1,0],[-1,1,0],[1,-1,0],[-1,-1,0],[1,0,1],[-1,0,1],[1,0,-1],[-1,0,-1],[0,1,1],[0,-1,1],[0,1,-1],[0,-1,-1]],this.grad4=[[0,1,1,1],[0,1,1,-1],[0,1,-1,1],[0,1,-1,-1],[0,-1,1,1],[0,-1,1,-1],[0,-1,-1,1],[0,-1,-1,-1],[1,0,1,1],[1,0,1,-1],[1,0,-1,1],[1,0,-1,-1],[-1,0,1,1],[-1,0,1,-1],[-1,0,-1,1],[-1,0,-1,-1],[1,1,0,1],[1,1,0,-1],[1,-1,0,1],[1,-1,0,-1],[-1,1,0,1],[-1,1,0,-1],[-1,-1,0,1],[-1,-1,0,-1],[1,1,1,0],[1,1,-1,0],[1,-1,1,0],[1,-1,-1,0],[-1,1,1,0],[-1,1,-1,0],[-1,-1,1,0],[-1,-1,-1,0]],this.p=[];for(let t=0;t<256;t++)this.p[t]=Math.floor(e.random()*256);this.perm=[];for(let t=0;t<512;t++)this.perm[t]=this.p[t&255];this.simplex=[[0,1,2,3],[0,1,3,2],[0,0,0,0],[0,2,3,1],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,2,3,0],[0,2,1,3],[0,0,0,0],[0,3,1,2],[0,3,2,1],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,3,2,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[1,2,0,3],[0,0,0,0],[1,3,0,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,3,0,1],[2,3,1,0],[1,0,2,3],[1,0,3,2],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,0,3,1],[0,0,0,0],[2,1,3,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[0,0,0,0],[2,0,1,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],[3,0,1,2],[3,0,2,1],[0,0,0,0],[3,1,2,0],[2,1,0,3],[0,0,0,0],[0,0,0,0],[0,0,0,0],[3,1,0,2],[0,0,0,0],[3,2,0,1],[3,2,1,0]]}noise(e,t){let n,s,a;const r=.5*(Math.sqrt(3)-1),o=(e+t)*r,l=Math.floor(e+o),c=Math.floor(t+o),h=(3-Math.sqrt(3))/6,d=(l+c)*h,u=l-d,f=c-d,g=e-u,v=t-f;let m,p;g>v?(m=1,p=0):(m=0,p=1);const _=g-m+h,M=v-p+h,x=g-1+2*h,E=v-1+2*h,T=l&255,b=c&255,S=this.perm[T+this.perm[b]]%12,D=this.perm[T+m+this.perm[b+p]]%12,R=this.perm[T+1+this.perm[b+1]]%12;let C=.5-g*g-v*v;C<0?n=0:(C*=C,n=C*C*this._dot(this.grad3[S],g,v));let I=.5-_*_-M*M;I<0?s=0:(I*=I,s=I*I*this._dot(this.grad3[D],_,M));let O=.5-x*x-E*E;return O<0?a=0:(O*=O,a=O*O*this._dot(this.grad3[R],x,E)),70*(n+s+a)}noise3d(e,t,n){let s,a,r,o;const c=(e+t+n)*.3333333333333333,h=Math.floor(e+c),d=Math.floor(t+c),u=Math.floor(n+c),f=1/6,g=(h+d+u)*f,v=h-g,m=d-g,p=u-g,_=e-v,M=t-m,x=n-p;let E,T,b,S,D,R;_>=M?M>=x?(E=1,T=0,b=0,S=1,D=1,R=0):_>=x?(E=1,T=0,b=0,S=1,D=0,R=1):(E=0,T=0,b=1,S=1,D=0,R=1):M<x?(E=0,T=0,b=1,S=0,D=1,R=1):_<x?(E=0,T=1,b=0,S=0,D=1,R=1):(E=0,T=1,b=0,S=1,D=1,R=0);const C=_-E+f,I=M-T+f,O=x-b+f,P=_-S+2*f,z=M-D+2*f,G=x-R+2*f,B=_-1+3*f,ne=M-1+3*f,W=x-1+3*f,j=h&255,ee=d&255,de=u&255,Ae=this.perm[j+this.perm[ee+this.perm[de]]]%12,K=this.perm[j+E+this.perm[ee+T+this.perm[de+b]]]%12,fe=this.perm[j+S+this.perm[ee+D+this.perm[de+R]]]%12,Se=this.perm[j+1+this.perm[ee+1+this.perm[de+1]]]%12;let Re=.6-_*_-M*M-x*x;Re<0?s=0:(Re*=Re,s=Re*Re*this._dot3(this.grad3[Ae],_,M,x));let le=.6-C*C-I*I-O*O;le<0?a=0:(le*=le,a=le*le*this._dot3(this.grad3[K],C,I,O));let Ue=.6-P*P-z*z-G*G;Ue<0?r=0:(Ue*=Ue,r=Ue*Ue*this._dot3(this.grad3[fe],P,z,G));let ft=.6-B*B-ne*ne-W*W;return ft<0?o=0:(ft*=ft,o=ft*ft*this._dot3(this.grad3[Se],B,ne,W)),32*(s+a+r+o)}noise4d(e,t,n,s){const a=this.grad4,r=this.simplex,o=this.perm,l=(Math.sqrt(5)-1)/4,c=(5-Math.sqrt(5))/20;let h,d,u,f,g;const v=(e+t+n+s)*l,m=Math.floor(e+v),p=Math.floor(t+v),_=Math.floor(n+v),M=Math.floor(s+v),x=(m+p+_+M)*c,E=m-x,T=p-x,b=_-x,S=M-x,D=e-E,R=t-T,C=n-b,I=s-S,O=D>R?32:0,P=D>C?16:0,z=R>C?8:0,G=D>I?4:0,B=R>I?2:0,ne=C>I?1:0,W=O+P+z+G+B+ne,j=r[W][0]>=3?1:0,ee=r[W][1]>=3?1:0,de=r[W][2]>=3?1:0,Ae=r[W][3]>=3?1:0,K=r[W][0]>=2?1:0,fe=r[W][1]>=2?1:0,Se=r[W][2]>=2?1:0,Re=r[W][3]>=2?1:0,le=r[W][0]>=1?1:0,Ue=r[W][1]>=1?1:0,ft=r[W][2]>=1?1:0,ke=r[W][3]>=1?1:0,at=D-j+c,ot=R-ee+c,ie=C-de+c,we=I-Ae+c,Me=D-K+2*c,Ze=R-fe+2*c,Ke=C-Se+2*c,wt=I-Re+2*c,Ye=D-le+3*c,pt=R-Ue+3*c,lt=C-ft+3*c,te=I-ke+3*c,L=D-1+4*c,Ee=R-1+4*c,ze=C-1+4*c,Ne=I-1+4*c,se=m&255,mt=p&255,Fe=_&255,Pe=M&255,A=o[se+o[mt+o[Fe+o[Pe]]]]%32,y=o[se+j+o[mt+ee+o[Fe+de+o[Pe+Ae]]]]%32,H=o[se+K+o[mt+fe+o[Fe+Se+o[Pe+Re]]]]%32,ae=o[se+le+o[mt+Ue+o[Fe+ft+o[Pe+ke]]]]%32,Q=o[se+1+o[mt+1+o[Fe+1+o[Pe+1]]]]%32;let oe=.6-D*D-R*R-C*C-I*I;oe<0?h=0:(oe*=oe,h=oe*oe*this._dot4(a[A],D,R,C,I));let ue=.6-at*at-ot*ot-ie*ie-we*we;ue<0?d=0:(ue*=ue,d=ue*ue*this._dot4(a[y],at,ot,ie,we));let Y=.6-Me*Me-Ze*Ze-Ke*Ke-wt*wt;Y<0?u=0:(Y*=Y,u=Y*Y*this._dot4(a[H],Me,Ze,Ke,wt));let $=.6-Ye*Ye-pt*pt-lt*lt-te*te;$<0?f=0:($*=$,f=$*$*this._dot4(a[ae],Ye,pt,lt,te));let ce=.6-L*L-Ee*Ee-ze*ze-Ne*Ne;return ce<0?g=0:(ce*=ce,g=ce*ce*this._dot4(a[Q],L,Ee,ze,Ne)),27*(h+d+u+f+g)}_dot(e,t,n){return e[0]*t+e[1]*n}_dot3(e,t,n,s){return e[0]*t+e[1]*n+e[2]*s}_dot4(e,t,n,s,a){return e[0]*t+e[1]*n+e[2]*s+e[3]*a}}class li extends vd{constructor(e,t,n=512,s=512,a,r,o){super(),this.width=n,this.height=s,this.clear=!0,this.camera=t,this.scene=e,this.output=0,this._renderGBuffer=!0,this._visibilityCache=[],this.blendIntensity=1,this.pdRings=2,this.pdRadiusExponent=2,this.pdSamples=16,this.gtaoNoiseTexture=m2(),this.pdNoiseTexture=this._generateNoise(),this.gtaoRenderTarget=new gn(this.width,this.height,{type:Xt,depthBuffer:!1}),this.pdRenderTarget=this.gtaoRenderTarget.clone(),this.gtaoMaterial=new Ft({defines:Object.assign({},bo.defines),uniforms:zi.clone(bo.uniforms),vertexShader:bo.vertexShader,fragmentShader:bo.fragmentShader,blending:_n,depthTest:!1,depthWrite:!1}),this.gtaoMaterial.defines.PERSPECTIVE_CAMERA=this.camera.isPerspectiveCamera?1:0,this.gtaoMaterial.uniforms.tNoise.value=this.gtaoNoiseTexture,this.gtaoMaterial.uniforms.resolution.value.set(this.width,this.height),this.gtaoMaterial.uniforms.cameraNear.value=this.camera.near,this.gtaoMaterial.uniforms.cameraFar.value=this.camera.far,this.normalMaterial=new Xb,this.normalMaterial.blending=_n,this.pdMaterial=new Ft({defines:Object.assign({},vo.defines),uniforms:zi.clone(vo.uniforms),vertexShader:vo.vertexShader,fragmentShader:vo.fragmentShader,depthTest:!1,depthWrite:!1}),this.pdMaterial.uniforms.tDiffuse.value=this.gtaoRenderTarget.texture,this.pdMaterial.uniforms.tNoise.value=this.pdNoiseTexture,this.pdMaterial.uniforms.resolution.value.set(this.width,this.height),this.pdMaterial.uniforms.lumaPhi.value=10,this.pdMaterial.uniforms.depthPhi.value=2,this.pdMaterial.uniforms.normalPhi.value=3,this.pdMaterial.uniforms.radius.value=8,this.depthRenderMaterial=new Ft({defines:Object.assign({},_o.defines),uniforms:zi.clone(_o.uniforms),vertexShader:_o.vertexShader,fragmentShader:_o.fragmentShader,blending:_n}),this.depthRenderMaterial.uniforms.cameraNear.value=this.camera.near,this.depthRenderMaterial.uniforms.cameraFar.value=this.camera.far,this.copyMaterial=new Ft({uniforms:zi.clone(ma.uniforms),vertexShader:ma.vertexShader,fragmentShader:ma.fragmentShader,transparent:!0,depthTest:!1,depthWrite:!1,blendSrc:Fc,blendDst:$a,blendEquation:ui,blendSrcAlpha:Nc,blendDstAlpha:$a,blendEquationAlpha:ui}),this.blendMaterial=new Ft({uniforms:zi.clone(lc.uniforms),vertexShader:lc.vertexShader,fragmentShader:lc.fragmentShader,transparent:!0,depthTest:!1,depthWrite:!1,blending:Tp,blendSrc:Fc,blendDst:$a,blendEquation:ui,blendSrcAlpha:Nc,blendDstAlpha:$a,blendEquationAlpha:ui}),this._fsQuad=new xd(null),this._originalClearColor=new He,this.setGBuffer(a?a.depthTexture:void 0,a?a.normalTexture:void 0),r!==void 0&&this.updateGtaoMaterial(r),o!==void 0&&this.updatePdMaterial(o)}setSize(e,t){this.width=e,this.height=t,this.gtaoRenderTarget.setSize(e,t),this.normalRenderTarget&&this.normalRenderTarget.setSize(e,t),this.pdRenderTarget.setSize(e,t),this.gtaoMaterial.uniforms.resolution.value.set(e,t),this.gtaoMaterial.uniforms.cameraProjectionMatrix.value.copy(this.camera.projectionMatrix),this.gtaoMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this.pdMaterial.uniforms.resolution.value.set(e,t),this.pdMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse)}dispose(){this.gtaoNoiseTexture.dispose(),this.pdNoiseTexture.dispose(),this.normalRenderTarget&&this.normalRenderTarget.dispose(),this.gtaoRenderTarget.dispose(),this.pdRenderTarget.dispose(),this.normalMaterial.dispose(),this.pdMaterial.dispose(),this.copyMaterial.dispose(),this.depthRenderMaterial.dispose(),this._fsQuad.dispose()}get gtaoMap(){return this.pdRenderTarget.texture}setGBuffer(e,t){if(e!==void 0)this.depthTexture=e,this.normalTexture=t,this._renderGBuffer=!1;else{if(this.normalRenderTarget===void 0){const s=new Ns;s.format=Gi,s.type=Ds,this.normalRenderTarget=new gn(this.width,this.height,{minFilter:Ut,magFilter:Ut,type:Xt,depthTexture:s})}this.depthTexture=this.normalRenderTarget.depthTexture,this.normalTexture=this.normalRenderTarget.texture,this._renderGBuffer=!0}const n=this.normalTexture?1:0;this.gtaoMaterial.defines.NORMAL_VECTOR_TYPE=n,this.gtaoMaterial.needsUpdate=!0,this.gtaoMaterial.uniforms.tNormal.value=this.normalTexture,this.gtaoMaterial.uniforms.tDepth.value=this.depthTexture,this.pdMaterial.defines.NORMAL_VECTOR_TYPE=n,this.pdMaterial.needsUpdate=!0,this.pdMaterial.uniforms.tNormal.value=this.normalTexture,this.pdMaterial.uniforms.tDepth.value=this.depthTexture,this.depthRenderMaterial.uniforms.tDepth.value=this.depthTexture}setSceneClipBox(e){e?(this.gtaoMaterial.needsUpdate=this.gtaoMaterial.defines.SCENE_CLIP_BOX!==1,this.gtaoMaterial.defines.SCENE_CLIP_BOX=1,this.gtaoMaterial.uniforms.sceneBoxMin.value.copy(e.min),this.gtaoMaterial.uniforms.sceneBoxMax.value.copy(e.max)):(this.gtaoMaterial.needsUpdate=this.gtaoMaterial.defines.SCENE_CLIP_BOX===0,this.gtaoMaterial.defines.SCENE_CLIP_BOX=0)}updateGtaoMaterial(e){e.radius!==void 0&&(this.gtaoMaterial.uniforms.radius.value=e.radius),e.distanceExponent!==void 0&&(this.gtaoMaterial.uniforms.distanceExponent.value=e.distanceExponent),e.thickness!==void 0&&(this.gtaoMaterial.uniforms.thickness.value=e.thickness),e.distanceFallOff!==void 0&&(this.gtaoMaterial.uniforms.distanceFallOff.value=e.distanceFallOff,this.gtaoMaterial.needsUpdate=!0),e.scale!==void 0&&(this.gtaoMaterial.uniforms.scale.value=e.scale),e.samples!==void 0&&e.samples!==this.gtaoMaterial.defines.SAMPLES&&(this.gtaoMaterial.defines.SAMPLES=e.samples,this.gtaoMaterial.needsUpdate=!0),e.screenSpaceRadius!==void 0&&(e.screenSpaceRadius?1:0)!==this.gtaoMaterial.defines.SCREEN_SPACE_RADIUS&&(this.gtaoMaterial.defines.SCREEN_SPACE_RADIUS=e.screenSpaceRadius?1:0,this.gtaoMaterial.needsUpdate=!0)}updatePdMaterial(e){let t=!1;e.lumaPhi!==void 0&&(this.pdMaterial.uniforms.lumaPhi.value=e.lumaPhi),e.depthPhi!==void 0&&(this.pdMaterial.uniforms.depthPhi.value=e.depthPhi),e.normalPhi!==void 0&&(this.pdMaterial.uniforms.normalPhi.value=e.normalPhi),e.radius!==void 0&&e.radius!==this.radius&&(this.pdMaterial.uniforms.radius.value=e.radius),e.radiusExponent!==void 0&&e.radiusExponent!==this.pdRadiusExponent&&(this.pdRadiusExponent=e.radiusExponent,t=!0),e.rings!==void 0&&e.rings!==this.pdRings&&(this.pdRings=e.rings,t=!0),e.samples!==void 0&&e.samples!==this.pdSamples&&(this.pdSamples=e.samples,t=!0),t&&(this.pdMaterial.defines.SAMPLES=this.pdSamples,this.pdMaterial.defines.SAMPLE_VECTORS=Dm(this.pdSamples,this.pdRings,this.pdRadiusExponent),this.pdMaterial.needsUpdate=!0)}render(e,t,n){switch(this._renderGBuffer&&(this._overrideVisibility(),this._renderOverride(e,this.normalMaterial,this.normalRenderTarget,7829503,1),this._restoreVisibility()),this.gtaoMaterial.uniforms.cameraNear.value=this.camera.near,this.gtaoMaterial.uniforms.cameraFar.value=this.camera.far,this.gtaoMaterial.uniforms.cameraProjectionMatrix.value.copy(this.camera.projectionMatrix),this.gtaoMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this.gtaoMaterial.uniforms.cameraWorldMatrix.value.copy(this.camera.matrixWorld),this._renderPass(e,this.gtaoMaterial,this.gtaoRenderTarget,16777215,1),this.pdMaterial.uniforms.cameraProjectionMatrixInverse.value.copy(this.camera.projectionMatrixInverse),this._renderPass(e,this.pdMaterial,this.pdRenderTarget,16777215,1),this.output){case li.OUTPUT.Off:break;case li.OUTPUT.Diffuse:this.copyMaterial.uniforms.tDiffuse.value=n.texture,this.copyMaterial.blending=_n,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case li.OUTPUT.AO:this.copyMaterial.uniforms.tDiffuse.value=this.gtaoRenderTarget.texture,this.copyMaterial.blending=_n,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case li.OUTPUT.Denoise:this.copyMaterial.uniforms.tDiffuse.value=this.pdRenderTarget.texture,this.copyMaterial.blending=_n,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case li.OUTPUT.Depth:this.depthRenderMaterial.uniforms.cameraNear.value=this.camera.near,this.depthRenderMaterial.uniforms.cameraFar.value=this.camera.far,this._renderPass(e,this.depthRenderMaterial,this.renderToScreen?null:t);break;case li.OUTPUT.Normal:this.copyMaterial.uniforms.tDiffuse.value=this.normalTexture||null,this.copyMaterial.blending=_n,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t);break;case li.OUTPUT.Default:this.copyMaterial.uniforms.tDiffuse.value=n.texture,this.copyMaterial.blending=_n,this._renderPass(e,this.copyMaterial,this.renderToScreen?null:t),this.blendMaterial.uniforms.intensity.value=this.blendIntensity,this.blendMaterial.uniforms.tDiffuse.value=this.pdRenderTarget.texture,this._renderPass(e,this.blendMaterial,this.renderToScreen?null:t);break;default:console.warn("THREE.GTAOPass: Unknown output type.")}}_renderPass(e,t,n,s,a){e.getClearColor(this._originalClearColor);const r=e.getClearAlpha(),o=e.autoClear;e.setRenderTarget(n),e.autoClear=!1,s!=null&&(e.setClearColor(s),e.setClearAlpha(a||0),e.clear()),this._fsQuad.material=t,this._fsQuad.render(e),e.autoClear=o,e.setClearColor(this._originalClearColor),e.setClearAlpha(r)}_renderOverride(e,t,n,s,a){e.getClearColor(this._originalClearColor);const r=e.getClearAlpha(),o=e.autoClear;e.setRenderTarget(n),e.autoClear=!1,s=t.clearColor||s,a=t.clearAlpha||a,s!=null&&(e.setClearColor(s),e.setClearAlpha(a||0),e.clear()),this.scene.overrideMaterial=t,e.render(this.scene,this.camera),this.scene.overrideMaterial=null,e.autoClear=o,e.setClearColor(this._originalClearColor),e.setClearAlpha(r)}_overrideVisibility(){const e=this.scene,t=this._visibilityCache;e.traverse(function(n){(n.isPoints||n.isLine||n.isLine2)&&n.visible&&(n.visible=!1,t.push(n))})}_restoreVisibility(){const e=this._visibilityCache;for(let t=0;t<e.length;t++)e[t].visible=!0;e.length=0}_generateNoise(e=64){const t=new _2,n=e*e*4,s=new Uint8Array(n);for(let r=0;r<e;r++)for(let o=0;o<e;o++){const l=r,c=o;s[(r*e+o)*4]=(t.noise(l,c)*.5+.5)*255,s[(r*e+o)*4+1]=(t.noise(l+e,c)*.5+.5)*255,s[(r*e+o)*4+2]=(t.noise(l,c+e)*.5+.5)*255,s[(r*e+o)*4+3]=(t.noise(l+e,c+e)*.5+.5)*255}const a=new Is(s,e,e,Wn,Sn);return a.wrapS=Si,a.wrapT=Si,a.needsUpdate=!0,a}}li.OUTPUT={Off:-1,Default:0,Diffuse:1,Depth:2,Normal:3,AO:4,Denoise:5};const Xa=new F;function On(i,e,t,n,s,a){const r=2*Math.PI*s/4,o=Math.max(a-2*s,0),l=Math.PI/4;Xa.copy(e),Xa[n]=0,Xa.normalize();const c=.5*r/(r+o),h=1-Xa.angleTo(i)/l;return Math.sign(Xa[t])===1?h*c:o/(r+o)+c+c*(1-h)}class Sd extends ti{constructor(e=1,t=1,n=1,s=2,a=.1){const r=s*2+1;if(a=Math.min(e/2,t/2,n/2,a),super(1,1,1,r,r,r),this.type="RoundedBoxGeometry",this.parameters={width:e,height:t,depth:n,segments:s,radius:a},r===1)return;const o=this.toNonIndexed();this.index=null,this.attributes.position=o.attributes.position,this.attributes.normal=o.attributes.normal,this.attributes.uv=o.attributes.uv;const l=new F,c=new F,h=new F(e,t,n).divideScalar(2).subScalar(a),d=this.attributes.position.array,u=this.attributes.normal.array,f=this.attributes.uv.array,g=d.length/6,v=new F,m=.5/r;for(let p=0,_=0;p<d.length;p+=3,_+=2)switch(l.fromArray(d,p),c.copy(l),c.x-=Math.sign(c.x)*m,c.y-=Math.sign(c.y)*m,c.z-=Math.sign(c.z)*m,c.normalize(),d[p+0]=h.x*Math.sign(l.x)+c.x*a,d[p+1]=h.y*Math.sign(l.y)+c.y*a,d[p+2]=h.z*Math.sign(l.z)+c.z*a,u[p+0]=c.x,u[p+1]=c.y,u[p+2]=c.z,Math.floor(p/g)){case 0:v.set(1,0,0),f[_+0]=On(v,c,"z","y",a,n),f[_+1]=1-On(v,c,"y","z",a,t);break;case 1:v.set(-1,0,0),f[_+0]=1-On(v,c,"z","y",a,n),f[_+1]=1-On(v,c,"y","z",a,t);break;case 2:v.set(0,1,0),f[_+0]=1-On(v,c,"x","z",a,e),f[_+1]=On(v,c,"z","x",a,n);break;case 3:v.set(0,-1,0),f[_+0]=1-On(v,c,"x","z",a,e),f[_+1]=1-On(v,c,"z","x",a,n);break;case 4:v.set(0,0,1),f[_+0]=1-On(v,c,"x","y",a,e),f[_+1]=1-On(v,c,"y","x",a,t);break;case 5:v.set(0,0,-1),f[_+0]=On(v,c,"x","y",a,e),f[_+1]=1-On(v,c,"y","x",a,t);break}}static fromJSON(e){return new Sd(e.width,e.height,e.depth,e.segments,e.radius)}}const v2="home-office-morning",x2="#cfc6b8",S2="#e9e2d6",M2="#ffe0b8",y2=16,w2=1,ts={id:v2,sky:x2,wall:S2,sun:M2,sunlight:y2,exposure:w2},dr=(i,e=.65,t=0)=>new En({color:i,roughness:e,metalness:t});function Pr(i,e,t,n,s,a){const r=new Tt(e,t);return r.position.set(n,s,a),r.castShadow=r.receiveShadow=!0,i.add(r),r}function ea(i,e,t,n,s,a,r,o,l=0){return Pr(i,l?new Sd(t,n,s,2,l):new ti(t,n,s),e,a,r,o)}function cc(i,e,t,n){const s=document.createElement("canvas");s.width=s.height=128;const a=s.getContext("2d");a.filter="blur(7px)",a.fillStyle="black",a.beginPath(),a.roundRect(21,21,86,86,n?43:7),a.fill();const r=new gi({map:new Nr(s),transparent:!0,opacity:.46,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-2,polygonOffsetUnits:-2}),o=Pr(i,new _i(e*1.5,t*1.5),r,0,6e-4,0);o.rotation.x=-Math.PI/2,o.castShadow=o.receiveShadow=!1}function T2(i,e){function t(c,h,d,u,f,g=0){const v=i.getObjectByName(c+"_prop");return v.position.set(h,d,u),v.scale.setScalar(f),v.rotation.y=g,v}i.traverse(c=>{if(c instanceof Tt&&(c.castShadow=c.receiveShadow=!0,c.material.name==="classic_laptop_screen")){const h=c.geometry.getAttribute("position"),d=new jn().setFromBufferAttribute(h),u=new wn(new Float32Array(h.count*2),2),f=new F;for(let g=0;g<h.count;g++)d.getParameter(f.fromBufferAttribute(h,g),f),u.setXY(g,f.x,f.y);c.geometry.setAttribute("uv",u),c.material=e}});const n=t("wooden_table_02",0,0,0,1),s=new jn().setFromObject(n).getSize(new F);n.scale.set(1.56/s.x,.73/s.y,.76/s.z),n.position.y=-.73;const a=t("potted_plant_04",-.68,0,-.12,1.12);cc(a,.14,.14,!0);const r=t("classic_laptop",-.116,0,-.185,.49,-.25);cc(r,.65,.44,!1),t("dining_chair_02",.28,-.73,.76,1,3.05),t("hanging_picture_frame_02",-.247,.335,-.377,.405),t("binder_notebook",.12,0,.16,1,-.2),t("book_encyclopedia_set_01",.35,0,-.18,1);const o=t("mug",-.19,0,.13,1,-.2),l=new mi;l.position.x=-.015,o.add(l),cc(l,.079,.079,!0),Pr(l,new Ar(.037,48),dr("#532912",.2),0,.082,0).rotation.x=-Math.PI/2,Pr(l,new ul(.034,.037,48),dr("#b27b47",.45),0,.0822,0).rotation.x=-Math.PI/2}function If(i){const e=document.createElement("canvas");e.width=512,e.height=i?512:320;const t=e.getContext("2d"),n=t.createLinearGradient(0,0,0,e.height);if(n.addColorStop(0,i?"#82b7d7":"#69b9c0"),n.addColorStop(.83,i?"#fff8ea":"#ffca91"),t.fillStyle=n,t.fillRect(0,0,512,e.height),i){t.filter="blur(12px)",t.fillStyle="#fffaf1";for(let a=0;a<10;a++)t.beginPath(),t.ellipse(45*a,365+20*Math.sin(a),50,13+7*Math.cos(a),0,0,2*Math.PI),t.fill();t.filter="blur(2px)";for(let a=0;a<10;a++){const r=448+Math.sin(a*8)*30;t.fillStyle=a%2?"#bad0d6":"#d3dfe3",t.fillRect(a*32,r,30,160),t.fillStyle="#fff5d9";for(let o=0;o<20;o++)(o+3*a)%5<2&&t.fillRect(a*32+o%3*8+4,r+Math.floor(o/3)*12+5,4,5)}}else t.fillStyle="#fff3cf",t.beginPath(),t.arc(118,116,42,0,2*Math.PI),t.fill(),["#7c969a","#456974","#1c394c"].forEach((a,r)=>{t.fillStyle=a,t.beginPath(),t.moveTo(0,320);for(let o=0;o<=512;o++)t.lineTo(o,166+47*r+Math.cos(o/77+r*4)*32+Math.sin(o/32)*9);t.lineTo(512,320),t.fill()});const s=new Nr(e);return s.colorSpace=zt,s}function E2(){const i=document.createElement("canvas");i.width=i.height=256;const e=i.getContext("2d");e.filter="blur(5px)",e.fillStyle="white";for(let t=0;t<2;t++)for(let n=0;n<3;n++)e.fillRect(t*128+4,n*85+4,120,77);return new Nr(i)}class A2 extends li{needsDepthTexture=!0;setDepthTexture(e){this.setGBuffer(e)}setSize(e,t){super.setSize(Math.ceil(e/2),Math.ceil(t/2))}}class R2{framing={height:.308,width:.365,offset:.26,centerY:.155};hdr;scene;pickCamera;onHead(e,t,n){const s=this.scene.getObjectByName(n);if(!s)return!1;const a=new A_;return a.setFromCamera(new ye(e,t),this.pickCamera),a.intersectObject(s,!0).length>0}renderer;ao;air;bloom;motes=Ry();plume=Cy();drift=!0;afterDraw;resting=!1;busy=!1;lightStarted=performance.now();head;headBone="";eye=new F;motion=matchMedia("(prefers-reduced-motion: reduce)");lighting;disposed=!1;key=new md("#ffdcb0",3.2,0,.2,.25,0);wall=dr("#ffffff",.94);floor=dr("#a98a68",.7);desk;sky=new gi({map:If(!0)});display=new En({color:"#141925",roughness:.2,emissive:16777215,emissiveMap:If(!1)});loader=new Rm().setMeshoptDecoder(Py);level;fixed;budget=new f2;constructor(e){const t=e.getContext("webgl2",{antialias:!0,alpha:!1,powerPreference:"high-performance"}),n=t?.getExtension("WEBGL_debug_renderer_info"),s=n&&/swiftshader|llvmpipe|software rasterizer/i.test(t.getParameter(n.UNMASKED_RENDERER_WEBGL)),a=new URLSearchParams(location.search).get("quality");this.fixed=a==="low"||a==="medium"||a==="high",this.hdr=!!t?.getExtension("EXT_color_buffer_float")&&a!=="low"&&(!s||this.fixed),this.level=this.hdr?a==="medium"?"medium":"high":"low"}get pixelRatio(){return this.level==="high"?2:this.level==="medium"?1.25:1}furnish(e,t,n,s){this.scene=e,this.pickCamera=n,this.renderer=t;const a=()=>{this.drift=!1};t.domElement.addEventListener("pointerdown",a,{once:!0}),t.domElement.addEventListener("wheel",a,{once:!0,passive:!0}),this.sky.map.wrapS=_r,this.desk=new En({map:s,roughness:.55});const r=ea(e,this.desk,1.56,.034,.76,0,-.017,0,.006);requestAnimationFrame(()=>requestAnimationFrame(()=>{this.disposed||(this.loader.load("room.glb",({scene:d})=>{this.disposed||(T2(d,this.display),e.add(d,this.plume),r.visible=!1,t.domElement.dataset.room="ready")},void 0,d=>{t.domElement.dataset.room="fallback",console.warn("Could not load the desk",d)}),new u2().load("daylight.hdr",d=>{if(this.disposed){d.dispose();return}d.mapping=Do,this.lighting=e.environment=d,e.environmentIntensity=this.hdr?.58:.86,e.environmentRotation.y=2.9,e.remove(h),t.domElement.dataset.environment="daylight"},void 0,()=>{t.domElement.dataset.environment="fallback"}))})),ea(e,this.floor,12,.04,10,0,-.75,0);const o=dr("#ede8de");ea(e,this.wall,14,6,.04,0,1,-.41).castShadow=!1;const l=-1.21,c=1.32;Pr(e,new _i(c,1.45),this.sky,l,.89,-.38).castShadow=!1;for(const d of[-c/2,0,c/2])ea(e,o,.038,1.48,.055,l+d,.89,-.36);for(const d of[.16,.65,1.14,1.61])ea(e,o,c+.05,.036,.07,l,d,-.36);ea(e,o,c+.1,.034,.135,l,.14,-.32,.005),e.fog=null;const h=new um(16775405,12886147,1.35);if(e.add(h),this.key.map=E2(),Object.assign(this.key.shadow.camera,{near:2,far:10}),Object.assign(this.key.shadow,{bias:-4e-4,normalBias:.02,radius:3}),e.add(this.key,this.key.target),e.add(this.motes),this.hdr){this.air=new Ay(n),this.bloom=new ya(new ye(1,1),.04,.6,1.5);const d=this.ao=new A2(e,n,1,1);d.blendIntensity=1,d.updateGtaoMaterial({radius:.08,distanceExponent:1,thickness:1,distanceFallOff:1,scale:1,samples:16}),d.updatePdMaterial({lumaPhi:10,depthPhi:2,normalPhi:3,radius:4,radiusExponent:1,rings:2,samples:16})}this.quality(this.level),this.select(ts.id)}quality(e){this.level=e,this.renderer.domElement.dataset.quality=e,this.renderer.shadowMap.enabled=e!=="low",this.key.castShadow=e!=="low",this.key.shadow.map?.dispose(),this.key.shadow.map=null,this.key.shadow.mapSize.setScalar(e==="high"?2048:1024),this.motes.geometry.setDrawRange(0,e==="high"?250:e==="medium"?80:60),this.ao&&this.air&&this.bloom&&(this.bloom.enabled=e==="high",this.renderer.setEffects(e==="low"?[]:[this.ao,this.air,this.bloom]))}select(e){e===ts.id&&(this.scene.background=new He(ts.sky),this.renderer.toneMapping=this.hdr?Kh:hl,this.renderer.toneMappingExposure=ts.exposure,this.sky.color.fromArray([1.18,1.52,1.9]),this.wall.color.set(ts.wall),this.desk.color.set("#b98d63"),this.key.color.set(ts.sun),this.key.intensity=ts.sunlight,this.key.position.set(-2.3,2.3,-2.9),this.key.target.position.set(-.85,0,0),this.key.angle=.14,this.key.penumbra=.2,this.display.emissiveIntensity=this.hdr?2.2:.96)}render(e,t,n){if(this.resting)return;const s=performance.now();this.headBone&&(this.head??=t.getObjectByName(this.headBone));const a=this.motion.matches?0:(s-this.lightStarted)/1e3,r=a%56,l=1-.3*(wr.smoothstep(r,30,36)-wr.smoothstep(r,43,49));if(this.key.intensity=(this.hdr?ts.sunlight:5)*l,this.air?.focus(n,this.level==="high",this.head,l),this.plume.material.uniforms.seconds.value=a,this.motes.material.uniforms.seconds.value=a,this.sky.map.offset.x=.11*Math.sin(.026*a),this.eye.copy(n.position),this.drift&&a&&n.translateX(.014*Math.sin(.19*a)),e.render(t,n),this.afterDraw?.(e.domElement),n.position.copy(this.eye),n.updateMatrixWorld(),!this.hdr||this.fixed)return;const c=this.budget.sample(s,performance.now()-s,this.level);this.level!==c&&this.quality(c)}dispose(){this.key.shadow.dispose(),this.key.map?.dispose(),this.disposed=!0,this.lighting?.dispose(),this.ao?.gtaoMaterial.dispose(),this.ao?.blendMaterial.dispose(),this.ao?.dispose(),this.air?.dispose(),this.bloom?.dispose()}}const Nf={type:"change"},Md={type:"start"},Lm={type:"end"},xo=new Ta,Ff=new ki,C2=Math.cos(70*wr.DEG2RAD),Ht=new F,bn=2*Math.PI,vt={NONE:-1,ROTATE:0,DOLLY:1,PAN:2,TOUCH_ROTATE:3,TOUCH_PAN:4,TOUCH_DOLLY_PAN:5,TOUCH_DOLLY_ROTATE:6},hc=1e-6;class P2 extends R_{constructor(e,t=null){super(e,t),this.state=vt.NONE,this.target=new F,this.cursor=new F,this.minDistance=0,this.maxDistance=1/0,this.minZoom=0,this.maxZoom=1/0,this.minTargetRadius=0,this.maxTargetRadius=1/0,this.minPolarAngle=0,this.maxPolarAngle=Math.PI,this.minAzimuthAngle=-1/0,this.maxAzimuthAngle=1/0,this.enableDamping=!1,this.dampingFactor=.05,this.enableZoom=!0,this.zoomSpeed=1,this.enableRotate=!0,this.rotateSpeed=1,this.keyRotateSpeed=1,this.enablePan=!0,this.panSpeed=1,this.screenSpacePanning=!0,this.keyPanSpeed=7,this.zoomToCursor=!1,this.autoRotate=!1,this.autoRotateSpeed=2,this.keys={LEFT:"ArrowLeft",UP:"ArrowUp",RIGHT:"ArrowRight",BOTTOM:"ArrowDown"},this.mouseButtons={LEFT:da.ROTATE,MIDDLE:da.DOLLY,RIGHT:da.PAN},this.touches={ONE:la.ROTATE,TWO:la.DOLLY_PAN},this.target0=this.target.clone(),this.position0=this.object.position.clone(),this.zoom0=this.object.zoom,this._cursorStyle="auto",this._domElementKeyEvents=null,this._lastPosition=new F,this._lastQuaternion=new Xn,this._lastTargetPosition=new F,this._quat=new Xn().setFromUnitVectors(e.up,new F(0,1,0)),this._quatInverse=this._quat.clone().invert(),this._spherical=new sf,this._sphericalDelta=new sf,this._scale=1,this._panOffset=new F,this._rotateStart=new ye,this._rotateEnd=new ye,this._rotateDelta=new ye,this._panStart=new ye,this._panEnd=new ye,this._panDelta=new ye,this._dollyStart=new ye,this._dollyEnd=new ye,this._dollyDelta=new ye,this._dollyDirection=new F,this._mouse=new ye,this._performCursorZoom=!1,this._pointers=[],this._pointerPositions={},this._controlActive=!1,this._onPointerMove=L2.bind(this),this._onPointerDown=D2.bind(this),this._onPointerUp=I2.bind(this),this._onContextMenu=z2.bind(this),this._onMouseWheel=U2.bind(this),this._onKeyDown=O2.bind(this),this._onTouchStart=k2.bind(this),this._onTouchMove=B2.bind(this),this._onMouseDown=N2.bind(this),this._onMouseMove=F2.bind(this),this._interceptControlDown=G2.bind(this),this._interceptControlUp=H2.bind(this),this.domElement!==null&&this.connect(this.domElement),this.update()}set cursorStyle(e){this._cursorStyle=e,e==="grab"?this.domElement.style.cursor="grab":this.domElement.style.cursor="auto"}get cursorStyle(){return this._cursorStyle}connect(e){super.connect(e),this.domElement.addEventListener("pointerdown",this._onPointerDown),this.domElement.addEventListener("pointercancel",this._onPointerUp),this.domElement.addEventListener("contextmenu",this._onContextMenu),this.domElement.addEventListener("wheel",this._onMouseWheel,{passive:!1}),this.domElement.ownerDocument.addEventListener("keydown",this._interceptControlDown,{passive:!0,capture:!0}),this.domElement.style.touchAction="none"}disconnect(){this.state=vt.NONE,this.domElement.removeEventListener("pointerdown",this._onPointerDown),this.domElement.ownerDocument.removeEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.removeEventListener("pointerup",this._onPointerUp),this.domElement.removeEventListener("pointercancel",this._onPointerUp),this.domElement.removeEventListener("wheel",this._onMouseWheel),this.domElement.removeEventListener("contextmenu",this._onContextMenu),this.stopListenToKeyEvents(),this.domElement.ownerDocument.removeEventListener("keydown",this._interceptControlDown,{capture:!0}),this.domElement.ownerDocument.removeEventListener("keyup",this._interceptControlUp,{capture:!0}),this._controlActive=!1,this._pointers.length=0,this._pointerPositions={},this.domElement.style.touchAction="",this.domElement.style.cursor="auto"}dispose(){this.disconnect()}getPolarAngle(){return this._spherical.phi}getAzimuthalAngle(){return this._spherical.theta}getDistance(){return this.object.position.distanceTo(this.target)}listenToKeyEvents(e){e.addEventListener("keydown",this._onKeyDown),this._domElementKeyEvents=e}stopListenToKeyEvents(){this._domElementKeyEvents!==null&&(this._domElementKeyEvents.removeEventListener("keydown",this._onKeyDown),this._domElementKeyEvents=null)}saveState(){this.target0.copy(this.target),this.position0.copy(this.object.position),this.zoom0=this.object.zoom}reset(){this.target.copy(this.target0),this.object.position.copy(this.position0),this.object.zoom=this.zoom0,this.object.updateProjectionMatrix(),this.dispatchEvent(Nf),this.update(),this.state=vt.NONE}pan(e,t){this._pan(e,t),this.update()}dollyIn(e){this._dollyIn(e),this.update()}dollyOut(e){this._dollyOut(e),this.update()}rotateLeft(e){this._rotateLeft(e),this.update()}rotateUp(e){this._rotateUp(e),this.update()}update(e=null){const t=this.object.position;Ht.copy(t).sub(this.target),Ht.applyQuaternion(this._quat),this._spherical.setFromVector3(Ht),this.autoRotate&&this.state===vt.NONE&&this._rotateLeft(this._getAutoRotationAngle(e)),this.enableDamping?(this._spherical.theta+=this._sphericalDelta.theta*this.dampingFactor,this._spherical.phi+=this._sphericalDelta.phi*this.dampingFactor):(this._spherical.theta+=this._sphericalDelta.theta,this._spherical.phi+=this._sphericalDelta.phi);let n=this.minAzimuthAngle,s=this.maxAzimuthAngle;isFinite(n)&&isFinite(s)&&(n<-Math.PI?n+=bn:n>Math.PI&&(n-=bn),s<-Math.PI?s+=bn:s>Math.PI&&(s-=bn),n<=s?this._spherical.theta=Math.max(n,Math.min(s,this._spherical.theta)):this._spherical.theta=this._spherical.theta>(n+s)/2?Math.max(n,this._spherical.theta):Math.min(s,this._spherical.theta)),this._spherical.phi=Math.max(this.minPolarAngle,Math.min(this.maxPolarAngle,this._spherical.phi)),this._spherical.makeSafe(),this.enableDamping===!0?this.target.addScaledVector(this._panOffset,this.dampingFactor):this.target.add(this._panOffset),this.target.sub(this.cursor),this.target.clampLength(this.minTargetRadius,this.maxTargetRadius),this.target.add(this.cursor);let a=!1;if(this.zoomToCursor&&this._performCursorZoom||this.object.isOrthographicCamera)this._spherical.radius=this._clampDistance(this._spherical.radius);else{const r=this._spherical.radius;this._spherical.radius=this._clampDistance(this._spherical.radius*this._scale),a=r!=this._spherical.radius}if(Ht.setFromSpherical(this._spherical),Ht.applyQuaternion(this._quatInverse),t.copy(this.target).add(Ht),this.object.lookAt(this.target),this.enableDamping===!0?(this._sphericalDelta.theta*=1-this.dampingFactor,this._sphericalDelta.phi*=1-this.dampingFactor,this._panOffset.multiplyScalar(1-this.dampingFactor)):(this._sphericalDelta.set(0,0,0),this._panOffset.set(0,0,0)),this.zoomToCursor&&this._performCursorZoom){let r=null;if(this.object.isPerspectiveCamera){const o=Ht.length();r=this._clampDistance(o*this._scale);const l=o-r;this.object.position.addScaledVector(this._dollyDirection,l),this.object.updateMatrixWorld(),a=!!l}else if(this.object.isOrthographicCamera){const o=new F(this._mouse.x,this._mouse.y,0);o.unproject(this.object);const l=this.object.zoom;this.object.zoom=Math.max(this.minZoom,Math.min(this.maxZoom,this.object.zoom/this._scale)),this.object.updateProjectionMatrix(),a=l!==this.object.zoom;const c=new F(this._mouse.x,this._mouse.y,0);c.unproject(this.object),this.object.position.sub(c).add(o),this.object.updateMatrixWorld(),r=Ht.length()}else console.warn("WARNING: OrbitControls.js encountered an unknown camera type - zoom to cursor disabled."),this.zoomToCursor=!1;r!==null&&(this.screenSpacePanning?this.target.set(0,0,-1).transformDirection(this.object.matrix).multiplyScalar(r).add(this.object.position):(xo.origin.copy(this.object.position),xo.direction.set(0,0,-1).transformDirection(this.object.matrix),Math.abs(this.object.up.dot(xo.direction))<C2?this.object.lookAt(this.target):(Ff.setFromNormalAndCoplanarPoint(this.object.up,this.target),xo.intersectPlane(Ff,this.target))))}else if(this.object.isOrthographicCamera){const r=this.object.zoom;this.object.zoom=Math.max(this.minZoom,Math.min(this.maxZoom,this.object.zoom/this._scale)),r!==this.object.zoom&&(this.object.updateProjectionMatrix(),a=!0)}return this._scale=1,this._performCursorZoom=!1,a||this._lastPosition.distanceToSquared(this.object.position)>hc||8*(1-this._lastQuaternion.dot(this.object.quaternion))>hc||this._lastTargetPosition.distanceToSquared(this.target)>hc?(this.dispatchEvent(Nf),this._lastPosition.copy(this.object.position),this._lastQuaternion.copy(this.object.quaternion),this._lastTargetPosition.copy(this.target),!0):!1}_getAutoRotationAngle(e){return e!==null?bn/60*this.autoRotateSpeed*e:bn/60/60*this.autoRotateSpeed}_getZoomScale(e){const t=Math.abs(e*.01);return Math.pow(.95,this.zoomSpeed*t)}_rotateLeft(e){this._sphericalDelta.theta-=e}_rotateUp(e){this._sphericalDelta.phi-=e}_panLeft(e,t){Ht.setFromMatrixColumn(t,0),Ht.multiplyScalar(-e),this._panOffset.add(Ht)}_panUp(e,t){this.screenSpacePanning===!0?Ht.setFromMatrixColumn(t,1):(Ht.setFromMatrixColumn(t,0),Ht.crossVectors(this.object.up,Ht)),Ht.multiplyScalar(e),this._panOffset.add(Ht)}_pan(e,t){const n=this.domElement;if(this.object.isPerspectiveCamera){const s=this.object.position;Ht.copy(s).sub(this.target);let a=Ht.length();a*=Math.tan(this.object.fov/2*Math.PI/180),this._panLeft(2*e*a/n.clientHeight,this.object.matrix),this._panUp(2*t*a/n.clientHeight,this.object.matrix)}else this.object.isOrthographicCamera?(this._panLeft(e*(this.object.right-this.object.left)/this.object.zoom/n.clientWidth,this.object.matrix),this._panUp(t*(this.object.top-this.object.bottom)/this.object.zoom/n.clientHeight,this.object.matrix)):(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - pan disabled."),this.enablePan=!1)}_dollyOut(e){this.object.isPerspectiveCamera||this.object.isOrthographicCamera?this._scale/=e:(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - dolly/zoom disabled."),this.enableZoom=!1)}_dollyIn(e){this.object.isPerspectiveCamera||this.object.isOrthographicCamera?this._scale*=e:(console.warn("WARNING: OrbitControls.js encountered an unknown camera type - dolly/zoom disabled."),this.enableZoom=!1)}_updateZoomParameters(e,t){if(!this.zoomToCursor)return;this._performCursorZoom=!0;const n=this.domElement.getBoundingClientRect(),s=e-n.left,a=t-n.top,r=n.width,o=n.height;this._mouse.x=s/r*2-1,this._mouse.y=-(a/o)*2+1,this._dollyDirection.set(this._mouse.x,this._mouse.y,1).unproject(this.object).sub(this.object.position).normalize()}_clampDistance(e){return Math.max(this.minDistance,Math.min(this.maxDistance,e))}_handleMouseDownRotate(e){this._rotateStart.set(e.clientX,e.clientY)}_handleMouseDownDolly(e){this._updateZoomParameters(e.clientX,e.clientY),this._dollyStart.set(e.clientX,e.clientY)}_handleMouseDownPan(e){this._panStart.set(e.clientX,e.clientY)}_handleMouseMoveRotate(e){this._rotateEnd.set(e.clientX,e.clientY),this._rotateDelta.subVectors(this._rotateEnd,this._rotateStart).multiplyScalar(this.rotateSpeed);const t=this.domElement;this._rotateLeft(bn*this._rotateDelta.x/t.clientHeight),this._rotateUp(bn*this._rotateDelta.y/t.clientHeight),this._rotateStart.copy(this._rotateEnd),this.update()}_handleMouseMoveDolly(e){this._dollyEnd.set(e.clientX,e.clientY),this._dollyDelta.subVectors(this._dollyEnd,this._dollyStart),this._dollyDelta.y>0?this._dollyOut(this._getZoomScale(this._dollyDelta.y)):this._dollyDelta.y<0&&this._dollyIn(this._getZoomScale(this._dollyDelta.y)),this._dollyStart.copy(this._dollyEnd),this.zoomToCursor&&(this._performCursorZoom=!0,this._dollyDirection.set(this._mouse.x,this._mouse.y,1).unproject(this.object).sub(this.object.position).normalize()),this.update()}_handleMouseMovePan(e){this._panEnd.set(e.clientX,e.clientY),this._panDelta.subVectors(this._panEnd,this._panStart).multiplyScalar(this.panSpeed),this._pan(this._panDelta.x,this._panDelta.y),this._panStart.copy(this._panEnd),this.update()}_handleMouseWheel(e){this._updateZoomParameters(e.clientX,e.clientY),e.deltaY<0?this._dollyIn(this._getZoomScale(e.deltaY)):e.deltaY>0&&this._dollyOut(this._getZoomScale(e.deltaY)),this.update()}_handleKeyDown(e){let t=!1;switch(e.code){case this.keys.UP:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateUp(bn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(0,this.keyPanSpeed),t=!0;break;case this.keys.BOTTOM:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateUp(-bn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(0,-this.keyPanSpeed),t=!0;break;case this.keys.LEFT:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateLeft(bn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(this.keyPanSpeed,0),t=!0;break;case this.keys.RIGHT:e.ctrlKey||e.metaKey||e.shiftKey?this.enableRotate&&this._rotateLeft(-bn*this.keyRotateSpeed/this.domElement.clientHeight):this.enablePan&&this._pan(-this.keyPanSpeed,0),t=!0;break}t&&(e.preventDefault(),this.update())}_handleTouchStartRotate(e){if(this._pointers.length===1)this._rotateStart.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._rotateStart.set(n,s)}}_handleTouchStartPan(e){if(this._pointers.length===1)this._panStart.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._panStart.set(n,s)}}_handleTouchStartDolly(e){const t=this._getSecondPointerPosition(e),n=e.pageX-t.x,s=e.pageY-t.y,a=Math.sqrt(n*n+s*s);this._dollyStart.set(0,a)}_handleTouchStartDollyPan(e){this.enableZoom&&this._handleTouchStartDolly(e),this.enablePan&&this._handleTouchStartPan(e)}_handleTouchStartDollyRotate(e){this.enableZoom&&this._handleTouchStartDolly(e),this.enableRotate&&this._handleTouchStartRotate(e)}_handleTouchMoveRotate(e){if(this._pointers.length==1)this._rotateEnd.set(e.pageX,e.pageY);else{const n=this._getSecondPointerPosition(e),s=.5*(e.pageX+n.x),a=.5*(e.pageY+n.y);this._rotateEnd.set(s,a)}this._rotateDelta.subVectors(this._rotateEnd,this._rotateStart).multiplyScalar(this.rotateSpeed);const t=this.domElement;this._rotateLeft(bn*this._rotateDelta.x/t.clientHeight),this._rotateUp(bn*this._rotateDelta.y/t.clientHeight),this._rotateStart.copy(this._rotateEnd)}_handleTouchMovePan(e){if(this._pointers.length===1)this._panEnd.set(e.pageX,e.pageY);else{const t=this._getSecondPointerPosition(e),n=.5*(e.pageX+t.x),s=.5*(e.pageY+t.y);this._panEnd.set(n,s)}this._panDelta.subVectors(this._panEnd,this._panStart).multiplyScalar(this.panSpeed),this._pan(this._panDelta.x,this._panDelta.y),this._panStart.copy(this._panEnd)}_handleTouchMoveDolly(e){const t=this._getSecondPointerPosition(e),n=e.pageX-t.x,s=e.pageY-t.y,a=Math.sqrt(n*n+s*s);this._dollyEnd.set(0,a),this._dollyDelta.set(0,Math.pow(this._dollyEnd.y/this._dollyStart.y,this.zoomSpeed)),this._dollyOut(this._dollyDelta.y),this._dollyStart.copy(this._dollyEnd);const r=(e.pageX+t.x)*.5,o=(e.pageY+t.y)*.5;this._updateZoomParameters(r,o)}_handleTouchMoveDollyPan(e){this.enableZoom&&this._handleTouchMoveDolly(e),this.enablePan&&this._handleTouchMovePan(e)}_handleTouchMoveDollyRotate(e){this.enableZoom&&this._handleTouchMoveDolly(e),this.enableRotate&&this._handleTouchMoveRotate(e)}_addPointer(e){this._pointers.push(e.pointerId)}_removePointer(e){delete this._pointerPositions[e.pointerId];for(let t=0;t<this._pointers.length;t++)if(this._pointers[t]==e.pointerId){this._pointers.splice(t,1);return}}_isTrackingPointer(e){for(let t=0;t<this._pointers.length;t++)if(this._pointers[t]==e.pointerId)return!0;return!1}_trackPointer(e){let t=this._pointerPositions[e.pointerId];t===void 0&&(t=new ye,this._pointerPositions[e.pointerId]=t),t.set(e.pageX,e.pageY)}_getSecondPointerPosition(e){const t=e.pointerId===this._pointers[0]?this._pointers[1]:this._pointers[0];return this._pointerPositions[t]}_customWheelEvent(e){const t=e.deltaMode,n={clientX:e.clientX,clientY:e.clientY,deltaY:e.deltaY};switch(t){case 1:n.deltaY*=16;break;case 2:n.deltaY*=100;break}return e.ctrlKey&&!this._controlActive&&(n.deltaY*=10),n}}function D2(i){this.enabled!==!1&&(this._pointers.length===0&&(this.domElement.setPointerCapture(i.pointerId),this.domElement.ownerDocument.addEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.addEventListener("pointerup",this._onPointerUp)),!this._isTrackingPointer(i)&&(this._addPointer(i),i.pointerType==="touch"?this._onTouchStart(i):this._onMouseDown(i),this._cursorStyle==="grab"&&(this.domElement.style.cursor="grabbing")))}function L2(i){this.enabled!==!1&&(i.pointerType==="touch"?this._onTouchMove(i):this._onMouseMove(i))}function I2(i){switch(this._removePointer(i),this._pointers.length){case 0:this.domElement.releasePointerCapture(i.pointerId),this.domElement.ownerDocument.removeEventListener("pointermove",this._onPointerMove),this.domElement.ownerDocument.removeEventListener("pointerup",this._onPointerUp),this.dispatchEvent(Lm),this.state=vt.NONE,this._cursorStyle==="grab"&&(this.domElement.style.cursor="grab");break;case 1:const e=this._pointers[0],t=this._pointerPositions[e];this._onTouchStart({pointerId:e,pageX:t.x,pageY:t.y});break}}function N2(i){let e;switch(i.button){case 0:e=this.mouseButtons.LEFT;break;case 1:e=this.mouseButtons.MIDDLE;break;case 2:e=this.mouseButtons.RIGHT;break;default:e=-1}switch(e){case da.DOLLY:if(this.enableZoom===!1)return;this._handleMouseDownDolly(i),this.state=vt.DOLLY;break;case da.ROTATE:if(i.ctrlKey||i.metaKey||i.shiftKey){if(this.enablePan===!1)return;this._handleMouseDownPan(i),this.state=vt.PAN}else{if(this.enableRotate===!1)return;this._handleMouseDownRotate(i),this.state=vt.ROTATE}break;case da.PAN:if(i.ctrlKey||i.metaKey||i.shiftKey){if(this.enableRotate===!1)return;this._handleMouseDownRotate(i),this.state=vt.ROTATE}else{if(this.enablePan===!1)return;this._handleMouseDownPan(i),this.state=vt.PAN}break;default:this.state=vt.NONE}this.state!==vt.NONE&&this.dispatchEvent(Md)}function F2(i){switch(this.state){case vt.ROTATE:if(this.enableRotate===!1)return;this._handleMouseMoveRotate(i);break;case vt.DOLLY:if(this.enableZoom===!1)return;this._handleMouseMoveDolly(i);break;case vt.PAN:if(this.enablePan===!1)return;this._handleMouseMovePan(i);break}}function U2(i){this.enabled===!1||this.enableZoom===!1||this.state!==vt.NONE||(i.preventDefault(),this.dispatchEvent(Md),this._handleMouseWheel(this._customWheelEvent(i)),this.dispatchEvent(Lm))}function O2(i){this.enabled!==!1&&this._handleKeyDown(i)}function k2(i){switch(this._trackPointer(i),this._pointers.length){case 1:switch(this.touches.ONE){case la.ROTATE:if(this.enableRotate===!1){this.state=vt.NONE;break}this._handleTouchStartRotate(i),this.state=vt.TOUCH_ROTATE;break;case la.PAN:if(this.enablePan===!1){this.state=vt.NONE;break}this._handleTouchStartPan(i),this.state=vt.TOUCH_PAN;break;default:this.state=vt.NONE}break;case 2:switch(this.touches.TWO){case la.DOLLY_PAN:if(this.enableZoom===!1&&this.enablePan===!1)return;this._handleTouchStartDollyPan(i),this.state=vt.TOUCH_DOLLY_PAN;break;case la.DOLLY_ROTATE:if(this.enableZoom===!1&&this.enableRotate===!1)return;this._handleTouchStartDollyRotate(i),this.state=vt.TOUCH_DOLLY_ROTATE;break;default:this.state=vt.NONE}break;default:this.state=vt.NONE}this.state!==vt.NONE&&this.dispatchEvent(Md)}function B2(i){switch(this._trackPointer(i),this.state){case vt.TOUCH_ROTATE:if(this.enableRotate===!1)return;this._handleTouchMoveRotate(i),this.update();break;case vt.TOUCH_PAN:if(this.enablePan===!1)return;this._handleTouchMovePan(i),this.update();break;case vt.TOUCH_DOLLY_PAN:if(this.enableZoom===!1&&this.enablePan===!1)return;this._handleTouchMoveDollyPan(i),this.update();break;case vt.TOUCH_DOLLY_ROTATE:if(this.enableZoom===!1&&this.enableRotate===!1)return;this._handleTouchMoveDollyRotate(i),this.update();break;default:this.state=vt.NONE}}function z2(i){this.enabled!==!1&&i.preventDefault()}function G2(i){i.key==="Control"&&(this._controlActive=!0,this.domElement.ownerDocument.addEventListener("keyup",this._interceptControlUp,{passive:!0,capture:!0}))}function H2(i){i.key==="Control"&&(this._controlActive=!1,this.domElement.ownerDocument.removeEventListener("keyup",this._interceptControlUp,{passive:!0,capture:!0}))}const Es=["pitch","roll","yaw","shoulder","elbow"],Ui=[0,0,0,0,0],Ah=360/4096,Im=[-1,1,1,1,1],Nm=i=>i.map((e,t)=>e===0?0:e*Im[t]*Ah),V2={low:[398,1032,1075,884,850],high:[1016,998,1127,378,378]},Uf=i=>Math.floor(i*10)/10;function W2(i){const e={};return Es.forEach((t,n)=>{const s=Uf(i.low[n]*Ah),a=Uf(i.high[n]*Ah);e[t]=Im[n]>0?[-s,a]:[-a,s]}),e}W2(V2);const Fm=[1900,2044,2015,2639,2570],en=32,Rh={t:0,color:"#ffd9a8",effect:"solid",speed:1},q2=i=>{const e=/^#?([0-9a-f]{6})$/i.exec(i.trim());if(!e)return[1,.85,.66];const t=parseInt(e[1],16);return[(t>>16&255)/255,(t>>8&255)/255,(t&255)/255]},X2=(i,e,t)=>{const n=Math.floor(i*6),s=i*6-n,a=t*(1-e),r=t*(1-s*e),o=t*(1-(1-s)*e);return[[t,o,a],[r,t,a],[a,t,o],[a,r,t],[o,a,t],[t,a,r]][(n%6+6)%6]},dc=(i,e)=>{const t=Math.sin(i*127.1+e*311.7)*43758.5453;return t-Math.floor(t)},j2=(i,e)=>{const t=Math.floor(e),n=e-t,s=n*n*(3-2*n);return dc(i,t)+(dc(i,t+1)-dc(i,t))*s};function nl(i,e,t){const[n,s,a]=q2(i.color),r=Math.max(.05,i.speed||1),o=Math.max(0,e);for(let l=0;l<en;l+=1){let c=1,h=n,d=s,u=a;switch(i.effect){case"off":c=0;break;case"solid":break;case"breathing":c=Math.sin(Math.PI*(o/(3/r)%1));break;case"candle":c=.8+.2*j2(l,o*(1.2+2*r));break;case"blink":c=Math.floor(o*r*6)%2===0?1:0;break;case"flash":{const f=.15/r,g=f+.1/r;c=o>=3*g||o%g<f?1:0;break}case"pulse":{const f=o/(.04/r)%en,g=Math.max(2,en/6),v=Math.abs(l-f),m=Math.min(v,en-v);c=Math.max(0,1-m/g);break}case"rainbow":[h,d,u]=X2((o*r/3+l/en)%1,1,1);break}t[l*3]=h*c,t[l*3+1]=d*c,t[l*3+2]=u*c}}function K2(i,e,t,n){let s=0;for(let o=0;o<i.length;o+=1)i[o].t<=e&&(s=o);const a=i[s]||Rh;nl(a,e-a.t,t);const r=(e-a.t)/.25;if(s>0&&r<1){const o=i[s-1];nl(o,e-o.t,n);for(let l=0;l<t.length;l+=1)t[l]=n[l]+(t[l]-n[l])*r}}const Y2={step_ms:52,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-6,0,0,5,13],[-13,0,0,11,27],[-21,0,0,19,43],[-36,0,0,37,75],[-40,0,0,42,83],[-42,0,0,45,87],[-44,0,0,47,90],[-45,0,0,49,91],[-45,0,0,49,92],[-45,0,0,50,92],[-45,0,0,51,92],[-45,0,0,51,92],[-45,0,0,50,92],[-36,0,0,37,75],[-27,0,0,25,56],[-15,0,0,10,34],[-3,0,0,-4,9],[10,0,0,-18,-17],[22,0,0,-30,-42],[33,0,0,-39,-66],[50,0,0,-51,-103],[55,0,0,-55,-114],[58,0,0,-60,-119],[61,0,0,-71,-120],[62,0,0,-77,-120],[63,0,0,-82,-120],[65,0,0,-90,-120],[65,0,0,-91,-120],[65,0,0,-92,-120],[65,0,0,-93,-120],[55,0,0,-81,-101],[45,0,0,-67,-82],[33,0,0,-50,-61],[10,0,0,-16,-19],[3,0,0,-5,-5],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},J2={step_ms:51,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-1,0,0],[0,0,-2,0,0],[0,0,-11,-1,0],[0,0,-21,-2,0],[0,1,-31,-2,-1],[0,1,-40,-2,-1],[0,1,-41,-2,-1],[0,1,-41,-2,-1],[0,1,-41,-2,-1],[0,1,-37,-2,-1],[0,1,-35,-2,-1],[0,1,-28,-2,-1],[-1,1,-9,-1,0],[-1,3,4,0,0],[-1,6,21,2,1],[-2,13,50,7,2],[-3,22,62,9,3],[-5,37,66,10,3],[-8,69,74,12,3],[-14,100,77,13,4],[-27,118,77,13,4],[-41,130,77,13,4],[-46,137,77,13,4],[-49,130,77,13,4],[-50,116,74,12,3],[-49,100,66,10,3],[-45,82,61,9,3],[-36,63,48,7,2],[-22,43,19,2,1],[-12,23,-2,-1,0],[-4,3,-24,-2,-1],[3,-18,-55,-3,-1],[7,-38,-74,-2,-1],[9,-57,-81,-2,-1],[4,-77,-83,-2,-1],[-14,-95,-87,-2,-1],[-21,-111,-87,-2,-1],[-22,-125,-87,-2,-1],[-20,-132,-86,-2,-1],[-17,-126,-85,-2,-1],[-14,-118,-79,-2,-1],[-10,-106,-58,-3,-1],[-6,-92,-41,-2,-1],[-2,-64,-16,-1,0],[0,3,25,3,1],[-3,69,46,6,2],[-8,97,52,7,2],[-14,112,53,7,2],[-20,123,54,8,2],[-25,132,54,8,2],[-29,137,54,8,2],[-27,132,51,7,2],[-23,123,50,7,2],[-19,110,46,6,2],[-11,86,35,4,1],[-5,52,28,3,1],[-2,26,16,2,0],[-1,3,-11,-1,0],[-1,-21,-30,-2,-1],[-3,-47,-38,-2,-1],[-9,-81,-42,-2,-1],[-16,-105,-48,-3,-1],[-20,-118,-50,-3,-1],[-23,-127,-51,-3,-1],[-25,-132,-51,-3,-1],[-23,-126,-51,-3,-1],[-21,-116,-49,-3,-1],[-18,-104,-38,-2,-1],[-14,-92,-13,-1,0],[-10,-79,-3,0,0],[-6,-66,-1,0,0],[-1,-52,0,0,0],[2,-39,0,0,0],[4,-27,0,0,0],[5,-15,0,0,0],[5,-5,0,0,0],[5,0,0,0,0],[4,0,0,0,0],[4,0,0,0,0],[3,0,0,0,0],[2,0,0,0,0],[1,0,0,0,0],[1,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},$2={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,0,0,-1],[-1,0,0,-1,-1],[-2,-1,0,-1,-2],[-3,-1,0,-2,-4],[-5,-2,0,-3,-7],[-8,-2,1,-4,-10],[-12,-4,1,-6,-15],[-18,-5,2,-9,-21],[-24,-7,2,-12,-29],[-33,-9,3,-15,-39],[-45,-12,3,-19,-52],[-60,-16,4,-23,-68],[-76,-19,5,-27,-83],[-89,-22,5,-28,-96],[-101,-24,6,-29,-106],[-109,-26,6,-29,-114],[-101,-27,6,-30,-112],[-101,-28,6,-30,-113],[-99,-29,6,-30,-114],[-98,-29,6,-30,-114],[-97,-29,6,-31,-114],[-96,-30,6,-31,-114],[-96,-30,6,-31,-114],[-96,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-95,-30,6,-31,-114],[-96,-30,6,-30,-114],[-96,-30,6,-30,-114],[-97,-30,6,-30,-114],[-99,-30,6,-28,-114],[-101,-30,6,-26,-114],[-106,-29,6,-23,-114],[-111,-29,6,-19,-113],[-115,-29,6,-13,-110],[-123,-28,6,-4,-107],[-118,-27,6,6,-96],[-112,-26,5,18,-81],[-105,-24,5,33,-62],[-98,-22,4,53,-39],[-91,-19,3,76,-11],[-85,-16,2,104,21],[-81,-12,1,129,49],[-79,-9,0,149,73],[-78,-6,-1,167,93],[-78,-4,-1,181,108],[-78,-2,-2,192,121],[-78,0,-2,201,131],[-78,1,-3,208,138],[-78,2,-3,212,144],[-78,2,-3,216,147],[-78,3,-3,218,150],[-78,3,-3,219,151],[-79,3,-3,220,152],[-79,3,-3,220,152],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-79,3,-3,221,153],[-78,3,-3,221,153],[-78,3,-3,220,152],[-78,3,-3,220,152],[-78,3,-3,219,151],[-77,3,-3,217,150],[-76,3,-3,214,148],[-75,3,-3,211,145],[-73,3,-3,206,140],[-71,3,-3,199,135],[-68,3,-3,190,128],[-64,3,-3,179,119],[-59,3,-3,165,109],[-53,2,-3,149,97],[-46,2,-3,129,82],[-38,2,-2,106,66],[-30,1,-2,83,51],[-23,1,-2,64,38],[-17,1,-1,49,29],[-13,1,-1,36,21],[-9,0,-1,26,15],[-7,0,-1,19,11],[-5,0,0,13,7],[-3,0,0,8,5],[-2,0,0,5,3],[-1,0,0,3,2],[-1,0,0,2,1],[0,0,0,1,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},Z2={step_ms:55,frames:[[0,0,0,0,0],[-20,0,0,-7,0],[-39,0,0,-51,7],[-68,1,0,-90,20],[-103,2,0,-96,22],[-126,3,0,-96,22],[-134,3,0,-96,22],[-128,3,0,-96,22],[-110,2,0,-96,22],[-81,2,0,-96,22],[-44,1,0,-95,20],[-16,0,0,-93,17],[-2,0,0,-89,12],[-3,0,0,-82,2],[-10,0,0,-82,2],[-32,0,0,-83,2],[-69,1,0,-84,3],[-103,2,0,-89,6],[-117,2,0,-101,16],[-125,3,0,-101,16],[-121,3,0,-101,16],[-111,2,0,-101,16],[-95,2,0,-101,16],[-71,1,0,-101,16],[-43,1,0,-101,16],[-20,0,0,-101,16],[-3,0,0,-101,16],[7,0,0,-101,16],[10,0,0,-101,16],[0,0,0,-101,16],[-29,1,0,-101,16],[-72,1,0,-101,16],[-102,2,0,-101,16],[-111,2,0,-101,16],[-104,2,0,-101,17],[-84,2,0,-101,17],[-50,1,0,-102,17],[-16,0,0,-102,18],[5,0,0,-103,18],[12,0,0,-103,19],[8,0,0,-104,20],[-5,0,0,-105,21],[-28,1,0,-106,22],[-57,1,0,-107,24],[-80,2,0,-108,25],[-92,2,0,-109,28],[-95,2,0,-111,30],[-86,2,0,-111,30],[-59,1,0,-111,30],[-17,1,0,-111,30],[10,0,0,-110,29],[18,0,0,-109,27],[9,0,0,-106,23],[-12,0,0,-100,15],[-49,1,0,-87,1],[-76,1,0,-87,1],[-92,2,0,-88,1],[-97,2,0,-88,3],[-89,2,0,-90,8],[-67,1,0,-96,22],[-42,1,0,-96,22],[-11,0,0,-96,22],[14,0,0,-96,22],[28,0,0,-96,22],[33,0,0,-96,22],[29,0,0,-96,22],[15,0,0,-95,22],[-7,0,0,-95,22],[-30,1,0,-94,21],[-44,1,0,-93,21],[-50,1,0,-90,20],[-49,1,0,-87,19],[-43,1,0,-83,17],[-31,0,0,-77,15],[-14,0,0,-69,12],[2,0,0,-58,9],[10,0,0,-44,6],[9,0,0,-25,2],[1,0,0,0,0],[0,0,0,0,0]]},Q2={step_ms:50,frames:[[0,0,0,0,0],[4,0,1,7,29],[8,0,2,17,59],[11,1,1,21,76],[15,1,0,22,80],[19,1,-1,25,80],[22,2,-2,29,79],[24,2,-2,32,79],[26,2,-3,34,78],[28,3,-4,35,77],[31,3,-5,37,74],[35,3,-5,38,70],[38,3,-6,38,68],[41,4,-6,38,68],[45,4,-6,37,69],[48,4,-6,36,71],[52,4,-6,34,74],[55,4,-7,33,75],[59,4,-7,32,74],[63,4,-7,32,72],[65,4,-8,33,71],[67,5,-8,33,68],[70,5,-9,35,64],[73,5,-10,36,58],[77,6,-11,39,50],[81,6,-12,42,41],[84,7,-13,45,30],[87,8,-14,48,19],[91,9,-16,51,6],[94,10,-17,55,-9],[97,11,-19,58,-23],[99,12,-21,61,-36],[101,13,-23,62,-48],[103,14,-25,64,-59],[105,14,-27,65,-68],[105,15,-27,66,-73],[106,15,-28,66,-77],[107,16,-29,67,-84],[108,17,-32,69,-96],[107,18,-34,70,-103],[106,18,-35,71,-107],[104,19,-36,73,-109],[102,19,-36,75,-113],[99,19,-36,78,-118],[96,18,-36,81,-126],[92,18,-36,85,-134],[88,18,-36,89,-145],[84,18,-36,94,-156],[79,17,-34,98,-165],[75,16,-32,102,-173],[71,15,-29,105,-180],[67,13,-25,108,-184],[64,11,-20,110,-187],[61,9,-15,112,-190],[59,8,-11,114,-191],[57,7,-8,115,-193],[56,6,-5,115,-194],[56,5,-4,115,-195],[56,5,-3,115,-196],[56,5,-3,115,-197],[56,4,-1,114,-197],[56,3,2,114,-198],[57,2,7,113,-198],[57,0,12,112,-198],[57,-2,17,111,-198],[58,-3,20,110,-197],[58,-3,22,109,-196],[59,-4,22,108,-196],[59,-4,23,108,-195],[60,-4,23,107,-194],[61,-4,24,107,-193],[61,-5,25,106,-191],[62,-5,26,105,-189],[63,-6,27,104,-188],[64,-6,29,103,-186],[64,-7,31,102,-184],[65,-8,33,101,-182],[66,-9,36,100,-180],[66,-10,39,98,-179],[67,-11,41,97,-178],[67,-12,43,96,-177],[68,-12,45,95,-176],[68,-13,46,95,-175],[68,-13,47,94,-175],[69,-14,48,94,-174],[69,-14,49,93,-173],[69,-14,49,93,-172],[69,-14,49,93,-170],[69,-14,49,93,-169],[69,-14,49,93,-167],[68,-14,49,93,-165],[68,-14,48,94,-163],[68,-13,47,94,-161],[67,-13,47,95,-160],[67,-13,46,95,-159],[66,-12,44,96,-158],[65,-12,43,97,-158],[65,-11,41,98,-158],[64,-10,40,98,-159],[63,-10,39,99,-158],[61,-10,38,100,-154],[59,-9,37,101,-146],[57,-9,36,101,-135],[55,-9,36,100,-124],[53,-9,35,100,-116],[51,-9,35,99,-112],[49,-8,35,100,-111],[47,-8,35,100,-108],[45,-8,33,99,-100],[42,-7,31,96,-86],[39,-6,28,91,-65],[35,-5,24,83,-38],[30,-4,19,71,-3],[25,-2,14,56,14],[21,-1,10,42,27],[17,0,7,30,33],[12,0,5,20,36],[7,1,4,15,34],[2,1,3,13,18],[0,0,0,0,0]]},ew={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,1,1],[-1,0,0,3,3],[-2,0,0,5,5],[-3,0,0,7,8],[-4,0,0,11,11],[-6,0,0,14,15],[-7,0,0,18,20],[-9,0,0,23,24],[-11,0,0,28,30],[-13,0,0,33,36],[-15,0,0,39,42],[-18,0,0,45,48],[-20,0,0,52,55],[-23,0,0,58,63],[-25,0,0,65,70],[-28,0,0,73,78],[-31,0,0,80,87],[-34,0,0,88,95],[-37,0,0,96,104],[-41,0,0,104,113],[-44,0,0,112,123],[-47,0,0,121,132],[-50,0,0,130,142],[-53,0,0,138,152],[-57,0,0,147,162],[-60,0,0,156,172],[-64,0,0,165,183],[-67,0,0,174,193],[-70,1,0,183,203],[-74,1,0,191,214],[-77,1,0,200,224],[-80,1,0,209,234],[-83,1,0,217,244],[-86,1,0,226,254],[-89,1,0,234,264],[-92,1,0,242,273],[-95,1,0,249,282],[-97,1,0,256,291],[-100,1,0,263,299],[-102,1,0,269,306],[-104,1,0,275,313],[-106,1,0,280,320],[-108,1,0,285,325],[-109,1,0,289,330],[-110,1,0,292,334],[-111,1,0,294,336],[-112,1,0,295,338],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,339],[-112,1,0,296,338],[-111,1,0,295,338],[-111,1,0,294,336],[-110,1,0,292,334],[-110,1,0,290,332],[-109,1,0,288,329],[-108,1,0,285,325],[-107,1,0,282,322],[-105,1,0,278,317],[-104,1,0,275,313],[-103,1,0,270,308],[-101,1,0,266,303],[-99,1,0,262,297],[-98,1,0,257,291],[-96,1,0,252,285],[-94,1,0,247,279],[-92,1,0,241,272],[-90,1,0,236,266],[-88,1,0,230,259],[-86,1,0,224,252],[-83,1,0,218,245],[-81,1,0,212,238],[-79,1,0,206,231],[-77,1,0,200,223],[-74,1,0,194,216],[-72,1,0,187,209],[-70,0,0,181,201],[-67,0,0,175,194],[-65,0,0,168,187],[-62,0,0,162,180],[-60,0,0,156,172],[-58,0,0,150,165],[-55,0,0,143,158],[-53,0,0,137,151],[-51,0,0,131,144],[-48,0,0,125,137],[-46,0,0,119,130],[-44,0,0,113,123],[-41,0,0,107,116],[-39,0,0,101,109],[-37,0,0,95,103],[-35,0,0,89,97],[-33,0,0,84,91],[-30,0,0,78,85],[-28,0,0,73,79],[-26,0,0,68,73],[-24,0,0,63,67],[-22,0,0,58,62],[-21,0,0,53,57],[-19,0,0,48,52],[-17,0,0,44,47],[-15,0,0,39,42],[-14,0,0,35,38],[-12,0,0,31,33],[-11,0,0,28,29],[-9,0,0,24,26],[-8,0,0,21,22],[-7,0,0,18,19],[-6,0,0,15,16],[-5,0,0,12,13],[-4,0,0,10,10],[-3,0,0,7,8],[-2,0,0,5,6],[-1,0,0,4,4],[-1,0,0,2,3],[-1,0,0,1,1],[0,0,0,1,1],[0,0,0,0,0],[0,0,0,0,0]]},tw={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,-1,0,-1,0],[0,-1,0,-1,0],[0,-1,0,-1,-1],[0,-2,0,-2,-1],[0,-3,0,-3,-1],[0,-4,0,-4,-2],[0,-5,0,-6,-2],[0,-8,0,-9,-3],[0,-11,0,-13,-4],[0,-16,0,-18,-5],[0,-22,0,-26,-7],[1,-31,0,-34,-8],[1,-37,0,-40,-9],[1,-42,0,-44,-10],[1,-45,0,-46,-10],[1,-48,0,-48,-11],[2,-49,0,-50,-11],[2,-50,0,-50,-11],[2,-51,0,-51,-11],[2,-52,0,-51,-11],[3,-52,0,-52,-11],[3,-52,0,-52,-11],[3,-52,0,-52,-11],[3,-53,0,-52,-10],[3,-53,0,-52,-10],[4,-53,0,-51,-9],[4,-53,0,-51,-7],[4,-53,0,-50,-5],[4,-53,0,-48,-1],[4,-53,0,-46,4],[5,-53,0,-43,12],[5,-53,0,-40,18],[5,-53,0,-39,22],[5,-53,0,-38,24],[5,-53,0,-37,26],[5,-52,0,-36,27],[5,-52,0,-36,27],[5,-52,0,-36,28],[5,-51,0,-35,28],[5,-51,0,-35,28],[5,-50,0,-34,29],[5,-48,0,-33,29],[5,-45,0,-32,29],[5,-41,0,-29,30],[5,-35,0,-26,30],[5,-26,0,-22,31],[5,-12,0,-15,32],[5,7,0,-5,34],[5,20,0,2,36],[5,30,1,7,37],[5,36,1,10,38],[5,40,1,12,38],[5,42,1,14,38],[5,44,1,14,38],[5,45,1,15,38],[5,46,1,15,38],[5,46,1,15,37],[5,47,1,15,36],[4,47,1,15,34],[4,47,1,14,31],[4,47,1,12,27],[4,47,1,10,22],[4,47,1,8,13],[4,47,2,3,1],[4,47,2,-1,-11],[4,47,2,-3,-19],[4,47,2,-5,-25],[4,47,2,-6,-28],[4,47,2,-7,-31],[4,47,3,-8,-33],[4,47,3,-8,-34],[4,46,3,-8,-35],[4,46,3,-8,-35],[4,46,4,-9,-35],[4,46,4,-9,-36],[3,45,4,-9,-36],[3,45,5,-9,-36],[2,44,5,-10,-36],[1,43,5,-10,-37],[0,41,5,-11,-37],[-2,39,5,-11,-37],[-5,36,6,-12,-37],[-8,32,6,-12,-37],[-12,27,6,-12,-37],[-15,20,6,-12,-37],[-20,11,6,-12,-37],[-24,-2,6,-12,-37],[-27,-15,6,-12,-37],[-30,-24,6,-12,-37],[-34,-31,6,-12,-36],[-36,-36,7,-11,-36],[-38,-40,7,-11,-35],[-39,-43,7,-11,-35],[-40,-45,7,-11,-33],[-41,-47,7,-10,-31],[-42,-48,7,-9,-29],[-43,-49,7,-8,-24],[-44,-49,7,-5,-17],[-44,-50,7,-2,-8],[-45,-50,7,1,-1],[-45,-50,7,2,4],[-46,-50,7,4,7],[-46,-51,7,6,9],[-46,-51,7,8,11],[-47,-51,7,11,12],[-47,-51,7,16,14],[-47,-51,6,23,16],[-47,-51,6,28,18],[-47,-51,6,31,19],[-47,-51,6,33,19],[-47,-51,6,34,20],[-47,-51,6,34,20],[-47,-51,6,35,20],[-47,-51,6,35,20],[-47,-51,6,35,20],[-46,-51,6,35,20],[-46,-51,6,35,20],[-46,-50,6,35,20],[-45,-50,6,35,20],[-45,-50,6,35,20],[-44,-49,6,35,20],[-43,-48,6,35,20],[-42,-47,6,35,20],[-41,-46,6,35,20],[-38,-43,6,35,20],[-35,-40,6,35,20],[-32,-36,6,35,20],[-30,-29,6,35,20],[-27,-20,6,34,20],[-23,-8,6,34,20],[-21,9,6,33,20],[-18,21,6,32,19],[-14,30,6,30,19],[-13,36,6,27,18],[-11,41,6,23,17],[-10,44,7,17,16],[-9,47,7,9,14],[-8,48,8,-3,11],[-8,49,8,-11,9],[-7,50,9,-17,8],[-6,51,9,-21,7],[-6,51,9,-24,6],[-5,52,9,-25,6],[-5,52,9,-27,6],[-5,52,9,-27,6],[-4,52,10,-28,5],[-4,52,10,-28,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-4,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,5],[-3,52,10,-29,6],[-3,52,10,-29,6],[-3,51,10,-28,8],[-3,51,10,-27,11],[-3,50,9,-25,18],[-3,49,9,-22,24],[-3,48,9,-21,28],[-3,46,9,-20,29],[-3,43,9,-20,30],[-3,39,9,-20,30],[-3,34,8,-20,30],[-3,26,7,-20,30],[-3,19,6,-20,30],[-3,13,5,-20,30],[-3,9,3,-20,30],[-3,7,2,-20,30],[-3,5,2,-20,30],[-4,3,1,-20,30],[-4,2,1,-20,29],[-4,2,0,-19,29],[-4,1,0,-17,27],[-4,1,0,-12,24],[-3,1,0,-6,16],[-3,0,0,-3,7],[-3,0,0,-1,3],[-3,0,0,-1,1],[-2,0,0,0,1],[-2,0,0,0,0],[-2,0,0,0,0],[-1,0,0,0,0],[-1,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0]]},nw={step_ms:61,frames:[[0,0,0,0,0],[0,0,1,0,0],[0,0,2,0,0],[-1,0,3,0,-1],[-1,0,4,-1,-2],[-1,0,4,-2,-5],[-2,0,5,-4,-10],[-3,0,5,-8,-18],[-5,0,6,-14,-30],[-8,0,6,-23,-47],[-9,0,7,-35,-71],[-10,0,8,-52,-101],[-11,0,10,-77,-141],[-10,0,15,-115,-190],[-11,0,24,-154,-234],[-13,0,34,-179,-263],[-15,0,42,-195,-284],[-18,0,48,-206,-299],[-21,0,53,-212,-309],[-24,0,56,-217,-316],[-26,0,57,-219,-321],[-27,0,58,-221,-323],[-28,0,58,-222,-325],[-26,0,59,-200,-293],[-24,0,58,-177,-261],[-21,0,57,-155,-228],[-18,0,54,-132,-196],[-15,0,49,-110,-163],[-12,0,42,-88,-131],[-9,0,32,-66,-99],[-6,0,19,-45,-66],[-3,0,8,-23,-33],[0,0,0,0,0]]},iw={step_ms:50,frames:[[0,0,0,0,0],[1,0,0,0,-1],[2,0,1,0,-4],[5,0,3,-1,-7],[8,0,5,-1,-8],[10,0,8,-1,-8],[9,0,12,-1,-10],[-2,0,18,-1,-11],[-23,0,24,-1,-11],[-39,0,31,-1,-11],[-56,0,39,-1,-12],[-58,0,46,-1,-12],[-53,0,52,-1,-12],[-48,0,57,-1,-12],[-44,0,61,-1,-12],[-40,0,65,-1,-12],[-38,0,67,-1,-12],[-36,0,68,-1,-12],[-35,0,69,-1,-12],[-33,0,70,0,-12],[-30,0,71,0,-12],[-25,0,72,1,-12],[-19,0,76,4,-11],[-11,0,82,9,-9],[-1,0,86,12,-7],[14,0,91,17,-5],[37,0,104,30,2],[67,0,118,49,13],[97,0,125,60,20],[127,0,129,68,28],[152,0,136,82,46],[170,0,139,93,69],[173,0,141,100,81],[175,0,141,105,92],[182,0,142,115,110],[187,0,142,122,122],[189,0,141,125,128],[189,0,140,127,131],[190,0,138,130,136],[187,0,136,132,139],[182,0,132,133,140],[175,0,128,133,141],[163,0,122,133,141],[151,0,116,133,142],[135,0,109,133,142],[107,0,101,133,142],[73,0,93,133,142],[51,0,86,133,142],[34,0,80,133,142],[14,0,74,133,142],[0,0,70,133,142],[-7,0,59,121,128],[-11,0,48,108,114],[-14,0,39,95,100],[-14,0,31,82,86],[-14,0,22,70,72],[-13,0,15,56,58],[-10,0,10,42,44],[-5,0,8,28,29],[-3,0,3,14,14],[0,0,0,0,0]]},sw={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,-1,0,1],[-3,0,-1,1,4],[-7,0,-2,2,9],[-12,0,-4,4,17],[-21,0,-5,8,30],[-32,0,-7,15,47],[-46,0,-10,24,70],[-62,0,-12,36,96],[-79,0,-14,50,126],[-97,0,-17,65,156],[-114,0,-21,79,186],[-129,0,-26,93,213],[-142,0,-33,105,236],[-152,0,-41,115,254],[-160,0,-52,123,269],[-167,0,-65,128,279],[-170,0,-79,131,285],[-172,0,-92,132,288],[-172,0,-103,132,287],[-171,0,-113,131,285],[-169,0,-120,128,281],[-165,0,-125,124,273],[-159,0,-128,118,262],[-151,0,-131,109,247],[-142,0,-133,98,228],[-130,0,-135,86,206],[-117,0,-136,72,182],[-105,0,-138,59,159],[-95,0,-139,49,141],[-87,0,-140,40,126],[-81,0,-141,34,114],[-77,0,-142,30,106],[-75,0,-142,29,103],[-75,0,-142,29,103],[-75,0,-142,29,103],[-75,0,-142,29,104],[-76,0,-142,29,105],[-77,0,-141,30,106],[-79,0,-141,31,109],[-82,0,-140,35,116],[-88,0,-138,40,127],[-96,0,-136,48,141],[-106,0,-134,59,160],[-118,0,-132,72,183],[-132,0,-129,87,209],[-145,0,-127,102,235],[-156,0,-124,114,257],[-165,0,-121,124,274],[-172,0,-117,133,288],[-178,0,-111,139,299],[-182,0,-104,145,308],[-185,0,-94,149,315],[-187,0,-81,154,321],[-189,0,-67,158,326],[-190,0,-53,162,331],[-190,0,-40,165,334],[-190,0,-29,168,335],[-189,0,-20,170,335],[-188,0,-13,171,335],[-186,0,-7,170,333],[-184,0,-3,169,331],[-181,0,-1,167,326],[-177,0,1,163,318],[-172,0,3,157,307],[-164,0,4,149,293],[-155,0,5,139,275],[-145,0,7,128,256],[-135,0,8,118,237],[-115,0,8,99,202],[-97,0,8,82,169],[-80,0,7,67,140],[-65,0,7,54,113],[-52,0,6,43,90],[-41,0,5,34,71],[-31,0,4,25,53],[-20,0,3,17,35],[-10,0,1,8,18],[0,0,0,0,0]]},aw={step_ms:50,frames:[[0,0,0,0,0],[1,0,0,-3,2],[3,0,0,-7,3],[5,0,0,-10,4],[8,0,0,-14,5],[12,0,0,-17,5],[15,0,0,-20,4],[18,0,0,-23,4],[20,0,0,-26,3],[22,0,0,-29,1],[24,-1,0,-32,-1],[26,-1,0,-34,-3],[27,-1,0,-37,-6],[29,-1,0,-39,-8],[30,-1,0,-41,-11],[31,-1,0,-43,-15],[32,-1,0,-46,-18],[33,-1,0,-50,-22],[34,-1,0,-53,-26],[35,-1,0,-54,-30],[35,-1,0,-54,-34],[36,-1,0,-55,-39],[36,-1,0,-57,-43],[36,-1,0,-58,-48],[36,-1,0,-59,-53],[35,-1,0,-59,-58],[35,-1,0,-59,-63],[34,0,0,-60,-68],[33,0,0,-60,-74],[32,0,0,-60,-79],[30,0,0,-60,-85],[28,0,0,-59,-90],[25,0,0,-58,-94],[22,0,0,-56,-99],[18,0,0,-54,-105],[12,0,0,-52,-112],[5,0,0,-50,-120],[-4,0,0,-46,-130],[-12,0,0,-43,-142],[-20,0,0,-39,-155],[-27,1,0,-35,-167],[-35,1,0,-30,-179],[-42,1,0,-26,-190],[-50,1,1,-20,-201],[-58,1,1,-15,-211],[-65,1,1,-10,-220],[-73,1,1,-5,-229],[-82,1,1,-1,-237],[-91,1,1,3,-245],[-100,1,1,7,-253],[-112,1,1,10,-262],[-123,1,1,12,-270],[-131,1,1,14,-278],[-137,1,1,16,-286],[-141,1,1,18,-292],[-145,1,1,20,-298],[-148,1,1,22,-303],[-151,1,1,24,-307],[-153,2,1,25,-309],[-154,2,1,26,-312],[-155,2,1,28,-315],[-156,2,1,30,-318],[-157,2,1,32,-321],[-157,2,1,33,-323],[-157,2,1,35,-325],[-156,2,1,37,-327],[-156,2,1,39,-329],[-155,2,1,40,-331],[-154,2,1,42,-332],[-152,2,1,43,-333],[-151,2,1,44,-333],[-149,2,1,46,-333],[-147,2,1,47,-333],[-144,2,1,48,-333],[-141,2,1,48,-332],[-138,2,1,49,-331],[-134,2,1,50,-330],[-129,2,1,51,-329],[-124,2,1,51,-328],[-118,2,1,52,-327],[-111,2,1,53,-326],[-100,2,1,53,-324],[-90,2,1,54,-323],[-82,2,1,54,-322],[-75,2,1,54,-320],[-68,2,1,55,-319],[-62,2,1,54,-316],[-56,2,1,54,-314],[-51,2,1,54,-311],[-45,2,1,53,-309],[-40,3,1,52,-307],[-36,2,1,46,-274],[-33,2,1,40,-242],[-29,2,1,34,-211],[-26,2,1,29,-180],[-22,1,0,23,-149],[-18,1,0,18,-119],[-14,1,0,14,-90],[-10,0,0,9,-60],[-5,0,0,4,-30],[0,0,0,0,0]]},rw={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[0,0,0,0,0],[-1,0,0,1,-3],[-4,0,0,3,-11],[-9,0,0,7,-24],[-17,0,0,13,-42],[-26,0,0,20,-62],[-37,0,0,30,-84],[-49,0,0,41,-107],[-63,0,0,53,-129],[-77,0,0,67,-149],[-92,0,0,82,-167],[-108,0,0,98,-181],[-123,0,0,114,-191],[-137,0,0,131,-197],[-151,0,0,146,-200],[-162,0,0,160,-200],[-173,0,0,172,-198],[-181,0,0,183,-195],[-187,0,0,190,-192],[-190,0,0,195,-190],[-172,0,0,177,-170],[-153,0,0,157,-151],[-134,0,0,138,-132],[-115,0,0,118,-114],[-96,0,0,98,-95],[-77,0,0,79,-76],[-57,0,0,59,-57],[-38,0,0,39,-38],[-19,0,0,20,-19],[0,0,0,0,0]]},ow={step_ms:50,frames:[[0,0,0,0,0],[0,0,0,0,0],[1,0,0,0,0],[2,0,1,0,0],[2,0,1,0,0],[4,0,3,0,0],[6,0,4,0,0],[9,0,7,0,0],[16,0,11,0,0],[24,0,17,0,0],[35,0,24,0,0],[56,0,34,0,0],[91,0,46,0,0],[120,0,58,0,0],[144,0,73,0,0],[149,0,87,0,0],[157,0,101,0,0],[163,0,110,0,0],[170,0,119,0,0],[175,0,126,0,0],[179,0,131,0,0],[183,0,134,0,0],[186,0,136,0,0],[188,0,138,0,0],[189,0,139,0,0],[190,0,140,0,0],[190,0,140,0,0],[190,0,141,-1,-1],[187,0,141,-1,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[186,0,142,-2,-2],[185,0,141,-2,-2],[184,0,140,-2,-3],[181,0,139,-3,-4],[178,0,137,-4,-4],[174,0,134,-4,-5],[168,0,130,-8,-9],[157,0,125,-15,-18],[148,0,121,-19,-23],[133,0,115,-28,-32],[112,0,109,-48,-50],[103,0,102,-59,-59],[97,0,98,-63,-62],[93,0,93,-68,-64],[92,0,90,-73,-67],[92,0,87,-78,-70],[92,0,85,-80,-71],[79,0,73,-72,-64],[67,0,62,-65,-57],[55,0,51,-57,-50],[44,0,41,-49,-43],[35,0,32,-40,-36],[26,0,24,-32,-28],[18,0,16,-24,-21],[11,0,10,-16,-14],[6,0,5,-8,-7],[0,0,0,0,0]]},lw={step_ms:92,frames:[[0,0,0,0,0],[-3,2,-2,14,55],[-4,3,-2,20,76],[-4,3,-3,26,93],[-3,4,-3,31,105],[-2,4,-3,35,110],[0,5,-4,39,112],[3,5,-4,42,110],[5,5,-4,45,107],[8,5,-4,47,104],[11,6,-4,49,99],[14,6,-3,51,95],[18,6,-3,53,91],[21,6,-3,54,87],[24,6,-3,55,83],[27,7,-3,56,80],[30,7,-3,57,76],[32,7,-3,58,72],[35,7,-3,59,68],[38,7,-3,59,64],[40,7,-3,60,61],[43,8,-3,61,57],[45,8,-3,61,53],[48,8,-3,62,49],[50,8,-3,63,45],[53,8,-3,63,40],[55,8,-3,64,36],[57,9,-3,64,32],[59,9,-3,65,28],[60,9,-3,65,23],[62,9,-3,66,19],[64,9,-2,66,14],[66,9,-2,67,9],[67,9,-2,67,5],[69,9,-2,68,0],[70,9,-2,69,-5],[72,10,-2,69,-10],[73,10,-2,70,-16],[75,10,-2,71,-21],[76,10,-2,72,-26],[78,10,-2,72,-32],[79,10,-2,73,-37],[80,10,-2,74,-43],[82,10,-2,75,-49],[83,10,-2,76,-54],[84,11,-2,77,-60],[85,11,-2,78,-65],[86,11,-2,80,-71],[87,11,-2,81,-76],[89,11,-2,82,-82],[90,11,-2,84,-88],[91,11,-2,85,-92],[91,11,-2,87,-97],[92,11,-2,89,-101],[93,11,-1,90,-106],[94,12,-1,92,-110],[95,12,-1,94,-115],[95,12,-1,96,-119],[96,12,-1,98,-124],[97,12,-1,101,-128],[98,12,-1,103,-133],[98,12,-1,105,-137],[99,12,-1,108,-142],[100,13,-1,110,-146],[100,13,-1,112,-150],[101,13,-1,115,-155],[102,13,-1,117,-159],[102,13,0,120,-163],[103,13,0,122,-167],[104,13,0,124,-172],[105,13,0,126,-176],[105,13,0,129,-180],[106,13,0,131,-184],[106,14,0,133,-188],[107,14,0,135,-191],[107,14,0,137,-194],[108,14,0,138,-198],[108,14,0,140,-201],[109,14,0,142,-204],[109,14,0,144,-207],[109,14,1,146,-210],[110,14,1,147,-212],[110,14,1,149,-215],[110,14,1,151,-217],[111,14,1,152,-220],[111,13,0,153,-222],[111,13,0,152,-224],[111,13,0,149,-225],[111,12,0,144,-226],[111,11,-1,135,-227],[111,10,-1,123,-227],[110,9,-1,109,-226],[108,8,-2,93,-228],[107,7,-2,76,-220],[99,6,-3,59,-186],[85,5,-3,45,-117],[64,5,-4,33,-43],[35,4,-4,26,-9],[7,4,-4,23,5],[0,0,0,0,0]]},cw={step_ms:50,frames:[[0,0,0,0,0],[-1,0,0,0,1],[-2,0,0,-1,1],[-2,0,0,0,3],[-3,0,0,1,3],[-5,0,0,1,3],[-6,0,0,0,2],[-7,0,0,-1,1],[-7,0,0,-2,0],[-6,0,0,1,3],[-3,0,0,12,14],[5,0,0,30,32],[18,0,0,53,56],[32,0,0,79,83],[44,0,0,104,110],[53,0,0,130,135],[64,0,0,155,159],[78,0,0,182,181],[90,0,0,210,200],[97,0,0,236,213],[98,0,0,248,219],[97,0,0,248,210],[91,0,0,246,189],[82,0,0,233,159],[68,0,0,208,123],[51,0,0,180,85],[33,0,0,158,48],[24,0,0,142,14],[30,0,0,132,-12],[39,0,0,124,-22],[43,0,0,113,-21],[30,0,0,89,-29],[27,0,0,59,-35],[48,0,0,25,-38],[61,0,0,-4,-38],[59,0,0,-24,-33],[53,0,0,-36,-25],[48,0,0,-36,-17],[43,0,0,-24,-9],[30,0,0,-8,-3],[0,0,0,0,0],[-1,0,0,0,1],[-2,0,0,-1,1],[-2,0,0,0,3],[-3,0,0,1,3],[-5,0,0,1,3],[-6,0,0,0,2],[-7,0,0,-1,1],[-7,0,0,-2,0],[-6,0,0,1,3],[-3,0,0,12,14],[5,0,0,30,32],[18,0,0,53,56],[32,0,0,79,83],[44,0,0,104,110],[53,0,0,130,135],[64,0,0,155,159],[78,0,0,182,181],[90,0,0,210,200],[97,0,0,236,213],[98,0,0,248,219],[97,0,0,248,210],[91,0,0,246,189],[82,0,0,233,159],[68,0,0,208,123],[51,0,0,180,85],[33,0,0,158,48],[24,0,0,142,14],[30,0,0,132,-12],[39,0,0,124,-22],[43,0,0,113,-21],[30,0,0,89,-29],[27,0,0,59,-35],[48,0,0,25,-38],[61,0,0,-4,-38],[59,0,0,-24,-33],[53,0,0,-36,-25],[48,0,0,-36,-17],[43,0,0,-24,-9],[30,0,0,-8,-3],[0,0,0,0,0]]},hw={step_ms:50,frames:[[0,0,0,0,0],[0,-1,0,-1,0],[0,-1,-1,-2,-1],[0,-2,-1,-3,-1],[0,-3,-1,-5,-2],[1,-5,-2,-7,-3],[1,-6,-3,-9,-3],[1,-8,-3,-11,-4],[1,-10,-4,-13,-5],[1,-12,-5,-15,-6],[1,-14,-6,-18,-7],[2,-16,-7,-20,-8],[2,-19,-8,-23,-9],[2,-21,-9,-25,-10],[2,-24,-11,-28,-10],[2,-27,-12,-30,-11],[3,-30,-13,-33,-12],[3,-34,-15,-35,-13],[3,-37,-16,-37,-13],[3,-41,-18,-38,-14],[3,-45,-20,-40,-14],[3,-49,-21,-41,-14],[3,-53,-23,-41,-14],[3,-58,-25,-42,-14],[3,-63,-27,-42,-14],[4,-68,-29,-41,-14],[4,-73,-31,-40,-14],[4,-78,-32,-39,-13],[4,-84,-34,-37,-12],[4,-90,-36,-35,-12],[4,-96,-38,-32,-11],[4,-103,-40,-28,-9],[4,-109,-43,-23,-8],[4,-116,-45,-18,-6],[4,-123,-48,-12,-4],[4,-130,-51,-6,-2],[5,-137,-54,2,0],[5,-144,-58,10,2],[6,-151,-62,19,5],[6,-158,-66,29,8],[7,-163,-72,38,11],[8,-168,-77,47,14],[9,-172,-82,56,18],[10,-175,-87,65,21],[11,-178,-91,72,25],[11,-181,-96,80,28],[12,-183,-100,87,32],[13,-185,-103,93,35],[14,-186,-107,99,38],[15,-187,-110,104,42],[15,-188,-113,109,44],[16,-189,-115,113,47],[17,-189,-117,117,50],[17,-190,-119,120,52],[17,-190,-120,123,53],[18,-191,-121,125,55],[18,-191,-122,127,56],[18,-191,-123,128,57],[18,-191,-123,128,57],[18,-191,-123,128,57],[18,-191,-122,127,56],[18,-190,-122,126,56],[17,-190,-121,125,55],[17,-189,-120,124,54],[16,-188,-118,122,53],[16,-188,-117,120,52],[15,-186,-115,117,50],[15,-185,-113,114,49],[14,-184,-111,111,47],[13,-182,-109,108,45],[12,-180,-106,104,44],[11,-178,-103,100,42],[11,-176,-101,96,40],[10,-173,-98,92,38],[9,-171,-95,88,36],[8,-167,-92,83,34],[7,-164,-89,79,32],[6,-161,-85,74,30],[6,-157,-82,69,28],[5,-154,-79,65,26],[5,-149,-76,61,24],[4,-145,-73,56,22],[3,-141,-70,53,21],[3,-136,-68,49,19],[3,-132,-65,45,18],[2,-127,-62,42,17],[2,-123,-60,40,16],[2,-119,-57,37,15],[1,-114,-55,35,14],[1,-110,-53,34,14],[1,-106,-51,33,13],[1,-102,-49,32,13],[0,-98,-47,31,13],[0,-95,-44,31,13],[0,-91,-42,31,13],[0,-87,-41,32,13],[-1,-83,-39,33,14],[-1,-79,-37,34,14],[-1,-76,-36,35,15],[-1,-72,-34,36,16],[-2,-69,-32,38,16],[-2,-65,-31,40,17],[-2,-62,-29,42,18],[-3,-59,-28,44,20],[-3,-56,-26,47,21],[-3,-53,-25,49,22],[-4,-50,-24,52,24],[-4,-47,-22,55,25],[-4,-44,-21,57,26],[-5,-41,-20,60,28],[-5,-38,-18,63,30],[-5,-35,-17,66,31],[-6,-33,-16,69,33],[-6,-30,-14,72,34],[-6,-28,-13,74,36],[-7,-25,-12,77,37],[-7,-23,-11,80,39],[-7,-20,-10,82,40],[-7,-18,-9,85,42],[-8,-15,-7,87,43],[-8,-13,-6,89,44],[-8,-11,-5,91,46],[-8,-9,-4,93,47],[-9,-6,-3,94,48],[-9,-4,-2,96,49],[-9,-2,-1,97,49],[-9,0,0,98,50],[-9,2,1,99,50],[-9,4,2,99,50],[-9,7,3,99,50],[-9,9,4,99,50],[-9,11,5,98,50],[-9,13,6,98,50],[-9,15,7,97,49],[-9,17,9,96,48],[-9,19,10,94,48],[-8,21,11,93,47],[-8,24,12,91,46],[-8,26,13,89,45],[-8,28,14,87,43],[-7,30,15,85,42],[-7,33,16,82,41],[-7,35,17,80,39],[-6,37,18,77,38],[-6,40,19,75,37],[-6,42,20,72,35],[-6,44,22,69,34],[-5,47,23,67,32],[-5,49,24,64,31],[-5,52,25,61,29],[-4,55,26,58,28],[-4,57,27,56,26],[-4,60,29,53,25],[-3,63,30,51,24],[-3,65,31,48,22],[-3,68,33,46,21],[-2,71,34,43,20],[-2,74,35,41,19],[-2,77,37,39,18],[-2,80,38,37,17],[-1,84,39,36,16],[-1,87,41,34,16],[-1,90,42,33,15],[-1,94,44,32,14],[0,97,45,31,14],[0,100,47,30,14],[0,103,49,30,14],[0,107,51,30,13],[1,111,53,30,13],[1,114,54,31,14],[1,118,56,31,14],[1,107,50,27,12],[1,94,44,23,10],[1,82,39,19,9],[0,71,33,15,7],[0,59,27,12,6],[0,48,21,9,4],[0,36,16,7,3],[0,24,11,4,2],[0,12,5,2,1],[0,0,0,0,0]]},dw={step_ms:50,frames:[[0,0,0,0,0],[-2,0,-14,1,2],[-4,0,-28,2,4],[-6,0,-42,2,5],[-7,0,-56,3,6],[-8,0,-69,3,6],[-9,0,-82,2,6],[-9,0,-94,2,6],[-9,0,-105,2,5],[-10,0,-116,2,4],[-10,0,-125,1,3],[-10,0,-134,1,3],[-10,0,-141,1,2],[-11,0,-142,1,2],[-11,0,-142,1,2],[-11,0,-141,1,2],[-11,0,-138,1,3],[-12,0,-134,1,5],[-12,0,-129,2,6],[-13,0,-122,2,9],[-13,0,-115,3,11],[-13,0,-106,4,14],[-14,0,-95,4,16],[-14,0,-83,5,20],[-14,0,-71,6,24],[-15,0,-57,6,27],[-15,0,-42,7,28],[-15,0,-27,7,29],[-14,0,-12,8,29],[-14,0,5,8,27],[-13,0,21,9,25],[-12,0,37,9,22],[-12,0,57,8,19],[-10,0,69,7,15],[-9,0,80,5,10],[-8,0,90,3,6],[-6,0,99,1,1],[-5,0,107,-2,-3],[-4,0,114,-4,-8],[-2,0,119,-7,-13],[0,0,124,-10,-17],[3,0,127,-13,-22],[5,0,127,-16,-26],[7,0,127,-19,-30],[8,0,126,-21,-34],[10,0,125,-23,-36],[11,0,122,-24,-38],[11,0,119,-24,-38],[10,0,114,-23,-38],[10,0,107,-22,-36],[9,0,98,-19,-35],[7,0,87,-16,-31],[5,0,75,-12,-27],[3,0,61,-8,-23],[0,0,46,-5,-19],[-1,0,30,-2,-15],[-3,0,14,0,-12],[-4,0,-4,2,-10],[-5,0,-21,3,-8],[-5,0,-37,2,-8],[-5,0,-51,2,-9],[-4,0,-64,1,-9],[-4,0,-74,0,-11],[-3,0,-82,-1,-12],[-2,0,-89,-3,-15],[-1,0,-93,-4,-17],[0,0,-96,-6,-19],[1,0,-98,-7,-21],[2,0,-98,-8,-23],[3,0,-97,-9,-24],[3,0,-95,-9,-24],[3,0,-91,-9,-24],[2,0,-87,-7,-22],[1,0,-82,-6,-20],[-1,0,-76,-3,-17],[-2,0,-71,-1,-13],[-4,0,-66,1,-9],[-7,0,-61,4,-4],[-9,0,-56,6,0],[-11,0,-50,8,5],[-13,0,-43,9,10],[-15,0,-35,10,14],[-17,0,-24,11,18],[-18,0,-12,11,21],[-19,0,3,10,23],[-19,0,18,10,23],[-19,0,33,9,23],[-18,0,47,8,23],[-18,0,61,7,23],[-17,0,73,6,22],[-17,0,83,5,20],[-16,0,92,4,18],[-15,0,99,4,17],[-14,0,106,3,14],[-13,0,111,2,12],[-12,0,116,1,10],[-11,0,121,0,8],[-10,0,125,-1,6],[-9,0,128,-2,3],[-8,0,131,-3,1],[-7,0,134,-4,-1],[-6,0,136,-5,-3],[-5,0,139,-6,-5],[-4,0,141,-7,-7],[-3,0,142,-8,-9],[-2,0,142,-9,-11],[-2,0,142,-10,-12],[-1,0,141,-10,-13],[-1,0,140,-10,-14],[-1,0,137,-10,-14],[-1,0,133,-9,-13],[-2,0,128,-8,-12],[-3,0,122,-6,-10],[-4,0,115,-4,-7],[-6,0,108,-2,-4],[-8,0,101,0,0],[-10,0,94,2,4],[-12,0,86,4,8],[-14,0,76,6,13],[-16,0,66,7,17],[-18,0,53,8,22],[-19,0,40,8,25],[-21,0,25,8,28],[-22,0,9,8,31],[-22,0,-6,8,32],[-22,0,-21,8,33],[-22,0,-34,8,33],[-22,0,-46,8,32],[-22,0,-56,8,30],[-21,0,-64,8,28],[-20,0,-71,8,26],[-19,0,-77,8,23],[-18,0,-81,8,20],[-16,0,-83,8,18],[-15,0,-83,8,15],[-14,0,-83,8,13],[-13,0,-83,8,10],[-12,0,-83,7,8],[-12,0,-82,7,6],[-11,0,-82,6,4],[-10,0,-80,6,3],[-10,0,-77,6,2],[-10,0,-72,6,2],[-10,0,-66,7,3],[-11,0,-58,8,5],[-12,0,-51,9,8],[-12,0,-43,10,11],[-13,0,-34,10,15],[-13,0,-25,11,18],[-14,0,-15,11,20],[-14,0,-2,10,22],[-14,0,9,9,22],[-14,0,20,8,22],[-13,0,29,7,21],[-13,0,39,7,20],[-13,0,48,6,19],[-12,0,57,5,18],[-12,0,65,4,16],[-11,0,73,3,14],[-10,0,80,2,11],[-9,0,86,1,8],[-9,0,92,0,4],[-8,0,96,-1,0],[-7,0,100,-2,-3],[-6,0,103,-3,-6],[-6,0,106,-4,-9],[-5,0,108,-5,-11],[-4,0,109,-5,-13],[-4,0,109,-6,-14],[-3,0,115,-6,-15],[-2,0,121,-7,-17],[-3,0,111,-7,-16],[-3,0,101,-6,-15],[-3,0,90,-5,-14],[-3,0,79,-4,-12],[-3,0,67,-3,-10],[-3,0,54,-2,-8],[-3,0,41,-1,-5],[-2,0,28,-1,-3],[-1,0,14,0,-1],[0,0,0,0,0]]},uw={step_ms:50,frames:[[0,0,0,0,0],[-5,0,0,7,-1],[-8,0,0,12,0],[-12,0,0,14,2],[-20,0,0,10,11],[-30,0,0,-1,23],[-40,0,0,-8,45],[-49,0,0,-13,58],[-56,0,0,-17,73],[-62,0,0,-24,87],[-67,0,0,-35,99],[-73,0,0,-51,122],[-77,0,0,-62,131],[-76,0,0,-75,142],[-76,0,0,-79,142],[-75,0,0,-79,139],[-72,0,-1,-76,135],[-67,0,-1,-67,125],[-58,0,-1,-51,105],[-47,0,-1,-29,91],[-35,0,0,-6,64],[-29,0,0,6,57],[-23,0,0,15,49],[-13,0,0,30,27],[-2,0,1,46,17],[5,0,1,54,10],[8,0,2,53,11],[10,0,2,53,14],[10,0,2,50,19],[10,0,3,46,24],[6,0,3,35,45],[-1,0,4,22,58],[-11,0,4,6,82],[-20,0,5,-9,97],[-26,0,6,-18,108],[-31,0,6,-25,119],[-40,0,7,-37,130],[-50,0,8,-51,144],[-60,0,9,-63,152],[-67,0,9,-68,158],[-71,0,10,-68,158],[-73,0,10,-66,157],[-74,0,10,-62,155],[-74,0,11,-51,150],[-72,0,10,-37,138],[-66,0,9,-19,128],[-60,0,9,-2,113],[-55,0,8,11,103],[-49,0,7,22,93],[-42,0,7,33,83],[-33,0,6,47,69],[-22,0,5,59,49],[-12,0,4,67,38],[-8,0,4,69,26],[-5,0,3,70,19],[0,0,3,70,9],[3,0,3,71,4],[1,0,2,70,4],[-2,0,2,70,5],[-6,0,2,69,8],[-11,0,2,68,13],[-18,0,2,65,23],[-29,0,3,57,32],[-41,0,4,44,51],[-54,0,4,26,65],[-65,0,5,7,82],[-73,0,5,-7,93],[-78,0,5,-20,103],[-83,0,5,-33,112],[-89,0,5,-51,123],[-93,0,5,-67,135],[-94,0,5,-79,140],[-94,0,4,-84,144],[-93,0,4,-85,145],[-89,0,3,-84,144],[-82,0,1,-81,142],[-70,0,0,-71,137],[-57,0,-1,-58,125],[-46,0,-2,-47,117],[-40,0,-3,-41,109],[-32,0,-3,-33,97],[-18,0,-4,-18,85],[-7,0,-5,-4,64],[2,0,-5,10,50],[8,0,-5,23,30],[8,0,-5,34,21],[7,0,-5,41,14],[6,0,-5,48,7],[3,0,-5,55,4],[-3,0,-4,63,3],[-12,0,-4,67,5],[-21,0,-3,67,13],[-29,0,-3,65,21],[-38,0,-2,62,29],[-47,0,-2,51,39],[-55,0,-2,36,58],[-61,0,-2,21,73],[-66,0,-2,7,86],[-69,0,-2,-7,98],[-71,0,-2,-21,111],[-71,0,-2,-37,125],[-67,0,-3,-54,140],[-58,0,-4,-68,147],[-50,0,-5,-75,149],[-43,0,-5,-77,149],[-35,0,-5,-76,144],[-27,0,-6,-72,138],[-20,0,-6,-67,132],[-13,0,-6,-60,125],[-6,0,-7,-51,118],[-2,0,-7,-40,111],[2,0,-7,-29,99],[5,0,-6,-15,78],[6,0,-6,0,58],[7,0,-6,16,46],[4,0,-6,34,32],[-2,0,-6,49,18],[-7,0,-6,61,13],[-11,0,-6,67,10],[-19,0,-5,70,9],[-31,0,-5,69,14],[-43,0,-4,68,28],[-52,0,-3,59,44],[-58,0,-3,43,56],[-63,0,-2,29,66],[-67,0,-2,17,79],[-69,0,-2,3,90],[-69,0,-2,-17,107],[-69,0,-1,-36,120],[-67,0,-1,-49,126],[-62,0,-1,-57,133],[-55,0,-2,-64,138],[-48,0,-2,-70,139],[-39,0,-2,-74,140],[-26,0,-3,-71,135],[-10,0,-3,-66,127],[3,0,-3,-60,120],[7,0,-4,-54,109],[9,0,-4,-42,102],[10,0,-4,-24,86],[10,0,-4,-4,64],[9,0,-4,16,45],[7,0,-4,34,33],[3,0,-4,50,26],[-3,0,-4,63,16],[-10,0,-4,71,6],[-20,0,-4,75,3],[-30,0,-4,78,3],[-40,0,-4,78,8],[-49,0,-4,72,18],[-55,0,-4,61,29],[-57,0,-4,60,26],[-57,0,-3,56,24],[-56,0,-3,49,24],[-54,0,-2,43,26],[-51,0,-2,36,26],[-46,0,-1,30,25],[-38,0,-1,23,22],[-29,0,0,16,17],[-16,0,0,8,10],[0,0,0,0,0]]},fw={step_ms:50,frames:[[0,0,0,0,0],[-3,0,1,1,-1],[-5,0,3,6,-5],[-2,0,7,20,-16],[1,0,10,33,-25],[12,0,14,54,-40],[35,0,22,88,-66],[46,0,26,110,-84],[50,0,27,118,-94],[65,0,32,119,-102],[98,0,44,112,-110],[127,0,55,94,-101],[141,0,60,81,-90],[147,0,66,65,-73],[154,0,75,36,-44],[145,0,82,17,-24],[140,0,85,12,-16],[136,0,86,11,-15],[123,0,87,8,-11],[94,0,91,2,-5],[77,0,93,0,-4],[64,0,94,-1,-4],[39,0,95,-3,-3],[24,0,94,-3,-4],[20,0,94,-2,-5],[19,0,94,-1,-5],[19,0,92,1,-7],[23,0,89,10,-12],[28,0,87,20,-19],[37,0,84,39,-33],[59,0,77,70,-59],[87,0,68,92,-85],[99,0,64,99,-96],[103,0,63,101,-100],[116,0,58,102,-110],[141,0,42,84,-124],[154,0,34,66,-123],[156,0,28,59,-116],[155,0,13,64,-89],[137,0,2,50,-52],[127,0,-2,41,-36],[122,0,-3,38,-31],[106,0,-4,37,-30],[70,0,-5,34,-25],[38,0,-5,17,-12],[24,0,-5,14,-9],[15,0,-3,12,-8],[3,0,0,10,-6],[2,0,2,10,-7],[2,0,3,10,-7],[2,0,7,12,-7],[10,0,14,25,-16],[27,0,21,48,-32],[40,0,25,62,-43],[52,0,27,74,-52],[67,0,31,90,-66],[83,0,35,101,-80],[97,0,38,103,-89],[116,0,42,104,-96],[145,0,50,86,-103],[162,0,59,70,-99],[165,0,65,64,-96],[165,0,70,63,-93],[160,0,76,59,-86],[151,0,82,55,-77],[142,0,87,54,-70],[124,0,93,53,-58],[91,0,100,40,-39],[59,0,105,23,-26],[42,0,106,14,-19],[33,0,107,9,-15],[26,0,107,2,-11],[17,0,108,-3,-7],[9,0,107,-4,-7],[9,0,106,-4,-7],[11,0,105,-3,-7],[23,0,101,2,-9],[37,0,97,8,-13],[46,0,94,15,-16],[56,0,92,23,-20],[78,0,87,36,-30],[114,0,78,52,-44],[133,0,73,59,-52],[150,0,67,60,-61],[177,0,56,59,-79],[189,0,49,59,-87],[190,0,44,60,-88],[190,0,37,60,-90],[187,0,27,63,-91],[168,0,15,72,-89],[154,0,10,83,-87],[136,0,8,91,-84],[98,0,2,96,-75],[74,0,-1,92,-68],[61,0,-2,86,-63],[49,0,-3,79,-57],[31,0,-6,62,-44],[8,0,-9,34,-24],[-1,0,-10,13,-10],[-5,0,-10,0,-2],[-8,0,-11,-10,5],[-3,0,-11,-15,8],[1,0,-10,-17,9],[3,0,-10,-18,9],[12,0,-9,-18,11],[36,0,-6,-19,14],[51,0,-5,-18,14],[66,0,-2,-12,12],[99,0,4,6,0],[128,0,9,24,-17],[141,0,10,29,-23],[144,0,11,33,-27],[150,0,15,48,-44],[160,0,22,68,-78],[160,0,25,69,-100],[158,0,32,69,-116],[144,0,47,69,-140],[121,0,64,87,-146],[111,0,71,96,-146],[107,0,75,99,-145],[94,0,85,100,-142],[66,0,105,101,-120],[52,0,114,99,-109],[42,0,119,90,-104],[22,0,131,69,-84],[8,0,138,42,-59],[3,0,140,32,-50],[2,0,141,31,-49],[1,0,142,19,-39],[3,0,143,-20,-11],[15,0,142,-27,-6],[4,0,133,-32,8],[1,0,123,-36,20],[15,0,109,-32,27],[12,0,98,-30,35],[-1,0,89,-30,42],[-3,0,76,-21,42],[14,0,56,-1,24],[23,0,33,6,5],[16,0,18,3,1],[0,0,0,0,0]]},pw={step_ms:53,frames:[[0,0,0,0,0],[-1,0,-1,-1,5],[-2,0,-3,-4,16],[-3,0,-5,-6,27],[-4,0,-7,-9,39],[-6,0,-9,-12,53],[-8,0,-13,-15,69],[-11,0,-17,-18,87],[-13,0,-21,-21,105],[-15,0,-26,-23,122],[-17,0,-32,-25,137],[-19,0,-38,-27,152],[-20,0,-45,-27,163],[-20,0,-53,-27,171],[-21,0,-60,-26,178],[-21,0,-67,-25,180],[-21,0,-74,-24,178],[-20,0,-80,-22,175],[-20,0,-86,-20,171],[-19,0,-90,-19,163],[-19,0,-94,-17,155],[-17,0,-97,-15,147],[-16,0,-100,-14,137],[-15,0,-101,-12,131],[-15,0,-101,-12,124],[-14,0,-101,-12,120],[-14,0,-100,-12,118],[-14,0,-99,-12,120],[-15,0,-97,-13,126],[-16,0,-94,-15,137],[-18,0,-90,-17,151],[-20,0,-86,-20,167],[-22,0,-81,-22,186],[-24,0,-75,-24,204],[-26,0,-68,-26,222],[-28,0,-59,-27,237],[-29,0,-48,-28,249],[-29,0,-36,-28,257],[-29,0,-24,-29,257],[-29,0,-11,-29,258],[-29,0,1,-29,252],[-28,0,13,-29,242],[-26,0,23,-28,230],[-24,0,31,-27,214],[-22,0,39,-25,197],[-20,0,46,-23,178],[-19,0,52,-20,159],[-16,0,58,-17,139],[-13,0,63,-14,118],[-11,0,67,-11,98],[-8,0,71,-6,79],[-6,0,73,-2,58],[-4,0,75,2,38],[-2,0,75,6,20],[1,0,75,10,3],[3,0,75,12,-12],[4,0,74,15,-23],[4,0,72,17,-31],[4,0,70,16,-30],[4,0,67,15,-29],[4,0,63,13,-24],[3,0,57,11,-15],[1,0,50,6,-1],[-1,0,43,1,16],[-4,0,34,-5,35],[-6,0,25,-10,53],[-8,0,15,-13,69],[-10,0,4,-16,83],[-12,0,-6,-19,92],[-12,0,-17,-20,98],[-12,0,-27,-19,98],[-12,0,-36,-19,97],[-12,0,-44,-18,94],[-11,0,-50,-16,88],[-10,0,-55,-14,80],[-8,0,-59,-12,71],[-8,0,-62,-11,61],[-6,0,-64,-9,52],[-5,0,-65,-7,42],[-4,0,-65,-5,35],[-4,0,-65,-4,30],[-3,0,-63,-4,29],[-4,0,-61,-5,31],[-4,0,-58,-6,37],[-6,0,-55,-9,48],[-8,0,-52,-12,61],[-10,0,-49,-14,78],[-12,0,-45,-18,95],[-14,0,-42,-21,114],[-17,0,-39,-24,135],[-19,0,-36,-27,155],[-21,0,-31,-29,174],[-23,0,-26,-30,193],[-25,0,-19,-31,209],[-26,0,-11,-31,222],[-27,0,-3,-31,231],[-27,0,7,-30,233],[-27,0,16,-29,234],[-27,0,26,-28,234],[-26,0,34,-26,233],[-26,0,41,-25,227],[-25,0,48,-24,220],[-24,0,53,-22,214],[-23,0,58,-21,205],[-22,0,62,-20,196],[-21,0,65,-19,186],[-20,0,68,-17,177],[-19,0,72,-16,167],[-17,0,74,-14,158],[-17,0,76,-13,148],[-15,0,78,-12,140],[-15,0,80,-11,131],[-13,0,81,-10,122],[-12,0,82,-8,113],[-11,0,84,-6,103],[-10,0,85,-5,94],[-9,0,85,-4,86],[-8,0,85,-3,80],[-8,0,84,-2,76],[-8,0,83,-2,73],[-8,0,81,-2,73],[-8,0,79,-4,76],[-9,0,76,-5,82],[-10,0,72,-8,91],[-12,0,68,-11,103],[-13,0,63,-13,117],[-15,0,59,-16,132],[-17,0,54,-19,150],[-19,0,49,-22,169],[-22,0,44,-24,189],[-24,0,37,-26,208],[-26,0,29,-27,227],[-28,0,21,-28,243],[-29,0,11,-28,257],[-30,0,2,-28,267],[-31,0,-8,-27,273],[-31,0,-17,-27,276],[-31,0,-26,-27,275],[-31,0,-33,-27,271],[-30,0,-39,-27,264],[-29,0,-45,-28,256],[-28,0,-49,-28,245],[-27,0,-52,-28,233],[-26,0,-54,-28,220],[-24,0,-56,-28,209],[-24,0,-56,-28,199],[-22,0,-56,-27,188],[-21,0,-56,-27,178],[-20,0,-56,-26,169],[-19,0,-55,-25,160],[-19,0,-55,-25,152],[-17,0,-54,-24,146],[-17,0,-52,-24,141],[-17,0,-49,-24,143],[-18,0,-45,-25,147],[-19,0,-40,-27,156],[-20,0,-36,-28,169],[-22,0,-31,-30,182],[-24,0,-26,-31,197],[-25,0,-20,-31,211],[-26,0,-14,-31,220],[-27,0,-6,-31,228],[-27,0,2,-30,230],[-27,0,10,-30,230],[-26,0,18,-29,230],[-26,0,27,-28,230],[-26,0,34,-26,228],[-26,0,40,-25,224],[-24,0,46,-24,218],[-24,0,51,-23,209],[-22,0,55,-22,201],[-21,0,52,-21,187],[-16,0,48,-18,145],[-13,0,44,-13,109],[-10,0,40,-11,85],[-7,0,35,-7,61],[-5,0,29,-5,46],[-4,0,22,-3,32],[-2,0,15,-2,20],[-1,0,7,-1,8],[0,0,0,0,0]]},mw={step_ms:50,frames:[[0,0,0,0,0],[2,0,0,-4,1],[2,0,0,-8,2],[2,0,1,-12,5],[2,0,3,-16,8],[3,0,5,-21,12],[7,0,9,-26,17],[12,0,13,-31,21],[17,0,18,-35,26],[23,0,22,-40,31],[28,0,27,-44,36],[34,0,31,-48,40],[39,0,36,-52,44],[45,0,40,-55,48],[52,0,45,-58,50],[59,0,49,-60,52],[67,0,53,-61,53],[76,0,58,-61,51],[88,0,62,-60,48],[101,0,66,-57,42],[114,0,70,-51,35],[127,0,73,-45,27],[141,0,77,-38,19],[154,0,80,-30,10],[166,0,83,-22,2],[177,0,85,-15,-5],[184,0,86,-9,-10],[188,0,85,-4,-14],[190,0,84,0,-16],[191,0,82,1,-15],[190,0,80,-1,-12],[187,0,77,-5,-8],[183,0,75,-11,-3],[178,0,72,-20,3],[171,0,68,-29,9],[162,0,65,-38,16],[152,0,62,-47,21],[140,0,58,-55,27],[128,0,55,-62,31],[116,0,52,-67,33],[104,0,49,-68,34],[92,0,47,-68,34],[82,0,45,-69,34],[72,0,44,-69,33],[63,0,43,-69,32],[55,0,43,-69,31],[47,0,42,-69,30],[39,0,42,-69,29],[32,0,42,-69,27],[27,0,42,-69,26],[24,0,42,-69,24],[25,0,42,-69,22],[28,0,42,-69,20],[31,0,42,-69,18],[35,0,42,-69,16],[38,0,41,-69,14],[41,0,41,-67,12],[43,0,40,-65,10],[45,0,39,-62,8],[45,0,37,-58,5],[44,0,35,-53,3],[43,0,32,-49,1],[41,0,30,-44,-1],[40,0,28,-38,-2],[38,0,25,-33,-4],[36,0,23,-27,-6],[33,0,20,-22,-7],[31,0,18,-17,-9],[28,0,16,-12,-10],[24,0,13,-8,-11],[20,0,11,-4,-12],[12,0,9,-1,-12],[4,0,7,1,-13],[-6,0,5,3,-13],[-16,0,4,3,-12],[-26,0,2,3,-11],[-35,0,1,1,-8],[-44,0,0,-3,-4],[-53,0,-1,-7,0],[-60,0,-1,-12,4],[-66,0,-1,-17,9],[-70,0,0,-23,15],[-72,0,1,-29,20],[-71,0,4,-35,26],[-68,0,7,-41,31],[-62,0,11,-46,36],[-56,0,14,-51,41],[-47,0,19,-55,45],[-35,0,23,-58,48],[-21,0,27,-60,51],[-6,0,31,-61,53],[10,0,36,-60,53],[26,0,40,-57,53],[42,0,45,-53,52],[58,0,49,-47,51],[74,0,53,-41,49],[90,0,57,-34,47],[105,0,61,-26,45],[120,0,65,-19,42],[133,0,69,-13,40],[146,0,72,-7,37],[157,0,75,-3,34],[167,0,78,0,31],[174,0,81,1,29],[178,0,83,0,27],[181,0,84,-2,25],[180,0,85,-5,23],[178,0,85,-10,21],[172,0,84,-15,21],[163,0,82,-21,20],[151,0,79,-28,21],[139,0,75,-34,23],[126,0,72,-41,27],[113,0,69,-47,31],[100,0,65,-53,35],[87,0,61,-58,40],[74,0,58,-63,45],[61,0,54,-66,50],[49,0,50,-69,54],[40,0,48,-69,57],[33,0,46,-69,59],[28,0,45,-69,60],[27,0,43,-69,60],[27,0,43,-69,59],[30,0,42,-69,59],[33,0,42,-69,58],[37,0,42,-68,57],[41,0,42,-67,56],[45,0,42,-64,55],[49,0,42,-60,53],[53,0,42,-55,52],[57,0,42,-50,50],[60,0,42,-43,48],[62,0,42,-36,46],[62,0,41,-29,45],[62,0,40,-22,43],[59,0,39,-15,40],[54,0,37,-9,38],[48,0,35,-3,36],[41,0,33,1,34],[34,0,31,5,32],[27,0,29,7,30],[19,0,26,8,27],[12,0,24,8,25],[4,0,22,5,23],[-4,0,19,2,21],[-12,0,17,-2,19],[-19,0,15,-7,17],[-27,0,13,-13,16],[-34,0,10,-19,14],[-41,0,8,-25,12],[-48,0,6,-32,11],[-54,0,5,-38,10],[-60,0,3,-44,9],[-65,0,2,-50,8],[-69,0,0,-55,7],[-73,0,-1,-59,6],[-76,0,-1,-63,6],[-77,0,-1,-65,6],[-76,0,-1,-66,7],[-73,0,1,-65,9],[-67,0,3,-62,13],[-60,0,6,-59,18],[-51,0,9,-54,24],[-42,0,13,-49,31],[-31,0,17,-43,38],[-20,0,21,-37,45],[-8,0,25,-30,52],[5,0,29,-23,60],[17,0,34,-17,66],[30,0,38,-11,72],[28,0,35,-5,71],[26,0,31,-1,69],[24,0,28,3,66],[21,0,24,6,60],[19,0,21,7,54],[16,0,17,7,45],[13,0,13,6,35],[9,0,9,5,24],[5,0,5,3,12],[0,0,0,0,0]]},gw={nod:Y2,headshake:J2,greeting:$2,laugh:Z2,shy:Q2,stretching:ew,idle:tw,acknowledge:nw,curious:iw,happy:sw,caring:aw,surprised:rw,confused:ow,sleepy:lw,excited:cw,scanning:hw,dance_chill:dw,dance_groove:uw,dance_hype:fw,dance_waltz:pw,dance_jazz:mw},bw=i=>(i.frames.length-1)/i.fps,_w=Object.fromEntries(Object.entries(gw).map(([i,e])=>[i,{hz:1e3/e.step_ms,step_ms:e.step_ms,frames:e.frames.map(Nm)}]));[...Object.keys(_w)];const vw={chirp:{tones:[{at:0,lasts:.09,from:900,to:1350,wave:"triangle"},{at:.08,lasts:.07,from:1350,to:1150,wave:"triangle",loud:.6}]},"chirp-up":{tones:[{at:0,lasts:.1,from:640,to:960,wave:"triangle"},{at:.12,lasts:.15,from:880,to:1500,wave:"triangle"}]},"chirp-down":{tones:[{at:0,lasts:.12,from:1250,to:820,wave:"triangle"},{at:.14,lasts:.18,from:900,to:500,wave:"triangle"}]},hmm:{tones:[{at:0,lasts:.55,from:215,to:232,via:262,wave:"sine",loud:1.3,wobble:5}]},giggle:{tones:[0,1,2,3,4].map(i=>({at:i*.085,lasts:.06,from:[1180,940,1240,980,1080][i],to:[1320,1040,1380,1060,900][i],wave:"triangle",loud:.8}))},gasp:{hiss:[{at:0,lasts:.2,from:700,to:3200,loud:.9}],tones:[{at:.04,lasts:.14,from:980,to:1750,wave:"sine",loud:.7}]},sigh:{hiss:[{at:0,lasts:.7,from:1900,to:480,loud:.8,sharp:.7}],tones:[{at:.02,lasts:.6,from:520,to:320,wave:"sine",loud:.45}]},purr:{purr:{at:0,lasts:.85}},beeps:{tones:[{at:0,lasts:.085,from:1040,to:1040,wave:"sine"},{at:.17,lasts:.085,from:1040,to:1040,wave:"sine"}]},whee:{tones:[{at:0,lasts:.62,from:520,to:1120,via:1560,wave:"sine",wobble:9}]},yawn:{tones:[{at:0,lasts:.95,from:300,to:235,via:540,wave:"sine",loud:1.1}],hiss:[{at:.3,lasts:.6,from:900,to:400,loud:.35,sharp:.6}]},"uh-oh":{tones:[{at:0,lasts:.15,from:660,to:650,wave:"triangle"},{at:.21,lasts:.24,from:470,to:430,wave:"triangle"}]}},xw=.16;class Sw{audio=null;out=null;noise=null;on=!0;constructor(){typeof window>"u"||(window.addEventListener("pointerdown",this.unlock,!0),window.addEventListener("keydown",this.unlock,!0))}unlock=()=>{if(this.on)try{if(!this.audio){const e=window.AudioContext||window.webkitAudioContext;if(!e)return;this.audio=new e,this.out=this.audio.createGain(),this.out.gain.value=xw,this.out.connect(this.audio.destination)}this.audio.state==="suspended"&&this.audio.resume()}catch{}};setOn(e){this.on=e}play(e){const t=this.audio,n=this.out,s=vw[e];if(!this.on||!t||!n||!s||t.state==="closed")return;const a=t.currentTime+.01;for(const r of s.tones||[]){const o=t.createOscillator(),l=t.createGain(),c=a+r.at,h=c+r.lasts,d=r.loud??1;if(o.type=r.wave||"sine",o.frequency.setValueAtTime(r.from,c),r.via?(o.frequency.exponentialRampToValueAtTime(r.via,c+r.lasts*.45),o.frequency.exponentialRampToValueAtTime(r.to,h)):o.frequency.exponentialRampToValueAtTime(Math.max(1,r.to),h),r.wobble){const u=t.createOscillator(),f=t.createGain();u.frequency.value=r.wobble,f.gain.value=r.from*.025,u.connect(f).connect(o.frequency),u.start(c),u.stop(h+.05)}l.gain.setValueAtTime(1e-4,c),l.gain.exponentialRampToValueAtTime(d,c+Math.min(.012,r.lasts*.25)),l.gain.setValueAtTime(d,c+r.lasts*.55),l.gain.exponentialRampToValueAtTime(1e-4,h+.04),o.connect(l).connect(n),o.start(c),o.stop(h+.06)}for(const r of s.hiss||[]){const o=t.createBufferSource(),l=t.createBiquadFilter(),c=t.createGain(),h=a+r.at,d=h+r.lasts,u=(r.loud??1)*.7;o.buffer=this.breath(t),l.type="bandpass",l.Q.value=1.4*(r.sharp??1),l.frequency.setValueAtTime(r.from,h),l.frequency.exponentialRampToValueAtTime(r.to,d),c.gain.setValueAtTime(1e-4,h),c.gain.exponentialRampToValueAtTime(u,h+r.lasts*.25),c.gain.exponentialRampToValueAtTime(1e-4,d),o.connect(l).connect(c).connect(n),o.start(h),o.stop(d+.02)}if(s.purr){const r=t.createOscillator(),o=t.createBiquadFilter(),l=t.createGain(),c=t.createOscillator(),h=t.createGain(),d=a+s.purr.at,u=d+s.purr.lasts;r.type="sawtooth",r.frequency.setValueAtTime(74,d),r.frequency.linearRampToValueAtTime(66,u),o.type="lowpass",o.frequency.value=420,c.frequency.value=23,h.gain.value=.45,l.gain.setValueAtTime(1e-4,d),l.gain.exponentialRampToValueAtTime(.5,d+.12),l.gain.setValueAtTime(.5,u-.2),l.gain.exponentialRampToValueAtTime(1e-4,u),c.connect(h).connect(l.gain),r.connect(o).connect(l).connect(n),r.start(d),c.start(d),r.stop(u+.02),c.stop(u+.02)}}breath(e){if(!this.noise){this.noise=e.createBuffer(1,e.sampleRate,e.sampleRate);const t=this.noise.getChannelData(0);let n=22222;for(let s=0;s<t.length;s+=1)n=n*16807%2147483647,t[s]=n/2147483647*2-1}return this.noise}dispose(){typeof window<"u"&&(window.removeEventListener("pointerdown",this.unlock,!0),window.removeEventListener("keydown",this.unlock,!0)),this.audio?.close().catch(()=>{}),this.audio=null,this.out=null}}const Mw={two:{eye:[-.35,.75,1.9],target:[.05,.25,.2]},visit:{eye:[.2,.6,1.5],target:[-.35,.45,-.6]},wide:{eye:[.4,1.15,3.4],target:[-.1,.35,-.4]}},yw=20,So={pitch:{bone:"wrist_pitch",axis:[-1,0,0],from:yw},roll:{bone:"wrist_roll",axis:[0,0,1],from:0},yaw:{bone:"base_yaw",axis:[0,-1,0],from:0},shoulder:{bone:"base_pitch",axis:[1,0,0],from:0},elbow:{bone:"elbow_pitch",axis:[-1,0,0],from:0}},Of=Math.PI/180,Ii={wide:1.56,deep:.76,thick:.034,high:.73},ta=new F(-.42,0,-.1),ww=.36,Tw=-.76/2-.012,kf=32,na={round:.44,down:1.3},Ew=.3,Aw=.25,Rw=.045,Cw=250,Bf=1.5,zf=i=>i*i*(3-2*i),ja=(i,e,t,n)=>i+(e-i)*(1-Math.exp(-t/n));class Pw{canvas;events;renderer;scene=new Mb;camera=new xn(kf,1,.05,30);controls;sounds=new Sw;watch=null;raf=0;last=0;clock=0;gone=!1;broken=!1;still=!1;wide=1;high=1;bones={};rest={};goal=[...Ui];pose=[...Ui];playing=null;breath=1;turn=new Xn;axis=new F;ring=new Float32Array(en*3);resting=new Float32Array(en*3);moving=new Float32Array(en*3);scratch=new Float32Array(en*3);leds=Array.from({length:en},()=>new F);face=null;spot=null;bounce=null;halo=null;lit=[];spill=[];mean=new He;seen=new F;out=new F;room={left:0,right:0,top:0,bottom:0};look=new F(ta.x+.2,.165,0);fit=1.3;shift=new ye;framed=!1;constructor(e,t={}){this.canvas=e,this.events=t,this.renderer=new My({canvas:e,antialias:!0,alpha:!1,powerPreference:"high-performance",...t.view?.hdr?{outputBufferType:Xt}:{}}),this.renderer.setPixelRatio(Math.min(window.devicePixelRatio||1,2)),this.renderer.shadowMap.enabled=!0,this.renderer.shadowMap.type=rr,this.renderer.toneMapping=hl,this.renderer.toneMappingExposure=1.12,this.scene.background=new He("#080b16"),this.scene.fog=new od("#080b16",.2),this.controls=new P2(this.camera,e),this.controls.enablePan=!1,this.controls.enableDamping=!0,this.controls.dampingFactor=.09,this.controls.rotateSpeed=.6,this.controls.zoomSpeed=.7,this.controls.minPolarAngle=.72,this.controls.maxPolarAngle=1.46,this.controls.minAzimuthAngle=na.round-1.05,this.controls.maxAzimuthAngle=na.round+.8,this.still=typeof window.matchMedia=="function"&&window.matchMedia("(prefers-reduced-motion: reduce)").matches,this.controls.addEventListener("start",()=>{this.transition=void 0}),t.view&&(this.camera.far=40),t.view?t.view.furnish(this.scene,this.renderer,this.camera,Gf()):this.furnish(),this.contact(),this.size(),this.reframe(),typeof ResizeObserver<"u"&&(this.watch=new ResizeObserver(()=>this.size()),this.watch.observe(e)),window.addEventListener("resize",this.size),document.addEventListener("visibilitychange",this.shown),nl(Rh,0,this.ring),this.draw()}async load(e="/lamp.glb",t=new Rm){if(!this.face)try{let n;for(let s=1;!n;s+=1)try{n=await t.loadAsync(e)}catch(a){if(s===5||this.gone)throw a;await new Promise(r=>setTimeout(r,1e3))}if(this.gone||this.face||(this.stand(n.scene),await this.renderer.compileAsync(this.scene,this.camera).catch(()=>{}),this.gone))return;this.reframe(!0),this.draw(),this.shown()}catch(n){this.broken=!0,this.end("stopped"),this.playing=null;const s=n instanceof Error?n.message:String(n);throw this.events.onError?.(`The lamp could not be loaded: ${s}`),n}}play(e,t){return this.held=!1,this.end("stopped"),this.gone||this.broken?Promise.resolve("stopped"):new Promise(n=>{const s=e.frames[0]||Ui;this.playing={motion:e,id:t,phase:"in",t:0,from:[...this.goal],took:this.reach(this.goal,s,.22,110),cue:0,lit:0,settled:!1,settle:n},this.events.onPlaying?.(t)})}stop(){this.held=!1;const e=this.playing;!e||e.settled||(this.end("stopped"),this.playing={...e,phase:"out",t:0,from:[...this.goal],took:this.reach(this.goal,Ui,.35,80),settled:!0},this.events.onPlaying?.(null))}held=!1;simulated=!1;shotName="hero";transition;hold(e,t){if(t.length!==this.ring.length)throw new RangeError("Expected RGB for every LED");this.playing&&(this.end("stopped"),this.playing=null,this.events.onPlaying?.(null)),this.held=!0,this.goal=[...e],this.ring.set(t)}drawn(){return[...this.pose]}setPlace(e){this.events.view?.select(e)}shot(e){this.shotName=e,this.transition={time:performance.now(),eye:this.camera.position.clone(),target:this.controls.target.clone()}}setRoom(e){this.room={left:Math.max(0,e.left||0),right:Math.max(0,e.right||0),top:Math.max(0,e.top||0),bottom:Math.max(0,e.bottom||0)},!this.raf&&!this.gone&&(this.reframe(!0),this.draw())}setSound(e){this.sounds.setOn(e)}dispose(){this.gone=!0,this.end("stopped"),cancelAnimationFrame(this.raf),this.watch?.disconnect(),window.removeEventListener("resize",this.size),document.removeEventListener("visibilitychange",this.shown),this.controls.dispose(),this.sounds.dispose(),this.scene.traverse(e=>{const t=e;t.geometry?.dispose?.();for(const n of[].concat(t.material||[])){for(const s of Object.values(n))s&&s.isTexture&&s.dispose();n.dispose()}}),this.spot?.shadow.map?.dispose(),this.events.view?.dispose(),this.renderer.dispose()}end(e){const t=this.playing;!t||t.settled||(t.settled=!0,t.settle(e))}reach(e,t,n,s){const a=Math.max(...e.map((r,o)=>Math.abs(t[o]-r)));return a<.3?0:Math.max(n,a/s)}step(e){this.clock+=e;const t=Ui.map(c=>c);if(!this.still){const c=Math.sin(this.clock/4.6*Math.PI*2),h=Math.sin(this.clock/4.6*Math.PI*2-.9);t[3]+=-.5*c*this.breath,t[4]+=.9*c*this.breath,t[0]+=.7*h*this.breath}nl(Rh,this.clock,this.resting);const n=this.playing;if(!n){this.breath=Math.min(1,this.breath+e/1.2),this.goal=t,this.ring.set(this.resting);return}this.breath=0;const{motion:s}=n,a=bw(s),r=s.frames[0]||Ui,o=s.frames[s.frames.length-1]||Ui;n.t+=e;let l=0;if(n.phase==="in"){const c=n.took>0?Math.min(1,n.t/n.took):1;this.goal=n.from.map((h,d)=>h+(r[d]-h)*zf(c)),n.lit=Math.min(1,n.lit+e/.25),c>=1&&(n.phase="run",n.t=0)}else if(n.phase==="run"){const c=Math.min(s.frames.length-1,n.t*s.fps),h=Math.min(s.frames.length-2,Math.floor(c)),d=s.frames[Math.max(0,h)],u=s.frames[Math.min(s.frames.length-1,h+1)];for(this.goal=d.map((f,g)=>f+(u[g]-f)*(c-h)),n.lit=Math.min(1,n.lit+e/.25),l=n.t;n.cue<s.sounds.length&&s.sounds[n.cue].t<=n.t;)this.sounds.play(s.sounds[n.cue].sound),n.cue+=1;n.t>=a&&(n.phase="out",n.t=0,n.from=[...o],n.took=this.reach(o,Ui,.35,80))}else{const c=n.took>0?Math.min(1,n.t/n.took):1;this.goal=n.from.map((h,d)=>h+(t[d]-h)*zf(c)),n.lit=Math.max(0,n.lit-e/.5),l=a+n.t,c>=1&&n.lit<=0&&(this.playing=null,n.settled||(n.settled=!0,n.settle("done"),this.events.onPlaying?.(null)))}K2(s.light,l,this.moving,this.scratch);for(let c=0;c<this.ring.length;c+=1)this.ring[c]=this.resting[c]+(this.moving[c]-this.resting[c])*n.lit}move(e){const t=this.simulated&&!this.still&&this.held&&this.goal.every(a=>Math.abs(a)<.01)?Math.sin(performance.now()*.00125):0,n=Cw*e,s=1-Math.exp(-e/Rw);Es.forEach((a,r)=>{const o=a==="elbow"?.7:a==="shoulder"?-.42:a==="pitch"?.5:0,l=(this.goal[r]+t*o-this.pose[r])*s;this.pose[r]+=Math.max(-n,Math.min(n,l));const c=this.bones[a],h=this.rest[a];!c||!h||(this.axis.fromArray(So[a].axis),c.quaternion.copy(h).multiply(this.turn.setFromAxisAngle(this.axis,(this.pose[r]+So[a].from)*Of)))})}shine(){let e=0,t=0,n=0,s=0;for(let r=0;r<en;r+=1){const o=this.ring[r*3]**2.2,l=this.ring[r*3+1]**2.2,c=this.ring[r*3+2]**2.2;this.leds[r].set(o,l,c),e+=o,t+=l,n+=c,s+=Math.max(o,l,c)}s/=en;const a=Math.max(e,t,n,1e-6);if(this.mean.setRGB(e/a,t/a,n/a),this.spot&&(this.spot.color.copy(this.mean),this.spot.intensity=Bf*s),this.bounce&&(this.bounce.color.copy(this.mean),this.bounce.intensity=Bf*.11*s),this.lit.forEach((r,o)=>{r.emissive.copy(this.mean),r.emissiveIntensity=this.spill[o]*s}),this.halo&&this.face){this.face.getWorldPosition(this.seen),this.out.set(0,1,0).transformDirection(this.face.matrixWorld);const r=Math.max(0,this.out.dot(this.seen.sub(this.camera.position).normalize().negate()));this.halo.material.color.copy(this.mean),this.halo.material.opacity=Math.min(1,.5*s*r**1.5)}}size=()=>{const e=Math.max(1,this.canvas.clientWidth),t=Math.max(1,this.canvas.clientHeight),n=Math.min(window.devicePixelRatio||1,this.events.view?.pixelRatio??2);e===this.wide&&t===this.high&&this.renderer.getPixelRatio()===n||(this.wide=e,this.high=t,this.renderer.setPixelRatio(n),this.renderer.setSize(e,t,!1),this.camera.aspect=e/t,this.camera.updateProjectionMatrix(),this.raf||(this.reframe(!0),this.draw()))};reframe(e=!1,t=0){const n={wide:Math.max(160,this.wide-this.room.left-this.room.right),high:Math.max(160,this.high-this.room.top-this.room.bottom)},s=Math.tan(kf*Of/2),a=Math.atan(s*n.high/this.high),r=Math.atan(s*n.wide/this.high),o=this.events.view?.framing,l=Math.max((o?.height??Ew)/Math.sin(a),(o?.width??Aw)/Math.sin(r)),c=Math.min(1,Math.max(0,(n.wide/n.high-.7)/.9)),h=ta.x+.03+(o?.offset??.2)*c,d=(this.room.right-this.room.left)/2,u=(this.room.bottom-this.room.top)/2+(this.shotName==="visit"?n.high*.065:0),f=e||!this.framed||!!this.events.view&&this.still,g=this.fit;this.fit=f?l:ja(this.fit,l,t,.16),this.shift.set(f?d:ja(this.shift.x,d,t,.16),f?u:ja(this.shift.y,u,t,.16)),o&&(this.look.y=o.centerY),this.look.x=f?h:ja(this.look.x,h,t,.16);const v=this.shotName==="hero"?null:Mw[this.shotName],m=v?Math.min(1,n.wide/(1.45*this.high),n.high/this.high):1,p=f||this.still?m:ja(this.camera.zoom,m,t,.16);Math.abs(p-this.camera.zoom)>1e-5&&(this.camera.zoom=p,this.camera.updateProjectionMatrix());const _=this.transition;if(v||_){if(this.controls.minDistance=.2,this.controls.maxDistance=Math.max(6,this.fit*1.9),_){const M=v?new F(...v.target):this.look,x=v?new F(...v.eye):new F().setFromSphericalCoords(this.fit,na.down-.3*(1-c),na.round).add(M),E=this.still?1:Math.min(1,(performance.now()-_.time)/900),T=E*E*(3-2*E);this.camera.position.lerpVectors(_.eye,x,T),this.controls.target.lerpVectors(_.target,M,T),E===1&&(this.transition=void 0)}}else this.controls.target.copy(this.look),this.controls.minDistance=this.fit*.5,this.controls.maxDistance=this.fit*1.9,this.framed?Math.abs(this.fit-g)>1e-6&&this.camera.position.sub(this.controls.target).multiplyScalar(this.fit/g).add(this.controls.target):(this.camera.position.setFromSphericalCoords(this.fit,na.down-.3*(1-c),na.round).add(this.look),this.framed=!0);Math.abs(this.shift.x)>.25||Math.abs(this.shift.y)>.25?this.camera.setViewOffset(this.wide,this.high,this.shift.x,this.shift.y,this.wide,this.high):this.camera.view?.enabled&&this.camera.clearViewOffset()}shown=()=>{cancelAnimationFrame(this.raf),this.raf=0,!(document.hidden||this.gone)&&(this.last=performance.now(),this.raf=requestAnimationFrame(this.tick))};tick=e=>{if(this.gone||(this.raf=requestAnimationFrame(this.tick),this.events.view&&(this.renderer.getPixelRatio()!==Math.min(window.devicePixelRatio||1,this.events.view.pixelRatio)&&this.size(),(!this.held||this.pose.every((s,a)=>Math.abs(s-this.goal[a])<.01))&&!this.playing&&!this.transition&&!this.events.view.busy&&e-this.last<32)))return;const t=Math.min(.25,Math.max(0,(e-this.last)/1e3));this.last=e,this.held||this.step(t),this.move(t),this.reframe(!1,t),this.draw()};draw(){this.controls.update(),this.shine(),this.events.view?this.events.view.render(this.renderer,this.scene,this.camera):this.renderer.render(this.scene,this.camera)}furnish(){const e=new kn({map:Gf(),color:"#8a6a52",roughness:.62,metalness:0}),t=new Tt(new ti(Ii.wide,Ii.thick,Ii.deep),e);t.position.set(0,-.034/2,0),t.receiveShadow=!0,this.scene.add(t);const n=new kn({color:"#1b2036",roughness:.8});for(const p of[-1,1]){const _=new Tt(new ti(.04,Ii.high-Ii.thick,Ii.deep-.1),n);_.position.set(p*(Ii.wide/2-.06),-.034-(Ii.high-Ii.thick)/2,0),_.receiveShadow=!0,this.scene.add(_)}const s=new Tt(new _i(9,4.4),new kn({color:"#2b3668",roughness:.96,emissive:"#0d1326",emissiveIntensity:1}));s.position.set(0,1.2,Tw),s.receiveShadow=!0,this.scene.add(s);const a=new Tt(new _i(9,6),new kn({color:"#0d1122",roughness:.9}));a.rotation.x=-Math.PI/2,a.position.set(0,-.73,1.6),a.receiveShadow=!0,this.scene.add(a);const r=new mi,o=new Tt(new ti(.2,.014,.145),new kn({color:"#27408f",roughness:.55})),l=new Tt(new ti(.194,.01,.141),new kn({color:"#e9e4d8",roughness:.9}));o.position.y=.007,l.position.set(.002,.0072,.003),r.add(o,l),r.position.set(.05,0,.1),r.rotation.y=-.22;const c=new kn({color:"#ded8cc",roughness:.42,side:In}),h=new mi,d=new Tt(new dd(.04,.035,.088,40,1,!0),c),u=new Tt(new Ar(.035,40),c),f=new Tt(new Ar(.038,40),new kn({color:"#2a1a12",roughness:.25})),g=new Tt(new ud(.024,.006,12,28,Math.PI),c);d.position.y=.044,u.rotation.x=Math.PI/2,u.position.y=5e-4,f.rotation.x=-Math.PI/2,f.position.y=.07,g.rotation.z=-Math.PI/2,g.position.set(.04,.046,0),h.add(d,u,f,g),h.position.set(.47,0,-.14),h.rotation.y=.5;for(const p of[r,h])p.traverse(_=>{_.castShadow=!0,_.receiveShadow=!0}),this.scene.add(p);this.scene.add(new um("#b4bde0","#14121c",.5));const v=new Sh("#c3ccff",.55);v.position.set(-1.6,2.2,.5),this.scene.add(v);const m=new Sh("#d9dcee",.24);m.position.set(.9,.8,2),this.scene.add(m)}contact(){const e=new Tt(new _i(.3,.3),new gi({map:Hf(),color:"#000000",transparent:!0,opacity:.62,depthWrite:!1,polygonOffset:!0,polygonOffsetFactor:-2,polygonOffsetUnits:-2}));e.rotation.x=-Math.PI/2,e.position.set(ta.x,8e-4,ta.z),e.renderOrder=1,this.scene.add(e)}stand(e){for(const _ of Es){const M=e.getObjectByName(So[_].bone);if(!M)throw new Error(`the model has no bone called ${So[_].bone}`);this.bones[_]=M,this.rest[_]=M.quaternion.clone()}e.traverse(_=>{const M=_;M.isMesh&&(M.castShadow=!0,M.receiveShadow=!0,M.frustumCulled=!1)}),this.events.view&&e.traverse(_=>{if(!(_ instanceof Tt))return;const M=_.material;if(M instanceof kn){const x=Math.max(M.color.r,M.color.g,M.color.b);M.roughness=x>.6?.42:x<.05?.6:.38,M.metalness=0}}),e.updateMatrixWorld(!0);const t=this.bones.roll,n=[],s=new F;e.traverse(_=>{const M=_;if(!M.isMesh||!Lw(M,"5_wrist_pitch"))return;const x=M.material;if(x.name==="Level 6"){const E=M.geometry.getAttribute("position");for(let b=0;b<E.count;b+=1)M.getVertexPosition(b,s),t.worldToLocal(M.localToWorld(s)),n.push(s.x,s.y,s.z);const T=x.clone();M.material=T,this.lit.push(T),this.spill.push(.06)}else if(x.name==="Level 1"){const E=x.clone();M.material=E,this.lit.push(E),this.spill.push(.06)}});const a=Dw(n)||{middle:new F(0,.068,0),out:new F(0,1,0),front:.004,across:.083},r=a.across,o=new At;o.position.copy(a.middle).addScaledVector(a.out,a.front),o.quaternion.setFromUnitVectors(new F(0,1,0),a.out),t.add(o),this.face=o,e.updateMatrixWorld(!0);const l=new F(0,1,0).transformDirection(o.matrixWorld);e.rotation.y=Math.atan2(l.z,l.x)-ww,e.updateMatrixWorld(!0);const c=e.getObjectByName("0_base")||e,h=new jn().setFromObject(c),d=h.getCenter(new F);e.position.set(ta.x-d.x,-h.min.y,ta.z-d.z),e.updateMatrixWorld(!0),this.scene.add(e);const u=new Ft({uniforms:{leds:{value:this.leds},across:{value:r}},vertexShader:"varying vec2 at; void main() { at = position.xy; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }",fragmentShader:`
        uniform vec3 leds[${en}];
        uniform float across;
        varying vec2 at;
        void main() {
          float r = length(at) / across;
          float round = (atan(at.x, at.y) / 6.28318530718 + 1.0) * ${en}.0;
          int a = int(mod(floor(round), ${en}.0));
          int b = int(mod(floor(round) + 1.0, ${en}.0));
          float u = fract(round);
          vec3 colour = mix(leds[a], leds[b], u * u * (3.0 - 2.0 * u));
          // (each light a little brighter over itself than between two; a bright band where the ring is, a wash over the rest)
          float bead = 0.9 + 0.1 * cos((u - 0.5) * 6.28318530718);
          float band = exp(-pow((r - 0.68) / 0.18, 2.0));
          float wash = smoothstep(1.0, 0.86, r) * smoothstep(0.14, 0.6, r);
          // (a light's own colour stays its colour: it is not passed through the picture's tone curve, which whitens what
          // is bright, and where it is lit it is seen in place of the pale part under it, not added to it)
          vec3 lit = colour * (band * bead * 1.3 + wash * 0.5);
          gl_FragColor = vec4(lit * ${this.events.view?.hdr?"3.0":"1.0"}, clamp(max(lit.r, max(lit.g, lit.b)) * 1.15, 0.0, 1.0));
          #include <colorspace_fragment>
        }`,transparent:!0,premultipliedAlpha:!0,depthWrite:!1,side:In,toneMapped:!1}),f=new Tt(new ul(r*.14,r,96,1),u);f.rotation.x=-Math.PI/2,f.position.y=.0012,f.renderOrder=2,o.add(f);const g=new md("#ffffff",0,4.5,1.02,.85,2);g.position.set(0,.014,0);const v=new At;v.position.set(0,1,0),o.add(g,v),g.target=v,g.castShadow=!0,g.shadow.mapSize.setScalar(2048),g.shadow.camera.near=.03,g.shadow.camera.far=4.5,g.shadow.bias=-6e-4,g.shadow.normalBias=.004,g.shadow.radius=3.5,this.spot=g;const m=new pm("#ffffff",0,3,2);m.position.set(0,.3,0),o.add(m),this.bounce=m;const p=new Lb(new em({map:Hf(),color:"#ffffff",transparent:!0,opacity:0,blending:mr,depthWrite:!1}));p.scale.setScalar(.46),p.position.set(0,.012,0),p.renderOrder=3,o.add(p),this.halo=p,this.move(0),e.updateMatrixWorld(!0)}}function Dw(i){const e=i.length/3;if(e<12)return null;const t=new F;for(let f=0;f<i.length;f+=3)t.x+=i[f],t.y+=i[f+1],t.z+=i[f+2];t.divideScalar(e);const n=[[0,0,0],[0,0,0],[0,0,0]];for(let f=0;f<i.length;f+=3){const g=[i[f]-t.x,i[f+1]-t.y,i[f+2]-t.z];for(let v=0;v<3;v+=1)for(let m=0;m<3;m+=1)n[v][m]+=g[v]*g[m]}const s=(f,g)=>f.map(v=>v[0]*g[0]+v[1]*g[1]+v[2]*g[2]),a=(f,g)=>{let v=g;for(let m=0;m<80;m+=1){const p=s(f,v),_=Math.hypot(p[0],p[1],p[2])||1;v=p.map(M=>M/_)}return v},r=a(n,[.31,.57,.76]),o=s(n,r).reduce((f,g,v)=>f+g*r[v],0),l=a(n.map((f,g)=>f.map((v,m)=>v-o*r[g]*r[m])),[.73,-.21,.65]),c=new F().fromArray(r).cross(new F().fromArray(l)).normalize();if(!(c.lengthSq()>.5))return null;c.dot(t)<0&&c.negate();let h=0,d=0;const u=new F;for(let f=0;f<i.length;f+=3){u.set(i[f],i[f+1],i[f+2]).sub(t);const g=u.dot(c);h=Math.max(h,g),d=Math.max(d,u.addScaledVector(c,-g).length())}return d>.02?{middle:t,out:c,front:h,across:d}:null}function Lw(i,e){for(let t=i;t;t=t.parent)if(t.name===e)return!0;return!1}function Gf(){const i=document.createElement("canvas");i.width=1024,i.height=512;const e=i.getContext("2d");if(e){e.fillStyle="#c9a88a",e.fillRect(0,0,i.width,i.height);let n=91;const s=()=>(n=n*16807%2147483647,n/2147483647);for(let a=0;a<520;a+=1){const r=s()*i.height,o=.6+s()*2.6,l=s();e.fillStyle=l>.5?`rgba(255, 236, 214, ${.03+s()*.07})`:`rgba(74, 44, 24, ${.03+s()*.09})`,e.fillRect(0,r,i.width,o)}for(let a=0;a<26;a+=1){e.strokeStyle=`rgba(66, 38, 20, ${.06+s()*.08})`,e.lineWidth=.8+s()*1.4;const r=s()*i.height,o=(s()-.5)*18;e.beginPath(),e.moveTo(0,r),e.bezierCurveTo(i.width*.3,r+o,i.width*.7,r-o,i.width,r+o*.4),e.stroke()}}const t=new Nr(i);return t.colorSpace=zt,t.anisotropy=8,t}function Hf(){const i=document.createElement("canvas");i.width=128,i.height=128;const e=i.getContext("2d");if(e){const n=e.createRadialGradient(64,64,0,64,64,64);n.addColorStop(0,"rgba(255, 255, 255, 0.9)"),n.addColorStop(.22,"rgba(255, 255, 255, 0.42)"),n.addColorStop(.55,"rgba(255, 255, 255, 0.1)"),n.addColorStop(1,"rgba(255, 255, 255, 0)"),e.fillStyle=n,e.fillRect(0,0,128,128)}const t=new Nr(i);return t.colorSpace=zt,t}const Um={pitch:"head_pitch",roll:"head_roll",yaw:"base_yaw",shoulder:"shoulder",elbow:"elbow"},Iw=4096/(2*Math.PI),Nw=2048,Vf={yellow:[1,.8,0],red:[1,0,0],green:[0,1,.12],blue:[0,.22,1],cyan:[0,.9,1],purple:[.62,0,1],orange:[1,.34,0],pink:[1,.22,.42],white:[1,.88,.72],warm:[1,.55,0]},uc=5;function Fw(i,e=Fm){const t=Array.isArray(i.name)?i.name:[],n=Array.isArray(i.position)?i.position:[],s=Es.map(r=>{const o=t.indexOf(Um[r]),l=o>=0?n[o]:void 0;return typeof l=="number"&&Number.isFinite(l)?Nw+l*Iw:null});return Nm(s.map((r,o)=>r===null?0:r-e[o])).map((r,o)=>s[o]===null?null:r)}function Wf(i,e){const t=Vf[String(i.colour)]??Vf.warm,n=Math.min(uc,Math.max(1,Number(i.level)||uc)),s=i.on===!1?0:.25+.75*(n-1)/(uc-1),a=t.map(r=>(r*s)**(1/2.2));for(let r=0;r<en;r+=1)e.set(a,r*3)}class Uw{stage;office;joined=!1;asked=[...Ui];ring=new Float32Array(en*3);stand=[...Fm];heard=0;constructor(e,t){this.office=new R2(e),this.stage=new Pw(e,{onError:t,view:this.office}),this.stage.setSound(!1),Wf({on:!0,colour:"warm",level:3},this.ring),this.stage.hold(this.asked,this.ring)}load(e){return this.stage.load(e,this.office.loader)}joints(e){const t=Fw(e,this.stand);this.asked=this.asked.map((n,s)=>t[s]??n),this.heard=performance.now(),this.joined=!0,this.stage.hold(this.asked,this.ring)}limits(e){for(const t of Array.isArray(e.joints)?e.joints:[]){const n=Es.findIndex(s=>Um[s]===t?.name);(Es[n]==="shoulder"||Es[n]==="elbow")&&typeof t.stand=="number"&&t.stand>0&&t.stand<4096&&(this.stand[n]=t.stand)}}light(e){Wf(e,this.ring),this.stage.hold(this.asked,this.ring)}age(){const e=this.heard?(performance.now()-this.heard)/1e3:1/0;return this.joined=e<1,e}said(){return[...this.asked]}ringNow(){return Array.from(this.ring.slice(0,3))}drawn(){return this.stage.drawn()}}const ca={id:"lamp",name:"Lamp",head:"wrist_roll",model:"lamp.glb",skinSlots:{shell:["Level 1"]},create:(i,e)=>new Uw(i,e)},qf=.15,Ow=.6,kw=400;class Om{blocks=0;lost=0;cancelled=0;header=null;level=0;heardAt=0;context=null;gain=null;next=0;queued=[];volume=.8;makeContext;constructor(e){this.makeContext=e??(()=>new AudioContext({latencyHint:"interactive"}))}get playing(){return this.context!==null}get pending(){return this.queued.length}async start(){if(this.context)return!0;const e=this.makeContext(),t=e.createGain();t.gain.value=this.volume,t.connect(e.destination),this.context=e,this.gain=t,this.forget();try{Xf(e)&&await e.resume()}catch(n){throw this.context===e&&this.stop(),n}return this.context===e}stop(){const e=this.context;this.context=null,this.gain=null,this.cancel(),this.forget(),e&&Xf(e)&&e.close().catch(()=>{})}restart(){this.cancel(),this.forget()}setVolume(e){this.volume=Math.min(1,Math.max(0,e)),this.gain&&(this.gain.gain.value=this.volume)}levelAt(e=performance.now()){return this.heardAt&&e-this.heardAt<kw?this.level:0}quietFor(e=performance.now()){return this.heardAt?(e-this.heardAt)/1e3:1/0}push(e,t=performance.now()){const n=e,s=n?.audio;if(!s||typeof n.pcm_b64!="string")return;const a=Number(s.sample_rate),r=Number(s.channels)||1;if(!(a>=3e3&&a<=384e3)||r<1||r>8||s.sample_format&&s.sample_format!=="S16LE")return;const o=Number(s.sequence)||0,l=this.header;if(l&&(l.sample_rate!==a||l.channels!==r))this.restart();else if(l){const _=o-l.sequence;_>1&&(this.lost+=_-1)}this.header={sample_rate:a,channels:r,sample_format:"S16LE",sequence:o};const c=Bw(n.pcm_b64),h=Math.floor(c.length/2/r);if(h===0)return;const d=new DataView(c.buffer,c.byteOffset,c.byteLength),u=this.context,f=u?u.createBuffer(r,h,a):null;let g=0;for(let _=0;_<r;_+=1){const M=f?.getChannelData(_);for(let x=0;x<h;x+=1){const E=d.getInt16((x*r+_)*2,!0)/32768;g+=E*E,M&&(M[x]=E)}}if(this.level=Math.sqrt(g/(h*r)),this.heardAt=t,this.blocks+=1,!u||!f||!this.gain)return;const v=u.currentTime,m=h/a;for(;this.queued.length&&this.queued[0].end<=v;)this.queued.shift();this.next<v+.01?this.next=v+qf:this.next+m>v+Ow&&(this.cancelled+=this.queued.length,this.cancel(),this.next=v+qf);const p=u.createBufferSource();p.buffer=f,p.connect(this.gain),p.start(this.next),this.queued.push({source:p,end:this.next+m}),this.next+=m}cancel(){for(const{source:e}of this.queued){try{e.stop()}catch{}e.disconnect()}this.queued=[],this.next=0}forget(){this.header=null,this.level=0,this.heardAt=0,this.blocks=0,this.lost=0,this.cancelled=0}}function Xf(i){return typeof OfflineAudioContext<"u"&&i instanceof OfflineAudioContext?!1:typeof i.close=="function"}function Bw(i){const e=atob(i),t=new Uint8Array(e.length);for(let n=0;n<e.length;n+=1)t[n]=e.charCodeAt(n);return t}class zw{phase="off";topic="";note="";player;read;changed;attempt=0;stopReading=null;constructor(e,t,n=()=>{}){this.player=e,this.read=t,this.changed=n}toggle(){return this.phase==="off"?this.start():(this.stop(),Promise.resolve())}async start(){if(this.phase!=="off")return;const e=++this.attempt;this.phase="starting",this.note="",this.changed();let t=!1,n="";try{t=await this.player.start()}catch(s){n=s instanceof Error?s.message:String(s)}if(e===this.attempt){if(!t){this.player.stop(),this.phase="off",this.note=n?`no sound: ${n}`:"",this.changed();return}this.phase="on",this.bind(),this.changed()}}stop(){this.attempt+=1,this.unbind(),this.player.stop(),this.phase="off",this.changed()}choose(e){e!==this.topic&&(this.topic=e,this.phase==="on"&&(this.unbind(),this.player.restart(),this.bind(),this.changed()))}lost(){this.player.restart(),this.changed()}bind(){this.topic&&!this.stopReading&&(this.stopReading=this.read(this.topic,e=>this.player.push(e)))}unbind(){this.stopReading?.(),this.stopReading=null}}const Gw=i=>{try{return atob(i.slice(0,64)).includes("simulated camera")}catch{return!1}},fc=60;class Hw{least=new Map;note(e,t=Date.now()){if(e<=0n)return;const n=t-Number(e/1000000n),s=Math.floor(t/1e3),a=this.least.get(s);if((a===void 0||n<a)&&this.least.set(s,n),this.least.size>fc+5)for(const r of this.least.keys())r<=s-fc&&this.least.delete(r)}lampNowMs(e=Date.now()){const t=Math.floor(e/1e3);let n=null;for(const[s,a]of this.least)s>t-fc&&(n===null||a<n)&&(n=a);return n===null?null:e-n}}function Vw(i,e,t=Date.now()){const{sec:n,nsec:s}=i??{},a=s??0;if(typeof n!="number"||!Number.isFinite(n)||n<=0||typeof a!="number"||!Number.isFinite(a)||a<0||a>=1e9)return{seconds:null,why:"no capture time",basis:"none"};const r=n*1e3+a/1e6,o=e===null?"computer":"lamp",l=((e??t)-r)/1e3;if(l<-1){const c=o==="lamp"?"the lamp's clock":"this computer's clock (the lamp's is not known yet)";return{seconds:null,why:`capture time ${il(-l)} ahead of ${c}`,basis:o}}return{seconds:Math.max(0,l),why:"",basis:o}}function il(i){if(i<10)return`${i.toFixed(1)} s`;if(i<120)return`${Math.round(i)} s`;const e=Math.round(i/60);return e<60?`${e} min`:`${(i/3600).toFixed(i<36e3?1:0)} h`}const Ch=3e3,Ww=["yellow","red","green","blue","cyan","purple","orange","pink","white","warm"];function jf(i){if(!i||typeof i!="object"||Array.isArray(i))return null;const{on:e,colour:t,level:n}=i;return typeof e!="boolean"||typeof t!="string"||!Ww.includes(t)||typeof n!="number"||!Number.isInteger(n)||n<1||n>5?null:{on:e,colour:t,level:n}}class qw{state=null;drawn=null;fromState(e,t=0n,n=performance.now()){const s=jf(e);return s&&(this.state={light:s,arrivedMs:n,sentMs:Number(t/1000000n)}),s!==null}fromDrawn(e,t=0n,n=performance.now()){const s=jf(e);return s&&(this.drawn={light:s,arrivedMs:n,sentMs:Number(t/1000000n)}),s!==null}now(e=performance.now(),t=null){const n=s=>e-s.arrivedMs<=Ch&&(t===null||s.sentMs<=0||t-s.sentMs<=Ch);return this.drawn&&n(this.drawn)?{light:this.drawn.light,source:"light/drawn",stale:!1}:this.state?{light:this.state.light,source:"light/state",stale:!n(this.state)}:this.drawn?{light:this.drawn.light,source:"light/drawn",stale:!0}:null}}const Xw=8765;function km(i){const e=i.toLowerCase().replace(/^\[|\]$/g,"").replace(/\.$/,"");return e==="localhost"||e==="::1"||/^127(\.\d{1,3}){3}$/.test(e)||/^::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}$/.test(e)}function ga(i){let e=i.trim().replace(/^(?:wss?|https?):\/\//i,"").replace(/\/.*$/,"").toLowerCase();if(!e||/[\s@?#]/.test(e))return null;!e.startsWith("[")&&(e.match(/:/g)??[]).length>1&&(e=`[${e}]`);const t=/^(\[[^\]]+\]|[^:[\]]+)(?::(\d{1,5}))?$/.exec(e);return!t||t[2]!==void 0&&!(Number(t[2])>=1&&Number(t[2])<=65535)?null:`${t[1]}:${t[2]??Xw}`}function yd(i){if(!i.protocol.startsWith("http")||!i.host||km(i.hostname))return null;const e=/:\d+$/.test(i.host.replace(/^\[[^\]]*\]/,""));return ga(e?i.host:`${i.host}:${i.protocol==="https:"?443:80}`)}const Bm=(i,e="http:")=>`${e==="https:"?"https":"http"}://${i}/`;function jw(i,e,t){const n=ga(t),s=yd(i);return n?s?n===s&&ga(e)===s?null:{navigate:Bm(n,i.protocol)}:n===ga(e)?null:{lamp:n}:null}function Kw(i,e){const t=yd(i),n=e?ga(e):null;return!t||!n||n===t?null:`${n} takes only its own page and pages on this computer, not ${t}'s`}const Ve=i=>{const e=document.querySelector(i);if(!e)throw new Error(`Mirror's page has no ${i}`);return e},vn=(i,e="",t="")=>{const n=document.createElement(i);return e&&(n.className=e),t&&(n.textContent=t),n},wd=()=>new Date().toLocaleTimeString("en-GB",{hour12:!1}),zm=new URLSearchParams(window.location.search),Yw=window.location.protocol.startsWith("http")&&window.location.host,vi=zm.get("lamp")?.trim()||(Yw?window.location.host:"127.0.0.1:8765"),Jw=/^wss?:\/\//i.test(vi)?vi:`${window.location.protocol==="https:"?"wss":"ws"}://${vi}/`,Gm=Kw(window.location,zm.get("lamp")),st=new A0(Jw,{refused:Gm??void 0});Ve("#lamp-name").textContent=ca.name;const ni=Ve("#panels"),Ph=Ve("#inspect"),$w=Ve("#gallery");Ve("#room").onclick=()=>$w.showModal();const Dr=Ve("#address");Dr.value=vi;Dr.size=Math.max(12,vi.length);Dr.title=yd(window.location)?"Enter another robot's address to open its own Mirror":"Enter the robot's address (host:port) to connect";Dr.addEventListener("keydown",i=>{if(i.key!=="Enter")return;const e=jw(window.location,vi,Dr.value);if(!e)return;if("navigate"in e){window.location.href=e.navigate;return}const t=new URLSearchParams(window.location.search);t.set("lamp",e.lamp),window.location.search=t.toString()});const pc=Ve("#lamp-mirror"),mc=ga(vi);Gm&&mc&&(pc.href=Bm(mc,window.location.protocol),pc.textContent=`open ${mc}'s own Mirror`,pc.hidden=!1);document.title=`Mirror · ${ca.name}`;const Mo=Ve("#link-state"),sl=Ve("#server"),Hm=Ve("#counts"),Vm=i=>{Mo.dataset.phase=i.phase,Mo.querySelector("b").textContent=i.phase==="open"?"":i.phase==="connecting"?"connecting…":i.phase==="refused"?"refused":"reconnecting…",Mo.title=i.why?vi+" · "+i.why:vi,Mo.querySelector("i").setAttribute("aria-label",i.phase==="open"?"Connected":i.phase),sl.textContent=i.phase==="refused"?i.why??"":st.info?.name??"",sl.dataset.level=i.phase==="refused"?"2":""},As=Ve("#sim-speech"),Wm=Ve("#sim-speech p"),ba=window.speechSynthesis;let Lr="";const Zw=()=>{!rn.speaker||!Lr||!ba||!window.SpeechSynthesisUtterance||Dh.includes("sim/speech")||(ba.cancel(),ba.speak(new SpeechSynthesisUtterance(Lr)))},ko=Ve("#media-note");let Dh="";function qm(){const e=km(location.hostname)&&vi===location.host&&window.top===window&&!As.hidden?[...st.services.values()].map(t=>t.name).filter(t=>["sim/sense","sim/listen","sim/speech","sim/speaker"].includes(t)).sort().join(","):"";e!==Dh&&(Dh=e,iu(),ko.hidden=!0,e&&(ba?.cancel(),iu(d1(st,Ve("#send-speech"),t=>{ko.textContent=t,ko.hidden=!t}))))}st.onState=i=>{As.hidden=i.phase!=="open"||st.info?.name!=="simulated lamp-bridge",qm(),Ot&&(Ot.stage.simulated=!As.hidden),As.hidden&&Lr&&(Lr="",Wm.textContent="Waiting for the simulator to speak…",ba?.cancel()),Vm(i),ls.restart(),Pa(),i.phase!=="open"&&(ol.textContent="voice",ol.dataset.state="",on.lost())};const Td=new Hw;st.onMessage=(i,e)=>{i!=="camera/jpeg"&&Td.note(e)};st.onStatus=(i,e)=>{sl.textContent=`${st.info?.name??""}${e?` · ${e}`:""}`,sl.dataset.level=String(i)};Vm(st.state);const Qw=Ve("#lamp-pane"),Rs=Ve("#lamp-note"),e3=Ve("#joints"),Ni=Ve("#light-chip");let Ot=null,al,rl="";const gc=i=>{rl||=i,Rs.textContent=rl,Rs.dataset.error="true"};try{Ot=ca.create(Ve("#stage"),gc),Ot.office.headBone=ca.head,g0(Ve("#stage"),st,(i,e)=>Ot?.office.onHead(i,e,ca.head)??!1),Rs.textContent="bringing in the model",al=Ot.load(new URL(ca.model,document.baseURI).href).then(()=>!0,i=>(gc(`The robot could not be loaded: ${i instanceof Error?i.message:String(i)}`),!1))}catch(i){gc(i instanceof Error?i.message:String(i)),al=Promise.resolve(!1)}const t3=["pitch","roll","yaw","shoulder","elbow"],n3=t3.map(i=>{const e=vn("dt","",i),t=vn("dd","","–");return e3.append(e,t),t});st.subscribe("body/joint_states",i=>Ot?.joints(i));st.subscribe("body/limits",i=>Ot?.limits(i));const Ed=new qw;let Kf="";const Ad=()=>{const i=Ed.now(performance.now(),Td.lampNowMs()),e=JSON.stringify(i);if(e===Kf)return;const t=Ni.querySelector("span"),n=Ni.querySelector("i");if(!i)Ni.dataset.source="",Ni.dataset.stale="false",Ni.title="",t.textContent="light not heard yet",n.style.background="transparent";else{const{light:s,source:a,stale:r}=i;Ot?.light(s),Ni.dataset.on=String(s.on),Ni.dataset.source=a,Ni.dataset.stale=String(r),Ni.title=`${a==="light/drawn"?"What the ring draws (light/drawn)":"The person's light (light/state): the ring has not said lately what it draws"}${r?`. Not said for over ${Ch/1e3} s: the lamp may show something else now.`:""}`,t.textContent=`${s.on?`${s.colour} · ${s.level}`:`off (${s.colour})`}${r?" · not current":""}`,n.style.background=s.on?i3[s.colour]??"#ffb547":"transparent"}Kf=e};st.subscribe("light/state",(i,e,t)=>{Ed.fromState(i,t)&&Ad()});st.subscribe("light/drawn",(i,e,t)=>{Ed.fromDrawn(i,t)&&Ad()});window.setInterval(Ad,250);const i3={yellow:"#ffcc00",red:"#ff2a2a",green:"#1fff3a",blue:"#2f6bff",cyan:"#00e5ff",purple:"#a000ff",orange:"#ff6a00",pink:"#ff5a8a",white:"#fff0dc",warm:"#ff9a1f"};al.then(i=>{i&&!rl&&(Rs.textContent="waiting for body/joint_states")});window.setInterval(()=>{if(!Ot)return;const i=Ot.said(),e=Ot.age();i.forEach((t,n)=>{n3[n].textContent=Number.isFinite(e)?`${t.toFixed(1)}°`:"–"}),!(rl||Rs.textContent==="bringing in the model")&&(Rs.textContent=Number.isFinite(e)?e<1?`live · ${Rd("body/joint_states")}`:`no joint states for ${Math.round(e)} s`:"waiting for body/joint_states",Rs.dataset.stale=String(e>=1),Qw.dataset.stale=String(e>=1))},200);const fi=Ve("#camera"),Yf=Ve("#camera-note"),Xm=Ve("#camera-empty"),s3=Ve("#camera-simulated"),bc=2;let jm=0,Ms=0,Km=null,ur="",Lh=!1;const a3=i=>{const e=i;if(typeof e?.data!="string"||!e.data)return;ur=`data:image/${typeof e.format=="string"&&/^[a-z0-9]+$/i.test(e.format)?e.format.toLowerCase():"jpeg"};base64,${e.data}`,Lh=Gw(e.data),jm+=1,Ms=performance.now(),Km=e.timestamp};window.setInterval(()=>{ur&&(fi.src=ur,ur="")},200);const Ym=Ve("#camera-frame");let ys=null;const Jm=i=>{Ym.hidden=!i,i&&!ys?ys=st.subscribe("camera/jpeg",a3):!i&&ys&&(ys(),ys=null,ur="",fi.removeAttribute("src"),Xm.hidden=!1,Ms=0),$m()};fi.addEventListener("load",()=>{Xm.hidden=!0,fi.dataset.frames=String(jm)});const $m=()=>{const i=fi.naturalWidth?` · ${fi.naturalWidth}×${fi.naturalHeight}`:"",e=Ms?(performance.now()-Ms)/1e3:1/0,t=Ms?Vw(Km,Td.lampNowMs()):null,n=e>bc||t?.seconds!==null&&t!==null&&t.seconds>bc;fi.classList.toggle("stale",!!Ms&&n),fi.dataset.stale=String(!!Ms&&n);const s=t?t.seconds===null?` · ${t.why}`:` · captured ${il(t.seconds)} ago${t.basis==="computer"?" (by this computer's clock)":""}`:"",a=e>bc&&Number.isFinite(e)?` · last came ${il(e)} ago`:"";s3.hidden=!(ys&&Lh),Ve("#camera-toggle").title=rn.camera?Lh?"Showing a test card, no live webcam picture":"Show camera feed in Mirror":"Camera off in Mirror",Yf.textContent=ys?st.channelOf("camera/jpeg")?`camera/jpeg · ${Rd("camera/jpeg")}${i}${s}${a}`:`camera/jpeg · not advertised${s}${a}`:"camera/jpeg · closed: not read",Ym.title=Yf.textContent};window.setInterval($m,250);Jm(!1);const mn=new Om,Fn=Ve("#audio-topic"),r3=Ve("#audio-note"),o3=Ve("#meter").querySelector("i"),Zm=i=>/^(pai|lamp)_msgs\/Audio$/.test(i.schemaName)||/(^|\/)(audio|sleep_audio|play)$/.test(i.topic);let Dn="",Ih=0,_c;const on=new zw(mn,(i,e)=>st.subscribe(i,e),()=>{Fn.setAttribute("aria-busy",String(on.phase==="starting")),on.phase==="off"&&(Fn.value=Dn="")});Fn.addEventListener("change",()=>{if(Dn=Fn.value,!Dn){on.stop();return}on.choose(Dn),on.start()});window.setInterval(()=>{const i=performance.now(),e=on.phase==="on"?mn.levelAt(i):Ih,t=e>0?Math.max(0,Math.min(1,(20*Math.log10(e)+60)/60)):0;o3.style.transform=`scaleX(${t.toFixed(3)})`;const n=mn.header,s=mn.quietFor(i),a=`${mn.lost?` · ${mn.lost} lost`:""}${mn.cancelled?` · ${mn.cancelled} skipped to catch up`:""}`,r=Dn&&!st.channelOf(Dn)?st.state.phase==="open"?`${Dn} is not advertised${on.phase==="on"?": it plays when it is again":""}`:"waiting for the lamp":"";r3.textContent=on.phase==="starting"?"starting the sound…":on.phase==="off"?on.note||r||(Fn.options.length?"":"no sound topic"):r||(n?`${(n.sample_rate/1e3).toFixed(n.sample_rate%1e3?1:0)} kHz · ${n.channels===1?"mono":`${n.channels} ch`}${a}${s>1?` · no sound for ${il(s)}`:""}`:"waiting for sound")},100);function Qm(){Fn.disabled=!rn.speaker||ni.hidden||fr("sound");for(const i of Fn.options)i.disabled=!!i.value&&!rn.mic&&!i.value.endsWith("/play");(Fn.disabled||Fn.selectedOptions[0]?.disabled)&&on.phase!=="off"&&on.stop()}function l3(){const i=[...new Set([...st.channels.values()].filter(Zm).map(n=>n.topic))].sort(),e=Dn&&!i.includes(Dn)?[...i,Dn].sort():i,t=n=>i.includes(n)?n:`${n} (not advertised)`;(!Fn.options.length||e.map(t).join(`
`)!==[...Fn.options].slice(1).map(n=>n.text).join(`
`))&&Fn.replaceChildren(new Option("Off",""),...e.map(n=>new Option(t(n),n))),Fn.value=Dn,Qm(),Dn&&on.choose(Dn)}const ia=Ve("#captions"),ol=Ve("#voice-state"),yo=[],Jf=(i,e)=>{const t=e;if(typeof t?.text!="string")return;const n=typeof t.request=="number"?t.request:void 0,s=t.finished!==!1;i==="heard"&&!As.hidden&&(Ve("#heard").textContent=t.text),i==="said"&&!As.hidden&&(Wm.textContent=t.text,As.scrollTop=0,s&&(Lr=t.text,Zw()));let a=[...yo].reverse().find(o=>o.kind===i&&!o.finished&&o.request===n);const r=ia.scrollHeight-ia.scrollTop-ia.clientHeight<24;if(!a){const o=vn("li",i);for(o.append(vn("b","",i),vn("span"),vn("time","",wd())),a={kind:i,request:n,finished:s,element:o},yo.push(a),ia.append(o);yo.length>80;)yo.shift()?.element.remove()}a.finished=s,a.element.classList.toggle("partial",!s),a.element.querySelector("span").textContent=t.text,r&&(ia.scrollTop=ia.scrollHeight)},c3=()=>st.subscribe("voice/state",i=>{const e=String(i?.state??"");ol.textContent=e?`voice: ${e}`:"voice",ol.dataset.state=e}),$f=Ve("#topics"),h3=Ve("#topics-note"),e0=Ve("#filter"),d3=Ve("#topic-names"),Hn=new Map,u3=200,Zf=3e3;function Rd(i){const e=Hn.get(i);if(!e||!e.count)return"nothing yet";const t=performance.now();for(;e.times.length&&t-e.times[0]>Zf;)e.times.shift();if(e.times.length>=2){const s=Math.max(t-e.times[0],20),a=(e.times.length-1)*1e3/Math.min(Zf,s);return`${a>=10?a.toFixed(0):a.toFixed(1)} Hz`}const n=(t-e.last)/1e3;return n<60?`${n.toFixed(0)} s ago`:`${Math.round(n/60)} min ago`}function ll(i,e=0){if(typeof i=="string")return i.length>160?`${i.slice(0,48)}… (${i.length.toLocaleString("en")} characters)`:i;if(e>12||i===null||typeof i!="object")return i;if(Array.isArray(i)){const t=i.slice(0,64).map(n=>ll(n,e+1));return i.length>64?[...t,`… ${i.length-64} more`]:t}return Object.fromEntries(Object.entries(i).map(([t,n])=>[t,ll(n,e+1)]))}function f3(i){const e=vn("div","topic");e.setAttribute("role","listitem"),e.dataset.topic=i.topic;const t=vn("button","topic-head");t.type="button",t.setAttribute("aria-expanded","false");const n=vn("span","names"),s=vn("small","type",i.schemaName);n.append(vn("span","name",i.topic),s);const a=vn("span","rate","–"),r=vn("span","preview");t.append(n,a,r);const o=vn("pre","json");o.hidden=!0,e.append(t,o);const l={topic:i.topic,channel:i,heavy:Zm(i),open:!1,gone:!1,latest:void 0,bytes:0,count:0,times:[],last:0,changed:!1,element:e,rate:a,preview:r,body:o,head:t,type:s,stop:null,refused:!1};return r.textContent=Nh(l),st.overhear(l.topic,(c,h)=>{l.latest=c,l.bytes=h,l.count+=1,l.last=performance.now(),l.times.push(l.last),l.times.length>400&&l.times.splice(0,l.times.length-400),l.changed=!0}),t.addEventListener("click",()=>{l.open=!l.open,t.setAttribute("aria-expanded",String(l.open)),o.hidden=!l.open,l.changed=!0,t0(l,l.open),s0(l)}),l}const Nh=i=>i.heavy?"sound blocks · open to read":"open to read";function t0(i,e){e&&!i.stop?i.stop=st.subscribe(i.topic,()=>{}):!e&&i.stop&&(i.stop(),i.stop=null)}const fr=i=>{const e=Ve("#fold-"+i);return e.hidden||!e.open},Qf=matchMedia("(max-width: 759px)");function Cd(){const i=!ni.hidden&&!Qf.matches,e=Math.ceil(Ve("#bar").getBoundingClientRect().bottom)+12;document.body.style.setProperty("--top",e+"px"),Ot?.stage.setRoom({left:i?Ve("#side").offsetWidth+18:0,right:i?Ve("#messages").offsetWidth+18:0,top:e,bottom:!ni.hidden&&Qf.matches?ni.offsetHeight:0})}let vc,xc=[];function Pa(){const i=!ni.hidden;Jm(rn.camera&&(ls.active()||i&&!fr("camera")));const e=i&&!fr("sound");if(Qm(),e&&rn.mic?_c??=st.subscribe("ears/level",t=>{const n=t?.level_db;typeof n=="number"&&(Ih=10**(n/20))}):(_c?.(),_c=void 0,Ih=0),e?vc??=c3():(vc?.(),vc=void 0),e)xc.length||(xc=[st.subscribe("voice/heard",t=>Jf("heard",t)),st.subscribe("voice/said",t=>Jf("said",t))]);else for(const t of xc.splice(0))t();for(const t of Hn.values())t.open&&t0(t,i&&!fr("topics"));Cd()}function Bo(i){ni.hidden=!i,Ph.setAttribute("aria-expanded",String(i)),Ph.querySelector("span").textContent=i?"Hide all panes":"Show all panes",Pa(),Ve("#panel-menu").hidePopover(),Ve("#menu").focus({preventScroll:!0})}let n0=!1;const i0=()=>{Ot&&(Ot.office.resting=n0&&!ls.active(),Ot.office.busy=ls.active())},ls=V0(st,rn,fi,()=>{Pa(),i0()});Ot&&(Ot.office.afterDraw=ls.frame);ls.connect(o1(i=>{n0=i,i0()}));u1(i=>{ls.devices(),i==="speaker"&&!rn.speaker&&ba?.cancel(),i==="mic"&&!rn.mic&&(ko.hidden=!0),Pa()});m0(Pa);Ph.onclick=()=>Bo(ni.hidden);window.addEventListener("resize",Cd);new ResizeObserver(Cd).observe(Ve("#bar"));const wa=Ve("#fullscreen");wa.disabled=!document.fullscreenEnabled;wa.onclick=async()=>{try{document.fullscreenElement?await document.exitFullscreen():await document.documentElement.requestFullscreen()}catch{wa.title="Full screen is unavailable in this window"}};document.addEventListener("fullscreenchange",()=>{wa.setAttribute("aria-pressed",String(!!document.fullscreenElement)),wa.title=document.fullscreenElement?"Exit full screen (F)":"Full screen (F)"});document.addEventListener("keydown",i=>{if(!document.querySelector("dialog[open]")){if(i.key==="Escape"&&document.fullscreenElement){document.exitFullscreen();return}if(!(i.key==="Escape"&&Ve("#panel-menu").matches(":popover-open"))){if(i.key==="Escape"&&document.body.classList.contains("clean")){document.body.classList.remove("clean"),Bo(!0);return}if(i.key==="Escape"&&!ni.hidden){Bo(!1);return}i.ctrlKey||i.metaKey||i.altKey||i.repeat||i.target?.closest?.("input,select,textarea,[contenteditable]")||(i.key.toLowerCase()==="f"&&wa.click(),i.key.toLowerCase()==="r"&&Ve("#record").click(),i.key.toLowerCase()==="t"&&(document.body.classList.toggle("clean",!ni.hidden),Bo(ni.hidden)))}}});Pa();function s0(i){const e=st.reading(i.topic),t=e?st.refusalOf(i.topic):null;if(i.element.classList.toggle("refused",t!==null),t){i.refused=!0,i.rate.textContent="refused",i.preview.textContent=`refused by the bridge: ${t.why} · ${t.retryInMs?`asked again in ${Math.ceil(t.retryInMs/1e3)} s`:"asked again"}`;return}if(i.refused&&(i.refused=!1,i.changed=!0,i.count===0&&(i.preview.textContent=e?"":Nh(i))),i.element.classList.toggle("unread",!e),!e){i.rate.textContent="–",i.preview.textContent=Nh(i),i.count=0,i.times=[],i.latest=void 0;return}if(i.rate.textContent=i.count?Rd(i.topic):"nothing yet",!i.changed||(i.changed=!1,i.count===0))return;const n=ll(i.latest),s=typeof n=="string"?n:JSON.stringify(n);i.preview.textContent=s.length>400?`${s.slice(0,400)}…`:s,i.open&&(i.body.textContent=`${typeof n=="string"?n:JSON.stringify(n,null,2)}

${i.bytes.toLocaleString("en")} bytes · ${wd()}`)}function a0(){const i=e0.value.trim().toLowerCase();let e=0;for(const n of Hn.values()){const s=i!==""&&!n.topic.toLowerCase().includes(i)&&!n.channel.schemaName.toLowerCase().includes(i);n.element.hidden=s,s||(e+=1)}const t=[...Hn.values()].filter(n=>!n.gone).length;h3.textContent=i?`${e} of ${Hn.size}`:`${t}${t!==Hn.size?` (and ${Hn.size-t} gone)`:""}`}function p3(){ls.channels();const i=new Map;for(const t of st.channels.values())i.has(t.topic)||i.set(t.topic,t);for(const[t,n]of i){let s=Hn.get(t);s||(s=f3(n),Hn.set(t,s)),s.channel=n,s.type.textContent=n.schemaName}for(const t of Hn.values())t.gone=!i.has(t.topic),t.element.classList.toggle("gone",t.gone);const e=[...Hn.values()].sort((t,n)=>t.topic.localeCompare(n.topic));e.some((t,n)=>$f.children[n]!==t.element)&&$f.replaceChildren(...e.map(t=>t.element)),d3.replaceChildren(...e.map(t=>new Option(t.topic))),a0(),l3(),Hm.textContent=`${i.size} topics · ${st.services.size} services`}st.onChannels=p3;e0.addEventListener("input",a0);window.setInterval(()=>{if(!ni.hidden&&!fr("topics"))for(const i of Hn.values())i.element.hidden||s0(i)},u3);const m3=Ve("#publish-topic"),g3=Ve("#publish-body"),Oi=Ve("#publish-note");let r0="";st.onRefused=(i,e)=>{i===r0&&(Oi.dataset.bad="true",Oi.textContent=`refused by the bridge: ${e}`)};Ve("#publish").addEventListener("submit",i=>{i.preventDefault();const e=m3.value.trim();if(Oi.dataset.bad="true",!e){Oi.textContent="a topic first";return}let t;try{t=JSON.parse(g3.value)}catch(n){Oi.textContent=`not JSON: ${n instanceof Error?n.message:String(n)}`;return}try{st.publish(e,t),r0=e,Oi.dataset.bad="false",Oi.textContent=`sent on ${e} at ${wd()}`,Oi.title="The bridge acknowledges nothing it takes: a refusal from it shows here."}catch(n){Oi.textContent=n instanceof Error?n.message:String(n)}});const Cs=Ve("#call-service"),bl=Ve("#call-body"),ns=Ve("#call-note"),wo=Ve("#call-reply"),b3={"voice/say":{text:"Hello from Mirror"},"body/mood":{gesture:"nod"},"body/gaze":{},"actions/call":{op:"call",name:"",args:{}},"skills/call":{op:"call",name:"",args:{}},"think/fast":{prompt:"A warm one-line hello"},"think/slow":{task:"Check tomorrow's weather"},"lamp/socket":{path:"/run/…sock",line:{}}};let Pd=!1;bl.addEventListener("input",()=>{Pd=!0});const o0=i=>JSON.stringify(b3[i]??(/echo/.test(i)?{hello:"mirror"}:{}),null,1).replace(/\n\s*/g," ");let Zn="";Cs.addEventListener("change",()=>{Cs.value&&(Zn=Cs.value,Pd||(bl.value=o0(Zn)),l0())});function l0(){const i=[...new Set([...st.services.values()].map(n=>n.name))].sort();!Zn&&i.length&&(Zn=i[0],Pd||(bl.value=o0(Zn)));const e=Zn!==""&&!i.includes(Zn),t=[...e?[new Option(`${Zn} (not advertised)`,"")]:[],...i.map(n=>new Option(n,n))];t.map(n=>n.text).join(`
`)!==[...Cs.options].map(n=>n.text).join(`
`)&&Cs.replaceChildren(...t),Cs.value=e?"":Zn,Hm.textContent=`${new Set([...st.channels.values()].map(n=>n.topic)).size} topics · ${st.services.size} services`}st.onServices=()=>{l0(),qm()};Ve("#call").addEventListener("submit",i=>{i.preventDefault();const e=Cs.value;if(ns.dataset.bad="true",!e){ns.textContent=Zn?`${Zn} is not advertised now: nothing was called`:"the lamp offers no services yet";return}let t;try{t=JSON.parse(bl.value||"{}")}catch(s){ns.textContent=`not JSON: ${s instanceof Error?s.message:String(s)}`;return}const n=performance.now();ns.dataset.bad="false",ns.textContent=`calling ${e}…`,wo.classList.remove("bad"),st.call(e,t).then(s=>{ns.textContent=`${e} replied in ${Math.round(performance.now()-n)} ms`,wo.textContent=typeof s=="string"?s:JSON.stringify(ll(s),null,2)},s=>{ns.dataset.bad="true",ns.textContent=`${e} failed after ${Math.round(performance.now()-n)} ms`,wo.classList.add("bad"),wo.textContent=s instanceof Error?s.message:String(s)})});window.mirror={ready:al,drawn:()=>Ot?.drawn()??[],said:()=>Ot?.said()??[],soundBlocks:()=>mn.blocks,link:st,listening:()=>({phase:on.phase,topic:on.topic,note:on.note,lost:mn.lost,blocks:mn.blocks,cancelled:mn.cancelled,pending:mn.pending,sequence:mn.header?.sequence??null,level:mn.levelAt()}),Player:Om,ring:()=>Ot?.ringNow()??[]};
